// SPDX-License-Identifier: GPL-3.0-or-later
// Copyright (C) 2026 the OpenRSP authors
//
// This file is part of OpenRSP.
//
// OpenRSP is free software: you can redistribute it and/or modify it under the terms of the
// GNU General Public License as published by the Free Software Foundation, either version 3 of
// the License, or (at your option) any later version.
//
// OpenRSP is distributed in the hope that it will be useful, but WITHOUT ANY WARRANTY; without
// even the implied warranty of MERCHANTABILITY or FITNESS FOR A PARTICULAR PURPOSE. See the
// GNU General Public License for more details.
//
// You should have received a copy of the GNU General Public License along with OpenRSP. If
// not, see <https://www.gnu.org/licenses/>.

// Автономный тест Diag/Control IPC v2 (без USB и без службы): DiagService + named pipe
// с фиктивным DiagHost проверяет handshake, L0/L1/L3-политику, ErrorDetail, подписку,
// события и аудит. Требует собранные libsdrplay_core.a и libsdrplay_platform.a (см. README).
#if defined(_WIN32)
#include "diag_ipc_v2.h"
#include "platform/LogSink.h"
#include "service/diag/DiagService.h"
#include "service/diag/LogHub.h"
#include "service/diag/Policy.h"

#include <windows.h>

#include <atomic>
#include <cmath>
#include <cstdio>
#include <cstring>
#include <mutex>
#include <string>
#include <thread>
#include <vector>

using namespace sdrplay;
using namespace sdrplay::service::diag;

