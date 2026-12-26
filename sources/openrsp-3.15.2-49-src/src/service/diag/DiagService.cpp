// SPDX-License-Identifier: GPL-3.0-or-later
// Copyright (C) 2026 the OpenRSP authors
//
// This file is part of OpenRSP.

#include "service/diag/DiagService.h"

#include "platform/Clock.h"
#include "platform/Thread.h"
#include "service/diag/DiagIpcServer.h"

#include <atomic>
#include <cstdio>
#include <cstring>
#include <memory>
#include <string_view>

namespace sdrplay {
namespace service {
namespace diag {

namespace {

template <typename T> bool readPod(const std::uint8_t *p, std::size_t len, T &out)
{
    if (len != sizeof(T)) return false;
    std::memcpy(&out, p, sizeof(T));
    return true;
}

template <typename T> void putPod(std::vector<std::uint8_t> &v, const T &x)
{
    v.resize(sizeof(T));
    std::memcpy(v.data(), &x, sizeof(T));
}

bool validLogPath(const diag_set_log_path_request_t &req)
{
    if ((req.flags & DIAG_LOG_PATH_DEFAULT) != 0) return req.path_len == 0;
    constexpr std::string_view prefix = R"(C:\ProgramData\OpenRSP\logs\)";
    if (req.path_len <= prefix.size() + 4 || req.path_len >= DIAG_LOG_PATH_MAX) return false;
    const std::string_view path(req.path, req.path_len);
    if (!path.starts_with(prefix) || !path.ends_with(".log")) return false;
    for (unsigned char ch : path.substr(prefix.size(), path.size() - prefix.size() - 4))
        if (!((ch >= 'a' && ch <= 'z') || (ch >= 'A' && ch <= 'Z') ||
              (ch >= '0' && ch <= '9') || ch == '-' || ch == '_')) return false;
    return true;
}

bool isStateTopic(std::uint16_t topic)
{
    return topic == DIAG_TOPIC_SERVICE_STATE || topic == DIAG_TOPIC_SLOT_STATE ||
           topic == DIAG_TOPIC_DEVICE_STATE || topic == DIAG_TOPIC_FIRMWARE_STATE ||
           topic == DIAG_TOPIC_POLICY;
}

// Ограничитель частоты для телеметрических тем подписки (max_rate_hz).
struct SubRateState {
    explicit SubRateState(std::uint32_t hz) : maxRateHz(hz) {}
    std::uint32_t maxRateHz = 0;
    std::atomic<std::uint64_t> lastMonoMs{0};
    bool allow(std::uint16_t topic)
    {
        if (maxRateHz == 0 || isStateTopic(topic)) return true;
        const std::uint64_t now = platform::monotonicNanos() / 1000000ull;
        const std::uint64_t prev = lastMonoMs.load(std::memory_order_relaxed);
        if (prev != 0 && now < prev + 1000ull / maxRateHz) return false;
        lastMonoMs.store(now, std::memory_order_relaxed);
        return true;
    }
};

} // namespace

DiagService::DiagService(DiagHost &host, LogHub &logHub) : host_(host), logHub_(logHub) {}

DiagService::~DiagService() { stop(); }

bool DiagService::start(const wchar_t *pipeName)
{
    if (running_.load()) return true;
    stop_ = false;
    server_ = std::make_unique<DiagIpcServer>(*this, pipeName);
    if (!server_->start()) {
        server_.reset();
        return false;
    }
    tickThread_ = platform::Thread::start([this] { tickLoop(); }, "diag-tick");
    running_ = true;
    return true;
}

void DiagService::stop()
{
    if (!running_.exchange(false)) return;
    stop_ = true;
    if (server_) {
        server_->stop();
        server_.reset();
    }
    if (tickThread_) {
        tickThread_->join();
        tickThread_.reset();
    }
    policy_.clear();
    std::lock_guard<std::mutex> lk(stateMtx_);
    conns_.clear();
}

DiagService::ConnState *DiagService::findConnLocked(std::uint32_t connId)
{
    for (auto &e : conns_)
        if (e->id == connId) return &e->st;
    return nullptr;
}

DiagService::ConnState *DiagService::findConn(std::uint32_t connId)
{
    std::lock_guard<std::mutex> lk(stateMtx_);
    return findConnLocked(connId);
}

void DiagService::connectionOpen(std::uint32_t connId, const AuthInfo &auth)
{
    std::lock_guard<std::mutex> lk(stateMtx_);
    auto e = std::make_unique<ConnEntry>();
    e->id = connId;
    e->st.id = connId;
    e->st.auth = auth;
    e->st.level = policyLevelFor(auth.bits);
    conns_.push_back(std::move(e));
}

void DiagService::connectionClosed(std::uint32_t connId)
{
    std::lock_guard<std::mutex> operation(operationMtx_);
    std::vector<std::uint32_t> subs;
    {
        std::lock_guard<std::mutex> lk(stateMtx_);
        ConnState *c = findConnLocked(connId);
        if (!c) return;
        c->sink = nullptr;
        subs.swap(c->subIds);
    }
    for (std::uint32_t id : subs) events_.removeSubscriber(id);
    applyExpired(policy_.releaseConnection(connId));
    std::lock_guard<std::mutex> lk(stateMtx_);
    for (auto it = conns_.begin(); it != conns_.end(); ++it) {
        if ((*it)->id == connId) {
            conns_.erase(it);
            break;
        }
    }
}

void DiagService::setEventSink(std::uint32_t connId, DiagEventSink *sink)
{
    std::lock_guard<std::mutex> lk(stateMtx_);
    ConnState *c = findConnLocked(connId);
    if (c) c->sink = sink;
}

void DiagService::slotRemoved(std::uint16_t slot)
{
    const PolicyEngine::Expired e = policy_.removeSlot(slot);
    for (const PolicyEngine::UnlockSession &u : e.unlocks) {
        char detail[96];
        std::snprintf(detail, sizeof detail, "device removed: unlock %u dropped", u.id);
        audit_.append(0, DIAG_OP_FWDIAG_LOCK, DIAG_OK, slot, 3, detail);
    }
    for (const PolicyEngine::Lease &l : e.leases) {
        char detail[96];
        std::snprintf(detail, sizeof detail, "device removed: lease %u dropped", l.id);
        audit_.append(0, DIAG_OP_RELEASE_EXCLUSIVE_LEASE, DIAG_OK, slot, 3, detail);
        publishEvent(DIAG_TOPIC_SLOT_STATE, DIAG_SEV_INFO, slot, l.generation, 2);
    }
}

void DiagService::deliverEvent(std::uint32_t connId, const diag_event_record_t &ev)
{
    std::lock_guard<std::mutex> lk(stateMtx_);
    ConnState *c = findConnLocked(connId);
    if (c && c->sink) c->sink->sendEventRecord(ev);
}

void DiagService::publishEvent(std::uint16_t topic, std::uint8_t severity, std::uint16_t slot,
                               std::uint32_t generation, std::uint32_t code, const void *payload,
                               std::size_t payloadLen)
{
    events_.publish(topic, severity, slot, generation, code, payload, payloadLen);
}

void DiagService::applyExpired(const PolicyEngine::Expired &e)
{
    for (const PolicyEngine::UnlockSession &u : e.unlocks) {
        diag_slot_request_t req{};
        req.slot_id = u.slot;
        req.generation = u.generation;
        (void)host_.diagFwLock(req);
        audit_.append(0, DIAG_OP_FWDIAG_LOCK, DIAG_OK, u.slot, 3, "unlock session auto-lock");
        publishEvent(DIAG_TOPIC_POLICY, DIAG_SEV_INFO, u.slot, u.generation, 1);
    }
    for (const PolicyEngine::Lease &l : e.leases) {
        // Автолок: unlock-сессии этого lease не должны переживать его истечение/снятие.
        (void)policy_.removeUnlocksForSlot(l.slot, l.generation);
        host_.diagLeaseRelease(l.slot, l.id);
        audit_.append(0, DIAG_OP_RELEASE_EXCLUSIVE_LEASE, DIAG_OK, l.slot, 3, "lease released");
        publishEvent(DIAG_TOPIC_SLOT_STATE, DIAG_SEV_INFO, l.slot, l.generation, 2);
    }
}

void DiagService::tickLoop()
{
    while (!stop_.load()) {
        platform::sleepMs(100);
        if (stop_.load()) break;
        std::lock_guard<std::mutex> operation(operationMtx_);
        applyExpired(policy_.expire(PolicyEngine::nowMs()));
    }
}

void DiagService::audit(std::uint32_t connId, std::uint16_t opcode, diag_status st, std::uint16_t slot,
                        const std::string &what)
{
    ConnState *c = findConn(connId);
    const std::uint32_t pid = c ? c->auth.pid : 0;
    const std::uint8_t level = c ? c->level : 0;
    char buf[128];
    if (c && !c->auth.user.empty())
        std::snprintf(buf, sizeof buf, "status=%u user=%s %s", static_cast<unsigned>(st), c->auth.user.c_str(),
                      what.c_str());
    else
        std::snprintf(buf, sizeof buf, "status=%u %s", static_cast<unsigned>(st), what.c_str());
    audit_.append(pid, opcode, static_cast<std::uint16_t>(st), slot, level, buf);
}

diag_status DiagService::checkLevel(std::uint32_t connId, std::uint8_t required)
{
    ConnState *c = findConn(connId);
    if (!c) return DIAG_INTERNAL_ERROR;
    if (c->level >= required) return DIAG_OK;
    return DIAG_POLICY_DENIED;
}

diag_status DiagService::requireLease(std::uint32_t connId, std::uint16_t slot, std::uint32_t generation)
{
    if (slot >= DIAG_IPC_MAX_SLOTS || generation == 0) return DIAG_INVALID_REQUEST;
    return policy_.leaseOwnedBy(connId, slot, generation, PolicyEngine::nowMs()) ? DIAG_OK : DIAG_NOT_OWNER;
}

diag_status DiagService::requireUnlock(std::uint32_t connId, std::uint16_t slot, std::uint32_t generation,
                                       std::uint64_t now)
{
    if (policy_.unlockActive(connId, slot, generation, now)) return DIAG_OK;
    if (policy_.wasUnlockExpired(connId, slot, generation)) return DIAG_UNLOCK_EXPIRED;
    return DIAG_UNLOCK_REQUIRED;
}

diag_status DiagService::handleRequest(std::uint32_t connId, const diag_frame_header_t &hdr,
                                       const std::uint8_t *payload, std::size_t payloadLen,
                                       std::vector<std::uint8_t> &response)
{
    std::lock_guard<std::mutex> operation(operationMtx_);
    response.clear();
    ConnState *c = findConn(connId);
    if (!c) return DIAG_INTERNAL_ERROR;
    if ((c->auth.bits & DIAG_AUTH_AUTHENTICATED) == 0) return DIAG_POLICY_DENIED;
    if (hdr.proto_major != DIAG_IPC_VERSION_MAJOR) return DIAG_UNSUPPORTED_VERSION;
    if (hdr.flags != 0 || hdr.reserved != 0 || hdr.status != 0 || hdr.request_id == 0) return DIAG_PROTOCOL_ERROR;
    if (payloadLen > DIAG_IPC_SERVER_MAX_PAYLOAD) return DIAG_LIMIT_EXCEEDED;
    if (!c->helloDone && hdr.opcode != DIAG_OP_HELLO) return DIAG_PROTOCOL_ERROR;

    switch (hdr.opcode) {
    case DIAG_OP_HELLO: {
        diag_hello_request_t req{};
        if (!readPod(payload, payloadLen, req)) return DIAG_INVALID_REQUEST;
        if (req.proto_major != DIAG_IPC_VERSION_MAJOR) {
            audit(connId, hdr.opcode, DIAG_UNSUPPORTED_VERSION, DIAG_IPC_SLOT_NONE, "hello rejected");
            return DIAG_UNSUPPORTED_VERSION;
        }
        c->helloDone = true;
        // A pre-extension client decodes the snapshot as an exact-size POD.
        c->extendedSnapshot = (req.desired_features & DIAG_CAP_MASK(DIAG_CAP_OVERLOAD_DIAG)) != 0;
        diag_welcome_response_t w{};
        w.proto_major = DIAG_IPC_VERSION_MAJOR;
        w.proto_minor = DIAG_IPC_VERSION_MINOR;
        host_.diagBuildTag(w.service_version);
        w.api_version_bits = host_.diagApiVersionBits();
        w.service_caps = PolicyEngine::kServiceCaps;
        w.max_payload = DIAG_IPC_SERVER_MAX_PAYLOAD;
        w.max_inflight = 32;
        w.client_pid = c->auth.pid;
        w.auth = c->auth.bits;
        w.policy_level = c->level;
        w.flags = 0;
        putPod(response, w);
        return DIAG_OK;
    }
    case DIAG_OP_GET_SERVICE_SNAPSHOT: {
        if (payloadLen != 0) return DIAG_INVALID_REQUEST;
        diag_service_snapshot_t s{};
        s.service_state = DIAG_SERVICE_RUNNING;
        s.pid = host_.diagProcessId();
        s.uptime_ms = host_.diagUptimeMs();
        s.api_version_bits = host_.diagApiVersionBits();
        host_.diagBuildTag(s.build_tag);
        s.config_epoch = host_.diagConfigEpoch();
        host_.diagLogSeqs(s.log_seq_first, s.log_seq_last);
        s.slot_count = host_.diagSlotCount();
        s.flags = 0;
        s.caps = PolicyEngine::kServiceCaps;
        s.ts_wall_ms = platform::realtimeMicros() / 1000ull;
        s.ts_mono_ns = platform::monotonicNanos();
        putPod(response, s);
        return DIAG_OK;
    }
    case DIAG_OP_GET_SLOTS: {
        if (payloadLen != 0) return DIAG_INVALID_REQUEST;
        diag_slot_info_t infos[DIAG_IPC_MAX_SLOTS] = {};
        std::uint16_t count = 0;
        const diag_status st = host_.diagListSlots(infos, DIAG_IPC_MAX_SLOTS, count);
        if (st != DIAG_OK) return st;
        if (count > DIAG_IPC_MAX_SLOTS) count = DIAG_IPC_MAX_SLOTS;
        response.resize(static_cast<std::size_t>(count) * sizeof(diag_slot_info_t));
        if (count) std::memcpy(response.data(), infos, static_cast<std::size_t>(count) * sizeof(diag_slot_info_t));
        return DIAG_OK;
    }
    case DIAG_OP_GET_DEVICE_SNAPSHOT: {
        diag_slot_request_t req{};
        if (!readPod(payload, payloadLen, req)) return DIAG_INVALID_REQUEST;
        diag_device_snapshot_t snap{};
        const diag_status st = host_.diagDeviceSnapshot(req, snap);
        if (st != DIAG_OK) {
            if (st == DIAG_GENERATION_MISMATCH) {
                diag_error_detail_t ed{};
                ed.detail = snap.generation; // актуальное поколение слота (ErrorDetail)
                std::snprintf(ed.message, sizeof ed.message, "generation mismatch: current=%u", snap.generation);
                putPod(response, ed);
            }
            return st;
        }
        const std::uint64_t now = PolicyEngine::nowMs();
        std::uint32_t leaseId = 0;
        if (policy_.leaseActiveForSlot(req.slot_id, now, leaseId)) snap.lease_id = leaseId;
        snap.unlock_active = policy_.unlockSlotActive(req.slot_id, snap.generation, now) ? 1u : 0u;
        if (c->extendedSnapshot) {
            putPod(response, snap);
        } else {
            snap.sections_mask &= ~DIAG_SNAP_SECTION_OVERLOAD;
            response.resize(offsetof(diag_device_snapshot_t, overload));
            std::memcpy(response.data(), &snap, response.size());
        }
        return DIAG_OK;
    }
    case DIAG_OP_GET_LOG_RING: {
        diag_log_ring_request_t req{};
        if (!readPod(payload, payloadLen, req)) return DIAG_INVALID_REQUEST;
        const LogTailResult tr =
            logHub_.tail(req.after_seq, req.max_records, req.min_level, req.component_mask, req.slot_filter);
        diag_log_ring_response_t out{};
        out.next_seq = tr.next_seq;
        out.first_seq = tr.first_seq;
        out.last_seq = tr.last_seq;
        out.dropped = tr.dropped;
        std::size_t n = tr.records.size();
        if (n > DIAG_IPC_MAX_LOG_RECORDS) n = DIAG_IPC_MAX_LOG_RECORDS;
        out.count = static_cast<std::uint16_t>(n);
        for (std::size_t i = 0; i < n; ++i) out.records[i] = tr.records[i];
        putPod(response, out);
        return DIAG_OK;
    }
    case DIAG_OP_SUBSCRIBE: {
        diag_subscribe_request_t req{};
        if (!readPod(payload, payloadLen, req)) return DIAG_INVALID_REQUEST;
        if (c->subIds.size() >= 16) return DIAG_LIMIT_EXCEEDED;
        const std::uint32_t topics = req.topics_mask & ((1u << DIAG_TOPIC_COUNT) - 1u);
        if (topics == 0) return DIAG_INVALID_REQUEST;
        auto rate = std::make_shared<SubRateState>(req.max_rate_hz);
        const std::uint32_t id = events_.addSubscriber(
            topics, req.min_level, req.slot_filter,
            [this, connId, rate](const diag_event_record_t &ev) {
                if (rate->allow(ev.topic)) deliverEvent(connId, ev);
            });
        if (id == 0) return DIAG_INTERNAL_ERROR;
        c->subIds.push_back(id);
        diag_subscribe_response_t out{};
        out.subscription_id = id;
        putPod(response, out);
        return DIAG_OK;
    }
    case DIAG_OP_UNSUBSCRIBE: {
        diag_unsubscribe_request_t req{};
        if (!readPod(payload, payloadLen, req)) return DIAG_INVALID_REQUEST;
        for (auto it = c->subIds.begin(); it != c->subIds.end(); ++it) {
            if (*it == req.subscription_id) {
                c->subIds.erase(it);
                events_.removeSubscriber(req.subscription_id);
                return DIAG_OK;
            }
        }
        return DIAG_NOT_FOUND;
    }
    case DIAG_OP_GET_CONFIG_SNAPSHOT: {
        if (payloadLen != 0) return DIAG_INVALID_REQUEST;
        diag_config_snapshot_t s{};
        host_.diagConfigSnapshot(s);
        putPod(response, s);
        return DIAG_OK;
    }
    case DIAG_OP_GET_POLICY_INFO: {
        if (payloadLen != 0) return DIAG_INVALID_REQUEST;
        diag_policy_info_t p{};
        p.policy_level = c->level;
        p.unlock_ttl_ms = PolicyEngine::kUnlockTtlMs;
        p.lease_ttl_ms = PolicyEngine::kLeaseDefaultTtlMs;
        p.flags = 0;
        p.capabilities = PolicyEngine::kServiceCaps;
        putPod(response, p);
        return DIAG_OK;
    }
    case DIAG_OP_GET_AUDIT_TAIL: {
        diag_audit_tail_request_t req{};
        if (!readPod(payload, payloadLen, req)) return DIAG_INVALID_REQUEST;
        diag_audit_tail_response_t out{};
        audit_.tail(req.after_seq, req.max_records, out);
        putPod(response, out);
        return DIAG_OK;
    }
    case DIAG_OP_SET_LOG_LEVEL: {
        diag_set_log_level_request_t req{};
        if (!readPod(payload, payloadLen, req)) return DIAG_INVALID_REQUEST;
        const diag_status lv = checkLevel(connId, 1);
        if (lv != DIAG_OK) {
            audit(connId, hdr.opcode, lv, req.slot_id, "set log level denied");
            return lv;
        }
        if (req.level > 4) return DIAG_INVALID_REQUEST;
        diag_set_log_level_response_t out{};
        const diag_status st = host_.diagSetLogLevel(req, out);
        if (st == DIAG_OK) putPod(response, out);
        audit(connId, hdr.opcode, st, req.slot_id, "set log level");
        return st;
    }
    case DIAG_OP_RELOAD_NOTCH_CONFIG: {
        if (payloadLen != 0) return DIAG_INVALID_REQUEST;
        const diag_status lv = checkLevel(connId, 1);
        if (lv != DIAG_OK) {
            audit(connId, hdr.opcode, lv, DIAG_IPC_SLOT_NONE, "reload notch denied");
            return lv;
        }
        diag_reload_notch_response_t out{};
        const diag_status st = host_.diagReloadNotch(out);
        if (st == DIAG_OK) putPod(response, out);
        audit(connId, hdr.opcode, st, DIAG_IPC_SLOT_NONE, "reload notch");
        return st;
    }
    case DIAG_OP_CLEAR_LOG_RING: {
        diag_clear_log_request_t req{};
        if (!readPod(payload, payloadLen, req)) return DIAG_INVALID_REQUEST;
        const diag_status lv = checkLevel(connId, 1);
        if (lv != DIAG_OK) {
            audit(connId, hdr.opcode, lv, DIAG_IPC_SLOT_NONE, "clear log denied");
            return lv;
        }
        if (req.scope > 1) return DIAG_INVALID_REQUEST;
        if (req.scope == 1 && req.slot_id == DIAG_IPC_SLOT_NONE) return DIAG_INVALID_REQUEST;
        host_.diagClearLogRing(req.scope, req.slot_id);
        audit(connId, hdr.opcode, DIAG_OK, req.slot_id, "clear log ring");
        return DIAG_OK;
    }
    case DIAG_OP_GET_NOTCH_CONFIG: {
        if (payloadLen != 0) return DIAG_INVALID_REQUEST;
        diag_notch_config_t cfg{};
        std::vector<double> offsets;
        std::vector<double> rf;
        const diag_status st = host_.diagGetNotchConfig(cfg, offsets, rf);
        if (st != DIAG_OK) return st;
        if (offsets.size() + rf.size() > DIAG_IPC_MAX_NOTCH_LINES) return DIAG_INTERNAL_ERROR;
        cfg.offsets_count = static_cast<std::uint32_t>(offsets.size());
        cfg.rf_count = static_cast<std::uint32_t>(rf.size());
        const std::size_t total = sizeof(cfg) + (offsets.size() + rf.size()) * sizeof(double);
        response.resize(total);
        std::memcpy(response.data(), &cfg, sizeof(cfg));
        std::size_t pos = sizeof(cfg);
        if (!offsets.empty()) {
            std::memcpy(response.data() + pos, offsets.data(), offsets.size() * sizeof(double));
            pos += offsets.size() * sizeof(double);
        }
        if (!rf.empty()) std::memcpy(response.data() + pos, rf.data(), rf.size() * sizeof(double));
        return DIAG_OK;
    }
    case DIAG_OP_APPLY_CONFIG: {
        if (payloadLen < sizeof(diag_config_apply_request_t)) return DIAG_INVALID_REQUEST;
        diag_config_apply_request_t req{};
        std::memcpy(&req, payload, sizeof(req));
        // Reject oversized line counts before allocating or decoding the payload.
        if (req.offsets_count > DIAG_IPC_MAX_NOTCH_LINES ||
            req.rf_count > DIAG_IPC_MAX_NOTCH_LINES - req.offsets_count) return DIAG_LIMIT_EXCEEDED;
        const std::size_t count = static_cast<std::size_t>(req.offsets_count) + req.rf_count;
        if (payloadLen != sizeof(req) + count * sizeof(double)) return DIAG_INVALID_REQUEST;
        const diag_status lv = checkLevel(connId, 1);
        if (lv != DIAG_OK) {
            audit(connId, hdr.opcode, lv, DIAG_IPC_SLOT_NONE, "apply config denied");
            return lv;
        }
        std::vector<double> offsets(req.offsets_count);
        std::vector<double> rf(req.rf_count);
        const std::uint8_t *data = payload + sizeof(req);
        if (!offsets.empty()) {
            std::memcpy(offsets.data(), data, offsets.size() * sizeof(double));
            data += offsets.size() * sizeof(double);
        }
        if (!rf.empty()) std::memcpy(rf.data(), data, rf.size() * sizeof(double));
        diag_config_apply_response_t out{};
        std::string err;
        const diag_status st = host_.diagApplyConfig(req, offsets, rf, out, err);
        if (st == DIAG_OK) {
            putPod(response, out);
            audit(connId, hdr.opcode, st, DIAG_IPC_SLOT_NONE,
                  (req.flags & DIAG_CONFIG_FLAG_DRY_RUN) != 0 ? "validate config" : "apply config");
            if ((req.flags & DIAG_CONFIG_FLAG_DRY_RUN) == 0)
                publishEvent(DIAG_TOPIC_SERVICE_STATE, DIAG_SEV_INFO, DIAG_IPC_SLOT_NONE, 0, 3);
        } else {
            diag_error_detail_t ed{};
            ed.detail = static_cast<std::uint32_t>(st);
            std::snprintf(ed.message, sizeof ed.message, "%s", err.empty() ? "config rejected" : err.c_str());
            putPod(response, ed);
            audit(connId, hdr.opcode, st, DIAG_IPC_SLOT_NONE, "apply config failed: " + err);
        }
        return st;
    }
    case DIAG_OP_SET_LOG_FILE_PATH: {
        if (payloadLen != sizeof(diag_set_log_path_request_t)) return DIAG_INVALID_REQUEST;
        diag_set_log_path_request_t req{};
        std::memcpy(&req, payload, sizeof(req));
        if (req.path_len > DIAG_LOG_PATH_MAX - 1) return DIAG_LIMIT_EXCEEDED;
        if ((req.flags & ~DIAG_LOG_PATH_DEFAULT) != 0 || !validLogPath(req)) return DIAG_INVALID_REQUEST;
        if ((req.flags & DIAG_LOG_PATH_DEFAULT) == 0 && req.path_len > 0 &&
            std::memchr(req.path, '\0', req.path_len) != nullptr)
            return DIAG_INVALID_REQUEST;
        const diag_status lv = checkLevel(connId, 1);
        if (lv != DIAG_OK) {
            audit(connId, hdr.opcode, lv, DIAG_IPC_SLOT_NONE, "set log file path denied");
            return lv;
        }
        diag_set_log_path_response_t out{};
        const diag_status st = host_.diagSetLogFilePath(req, out);
        if (st == DIAG_OK) {
            putPod(response, out);
            audit(connId, hdr.opcode, st, DIAG_IPC_SLOT_NONE, "set log file path");
        } else {
            diag_error_detail_t ed{};
            ed.detail = static_cast<std::uint32_t>(st);
            std::snprintf(ed.message, sizeof ed.message, "set log file path failed");
            putPod(response, ed);
            audit(connId, hdr.opcode, st, DIAG_IPC_SLOT_NONE, "set log file path failed");
        }
        return st;
    }
    case DIAG_OP_ACQUIRE_EXCLUSIVE_LEASE: {
        diag_lease_request_t req{};
        if (!readPod(payload, payloadLen, req)) return DIAG_INVALID_REQUEST;
        const diag_status lv = checkLevel(connId, 3);
        if (lv != DIAG_OK) {
            audit(connId, hdr.opcode, lv, req.slot_id, "lease acquire denied");
            return lv;
        }
        if (req.slot_id >= DIAG_IPC_MAX_SLOTS || req.generation == 0) return DIAG_INVALID_REQUEST;
        const std::uint64_t now = PolicyEngine::nowMs();
        std::uint32_t activeId = 0;
        if (policy_.leaseActiveForSlot(req.slot_id, now, activeId)) return DIAG_BUSY;
        std::uint32_t ttl = req.ttl_ms;
        if (ttl == 0) ttl = PolicyEngine::kLeaseDefaultTtlMs;
        if (ttl > PolicyEngine::kLeaseMaxTtlMs) ttl = PolicyEngine::kLeaseMaxTtlMs;
        const std::uint32_t leaseId = policy_.createLease(connId, req.slot_id, req.generation, ttl, now);
        diag_slot_request_t sreq{};
        sreq.slot_id = req.slot_id;
        sreq.generation = req.generation;
        const diag_status st = host_.diagLeaseAcquire(sreq, leaseId);
        if (st != DIAG_OK) {
            PolicyEngine::Lease tmp;
            (void)policy_.removeLease(leaseId, connId, tmp);
            audit(connId, hdr.opcode, st, req.slot_id, "lease acquire failed");
            return st;
        }
        diag_lease_response_t out{};
        out.lease_id = leaseId;
        out.ttl_ms = ttl;
        putPod(response, out);
        audit(connId, hdr.opcode, DIAG_OK, req.slot_id, "lease acquired");
        publishEvent(DIAG_TOPIC_SLOT_STATE, DIAG_SEV_INFO, req.slot_id, req.generation, 1);
        return DIAG_OK;
    }
    case DIAG_OP_RELEASE_EXCLUSIVE_LEASE: {
        diag_release_lease_request_t req{};
        if (!readPod(payload, payloadLen, req)) return DIAG_INVALID_REQUEST;
        const diag_status lv = checkLevel(connId, 3);
        if (lv != DIAG_OK) return lv;
        PolicyEngine::Lease lease;
        if (!policy_.findLease(req.lease_id, connId, lease)) return DIAG_NOT_FOUND;
        PolicyEngine::Lease tmp;
        if (!policy_.removeLease(req.lease_id, connId, tmp)) return DIAG_NOT_FOUND;
        // Автолок: unlock-сессии этого lease снимаются; прошивку блокирует host при разрушении сессии.
        (void)policy_.removeUnlocksForSlot(lease.slot, lease.generation);
        host_.diagLeaseRelease(lease.slot, lease.id);
        audit(connId, hdr.opcode, DIAG_OK, lease.slot, "lease released");
        publishEvent(DIAG_TOPIC_SLOT_STATE, DIAG_SEV_INFO, lease.slot, lease.generation, 2);
        return DIAG_OK;
    }
    case DIAG_OP_FWDIAG_LOG_GET: {
        diag_slot_request_t req{};
        if (!readPod(payload, payloadLen, req)) return DIAG_INVALID_REQUEST;
        const diag_status lv = checkLevel(connId, 3);
        if (lv != DIAG_OK) return lv;
        const diag_status lease = requireLease(connId, req.slot_id, req.generation);
        if (lease != DIAG_OK) return lease;
        diag_fwdiag_log_t out{};
        const diag_status st = host_.diagFwLogGet(req, out);
        if (st == DIAG_OK) putPod(response, out);
        audit(connId, hdr.opcode, st, req.slot_id, "fwdiag log get");
        return st;
    }
    case DIAG_OP_FWDIAG_LOG_CLEAR: {
        diag_slot_request_t req{};
        if (!readPod(payload, payloadLen, req)) return DIAG_INVALID_REQUEST;
        const diag_status lv = checkLevel(connId, 3);
        if (lv != DIAG_OK) return lv;
        const diag_status lease = requireLease(connId, req.slot_id, req.generation);
        if (lease != DIAG_OK) return lease;
        const diag_status st = host_.diagFwLogClear(req);
        audit(connId, hdr.opcode, st, req.slot_id, "fwdiag log clear");
        return st;
    }
    case DIAG_OP_FWDIAG_SELFTEST: {
        diag_fwdiag_selftest_request_t req{};
        if (!readPod(payload, payloadLen, req)) return DIAG_INVALID_REQUEST;
        const diag_status lv = checkLevel(connId, 3);
        if (lv != DIAG_OK) return lv;
        const diag_status lease = requireLease(connId, req.slot_id, req.generation);
        if (lease != DIAG_OK) return lease;
        diag_fwdiag_selftest_response_t out{};
        const diag_status st = host_.diagFwSelfTest(req, out);
        if (st == DIAG_OK) putPod(response, out);
        audit(connId, hdr.opcode, st, req.slot_id, "fwdiag selftest");
        return st;
    }
    case DIAG_OP_FWDIAG_UNLOCK: {
        diag_slot_request_t req{};
        if (!readPod(payload, payloadLen, req)) return DIAG_INVALID_REQUEST;
        const diag_status lv = checkLevel(connId, 3);
        if (lv != DIAG_OK) {
            audit(connId, hdr.opcode, lv, req.slot_id, "fwdiag unlock denied");
            return lv;
        }
        const diag_status lease = requireLease(connId, req.slot_id, req.generation);
        if (lease != DIAG_OK) return lease;
        const diag_status st = host_.diagFwUnlock(req);
        if (st != DIAG_OK) {
            audit(connId, hdr.opcode, st, req.slot_id, "fwdiag unlock failed");
            return st;
        }
        const std::uint32_t ttl = PolicyEngine::kUnlockTtlMs;
        const std::uint32_t id =
            policy_.createUnlock(connId, req.slot_id, req.generation, ttl, PolicyEngine::nowMs());
        diag_fwdiag_unlock_response_t out{};
        out.unlock_id = id;
        out.ttl_ms = ttl;
        putPod(response, out);
        audit(connId, hdr.opcode, DIAG_OK, req.slot_id, "fwdiag unlocked");
        publishEvent(DIAG_TOPIC_POLICY, DIAG_SEV_INFO, req.slot_id, req.generation, 2);
        return DIAG_OK;
    }
    case DIAG_OP_FWDIAG_LOCK: {
        diag_fwdiag_lock_request_t req{};
        if (!readPod(payload, payloadLen, req)) return DIAG_INVALID_REQUEST;
        const diag_status lv = checkLevel(connId, 3);
        if (lv != DIAG_OK) return lv;
        PolicyEngine::UnlockSession sess;
        if (!policy_.removeUnlock(req.unlock_id, connId, sess)) return DIAG_NOT_FOUND;
        const diag_status lease = requireLease(connId, sess.slot, sess.generation);
        if (lease != DIAG_OK) return lease;
        diag_slot_request_t sreq{};
        sreq.slot_id = sess.slot;
        sreq.generation = sess.generation;
        (void)host_.diagFwLock(sreq);
        audit(connId, hdr.opcode, DIAG_OK, sess.slot, "fwdiag locked");
        publishEvent(DIAG_TOPIC_POLICY, DIAG_SEV_INFO, sess.slot, sess.generation, 1);
        return DIAG_OK;
    }
    case DIAG_OP_WREG: {
        diag_wreg_request_t req{};
        if (!readPod(payload, payloadLen, req)) return DIAG_INVALID_REQUEST;
        const diag_status lv = checkLevel(connId, 3);
        if (lv != DIAG_OK) {
            audit(connId, hdr.opcode, lv, req.slot_id, "wreg denied");
            return lv;
        }
        const diag_status lease = requireLease(connId, req.slot_id, req.generation);
        if (lease != DIAG_OK) return lease;
        diag_wreg_response_t out{};
        const diag_status st = host_.diagWreg(req, out);
        if (st == DIAG_OK) putPod(response, out);
        audit(connId, hdr.opcode, st, req.slot_id, "wreg");
        return st;
    }
    case DIAG_OP_RDREG: {
        diag_rdreg_request_t req{};
        if (!readPod(payload, payloadLen, req)) return DIAG_INVALID_REQUEST;
        const diag_status lv = checkLevel(connId, 3);
        if (lv != DIAG_OK) return lv;
        const diag_status lease = requireLease(connId, req.slot_id, req.generation);
        if (lease != DIAG_OK) return lease;
        diag_rdreg_response_t out{};
        const diag_status st = host_.diagRdreg(req, out);
        if (st == DIAG_OK) putPod(response, out);
        audit(connId, hdr.opcode, st, req.slot_id, "rdreg");
        return st;
    }
    case DIAG_OP_BATCH_WREG: {
        diag_batch_wreg_request_t req{};
        if (!readPod(payload, payloadLen, req)) return DIAG_INVALID_REQUEST;
        const diag_status lv = checkLevel(connId, 3);
        if (lv != DIAG_OK) {
            audit(connId, hdr.opcode, lv, req.slot_id, "batch wreg denied");
            return lv;
        }
        const diag_status lease = requireLease(connId, req.slot_id, req.generation);
        if (lease != DIAG_OK) return lease;
        if (req.count == 0 || req.count > DIAG_IPC_MAX_BATCH) return DIAG_INVALID_REQUEST;
        const diag_status ul = requireUnlock(connId, req.slot_id, req.generation, PolicyEngine::nowMs());
        if (ul != DIAG_OK) {
            audit(connId, hdr.opcode, ul, req.slot_id, "batch wreg unlock required");
            return ul;
        }
        diag_batch_wreg_response_t out{};
        const diag_status st = host_.diagBatchWreg(req, out);
        if (st == DIAG_OK) putPod(response, out);
        audit(connId, hdr.opcode, st, req.slot_id, "batch wreg");
        return st;
    }
    case DIAG_OP_SPI_TUNER: {
        diag_spi_tuner_request_t req{};
        if (!readPod(payload, payloadLen, req)) return DIAG_INVALID_REQUEST;
        const diag_status lv = checkLevel(connId, 3);
        if (lv != DIAG_OK) return lv;
        const diag_status lease = requireLease(connId, req.slot_id, req.generation);
        if (lease != DIAG_OK) return lease;
        const diag_status st = host_.diagSpiTuner(req);
        audit(connId, hdr.opcode, st, req.slot_id, "spi tuner");
        return st;
    }
    case DIAG_OP_EEPROM_READ: {
        diag_eeprom_read_request_t req{};
        if (!readPod(payload, payloadLen, req)) return DIAG_INVALID_REQUEST;
        const diag_status lv = checkLevel(connId, 3);
        if (lv != DIAG_OK) return lv;
        const diag_status lease = requireLease(connId, req.slot_id, req.generation);
        if (lease != DIAG_OK) return lease;
        if (req.len == 0 || req.len > DIAG_IPC_MAX_EEPROM ||
            static_cast<std::uint32_t>(req.addr) + req.len > 0x10000u) return DIAG_LIMIT_EXCEEDED;
        diag_eeprom_read_response_t out{};
        const diag_status st = host_.diagEepromRead(req, out);
        if (st == DIAG_OK) putPod(response, out);
        audit(connId, hdr.opcode, st, req.slot_id, "eeprom read");
        return st;
    }
    case DIAG_OP_EEPROM_WRITE: {
        diag_eeprom_write_request_t req{};
        if (!readPod(payload, payloadLen, req)) return DIAG_INVALID_REQUEST;
        const diag_status lv = checkLevel(connId, 3);
        if (lv != DIAG_OK) {
            audit(connId, hdr.opcode, lv, req.slot_id, "eeprom write denied");
            return lv;
        }
        const diag_status lease = requireLease(connId, req.slot_id, req.generation);
        if (lease != DIAG_OK) return lease;
        if (req.confirm != 1) return DIAG_INVALID_REQUEST;
        if (req.len == 0 || req.len > DIAG_IPC_MAX_EEPROM ||
            static_cast<std::uint32_t>(req.addr) + req.len > 0x10000u) return DIAG_LIMIT_EXCEEDED;
        const diag_status ul = requireUnlock(connId, req.slot_id, req.generation, PolicyEngine::nowMs());
        if (ul != DIAG_OK) {
            audit(connId, hdr.opcode, ul, req.slot_id, "eeprom write unlock required");
            return ul;
        }
        const diag_status st = host_.diagEepromWrite(req);
        audit(connId, hdr.opcode, st, req.slot_id, "eeprom write");
        return st;
    }
    case DIAG_OP_REBOOT_TO_LOADER: {
        diag_reboot_request_t req{};
        if (!readPod(payload, payloadLen, req)) return DIAG_INVALID_REQUEST;
        const diag_status lv = checkLevel(connId, 3);
        if (lv != DIAG_OK) {
            audit(connId, hdr.opcode, lv, req.slot_id, "reboot denied");
            return lv;
        }
        const diag_status lease = requireLease(connId, req.slot_id, req.generation);
        if (lease != DIAG_OK) return lease;
        if (req.confirm != 1) return DIAG_INVALID_REQUEST;
        const diag_status ul = requireUnlock(connId, req.slot_id, req.generation, PolicyEngine::nowMs());
        if (ul != DIAG_OK) {
            audit(connId, hdr.opcode, ul, req.slot_id, "reboot unlock required");
            return ul;
        }
        const diag_status st = host_.diagRebootToLoader(req);
        audit(connId, hdr.opcode, st, req.slot_id, "reboot to loader");
        if (st == DIAG_OK)
            publishEvent(DIAG_TOPIC_FIRMWARE_STATE, DIAG_SEV_WARNING, req.slot_id, req.generation, 1);
        return st;
    }
    case DIAG_OP_GET_EXPERIMENTAL: {
        diag_slot_request_t req{};
        if (!readPod(payload, payloadLen, req)) return DIAG_INVALID_REQUEST;
        const diag_status lv = checkLevel(connId, 3);
        if (lv != DIAG_OK) {
            audit(connId, hdr.opcode, lv, req.slot_id, "experimental get denied");
            return lv;
        }
        diag_experimental_get_response_t out{};
        const diag_status st = host_.diagGetExperimental(req, out);
        if (st == DIAG_OK) putPod(response, out);
        audit(connId, hdr.opcode, st, req.slot_id, "experimental get");
        return st;
    }
    case DIAG_OP_SET_EXPERIMENTAL: {
        diag_experimental_set_request_t req{};
        if (!readPod(payload, payloadLen, req)) return DIAG_INVALID_REQUEST;
        const diag_status lv = checkLevel(connId, 3);
        if (lv != DIAG_OK) {
            audit(connId, hdr.opcode, lv, req.slot_id, "experimental set denied");
            return lv;
        }
        if (req.generation == 0) return DIAG_INVALID_REQUEST;
        const diag_status st = host_.diagSetExperimental(req);
        audit(connId, hdr.opcode, st, req.slot_id, "experimental set");
        return st;
    }
    default: return DIAG_UNSUPPORTED_OPCODE;
    }
}

} // namespace diag
} // namespace service
} // namespace sdrplay