namespace {

struct NullSink final : platform::LogSink {
    void write(platform::LogPriority, const std::string &) override {}
};

struct FakeHost final : DiagHost {
    std::atomic<int> logLevel{3};
    std::atomic<int> reloads{0};
    std::atomic<int> cleared{0};
    mutable std::mutex notchMtx;
    bool notchEnabled = true;
    double notchBw = 100.0;
    std::vector<double> notchOffsets{-150000.0};
    std::vector<double> notchRf{288000000.0};
    std::uint64_t notchEpoch = 1;
    int applies = 0;
    std::uint32_t experimentalConfig = 0;
    std::atomic<int> logPathSets{0};
    std::uint32_t diagProcessId() const override { return 4242; }
    std::uint64_t diagUptimeMs() const override { return 12345; }
    std::uint32_t diagApiVersionBits() const override
    {
        const float v = 3.15f;
        std::uint32_t b = 0;
        std::memcpy(&b, &v, sizeof b);
        return b;
    }
    void diagBuildTag(char out[32]) const override { std::snprintf(out, 32, "%s", "Harness 1.0"); }
    std::uint64_t diagConfigEpoch() const override { return 7; }
    void diagLogSeqs(std::uint64_t &first, std::uint64_t &last) const override
    {
        first = 10;
        last = 20;
    }
    std::uint16_t diagSlotCount() override { return 1; }
    diag_status diagListSlots(diag_slot_info_t *out, std::uint16_t max, std::uint16_t &count) override
    {
        if (max < 1) return DIAG_LIMIT_EXCEEDED;
        out[0] = diag_slot_info_t{};
        out[0].slot_id = 0;
        out[0].present = 1;
        out[0].dev_avail = 1;
        out[0].hw_ver = 1;
        out[0].generation = 5;
        std::snprintf(out[0].serial, sizeof out[0].serial, "%s", "TEST000001");
        count = 1;
        return DIAG_OK;
    }
    void diagConfigSnapshot(diag_config_snapshot_t &out) const override
    {
        out = diag_config_snapshot_t{};
        out.log_level = static_cast<std::uint8_t>(logLevel.load());
        std::snprintf(out.firmware_set, sizeof out.firmware_set, "%s", "own");
        std::lock_guard<std::mutex> lk(notchMtx);
        out.notch_enabled = notchEnabled ? 1u : 0u;
        out.notch_bandwidth_hz = notchBw;
        out.notch_offsets = static_cast<std::uint32_t>(notchOffsets.size());
        out.notch_rf = static_cast<std::uint32_t>(notchRf.size());
        out.notch_epoch = notchEpoch;
    }
    diag_status diagDeviceSnapshot(const diag_slot_request_t &req, diag_device_snapshot_t &out) override
    {
        if (req.generation != 0 && req.generation != 5) {
            out.generation = 9;
            return DIAG_GENERATION_MISMATCH;
        }
        if (req.slot_id != 0) return DIAG_NOT_FOUND;
        out.generation = 5;
        out.sections_mask = DIAG_SNAP_SECTION_PARAMS | DIAG_SNAP_SECTION_OVERLOAD;
        out.overload.blocks = 987;
        return DIAG_OK;
    }
    diag_status diagSetLogLevel(const diag_set_log_level_request_t &req,
                                diag_set_log_level_response_t &out) override
    {
        out = diag_set_log_level_response_t{};
        logLevel.store(req.level);
        out.applied_level = req.level;
        out.slot_id = req.slot_id;
        return DIAG_OK;
    }
    diag_status diagReloadNotch(diag_reload_notch_response_t &out) override
    {
        out = diag_reload_notch_response_t{};
        out.epoch = static_cast<std::uint64_t>(++reloads);
        out.bandwidth_hz = 100.0;
        out.lines = 231;
        out.enabled = 1;
        return DIAG_OK;
    }
    void diagClearLogRing(std::uint8_t, std::uint16_t) override { ++cleared; }
    diag_status diagGetNotchConfig(diag_notch_config_t &out, std::vector<double> &offsets,
                                   std::vector<double> &rf) override
    {
        std::lock_guard<std::mutex> lk(notchMtx);
        out = diag_notch_config_t{};
        out.enabled = notchEnabled ? 1u : 0u;
        out.bandwidth_hz = notchBw;
        out.offsets_count = static_cast<std::uint32_t>(notchOffsets.size());
        out.rf_count = static_cast<std::uint32_t>(notchRf.size());
        out.epoch = notchEpoch;
        offsets = notchOffsets;
        rf = notchRf;
        return DIAG_OK;
    }
    diag_status diagApplyConfig(const diag_config_apply_request_t &req, const std::vector<double> &offsets,
                                const std::vector<double> &rf, diag_config_apply_response_t &out,
                                std::string &err) override
    {
        std::lock_guard<std::mutex> lk(notchMtx);
        if ((req.flags & ~(DIAG_CONFIG_FLAG_DRY_RUN | DIAG_CONFIG_FLAG_RESTORE_DEFAULTS)) != 0) {
            err = "unknown flags";
            return DIAG_INVALID_REQUEST;
        }
        const bool dry = (req.flags & DIAG_CONFIG_FLAG_DRY_RUN) != 0;
        const bool restore = (req.flags & DIAG_CONFIG_FLAG_RESTORE_DEFAULTS) != 0;
        if (req.log_level != DIAG_CONFIG_LOG_LEVEL_KEEP && req.log_level > 4) {
            err = "bad log_level";
            return DIAG_INVALID_REQUEST;
        }
        if (offsets.size() + rf.size() > DIAG_IPC_MAX_NOTCH_LINES) {
            err = "too many notch lines";
            return DIAG_LIMIT_EXCEEDED;
        }
        if (restore && (!offsets.empty() || !rf.empty())) {
            err = "restore defaults takes no lines";
            return DIAG_INVALID_REQUEST;
        }
        const bool enabled = restore ? true : req.notch_enabled != 0;
        const double bw = restore ? 100.0 : req.notch_bandwidth_hz;
        if (!std::isfinite(bw) || bw <= 0.0 || bw > 100000.0) {
            err = "bad bandwidth_hz";
            return DIAG_INVALID_REQUEST;
        }
        const std::size_t lines = restore ? 231 : offsets.size() + rf.size();
        if (enabled && lines == 0) {
            err = "enabled but no offset_hz/rf_hz lines";
            return DIAG_INVALID_REQUEST;
        }
        if (!dry) {
            notchEnabled = enabled;
            notchBw = bw;
            if (restore) {
                notchOffsets.clear();
                notchRf.assign(231, 1000000.0);
            } else {
                notchOffsets = offsets;
                notchRf = rf;
            }
            ++notchEpoch;
            ++applies;
            if (req.log_level != DIAG_CONFIG_LOG_LEVEL_KEEP) logLevel.store(req.log_level);
        }
        out = diag_config_apply_response_t{};
        out.epoch = notchEpoch;
        out.applied = dry ? 0 : 1;
        out.notch_enabled = enabled ? 1u : 0u;
        out.log_level = req.log_level != DIAG_CONFIG_LOG_LEVEL_KEEP ? req.log_level
                                                                    : static_cast<std::uint8_t>(logLevel.load());
out.lines = static_cast<std::uint32_t>(lines);
        out.bandwidth_hz = bw;
        return DIAG_OK;
    }
    diag_status diagSetLogFilePath(const diag_set_log_path_request_t &req,
                                   diag_set_log_path_response_t &out) override
    {
        std::lock_guard<std::mutex> lk(notchMtx);
        if ((req.flags & ~DIAG_LOG_PATH_DEFAULT) != 0 || req.path_len > DIAG_LOG_PATH_MAX - 1)
            return DIAG_INVALID_REQUEST;
        if ((req.flags & DIAG_LOG_PATH_DEFAULT) == 0 &&
            (req.path_len == 0 || std::memchr(req.path, '\0', req.path_len) != nullptr))
            return DIAG_INVALID_REQUEST;
        out = diag_set_log_path_response_t{};
        if ((req.flags & DIAG_LOG_PATH_DEFAULT) != 0) {
            const char def[] = "C:\\ProgramData\\OpenRSP\\logs\\service.log";
            std::snprintf(out.path, sizeof out.path, "%s", def);
            out.path_len = static_cast<std::uint32_t>(std::strlen(def));
        } else {
            std::memcpy(out.path, req.path, req.path_len);
            out.path[req.path_len] = '\0';
            out.path_len = req.path_len;
        }
        out.applied = 1;
        ++logPathSets;
        return DIAG_OK;
    }
    diag_status diagLeaseAcquire(const diag_slot_request_t &, std::uint32_t) override { return DIAG_OK; }
    void diagLeaseRelease(std::uint16_t, std::uint32_t) override {}
    diag_status diagFwLogGet(const diag_slot_request_t &, diag_fwdiag_log_t &) override
    {
        return DIAG_NOT_OWNER;
    }
    diag_status diagFwLogClear(const diag_slot_request_t &) override { return DIAG_NOT_OWNER; }
    diag_status diagFwSelfTest(const diag_fwdiag_selftest_request_t &, diag_fwdiag_selftest_response_t &) override
    {
        return DIAG_NOT_OWNER;
    }
    diag_status diagFwUnlock(const diag_slot_request_t &) override { return DIAG_NOT_OWNER; }
    diag_status diagFwLock(const diag_slot_request_t &) override { return DIAG_NOT_OWNER; }
    diag_status diagGetExperimental(const diag_slot_request_t &req,
                                    diag_experimental_get_response_t &out) override
    {
        if (req.slot_id != 0) return DIAG_NOT_FOUND;
        if (req.generation != 0 && req.generation != 5) return DIAG_GENERATION_MISMATCH;
        out = diag_experimental_get_response_t{};
        out.config = experimentalConfig;
        return DIAG_OK;
    }
    diag_status diagSetExperimental(const diag_experimental_set_request_t &req) override
    {
        if (req.slot_id != 0) return DIAG_NOT_FOUND;
        if (req.generation != 0 && req.generation != 5) return DIAG_GENERATION_MISMATCH;
        if ((req.config & ~0x0F7Fu) != 0) return DIAG_INVALID_REQUEST;
        const std::uint32_t iflp = (req.config >> 8) & 7u;
        if (iflp != 0u && iflp != 1u && iflp != 2u && iflp != 4u) return DIAG_INVALID_REQUEST;
        experimentalConfig = req.config;
        return DIAG_OK;
    }
    diag_status diagWreg(const diag_wreg_request_t &, diag_wreg_response_t &) override { return DIAG_NOT_OWNER; }
    diag_status diagRdreg(const diag_rdreg_request_t &, diag_rdreg_response_t &) override { return DIAG_NOT_OWNER; }
    diag_status diagBatchWreg(const diag_batch_wreg_request_t &, diag_batch_wreg_response_t &) override
    {
        return DIAG_NOT_OWNER;
    }
    diag_status diagSpiTuner(const diag_spi_tuner_request_t &) override { return DIAG_NOT_OWNER; }
    diag_status diagEepromRead(const diag_eeprom_read_request_t &, diag_eeprom_read_response_t &) override
    {
        return DIAG_NOT_OWNER;
    }
    diag_status diagEepromWrite(const diag_eeprom_write_request_t &) override { return DIAG_NOT_OWNER; }
    diag_status diagRebootToLoader(const diag_reboot_request_t &) override { return DIAG_NOT_OWNER; }
};

int g_fail = 0;

void check(bool ok, const char *what)
{
    std::printf("%s %s\n", ok ? "ok  " : "FAIL", what);
    if (!ok) ++g_fail;
}

struct Client {
    HANDLE h = INVALID_HANDLE_VALUE;
    std::uint64_t nextReq = 1;
    DiagService *direct = nullptr;
    std::uint32_t directId = 0;

    bool open(const wchar_t *pipeName = L"\\\\.\\pipe\\OpenRSP.Control.UnitTest")
    {
        for (int i = 0; i < 200; ++i) {
            h = CreateFileW(pipeName, FILE_READ_DATA | FILE_WRITE_DATA | FILE_READ_ATTRIBUTES |
                                      FILE_WRITE_ATTRIBUTES | SYNCHRONIZE, 0, nullptr, OPEN_EXISTING,
                            SECURITY_SQOS_PRESENT | SECURITY_IDENTIFICATION, nullptr);
            if (h != INVALID_HANDLE_VALUE) break;
            Sleep(10);
        }
        if (h == INVALID_HANDLE_VALUE) return false;
        DWORD mode = PIPE_READMODE_MESSAGE;
        SetNamedPipeHandleState(h, &mode, nullptr, nullptr);
        return true;
    }

    void close()
    {
        if (h != INVALID_HANDLE_VALUE) CloseHandle(h);
        h = INVALID_HANDLE_VALUE;
    }

    bool sendFrame(std::uint16_t msgType, std::uint16_t opcode, std::uint64_t reqId, const void *payload,
                   std::size_t len)
    {
        std::vector<std::uint8_t> buf(DIAG_IPC_HEADER_SIZE + len);
        diag_frame_header_t hdr{};
        hdr.magic = DIAG_IPC_MAGIC;
        hdr.proto_major = DIAG_IPC_VERSION_MAJOR;
        hdr.proto_minor = DIAG_IPC_VERSION_MINOR;
        hdr.msg_type = msgType;
        hdr.opcode = opcode;
        hdr.request_id = reqId;
        hdr.payload_len = static_cast<std::uint32_t>(len);
        std::memcpy(buf.data(), &hdr, sizeof hdr);
        if (len) std::memcpy(buf.data() + DIAG_IPC_HEADER_SIZE, payload, len);
        DWORD written = 0;
        return WriteFile(h, buf.data(), static_cast<DWORD>(buf.size()), &written, nullptr) &&
               written == buf.size();
    }

    bool recvFrame(diag_frame_header_t &hdr, std::vector<std::uint8_t> &payload)
    {
        std::vector<std::uint8_t> buf(1 + DIAG_IPC_SERVER_MAX_PAYLOAD);
        DWORD got = 0;
        if (!ReadFile(h, buf.data(), static_cast<DWORD>(buf.size()), &got, nullptr)) return false;
        if (got < DIAG_IPC_HEADER_SIZE) return false;
        std::memcpy(&hdr, buf.data(), sizeof hdr);
        if (hdr.payload_len > DIAG_IPC_SERVER_MAX_PAYLOAD) return false;
        payload.assign(buf.begin() + DIAG_IPC_HEADER_SIZE, buf.begin() + DIAG_IPC_HEADER_SIZE + hdr.payload_len);
        return true;
    }

    // Отправить запрос и получить ответ; события (DIAG_MSG_EVENT) пропускаются.
    int request(std::uint16_t opcode, const void *payload, std::size_t len, diag_frame_header_t &hdr,
                std::vector<std::uint8_t> &resp)
    {
        const std::uint64_t id = nextReq++;
        if (direct) {
            hdr = {};
            hdr.magic = DIAG_IPC_MAGIC;
            hdr.proto_major = DIAG_IPC_VERSION_MAJOR;
            hdr.msg_type = DIAG_MSG_REQUEST;
            hdr.opcode = opcode;
            hdr.request_id = id;
            hdr.payload_len = static_cast<std::uint32_t>(len);
            const auto result = direct->handleRequest(directId, hdr, static_cast<const std::uint8_t *>(payload), len, resp);
            hdr.msg_type = DIAG_MSG_RESPONSE;
            hdr.status = static_cast<std::uint16_t>(result);
            return result;
        }
        if (!sendFrame(DIAG_MSG_REQUEST, opcode, id, payload, len)) return -1;
        for (;;) {
            if (!recvFrame(hdr, resp)) return -1;
            if (hdr.msg_type == DIAG_MSG_EVENT) continue;
            if (hdr.request_id != id) return -1;
            return static_cast<int>(hdr.status);
        }
    }
};

template <typename T> const T *as(const std::vector<std::uint8_t> &v)
{
    return v.size() == sizeof(T) ? reinterpret_cast<const T *>(v.data()) : nullptr;
}

} // namespace

int main()
{
    std::setvbuf(stdout, nullptr, _IONBF, 0);
    NullSink sink;
    LogHub hub(&sink);
    FakeHost host;
    DiagService svc(host, hub);
    if (!svc.start(L"\\\\.\\pipe\\OpenRSP.Control.UnitTest")) {
        std::printf("FAIL start\n");
        return 1;
    }

    bool clientOk = false;
    std::thread th([&] {
        Client c;
        if (!c.open()) {
            check(false, "pipe connect");
            return;
        }
        diag_frame_header_t h{};
        std::vector<std::uint8_t> resp;

        // 1. Запрос до Hello -> ProtocolError с ErrorDetail.
        int st = c.request(DIAG_OP_GET_SLOTS, nullptr, 0, h, resp);
        const diag_error_detail_t *ed = as<diag_error_detail_t>(resp);
        check(st == DIAG_PROTOCOL_ERROR && ed != nullptr && ed->message[0] != '\0',
              "pre-hello request rejected with error detail");

        // 2. Hello.
        diag_hello_request_t hello{};
        std::snprintf(hello.client_name, sizeof hello.client_name, "%s", "harness");
        std::snprintf(hello.client_version, sizeof hello.client_version, "%s", "1.0");
        hello.proto_major = DIAG_IPC_VERSION_MAJOR;
        hello.proto_minor = DIAG_IPC_VERSION_MINOR;
        st = c.request(DIAG_OP_HELLO, &hello, sizeof hello, h, resp);
        const diag_welcome_response_t *w = as<diag_welcome_response_t>(resp);
        check(st == DIAG_OK && h.msg_type == DIAG_MSG_RESPONSE && w != nullptr, "hello response");
        std::uint8_t policyLevel = 0;
        if (w) {
            policyLevel = w->policy_level;
            check(w->proto_major == 1 && w->max_payload == DIAG_IPC_SERVER_MAX_PAYLOAD, "welcome proto/payload");
            check(w->service_caps != 0 && w->policy_level == policyLevelFor(w->auth) &&
                      (w->auth & DIAG_AUTH_AUTHENTICATED) != 0, "welcome caps/policy");
            check((w->service_caps & DIAG_CAP_MASK(DIAG_CAP_CONFIG_APPLY)) != 0, "welcome config_apply cap");
            check((w->service_caps & DIAG_CAP_MASK(DIAG_CAP_OVERLOAD_DIAG)) != 0, "welcome overload_diag cap");
            check(w->client_pid == static_cast<std::uint32_t>(GetCurrentProcessId()), "welcome client pid");
            std::printf("     policy_level=%u auth=0x%08x caps=0x%016llx\n", w->policy_level, w->auth,
                        static_cast<unsigned long long>(w->service_caps));
        }

        // 3. Service snapshot.
        st = c.request(DIAG_OP_GET_SERVICE_SNAPSHOT, nullptr, 0, h, resp);
        const diag_service_snapshot_t *ss = as<diag_service_snapshot_t>(resp);
        check(st == DIAG_OK && ss && ss->pid == 4242 && ss->slot_count == 1 && ss->config_epoch == 7 &&
                  ss->log_seq_first == 10 && ss->log_seq_last == 20 && std::strcmp(ss->build_tag, "Harness 1.0") == 0,
              "service snapshot");

        // 4. Slots.
        st = c.request(DIAG_OP_GET_SLOTS, nullptr, 0, h, resp);
        const diag_slot_info_t *slot = as<diag_slot_info_t>(resp);
        check(st == DIAG_OK && slot && slot->slot_id == 0 && slot->present == 1 && slot->generation == 5 &&
                  std::strcmp(slot->serial, "TEST000001") == 0,
              "slots");

        // 5. Policy info.
        st = c.request(DIAG_OP_GET_POLICY_INFO, nullptr, 0, h, resp);
        const diag_policy_info_t *pi = as<diag_policy_info_t>(resp);
        check(st == DIAG_OK && pi && pi->capabilities == PolicyEngine::kServiceCaps &&
                  pi->unlock_ttl_ms == PolicyEngine::kUnlockTtlMs,
              "policy info");

        // 6. Config snapshot.
        st = c.request(DIAG_OP_GET_CONFIG_SNAPSHOT, nullptr, 0, h, resp);
        const diag_config_snapshot_t *cs = as<diag_config_snapshot_t>(resp);
        check(st == DIAG_OK && cs && std::strcmp(cs->firmware_set, "own") == 0, "config snapshot");

        // 7. Unknown opcode.
        st = c.request(0x0FFF, nullptr, 0, h, resp);
        check(st == DIAG_UNSUPPORTED_OPCODE, "unknown opcode");

        // 8. NeedHello/TLS? Protocol error for unknown msg_type on new connection tested later.

        // A standard-user pipe must not acquire mutation privileges. Exercise
        // the administrator dispatcher separately with a synthetic token and mock host.
        check(policyLevelFor(0) == 0 && policyLevelFor(DIAG_AUTH_ELEVATED) == 0 &&
                  policyLevelFor(DIAG_AUTH_AUTHENTICATED) == 0 &&
                  policyLevelFor(DIAG_AUTH_AUTHENTICATED | DIAG_AUTH_ELEVATED) == 3,
              "policy matrix");
        if (policyLevel == 0) {
            diag_set_log_level_request_t deny{};
            deny.level = 2;
            deny.slot_id = DIAG_IPC_SLOT_NONE;
            check(c.request(DIAG_OP_SET_LOG_LEVEL, &deny, sizeof deny, h, resp) == DIAG_POLICY_DENIED,
                  "non-elevated pipe cannot mutate");
            diag_set_log_path_request_t deniedPath{};
            deniedPath.flags = DIAG_LOG_PATH_DEFAULT;
            check(c.request(DIAG_OP_SET_LOG_FILE_PATH, &deniedPath, sizeof deniedPath, h, resp) == DIAG_POLICY_DENIED &&
                      host.logPathSets.load() == 0, "non-elevated pipe cannot configure service log path");
            diag_lease_request_t deniedLease{};
            deniedLease.slot_id = 0;
            deniedLease.generation = 5;
            check(c.request(DIAG_OP_ACQUIRE_EXCLUSIVE_LEASE, &deniedLease, sizeof deniedLease, h, resp) == DIAG_POLICY_DENIED,
                  "non-elevated pipe cannot acquire lease");
            c.direct = &svc;
            c.directId = 100000u;
            svc.connectionOpen(c.directId, AuthInfo{4243, DIAG_AUTH_AUTHENTICATED | DIAG_AUTH_ELEVATED, "mock-admin"});
            check(c.request(DIAG_OP_HELLO, &hello, sizeof hello, h, resp) == DIAG_OK, "mock elevated hello");
            policyLevel = 3;
        }

        // 9. L1: SetLogLevel.
        diag_set_log_level_request_t lr{};
        lr.component = 0;
        lr.level = 2;
        lr.slot_id = DIAG_IPC_SLOT_NONE;
        st = c.request(DIAG_OP_SET_LOG_LEVEL, &lr, sizeof lr, h, resp);
        const diag_set_log_level_response_t *lresp = as<diag_set_log_level_response_t>(resp);
        check(st == DIAG_OK && lresp && lresp->applied_level == 2 && host.logLevel.load() == 2, "set log level");

        // 10. L1: ReloadNotchConfig, ClearLogRing.
        st = c.request(DIAG_OP_RELOAD_NOTCH_CONFIG, nullptr, 0, h, resp);
        const diag_reload_notch_response_t *rr = as<diag_reload_notch_response_t>(resp);
        check(st == DIAG_OK && rr && rr->lines == 231 && rr->epoch == 1, "reload notch");
        diag_clear_log_request_t clr{};
        clr.scope = 0;
        clr.slot_id = DIAG_IPC_SLOT_NONE;
        st = c.request(DIAG_OP_CLEAR_LOG_RING, &clr, sizeof clr, h, resp);
        check(st == DIAG_OK && host.cleared.load() == 1, "clear log ring");
        clr.scope = 1;
        clr.slot_id = 0;
        st = c.request(DIAG_OP_CLEAR_LOG_RING, &clr, sizeof clr, h, resp);
        check(st == DIAG_OK && host.cleared.load() == 2, "clear log ring slot scope");
        clr.slot_id = DIAG_IPC_SLOT_NONE;
        st = c.request(DIAG_OP_CLEAR_LOG_RING, &clr, sizeof clr, h, resp);
        check(st == DIAG_INVALID_REQUEST, "clear log ring slot scope requires slot");

        // 10a. Конфигурация: GetNotchConfig (L0) и ApplyConfig (L1: dry-run, ошибки, запись, restore).
        st = c.request(DIAG_OP_GET_NOTCH_CONFIG, nullptr, 0, h, resp);
        check(st == DIAG_OK && resp.size() == sizeof(diag_notch_config_t) + 2 * sizeof(double),
              "get notch config");
        if (st == DIAG_OK && resp.size() == sizeof(diag_notch_config_t) + 2 * sizeof(double)) {
            diag_notch_config_t nc{};
            std::memcpy(&nc, resp.data(), sizeof nc);
            double off = 0.0, rf = 0.0;
            std::memcpy(&off, resp.data() + sizeof nc, sizeof off);
            std::memcpy(&rf, resp.data() + sizeof nc + sizeof off, sizeof rf);
            check(nc.enabled == 1 && nc.bandwidth_hz == 100.0 && nc.offsets_count == 1 && nc.rf_count == 1 &&
                      nc.epoch == 1 && off == -150000.0 && rf == 288000000.0,
                  "notch config contents");
        }
        {
            diag_config_apply_request_t ar{};
            ar.flags = DIAG_CONFIG_FLAG_DRY_RUN;
            ar.log_level = DIAG_CONFIG_LOG_LEVEL_KEEP;
            ar.notch_enabled = 1;
            ar.notch_bandwidth_hz = 150.0;
            ar.offsets_count = 1;
            std::vector<std::uint8_t> pay(sizeof ar + sizeof(double));
            std::memcpy(pay.data(), &ar, sizeof ar);
            const double off = 100000.0;
            std::memcpy(pay.data() + sizeof ar, &off, sizeof off);
            st = c.request(DIAG_OP_APPLY_CONFIG, pay.data(), pay.size(), h, resp);
            const diag_config_apply_response_t *arOut = as<diag_config_apply_response_t>(resp);
            check(st == DIAG_OK && arOut && arOut->applied == 0 && arOut->epoch == 1 && arOut->lines == 1 &&
                      arOut->bandwidth_hz == 150.0 && arOut->log_level == 2 && host.applies == 0,
                  "apply config dry-run");
        }
        {
            diag_config_apply_request_t ar{};
            ar.log_level = DIAG_CONFIG_LOG_LEVEL_KEEP;
            ar.notch_enabled = 1;
            ar.notch_bandwidth_hz = 100.0;
            ar.offsets_count = 1;
            st = c.request(DIAG_OP_APPLY_CONFIG, &ar, sizeof ar, h, resp);
            check(st == DIAG_INVALID_REQUEST, "apply config length mismatch rejected");
        }
        {
            diag_config_apply_request_t ar{};
            ar.log_level = DIAG_CONFIG_LOG_LEVEL_KEEP;
            ar.notch_enabled = 1;
            ar.notch_bandwidth_hz = 100.0;
            ar.offsets_count = static_cast<std::uint16_t>(DIAG_IPC_MAX_NOTCH_LINES + 1);
            st = c.request(DIAG_OP_APPLY_CONFIG, &ar, sizeof ar, h, resp);
            check(st == DIAG_LIMIT_EXCEEDED, "apply config line limit");
        }
        {
            diag_config_apply_request_t ar{};
            ar.log_level = DIAG_CONFIG_LOG_LEVEL_KEEP;
            ar.notch_enabled = 1;
            ar.notch_bandwidth_hz = 100.0;
            st = c.request(DIAG_OP_APPLY_CONFIG, &ar, sizeof ar, h, resp);
            const diag_error_detail_t *eed = as<diag_error_detail_t>(resp);
            check(st == DIAG_INVALID_REQUEST && eed != nullptr &&
                      std::strstr(eed->message, "no offset") != nullptr,
                  "apply config validation error detail");
        }
        {
            diag_config_apply_request_t ar{};
            ar.flags = 0;
            ar.log_level = 2;
            ar.notch_enabled = 1;
            ar.notch_bandwidth_hz = 125.0;
            ar.offsets_count = 2;
            ar.rf_count = 1;
            std::vector<std::uint8_t> pay(sizeof ar + 3 * sizeof(double));
            std::memcpy(pay.data(), &ar, sizeof ar);
            const double vals[3] = {-150000.0, 200000.0, 288000000.0};
            std::memcpy(pay.data() + sizeof ar, vals, sizeof vals);
            st = c.request(DIAG_OP_APPLY_CONFIG, pay.data(), pay.size(), h, resp);
            const diag_config_apply_response_t *arOut = as<diag_config_apply_response_t>(resp);
            check(st == DIAG_OK && arOut && arOut->applied == 1 && arOut->epoch == 2 && arOut->lines == 3 &&
                      arOut->notch_enabled == 1 && arOut->bandwidth_hz == 125.0 && arOut->log_level == 2 &&
                      host.applies == 1 && host.logLevel.load() == 2,
                  "apply config");
            st = c.request(DIAG_OP_GET_NOTCH_CONFIG, nullptr, 0, h, resp);
            diag_notch_config_t nc{};
            const bool sized = resp.size() == sizeof nc + 3 * sizeof(double);
            if (sized) std::memcpy(&nc, resp.data(), sizeof nc);
            check(st == DIAG_OK && sized && nc.offsets_count == 2 && nc.rf_count == 1 && nc.epoch == 2 &&
                      nc.bandwidth_hz == 125.0,
                  "applied notch config visible");
        }
        {
            diag_config_apply_request_t ar{};
            ar.flags = DIAG_CONFIG_FLAG_RESTORE_DEFAULTS | DIAG_CONFIG_FLAG_DRY_RUN;
            ar.log_level = DIAG_CONFIG_LOG_LEVEL_KEEP;
            ar.offsets_count = 1;
            std::vector<std::uint8_t> pay(sizeof ar + sizeof(double));
            std::memcpy(pay.data(), &ar, sizeof ar);
            const double off = 100000.0;
            std::memcpy(pay.data() + sizeof ar, &off, sizeof off);
            st = c.request(DIAG_OP_APPLY_CONFIG, pay.data(), pay.size(), h, resp);
            check(st == DIAG_INVALID_REQUEST, "restore defaults with lines rejected");

            ar.flags = DIAG_CONFIG_FLAG_RESTORE_DEFAULTS;
            ar.offsets_count = 0;
            st = c.request(DIAG_OP_APPLY_CONFIG, &ar, sizeof ar, h, resp);
            const diag_config_apply_response_t *arOut = as<diag_config_apply_response_t>(resp);
            check(st == DIAG_OK && arOut && arOut->applied == 1 && arOut->epoch == 3 && arOut->lines == 231 &&
                      arOut->bandwidth_hz == 100.0 && host.applies == 2,
                  "apply config restore defaults");
        }

        // 10b. GenerationMismatch несёт актуальное generation в ErrorDetail.
        diag_slot_request_t badGen{};
        badGen.slot_id = 0;
        badGen.generation = 4;
        st = c.request(DIAG_OP_GET_DEVICE_SNAPSHOT, &badGen, sizeof badGen, h, resp);
        const diag_error_detail_t *ged = as<diag_error_detail_t>(resp);
        check(st == DIAG_GENERATION_MISMATCH && ged != nullptr && ged->detail == 9,
              "generation mismatch error detail");

        // 10c. L1: SetLogFilePath (default flag, произвольный путь, неизвестный флаг).
        {
            diag_set_log_path_request_t sp{};
            sp.flags = DIAG_LOG_PATH_DEFAULT;
            st = c.request(DIAG_OP_SET_LOG_FILE_PATH, &sp, sizeof sp, h, resp);
            const diag_set_log_path_response_t *spOut = as<diag_set_log_path_response_t>(resp);
            check(st == DIAG_OK && spOut && spOut->applied == 1 && spOut->path_len > 0 &&
                      host.logPathSets.load() == 1,
                  "set log file path (default)");

            diag_set_log_path_request_t sp2{};
            std::snprintf(sp2.path, sizeof sp2.path, "%s", "C:\\ProgramData\\OpenRSP\\logs\\test.log");
            sp2.path_len = static_cast<std::uint32_t>(std::strlen(sp2.path));
            st = c.request(DIAG_OP_SET_LOG_FILE_PATH, &sp2, sizeof sp2, h, resp);
            const diag_set_log_path_response_t *spOut2 = as<diag_set_log_path_response_t>(resp);
            check(st == DIAG_OK && spOut2 && spOut2->applied == 1 && spOut2->path_len == sp2.path_len &&
                      std::strncmp(spOut2->path, sp2.path, sp2.path_len) == 0 && host.logPathSets.load() == 2,
                  "set log file path (custom)");

            const char *invalidPaths[] = {R"(\server\share\svc.log)", R"(\?\C:\svc.log)",
                                          "relative.log", R"(C:	empile.log:stream)",
                                          R"(C:	emp\..\svc.log)", R"(C:	emp\svc.exe)"};
            for (const char *path : invalidPaths) {
                diag_set_log_path_request_t badPath{};
                std::snprintf(badPath.path, sizeof badPath.path, "%s", path);
                badPath.path_len = static_cast<std::uint32_t>(std::strlen(path));
                check(c.request(DIAG_OP_SET_LOG_FILE_PATH, &badPath, sizeof badPath, h, resp) == DIAG_INVALID_REQUEST,
                      "unsafe log path rejected");
            }
            check(host.logPathSets.load() == 2, "invalid log paths do not reach host");

            diag_set_log_path_request_t sp3{};
            sp3.flags = 0x8000;
            st = c.request(DIAG_OP_SET_LOG_FILE_PATH, &sp3, sizeof sp3, h, resp);
            check(st == DIAG_INVALID_REQUEST, "set log file path unknown flags rejected");
        }

        // 11. GetLogRing.
        diag_log_ring_request_t glr{};
        glr.max_records = 4;
        st = c.request(DIAG_OP_GET_LOG_RING, &glr, sizeof glr, h, resp);
        const diag_log_ring_response_t *gr = as<diag_log_ring_response_t>(resp);
        check(st == DIAG_OK && gr && gr->count == 0, "log ring empty");

        // 12. L3-политика: локальный аутентифицированный клиент получает L3 без повышения прав
        //     (policy_level=3, auth=authenticated) — FwDiag без lease даёт NotOwner, lease доступен.
        diag_slot_request_t sr{};
        sr.slot_id = 0;
        sr.generation = 5;
        st = c.request(DIAG_OP_FWDIAG_LOG_GET, &sr, sizeof sr, h, resp);
        const bool canL3 = policyLevel >= 3;
        check(st == (canL3 ? DIAG_NOT_OWNER : DIAG_POLICY_DENIED), "L3 policy gate (fw log)");

        // 12a. L3 experimental profile: Get/Set, capability-gated, validation.
        {
            diag_experimental_get_response_t eg{};
            st = c.request(DIAG_OP_GET_EXPERIMENTAL, &sr, sizeof sr, h, resp);
            const diag_experimental_get_response_t *egp = as<diag_experimental_get_response_t>(resp);
            check(st == (canL3 ? DIAG_OK : DIAG_POLICY_DENIED) && (!canL3 || (egp && egp->config == 0)),
                  "experimental get initial");
            (void)eg;

            diag_experimental_set_request_t es{};
            es.slot_id = 0;
            es.generation = 5;
            es.config = 0x94F; // bw14, fs>10, swap, bypass, format=4, IF_LPMODE=1
            st = c.request(DIAG_OP_SET_EXPERIMENTAL, &es, sizeof es, h, resp);
            check(st == (canL3 ? DIAG_OK : DIAG_POLICY_DENIED), "experimental set");
            if (canL3) {
                st = c.request(DIAG_OP_GET_EXPERIMENTAL, &sr, sizeof sr, h, resp);
                const diag_experimental_get_response_t *egp2 = as<diag_experimental_get_response_t>(resp);
                check(st == DIAG_OK && egp2 && egp2->config == 0x94Fu, "experimental set visible");
                es.generation = 4;
                st = c.request(DIAG_OP_SET_EXPERIMENTAL, &es, sizeof es, h, resp);
                check(st == DIAG_GENERATION_MISMATCH, "experimental set generation mismatch");
                es.generation = 5;
                es.config = 0x1000; // reserved bit
                st = c.request(DIAG_OP_SET_EXPERIMENTAL, &es, sizeof es, h, resp);
                check(st == DIAG_INVALID_REQUEST, "experimental set config validation");
            }
        }

        diag_lease_request_t lease{};
        lease.slot_id = 0;
        lease.generation = 5;
        st = c.request(DIAG_OP_ACQUIRE_EXCLUSIVE_LEASE, &lease, sizeof lease, h, resp);
        if (canL3) {
            const diag_lease_response_t *lresp2 = as<diag_lease_response_t>(resp);
            check(st == DIAG_OK && lresp2 && lresp2->lease_id != 0 && lresp2->ttl_ms > 0, "lease acquire");
            if (lresp2) {
                diag_release_lease_request_t rel{};
                rel.lease_id = lresp2->lease_id;
                st = c.request(DIAG_OP_RELEASE_EXCLUSIVE_LEASE, &rel, sizeof rel, h, resp);
                check(st == DIAG_OK, "lease release");
            }
        } else {
            check(st == DIAG_POLICY_DENIED, "lease requires L3 policy");
        }

        if (c.direct) {
            svc.connectionClosed(c.directId);
            c.direct = nullptr;
        }

        // 13. Подписка на события и доставка.
        diag_subscribe_request_t sub{};
        sub.topics_mask = 1u << DIAG_TOPIC_SERVICE_STATE;
        sub.slot_filter = DIAG_IPC_SLOT_NONE;
        st = c.request(DIAG_OP_SUBSCRIBE, &sub, sizeof sub, h, resp);
        const diag_subscribe_response_t *sr2 = as<diag_subscribe_response_t>(resp);
        check(st == DIAG_OK && sr2 && sr2->subscription_id != 0, "subscribe");
        if (sr2) {
            svc.publishEvent(DIAG_TOPIC_SERVICE_STATE, DIAG_SEV_WARNING, DIAG_IPC_SLOT_NONE, 0, 77);
            bool gotEvent = false;
            for (int i = 0; i < 3 && !gotEvent; ++i) {
                if (!c.recvFrame(h, resp)) break;
                if (h.msg_type == DIAG_MSG_EVENT) {
                    const diag_event_record_t *ev = as<diag_event_record_t>(resp);
                    if (ev && ev->code == 77 && ev->topic == DIAG_TOPIC_SERVICE_STATE) gotEvent = true;
                }
            }
            check(gotEvent, "event delivered");
        }

        // 14. Audit tail содержит записи L1/L3.
        diag_audit_tail_request_t at{};
        at.max_records = 32;
        st = c.request(DIAG_OP_GET_AUDIT_TAIL, &at, sizeof at, h, resp);
        const diag_audit_tail_response_t *aresp = as<diag_audit_tail_response_t>(resp);
        check(st == DIAG_OK && aresp && aresp->count > 0, "audit tail");

        c.close();

        // 15. Вторая клиентская сессия: неверный proto_major в Hello -> UnsupportedVersion.
        Client c2;
        if (c2.open()) {
            diag_hello_request_t bad{};
            bad.proto_major = 2;
            st = c2.request(DIAG_OP_HELLO, &bad, sizeof bad, h, resp);
            check(st == DIAG_UNSUPPORTED_VERSION, "hello wrong major rejected");
            c2.close();
        }
        clientOk = true;
    });
    th.join();
    // Two distinct elevated clients cannot operate each other's active leases.
    Client owner;
    owner.direct = &svc;
    owner.directId = 100001u;
    Client other;
    other.direct = &svc;
    other.directId = 100002u;
    const auto elevated = DIAG_AUTH_AUTHENTICATED | DIAG_AUTH_ELEVATED;
    svc.connectionOpen(owner.directId, AuthInfo{4244, elevated, "mock-owner"});
    svc.connectionOpen(other.directId, AuthInfo{4245, elevated, "mock-other"});
    diag_hello_request_t hello{};
    hello.proto_major = DIAG_IPC_VERSION_MAJOR;
    diag_frame_header_t h{};
    std::vector<std::uint8_t> resp;
    check(owner.request(DIAG_OP_HELLO, &hello, sizeof hello, h, resp) == DIAG_OK, "owner hello");
    // Two simultaneous peers, with and without the snapshot extension.
    hello.proto_minor = DIAG_IPC_VERSION_MINOR;
    hello.desired_features = DIAG_CAP_MASK(DIAG_CAP_OVERLOAD_DIAG);
    check(other.request(DIAG_OP_HELLO, &hello, sizeof hello, h, resp) == DIAG_OK, "extended hello");
    diag_slot_request_t slotReq{};
    slotReq.generation = 5;
    check(other.request(DIAG_OP_GET_DEVICE_SNAPSHOT, &slotReq, sizeof slotReq, h, resp) == DIAG_OK &&
              resp.size() == 792 && as<diag_device_snapshot_t>(resp)->overload.blocks == 987 &&
              (as<diag_device_snapshot_t>(resp)->sections_mask & DIAG_SNAP_SECTION_OVERLOAD),
          "extended client gets full overload data");
    check(owner.request(DIAG_OP_GET_DEVICE_SNAPSHOT, &slotReq, sizeof slotReq, h, resp) == DIAG_OK &&
              resp.size() == 712, "v1.0 client keeps its exact snapshot size");
    diag_device_snapshot_t prefix{};
    if (resp.size() == 712) std::memcpy(&prefix, resp.data(), resp.size());
    check(prefix.generation == 5 && prefix.sections_mask == DIAG_SNAP_SECTION_PARAMS,
          "legacy prefix preserves old fields and clears extension bit");
    diag_config_apply_request_t overflow{};
    overflow.offsets_count = 0xffffu;
    overflow.rf_count = 1;
    check(owner.request(DIAG_OP_APPLY_CONFIG, &overflow, sizeof overflow, h, resp) == DIAG_LIMIT_EXCEEDED,
          "oversized config count blocked");
    diag_lease_request_t lease{};
    lease.slot_id = 0;
    lease.generation = 5;
    check(owner.request(DIAG_OP_ACQUIRE_EXCLUSIVE_LEASE, &lease, sizeof lease, h, resp) == DIAG_OK, "owner lease");
    const auto *lr = as<diag_lease_response_t>(resp);
    const auto id = lr ? lr->lease_id : 0;
    diag_rdreg_request_t rd{};
    rd.slot_id = 0;
    rd.generation = 5;
    check(other.request(DIAG_OP_RDREG, &rd, sizeof rd, h, resp) == DIAG_NOT_OWNER,
          "another elevated connection cannot read leased hardware");
    diag_slot_request_t unlock{};
    unlock.slot_id = 0;
    unlock.generation = 5;
    check(other.request(DIAG_OP_FWDIAG_UNLOCK, &unlock, sizeof unlock, h, resp) == DIAG_NOT_OWNER,
          "another elevated connection cannot unlock hardware");
    diag_release_lease_request_t rel{};
    rel.lease_id = id;
    check(other.request(DIAG_OP_RELEASE_EXCLUSIVE_LEASE, &rel, sizeof rel, h, resp) == DIAG_NOT_FOUND,
          "another connection cannot release lease");
    unlock.generation = 0;
    check(owner.request(DIAG_OP_FWDIAG_UNLOCK, &unlock, sizeof unlock, h, resp) == DIAG_INVALID_REQUEST,
          "wildcard generation cannot mutate hardware");
    check(owner.request(DIAG_OP_RELEASE_EXCLUSIVE_LEASE, &rel, sizeof rel, h, resp) == DIAG_OK, "owner releases lease");
    svc.connectionClosed(owner.directId);
    svc.connectionClosed(other.directId);
    svc.stop();
    if (!clientOk) ++g_fail;
    std::printf(g_fail == 0 ? "ALL OK\n" : "FAILURES: %d\n", g_fail);
    return g_fail == 0 ? 0 : 1;
}

#else
#include <cstdio>
int main()
{
    std::printf("Diag IPC test: Windows only\n");
    return 0;
}
#endif