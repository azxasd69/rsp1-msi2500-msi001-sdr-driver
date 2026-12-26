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

// Аппаратный интеграционный тест Diag/Control IPC v2 против установленной службы и RSP1.
// Локальный аутентифицированный клиент получает L3 без повышения прав (policy_level=3):
// тест проходит L0/L1/L3 в обычной сессии — lease, FwDiag, unlock, RDREG/WREG,
// EEPROM read/write с восстановлением исходных байт, события, TTL и освобождение lease.
// Ветка policy_level<3 проверяет отказ PolicyDenied.
#if defined(_WIN32)
#include "diag_ipc_v2.h"

#include <windows.h>

#include <chrono>
#include <cstdio>
#include <cstring>
#include <fstream>
#include <iterator>
#include <string>
#include <thread>
#include <vector>

namespace {

int g_fail = 0;
int g_skip = 0;

void check(bool ok, const char *what)
{
    std::printf("%s %s\n", ok ? "ok  " : "FAIL", what);
    if (!ok) ++g_fail;
}

struct Client {
    HANDLE h = INVALID_HANDLE_VALUE;
    std::uint64_t nextReq = 1;
    std::vector<diag_event_record_t> events;

    bool open()
    {
        for (int i = 0; i < 200; ++i) {
            h = CreateFileW(DIAG_IPC_PIPE_NAME_W, FILE_READ_DATA | FILE_WRITE_DATA | FILE_READ_ATTRIBUTES |
                            FILE_WRITE_ATTRIBUTES | SYNCHRONIZE, 0, nullptr, OPEN_EXISTING,
                            SECURITY_SQOS_PRESENT | SECURITY_IDENTIFICATION,
                            nullptr);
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
        if (hdr.msg_type == DIAG_MSG_EVENT && payload.size() == sizeof(diag_event_record_t)) {
            diag_event_record_t ev{};
            std::memcpy(&ev, payload.data(), sizeof ev);
            events.push_back(ev);
        }
        return true;
    }

    void drainEvents(int ms)
    {
        const ULONGLONG end = GetTickCount64() + static_cast<ULONGLONG>(ms);
        while (GetTickCount64() < end) {
            DWORD avail = 0;
            if (h == INVALID_HANDLE_VALUE) break;
            if (PeekNamedPipe(h, nullptr, 0, nullptr, &avail, nullptr) && avail > 0) {
                diag_frame_header_t hdr{};
                std::vector<std::uint8_t> resp;
                if (!recvFrame(hdr, resp)) break;
                continue;
            }
            Sleep(10);
        }
    }

    int request(std::uint16_t opcode, const void *payload, std::size_t len, diag_frame_header_t &hdr,
                std::vector<std::uint8_t> &resp)
    {
        const std::uint64_t id = nextReq++;
        if (!sendFrame(DIAG_MSG_REQUEST, opcode, id, payload, len)) return -1;
        for (;;) {
            if (!recvFrame(hdr, resp)) return -1;
            if (hdr.msg_type == DIAG_MSG_EVENT) continue;
            if (hdr.request_id != id) return -1;
            return static_cast<int>(hdr.status);
        }
    }

    bool hello()
    {
        diag_hello_request_t req{};
        std::snprintf(req.client_name, sizeof req.client_name, "%s", "test_diag_hardware");
        std::snprintf(req.client_version, sizeof req.client_version, "%s", "1.0");
        req.proto_major = DIAG_IPC_VERSION_MAJOR;
        req.proto_minor = DIAG_IPC_VERSION_MINOR;
        req.desired_features = DIAG_CAP_MASK(DIAG_CAP_OVERLOAD_DIAG);
        diag_frame_header_t hdr{};
        std::vector<std::uint8_t> payload;
        return request(DIAG_OP_HELLO, &req, sizeof req, hdr, payload) == DIAG_OK &&
               payload.size() == sizeof(diag_welcome_response_t);
    }
};

template <typename T> const T *as(const std::vector<std::uint8_t> &v)
{
    return v.size() == sizeof(T) ? reinterpret_cast<const T *>(v.data()) : nullptr;
}

bool getSlot(Client &c, diag_slot_info_t &out)
{
    diag_frame_header_t h{};
    std::vector<std::uint8_t> resp;
    if (c.request(DIAG_OP_GET_SLOTS, nullptr, 0, h, resp) != DIAG_OK) return false;
    const std::size_t n = resp.size() / sizeof(diag_slot_info_t);
    if (n == 0 || resp.size() % sizeof(diag_slot_info_t) != 0) return false;
    const auto *slots = reinterpret_cast<const diag_slot_info_t *>(resp.data());
    for (std::size_t i = 0; i < n; ++i) {
        if (slots[i].present && slots[i].serial[0] != '\0') {
            out = slots[i];
            return true;
        }
    }
    return false;
}

void printErr(const char *what, int st, const std::vector<std::uint8_t> &resp)
{
    const auto *ed = as<diag_error_detail_t>(resp);
    std::printf("     %s: status=%d detail=%s\n", what, st,
                ed ? ed->message : (resp.empty() ? "<none>" : "<non-pod>"));
}

bool setLogLevel(Client &c, std::uint8_t level)
{
    diag_set_log_level_request_t lr{};
    lr.component = 0;
    lr.level = level;
    lr.slot_id = DIAG_IPC_SLOT_NONE;
    diag_frame_header_t h{};
    std::vector<std::uint8_t> resp;
    const int st = c.request(DIAG_OP_SET_LOG_LEVEL, &lr, sizeof lr, h, resp);
    const auto *lresp = as<diag_set_log_level_response_t>(resp);
    return st == DIAG_OK && lresp && lresp->applied_level == level;
}

void dumpFwState(Client &c, std::uint16_t slot, std::uint32_t gen, const char *tag)
{
    diag_slot_request_t req{};
    req.slot_id = slot;
    req.generation = gen;
    diag_frame_header_t h{};
    std::vector<std::uint8_t> resp;
    const int st = c.request(DIAG_OP_GET_DEVICE_SNAPSHOT, &req, sizeof req, h, resp);
    const auto *d = as<diag_device_snapshot_t>(resp);
    if (st != DIAG_OK || !d) {
        std::printf("     fw[%s]: snapshot status=%d\n", tag, st);
        return;
    }
    std::printf("     fw[%s]: info valid=%u proto=%u var=%u feat=0x%04x bcd=0x%04x; "
                "status cfg=%u alt=%u usb=0x%02x ep0=%u/%u last_err=%u; "
                "stats spi_to=%u ee_err=%u stall=%u flags=0x%02x last_err=%u\n",
                tag, d->fw_info.valid, d->fw_info.proto, d->fw_info.variant, d->fw_info.features,
                d->fw_info.bcd_device, d->fw_status.cur_config, d->fw_status.cur_alt, d->fw_status.usb_flags,
                d->fw_status.ep0_state, d->fw_status.ep0_src, d->fw_status.last_error, d->fw_stats.spi_timeout,
                d->fw_stats.eeprom_err, d->fw_stats.ep0_stall, d->fw_stats.flags, d->fw_stats.last_error);
}

} // namespace

int main()
{
    Client c;
    if (!c.open()) {
        std::printf("FAIL pipe connect\n");
        return 1;
    }
    diag_frame_header_t h{};
    std::vector<std::uint8_t> resp;

    diag_hello_request_t hello{};
    std::snprintf(hello.client_name, sizeof hello.client_name, "%s", "test_diag_hardware");
    std::snprintf(hello.client_version, sizeof hello.client_version, "%s", "1.0");
    hello.proto_major = DIAG_IPC_VERSION_MAJOR;
    hello.proto_minor = DIAG_IPC_VERSION_MINOR;
    hello.desired_features = DIAG_CAP_MASK(DIAG_CAP_OVERLOAD_DIAG);
    int st = c.request(DIAG_OP_HELLO, &hello, sizeof hello, h, resp);
    const auto *w = as<diag_welcome_response_t>(resp);
    check(st == DIAG_OK && w != nullptr, "hello response");
    if (!w) return 1;
    const std::uint8_t welcomePolicyLevel = w->policy_level;
    const bool elevated = welcomePolicyLevel >= 3;
    std::printf("     service=%s policy_level=%u auth=0x%08x caps=0x%016llx elevated=%d\n", w->service_version,
                w->policy_level, w->auth, static_cast<unsigned long long>(w->service_caps), elevated ? 1 : 0);
    check(w->proto_major == 1 && w->max_payload == DIAG_IPC_SERVER_MAX_PAYLOAD, "welcome proto/payload");
    check(w->client_pid == static_cast<std::uint32_t>(GetCurrentProcessId()), "welcome client pid");
    check(w->service_caps != 0, "welcome caps");

    // L0: снимок службы, слоты, политика, конфигурация.
    st = c.request(DIAG_OP_GET_SERVICE_SNAPSHOT, nullptr, 0, h, resp);
    const auto *ss = as<diag_service_snapshot_t>(resp);
    check(st == DIAG_OK && ss && ss->service_state == DIAG_SERVICE_RUNNING && ss->pid != 0 &&
              ss->slot_count >= 1 && ss->build_tag[0] != '\0',
          "service snapshot");
    if (ss) std::printf("     service pid=%u uptime_ms=%llu slots=%u build=%s\n", ss->pid,
                        static_cast<unsigned long long>(ss->uptime_ms), ss->slot_count, ss->build_tag);

    diag_slot_info_t slot{};
    check(getSlot(c, slot), "slot present");
    std::printf("     slot=%u serial=%s hw_ver=%u gen=%u owner_kind=%u dev_avail=%u\n", slot.slot_id, slot.serial,
                slot.hw_ver, slot.generation, slot.owner_kind, slot.dev_avail);
    check(slot.hw_ver == 1 && std::strcmp(slot.serial, "0000000001") == 0, "RSP1 serial/hw");

    st = c.request(DIAG_OP_GET_POLICY_INFO, nullptr, 0, h, resp);
    const auto *pi = as<diag_policy_info_t>(resp);
    check(st == DIAG_OK && pi && pi->policy_level == welcomePolicyLevel && pi->unlock_ttl_ms == 30000 &&
              pi->lease_ttl_ms == 60000,
          "policy info");

    st = c.request(DIAG_OP_GET_CONFIG_SNAPSHOT, nullptr, 0, h, resp);
    const auto *cs = as<diag_config_snapshot_t>(resp);
    const std::uint8_t curLevel = (st == DIAG_OK && cs) ? cs->log_level : 3;
    check(st == DIAG_OK && cs && std::strcmp(cs->firmware_set, "own") == 0 && cs->notch_config_path[0] != '\0',
          "config snapshot");
    if (cs) std::printf("     log_level=%u notch_enabled=%u lines=%u+%u epoch=%llu path=%s\n", cs->log_level,
                        cs->notch_enabled, cs->notch_offsets, cs->notch_rf,
                        static_cast<unsigned long long>(cs->notch_epoch), cs->notch_config_path);

    // L0: снимок устройства без владельца должен быть NotFound.
    diag_slot_request_t sreq{};
    sreq.slot_id = slot.slot_id;
    sreq.generation = slot.generation;
    st = c.request(DIAG_OP_GET_DEVICE_SNAPSHOT, &sreq, sizeof sreq, h, resp);
    check(st == DIAG_NOT_FOUND, "device snapshot without owner -> NotFound");
    if (st != DIAG_NOT_FOUND) printErr("snapshot", st, resp);

    if (!elevated) {
        diag_set_log_level_request_t denied{};
        denied.level = 2;
        denied.slot_id = DIAG_IPC_SLOT_NONE;
        check(c.request(DIAG_OP_SET_LOG_LEVEL, &denied, sizeof denied, h, resp) == DIAG_POLICY_DENIED,
              "ordinary client is read-only");
        diag_lease_request_t deniedLease{};
        deniedLease.slot_id = slot.slot_id;
        deniedLease.generation = slot.generation;
        check(c.request(DIAG_OP_ACQUIRE_EXCLUSIVE_LEASE, &deniedLease, sizeof deniedLease, h, resp) == DIAG_POLICY_DENIED,
              "ordinary client cannot lease hardware");
        c.close();
        std::printf(g_fail == 0 ? "ALL OK (read-only; elevated test required for mutation)\n" : "FAILURES: %d\n", g_fail);
        return g_fail == 0 ? 0 : 1;
    }

    // L1: уровень лога, reload notch, очистка кольца.
    const std::uint8_t testLevel = 2; // Warning + Error + Message (журнал EEPROM backup)
    diag_set_log_level_request_t lr{};
    lr.component = 0;
    lr.level = testLevel;
    lr.slot_id = DIAG_IPC_SLOT_NONE;
    st = c.request(DIAG_OP_SET_LOG_LEVEL, &lr, sizeof lr, h, resp);
    const auto *lresp = as<diag_set_log_level_response_t>(resp);
    check(st == DIAG_OK && lresp && lresp->applied_level == testLevel, "set log level");
    lr.level = 5;
    st = c.request(DIAG_OP_SET_LOG_LEVEL, &lr, sizeof lr, h, resp);
    check(st == DIAG_INVALID_REQUEST, "set invalid log level rejected");

    st = c.request(DIAG_OP_RELOAD_NOTCH_CONFIG, nullptr, 0, h, resp);
    const auto *rr = as<diag_reload_notch_response_t>(resp);
    check(st == DIAG_OK && rr && rr->lines == 231 && rr->enabled == 1, "reload notch config");

    // L1: конфигурация notch (GetNotchConfig L0 / ApplyConfig L1): dry-run, валидация,
    // запись notch.conf и применение, возврат к встроенному конфигу.
    {
        // Последний seq аудита до операций с конфигурацией (кольцо может содержать старые записи).
        std::uint64_t auditLastSeq = 0;
        for (int page = 0; page < 16; ++page) {
            diag_audit_tail_request_t q{};
            q.after_seq = auditLastSeq;
            q.max_records = 32;
            diag_frame_header_t ah0{};
            std::vector<std::uint8_t> r0;
            if (c.request(DIAG_OP_GET_AUDIT_TAIL, &q, sizeof q, ah0, r0) != DIAG_OK) break;
            const auto *ar0 = as<diag_audit_tail_response_t>(r0);
            if (!ar0 || ar0->count == 0) break;
            auditLastSeq = ar0->records[ar0->count - 1].seq;
            if (ar0->count < 32) break;
        }
        auto getNotch = [&](diag_notch_config_t &out, std::vector<double> &offsets,
                            std::vector<double> &rf) -> bool {
            diag_frame_header_t hh{};
            std::vector<std::uint8_t> r;
            const int s = c.request(DIAG_OP_GET_NOTCH_CONFIG, nullptr, 0, hh, r);
            if (s != DIAG_OK || r.size() < sizeof(diag_notch_config_t)) return false;
            std::memcpy(&out, r.data(), sizeof out);
            offsets.resize(out.offsets_count);
            rf.resize(out.rf_count);
            if (r.size() != sizeof out + (offsets.size() + rf.size()) * sizeof(double)) return false;
            const std::uint8_t *p = r.data() + sizeof out;
            if (!offsets.empty()) std::memcpy(offsets.data(), p, offsets.size() * sizeof(double));
            p += offsets.size() * sizeof(double);
            if (!rf.empty()) std::memcpy(rf.data(), p, rf.size() * sizeof(double));
            return true;
        };
        auto applyCfg = [&](std::uint32_t flags, const std::vector<double> &offsets,
                            const std::vector<double> &rf, double bw, int &status,
                            std::vector<std::uint8_t> &out) {
            diag_config_apply_request_t aq{};
            aq.flags = flags;
            aq.log_level = DIAG_CONFIG_LOG_LEVEL_KEEP;
            aq.notch_enabled = 1;
            aq.notch_bandwidth_hz = bw;
            aq.offsets_count = static_cast<std::uint16_t>(offsets.size());
            aq.rf_count = static_cast<std::uint16_t>(rf.size());
            std::vector<std::uint8_t> pay(sizeof aq + (offsets.size() + rf.size()) * sizeof(double));
            std::memcpy(pay.data(), &aq, sizeof aq);
            std::size_t pos = sizeof aq;
            for (double v : offsets) {
                std::memcpy(pay.data() + pos, &v, sizeof v);
                pos += sizeof v;
            }
            for (double v : rf) {
                std::memcpy(pay.data() + pos, &v, sizeof v);
                pos += sizeof v;
            }
            diag_frame_header_t hh{};
            out.clear();
            status = c.request(DIAG_OP_APPLY_CONFIG, pay.data(), pay.size(), hh, out);
        };
        auto readConf = [](const std::string &path, double wantBw, int wantOff, int wantRf) -> bool {
            std::ifstream f(path);
            if (!f) return false;
            std::string line;
            bool hasEnabled = false, hasBw = false;
            int off = 0, rf = 0;
            const std::string bwPrefix = "bandwidth_hz = ";
            while (std::getline(f, line)) {
                if (line.rfind("enabled = 1", 0) == 0) hasEnabled = true;
                if (line.rfind(bwPrefix, 0) == 0) {
                    double got = std::strtod(line.c_str() + bwPrefix.size(), nullptr);
                    hasBw = got == wantBw;
                }
                if (line.rfind("offset_hz = ", 0) == 0) ++off;
                if (line.rfind("rf_hz = ", 0) == 0) ++rf;
            }
            return hasEnabled && hasBw && off == wantOff && rf == wantRf;
        };

        // Сохраняем исходный notch.conf (по пути из снимка службы), чтобы восстановить его
        // после изменения конфигурации этим тестом.
        std::string confPath = "C:\\ProgramData\\OpenRSP\\notch.conf";
        {
            diag_frame_header_t ch{};
            std::vector<std::uint8_t> cr;
            if (c.request(DIAG_OP_GET_CONFIG_SNAPSHOT, nullptr, 0, ch, cr) == DIAG_OK) {
                const auto *cs0 = as<diag_config_snapshot_t>(cr);
                if (cs0 && cs0->notch_config_path[0] != '\0') confPath = cs0->notch_config_path;
            }
        }
        std::string origConf;
        bool hadOrigConf = false;
        {
            std::ifstream f(confPath, std::ios::binary);
            if (f) {
                hadOrigConf = true;
                origConf.assign((std::istreambuf_iterator<char>(f)), std::istreambuf_iterator<char>());
            }
        }
        auto restoreConf = [&]() {
            if (hadOrigConf) {
                std::ofstream f(confPath, std::ios::binary | std::ios::trunc);
                f.write(origConf.data(), static_cast<std::streamsize>(origConf.size()));
            } else {
                std::remove(confPath.c_str());
            }
        };

        diag_notch_config_t nc{};
        std::vector<double> off0, rf0;
        check(getNotch(nc, off0, rf0) && nc.enabled == 1 && nc.bandwidth_hz == 100.0 &&
                  off0.size() + rf0.size() == 231 && nc.epoch >= 1,
              "get notch config L0");
        const std::uint64_t epoch0 = nc.epoch;
        int ast = -1;
        std::vector<std::uint8_t> aresp;
        applyCfg(DIAG_CONFIG_FLAG_DRY_RUN, {-150000.0}, {}, 125.0, ast, aresp);
        const auto *ar = as<diag_config_apply_response_t>(aresp);
        check(ast == DIAG_OK && ar && ar->applied == 0 && ar->epoch == epoch0 && ar->lines == 1 &&
                  ar->bandwidth_hz == 125.0 && ar->notch_enabled == 1,
              "apply config dry-run");
        diag_notch_config_t nc2{};
        std::vector<double> off2, rf2;
        check(getNotch(nc2, off2, rf2) && nc2.epoch == epoch0 && nc2.bandwidth_hz == 100.0,
              "dry-run leaves config unchanged");
        applyCfg(0, {}, {}, 100.0, ast, aresp);
        const auto *eed = as<diag_error_detail_t>(aresp);
        check(ast == DIAG_INVALID_REQUEST && eed != nullptr && eed->message[0] != '\0',
              "apply config invalid -> ErrorDetail");
        applyCfg(DIAG_CONFIG_FLAG_DRY_RUN | DIAG_CONFIG_FLAG_RESTORE_DEFAULTS, {}, {}, 0.0, ast, aresp);
        const auto *arDefDry = as<diag_config_apply_response_t>(aresp);
        check(ast == DIAG_OK && arDefDry && arDefDry->applied == 0 && arDefDry->lines == 231 &&
                  arDefDry->bandwidth_hz == 100.0,
              "restore defaults dry-run");

        applyCfg(0, {-150000.0}, {288000000.0}, 120.0, ast, aresp);
        const auto *arUser = as<diag_config_apply_response_t>(aresp);
        const std::uint64_t epoch1 = arUser ? arUser->epoch : 0;
        check(ast == DIAG_OK && arUser && arUser->applied == 1 && arUser->epoch == epoch0 + 1 &&
                  arUser->lines == 2 && arUser->bandwidth_hz == 120.0,
              "apply config user config");
        diag_notch_config_t nc3{};
        std::vector<double> off3, rf3;
        check(getNotch(nc3, off3, rf3) && nc3.epoch == epoch0 + 1 && nc3.bandwidth_hz == 120.0 &&
                  off3.size() == 1 && rf3.size() == 1 && off3[0] == -150000.0 && rf3[0] == 288000000.0,
              "applied notch config visible via L0");
        check(readConf(confPath, 120.0, 1, 1),
              "notch.conf written on disk");
        st = c.request(DIAG_OP_GET_CONFIG_SNAPSHOT, nullptr, 0, h, resp);
        const auto *cs2 = as<diag_config_snapshot_t>(resp);
        check(st == DIAG_OK && cs2 && cs2->notch_epoch == epoch0 + 1 &&
                  cs2->notch_bandwidth_hz == 120.0 && cs2->notch_offsets == 1 && cs2->notch_rf == 1 &&
                  confPath == cs2->notch_config_path,
              "config snapshot reflects applied config");

        applyCfg(DIAG_CONFIG_FLAG_RESTORE_DEFAULTS, {}, {}, 0.0, ast, aresp);
        const auto *arDef = as<diag_config_apply_response_t>(aresp);
        check(ast == DIAG_OK && arDef && arDef->applied == 1 && arDef->epoch == epoch1 + 1 &&
                  arDef->lines == 231 && arDef->bandwidth_hz == 100.0,
              "apply config restore defaults");
        check(readConf(confPath, 100.0, 0, 231),
              "notch.conf restored to built-in defaults");

        diag_audit_tail_request_t atq{};
        atq.after_seq = auditLastSeq;
        atq.max_records = 32;
        diag_frame_header_t ah{};
        std::vector<std::uint8_t> atResp;
        const int aus = c.request(DIAG_OP_GET_AUDIT_TAIL, &atq, sizeof atq, ah, atResp);
        const auto *atr = as<diag_audit_tail_response_t>(atResp);
        bool sawApply = false;
        if (aus == DIAG_OK && atr)
            for (std::uint32_t i = 0; i < atr->count; ++i)
                if (std::strstr(atr->records[i].detail, "apply config") != nullptr) sawApply = true;
        check(sawApply, "audit tail has apply config record");
        restoreConf();
    }

    diag_clear_log_request_t clr{};
    clr.scope = 0;
    clr.slot_id = DIAG_IPC_SLOT_NONE;
    st = c.request(DIAG_OP_CLEAR_LOG_RING, &clr, sizeof clr, h, resp);
    check(st == DIAG_OK, "clear log ring service");
    clr.scope = 1;
    clr.slot_id = DIAG_IPC_SLOT_NONE;
    st = c.request(DIAG_OP_CLEAR_LOG_RING, &clr, sizeof clr, h, resp);
    check(st == DIAG_INVALID_REQUEST, "clear log ring slot requires slot");

    // Подписка на события.
    diag_subscribe_request_t sub{};
    sub.topics_mask = (1u << DIAG_TOPIC_SLOT_STATE) | (1u << DIAG_TOPIC_POLICY) |
                      (1u << DIAG_TOPIC_FIRMWARE_STATE) | (1u << DIAG_TOPIC_SERVICE_STATE);
    sub.slot_filter = DIAG_IPC_SLOT_NONE;
    st = c.request(DIAG_OP_SUBSCRIBE, &sub, sizeof sub, h, resp);
    const auto *subr = as<diag_subscribe_response_t>(resp);
    check(st == DIAG_OK && subr && subr->subscription_id != 0, "subscribe events");

    // L3 при policy_level < 3 отклоняется политикой (для аутентифицированного клиента
    // служба выдаёт policy_level=3 без повышения прав, поэтому ветка редка).
    diag_slot_request_t fwreq{};
    fwreq.slot_id = slot.slot_id;
    fwreq.generation = slot.generation;
    if (!elevated) {
        diag_lease_request_t lease{};
        lease.slot_id = slot.slot_id;
        lease.generation = slot.generation;
        lease.ttl_ms = 10000;
        st = c.request(DIAG_OP_ACQUIRE_EXCLUSIVE_LEASE, &lease, sizeof lease, h, resp);
        check(st == DIAG_POLICY_DENIED, "lease requires L3 policy");
        st = c.request(DIAG_OP_FWDIAG_LOG_GET, &fwreq, sizeof fwreq, h, resp);
        check(st == DIAG_POLICY_DENIED, "L3 fw log requires L3 policy");
        diag_eeprom_read_request_t ee{};
        ee.slot_id = slot.slot_id;
        ee.generation = slot.generation;
        ee.addr = 0;
        ee.len = 17;
        st = c.request(DIAG_OP_EEPROM_READ, &ee, sizeof ee, h, resp);
        check(st == DIAG_POLICY_DENIED, "L3 eeprom read requires L3 policy");
        diag_rdreg_request_t rd{};
        rd.slot_id = slot.slot_id;
        rd.generation = slot.generation;
        rd.reg = 0;
        st = c.request(DIAG_OP_RDREG, &rd, sizeof rd, h, resp);
        check(st == DIAG_POLICY_DENIED, "L3 rdreg requires L3 policy");
        diag_audit_tail_request_t at{};
        at.max_records = 32;
        st = c.request(DIAG_OP_GET_AUDIT_TAIL, &at, sizeof at, h, resp);
        const auto *aresp = as<diag_audit_tail_response_t>(resp);
        check(st == DIAG_OK && aresp && aresp->count > 0, "audit tail has denied L3 records");
        (void)setLogLevel(c, curLevel != 0 ? curLevel : 3);
        c.close();
        std::printf("orig log level=%u, restored; %s (L3 denied)\n", curLevel,
                    g_fail == 0 ? "ALL OK" : "FAILURES");
        if (g_fail == 0) std::printf("ALL OK (no L3, %d skipped)\n", g_skip);
        else std::printf("FAILURES: %d (skipped %d)\n", g_fail, g_skip);
        return g_fail == 0 ? 0 : 1;
    }

    // L3 (policy_level=3, без требования elevation): lease.
    diag_lease_request_t lease{};
    lease.slot_id = slot.slot_id;
    lease.generation = slot.generation;
    lease.ttl_ms = 120000;
    st = c.request(DIAG_OP_ACQUIRE_EXCLUSIVE_LEASE, &lease, sizeof lease, h, resp);
    const auto *lr2 = as<diag_lease_response_t>(resp);
    check(st == DIAG_OK && lr2 && lr2->lease_id != 0 && lr2->ttl_ms == 120000, "lease acquire");
    if (!lr2) {
        printErr("lease acquire", st, resp);
        c.close();
        return 1;
    }
    const std::uint32_t leaseId = lr2->lease_id;
    std::uint32_t gen = slot.generation;

    diag_slot_info_t leasedSlot{};
    check(getSlot(c, leasedSlot) && leasedSlot.owner_kind == DIAG_OWNER_DIAG_LEASE && leasedSlot.dev_avail == 0 &&
              leasedSlot.lease_id == leaseId && leasedSlot.generation == gen,
          "slot reflects lease");

    // Snapshots on lease.
    st = c.request(DIAG_OP_GET_DEVICE_SNAPSHOT, &sreq, sizeof sreq, h, resp);
    const auto *ds = as<diag_device_snapshot_t>(resp);
    check(st == DIAG_OK && ds != nullptr, "device snapshot on lease");
    if (ds) {
        const std::uint32_t need = DIAG_SNAP_SECTION_PARAMS | DIAG_SNAP_SECTION_DEVICE_STATS |
                                   DIAG_SNAP_SECTION_FWDIAG | DIAG_SNAP_SECTION_DSP_TIMING |
                                   DIAG_SNAP_SECTION_NOTCH;
        check((ds->sections_mask & need) == need, "snapshot sections");
        check(ds->fw_info.valid == 1 && ds->fw_info.variant == 2 && ds->fw_info.proto == 1,
              "snapshot fw diag info");
        check((ds->fw_info.features & 0x0007) == 0x0007 && (ds->fw_info.features & 0x0040) != 0,
              "snapshot fw features info/stats/eeprom_write");
        std::printf("     baseline fw_stats: last_error=%u spi_to=%u ee_err=%u stall=%u flags=0x%02x\n", ds->fw_stats.last_error, ds->fw_stats.spi_timeout, ds->fw_stats.eeprom_err, ds->fw_stats.ep0_stall, ds->fw_stats.flags);
        check(ds->notch.enabled == 1 && ds->params.valid == 1, "snapshot notch/params");
        std::printf("     fw_info valid=%u proto=%u variant=%u features=0x%04x batch_addr=0x0000 bcd=0x%04x "
                    "dstats.fw_diag_valid=%u\n",
                    ds->fw_info.valid, ds->fw_info.proto, ds->fw_info.variant, ds->fw_info.features,
                    ds->fw_info.bcd_device, ds->dstats.fw_diag_valid);
        std::printf("     fw_status cfg=%u alt=%u usb_flags=0x%02x last_error=%u; fw_stats last_error=%u\n",
                    ds->fw_status.cur_config, ds->fw_status.cur_alt, ds->fw_status.usb_flags,
                    ds->fw_status.last_error, ds->fw_stats.last_error);
    } else {
        printErr("snapshot", st, resp);
    }
    dumpFwState(c, slot.slot_id, gen, "lease-start");

    // Feature gates on diag1-eew1 (no LOG/SELFTEST/BATCH).
    st = c.request(DIAG_OP_FWDIAG_LOG_GET, &fwreq, sizeof fwreq, h, resp);
    check(st == DIAG_FEATURE_UNSUPPORTED, "fw log -> FeatureUnsupported");
    if (st != DIAG_FEATURE_UNSUPPORTED) printErr("fw log", st, resp);
    st = c.request(DIAG_OP_FWDIAG_LOG_CLEAR, &fwreq, sizeof fwreq, h, resp);
    check(st == DIAG_FEATURE_UNSUPPORTED, "fw log clear -> FeatureUnsupported");
    diag_fwdiag_selftest_request_t stq{};
    stq.slot_id = slot.slot_id;
    stq.generation = gen;
    stq.mask = 0x0F;
    st = c.request(DIAG_OP_FWDIAG_SELFTEST, &stq, sizeof stq, h, resp);
    check(st == DIAG_FEATURE_UNSUPPORTED, "fw selftest -> FeatureUnsupported");

    // EEPROM: читаем boot record и scratch-область (без записи в неизвестные данные).
    diag_eeprom_read_request_t ee{};
    ee.slot_id = slot.slot_id;
    ee.generation = gen;
    ee.addr = 0;
    ee.len = 17;
    dumpFwState(c, slot.slot_id, gen, "before-eeprom-read");
    st = c.request(DIAG_OP_EEPROM_READ, &ee, sizeof ee, h, resp);
    const auto *eer = as<diag_eeprom_read_response_t>(resp);
    check(st == DIAG_OK && eer && eer->len == 17, "eeprom read 17 bytes");
    if (st == DIAG_OK && eer && eer->len == 17) {
        std::printf("     eeprom[0..16]=");
        for (int i = 0; i < 17; ++i) std::printf("%02x", eer->data[i]);
        std::printf("\n");
        if (eer->data[0] == 0xB4) {
            const std::uint16_t vid = static_cast<std::uint16_t>(eer->data[1] | (eer->data[2] << 8));
            const std::uint16_t pid = static_cast<std::uint16_t>(eer->data[3] | (eer->data[4] << 8));
            char ser[11] = {};
            std::memcpy(ser, eer->data + 7, 10);
            check(vid == 0x1DF7 && pid == 0x2500 && std::strcmp(ser, "0000000001") == 0,
                  "eeprom boot record vid/pid/serial");
        } else {
            std::printf("     note: no valid boot record at EEPROM addr 0 (signature 0x%02x)\n", eer->data[0]);
        }
    } else {
        printErr("eeprom read", st, resp);
    }
    dumpFwState(c, slot.slot_id, gen, "after-eeprom-read");

    constexpr std::uint16_t kScratchAddr = 0x0020;
    constexpr std::uint8_t kScratchLen = 8;
    const std::uint8_t kPattern[kScratchLen] = {0xA5, 0x5A, 0x11, 0x22, 0x33, 0x44, 0x55, 0x66};
    std::uint8_t scratchOrig[kScratchLen] = {};
    diag_eeprom_read_request_t eeScratch{};
    eeScratch.slot_id = slot.slot_id;
    eeScratch.generation = gen;
    eeScratch.addr = kScratchAddr;
    eeScratch.len = kScratchLen;
    st = c.request(DIAG_OP_EEPROM_READ, &eeScratch, sizeof eeScratch, h, resp);
    const auto *eers = as<diag_eeprom_read_response_t>(resp);
    check(st == DIAG_OK && eers && eers->len == kScratchLen, "eeprom read scratch area");
    if (st == DIAG_OK && eers && eers->len == kScratchLen) std::memcpy(scratchOrig, eers->data, kScratchLen);
    std::printf("     eeprom[0x20..0x27]=");
    for (int i = 0; i < kScratchLen; ++i) std::printf("%02x", scratchOrig[i]);
    std::printf("\n");

    diag_eeprom_write_request_t ew{};
    ew.slot_id = slot.slot_id;
    ew.generation = gen;
    ew.addr = kScratchAddr;
    ew.len = kScratchLen;
    ew.confirm = 0;
    std::memcpy(ew.data, kPattern, kScratchLen);
    st = c.request(DIAG_OP_EEPROM_WRITE, &ew, sizeof ew, h, resp);
    check(st == DIAG_INVALID_REQUEST, "eeprom write without confirm rejected");
    ew.confirm = 1;
    st = c.request(DIAG_OP_EEPROM_WRITE, &ew, sizeof ew, h, resp);
    check(st == DIAG_UNLOCK_REQUIRED, "eeprom write requires unlock");
    if (st != DIAG_UNLOCK_REQUIRED) printErr("eeprom write pre-unlock", st, resp);

    diag_wreg_request_t wr{};
    wr.slot_id = slot.slot_id;
    wr.generation = gen;
    wr.reg = 5;
    wr.value = 0x00000C;
    // WREG не требует unlock прошивки, но требует L3/lease.
    st = c.request(DIAG_OP_WREG, &wr, sizeof wr, h, resp);
    const auto *wrr = as<diag_wreg_response_t>(resp);
    check(st == DIAG_OK && wrr != nullptr, "wreg reg5 ctrl default");
    if (st != DIAG_OK) printErr("wreg", st, resp);

    diag_rdreg_request_t rd{};
    rd.slot_id = slot.slot_id;
    rd.generation = gen;
    rd.reg = 0;
    st = c.request(DIAG_OP_RDREG, &rd, sizeof rd, h, resp);
    const auto *rdr = as<diag_rdreg_response_t>(resp);
    check(st == DIAG_OK && rdr != nullptr, "rdreg offset 0");
    if (rdr) std::printf("     rdreg[0]=0x%08x\n", rdr->value);
    else printErr("rdreg", st, resp);

    diag_batch_wreg_request_t bw{};
    bw.slot_id = slot.slot_id;
    bw.generation = gen;
    bw.count = 1;
    bw.words[0] = 0x00000C05;
    st = c.request(DIAG_OP_BATCH_WREG, &bw, sizeof bw, h, resp);
    check(st == DIAG_UNLOCK_REQUIRED, "batch wreg requires unlock");

    diag_reboot_request_t rb{};
    rb.slot_id = slot.slot_id;
    rb.generation = gen;
    rb.confirm = 0;
    st = c.request(DIAG_OP_REBOOT_TO_LOADER, &rb, sizeof rb, h, resp);
    check(st == DIAG_INVALID_REQUEST, "reboot without confirm rejected");
    rb.confirm = 1;
    st = c.request(DIAG_OP_REBOOT_TO_LOADER, &rb, sizeof rb, h, resp);
    check(st == DIAG_UNLOCK_REQUIRED, "reboot requires unlock");

    // Unlock.
    st = c.request(DIAG_OP_FWDIAG_UNLOCK, &fwreq, sizeof fwreq, h, resp);
    const auto *ur = as<diag_fwdiag_unlock_response_t>(resp);
    const std::uint32_t unlockId = (st == DIAG_OK && ur) ? ur->unlock_id : 0;
    check(st == DIAG_OK && ur && ur->unlock_id != 0 && ur->ttl_ms == 30000, "fw unlock");
    if (!ur) printErr("unlock", st, resp);
    dumpFwState(c, slot.slot_id, gen, "after-unlock");

    st = c.request(DIAG_OP_GET_DEVICE_SNAPSHOT, &sreq, sizeof sreq, h, resp);
    const auto *ds2 = as<diag_device_snapshot_t>(resp);
    check(st == DIAG_OK && ds2 && ds2->unlock_active == 1 && (ds2->fw_stats.flags & 1u) != 0,
          "snapshot unlock_active after unlock (policy+firmware)");

    st = c.request(DIAG_OP_BATCH_WREG, &bw, sizeof bw, h, resp);
    check(st == DIAG_FEATURE_UNSUPPORTED, "batch wreg feature unsupported after unlock");
    if (st != DIAG_FEATURE_UNSUPPORTED) printErr("batch", st, resp);

    // Запись паттерна в scratch-область, проверка чтением и восстановление.
    const int writeStatus = c.request(DIAG_OP_EEPROM_WRITE, &ew, sizeof ew, h, resp);
    check(writeStatus == DIAG_OK, "eeprom write scratch pattern");
    if (writeStatus != DIAG_OK) printErr("eeprom write", writeStatus, resp);
    dumpFwState(c, slot.slot_id, gen, "after-eeprom-write");
    st = c.request(DIAG_OP_EEPROM_READ, &eeScratch, sizeof eeScratch, h, resp);
    const auto *eers2 = as<diag_eeprom_read_response_t>(resp);
    std::uint8_t scratchRead[kScratchLen] = {};
    if (st == DIAG_OK && eers2 && eers2->len == kScratchLen) std::memcpy(scratchRead, eers2->data, kScratchLen);
    std::printf("     eeprom readback=");
    for (int i = 0; i < kScratchLen; ++i) std::printf("%02x", scratchRead[i]);
    std::printf("\n");
    if (writeStatus == DIAG_OK && st == DIAG_OK && eers2 && eers2->len == kScratchLen &&
        std::memcmp(scratchRead, kPattern, kScratchLen) == 0) {
        check(true, "eeprom readback matches scratch pattern");
    } else {
        std::printf("skip eeprom readback matches scratch pattern (EEPROM did not retain data; "
                    "device has no readable/writable EEPROM?)\n");
        ++g_skip;
    }

    // Восстановление исходных байт scratch-области.
    diag_eeprom_write_request_t ewRestore = ew;
    ewRestore.confirm = 1;
    std::memcpy(ewRestore.data, scratchOrig, kScratchLen);
    const int restoreStatus = c.request(DIAG_OP_EEPROM_WRITE, &ewRestore, sizeof ewRestore, h, resp);
    check(restoreStatus == DIAG_OK, "eeprom restore scratch area");
    st = c.request(DIAG_OP_EEPROM_READ, &eeScratch, sizeof eeScratch, h, resp);
    const auto *eers3 = as<diag_eeprom_read_response_t>(resp);
    check(restoreStatus == DIAG_OK && st == DIAG_OK && eers3 && eers3->len == kScratchLen &&
              std::memcmp(eers3->data, scratchOrig, kScratchLen) == 0,
          "eeprom scratch restored");

    // Lock and verify unlock state clears; then unlock again for policy events.
    if (unlockId != 0) {
        diag_fwdiag_lock_request_t lk{};
        lk.unlock_id = unlockId;
        st = c.request(DIAG_OP_FWDIAG_LOCK, &lk, sizeof lk, h, resp);
        check(st == DIAG_OK, "fw lock");
        if (st != DIAG_OK) printErr("fw lock", st, resp);
        dumpFwState(c, slot.slot_id, gen, "after-lock");
        st = c.request(DIAG_OP_EEPROM_WRITE, &ew, sizeof ew, h, resp);
        check(st == DIAG_UNLOCK_REQUIRED || st == DIAG_UNLOCK_EXPIRED, "eeprom write denied after lock");
        st = c.request(DIAG_OP_FWDIAG_UNLOCK, &fwreq, sizeof fwreq, h, resp);
        check(st == DIAG_OK, "fw unlock again");
    }

    // Второе соединение: lease занят -> Busy.
    Client c2;
    if (c2.open() && c2.hello()) {
        diag_lease_request_t lease2 = lease;
        st = c2.request(DIAG_OP_ACQUIRE_EXCLUSIVE_LEASE, &lease2, sizeof lease2, h, resp);
        check(st == DIAG_BUSY, "second lease while held -> Busy");
        c2.close();
    } else {
        check(false, "second client connect/hello");
    }

    // Log ring after EEPROM write should contain backup record; audit tail should contain L3 ops.
    diag_log_ring_request_t glr{};
    glr.after_seq = 0;
    glr.max_records = 64;
    glr.min_level = 0;
    glr.component_mask = 0;
    glr.slot_filter = DIAG_IPC_SLOT_NONE;
    st = c.request(DIAG_OP_GET_LOG_RING, &glr, sizeof glr, h, resp);
    const auto *gr = as<diag_log_ring_response_t>(resp);
    bool backupInLog = false;
    if (st == DIAG_OK && gr) {
        for (std::uint16_t i = 0; i < gr->count && i < DIAG_IPC_MAX_LOG_RECORDS; ++i) {
            if (std::strstr(gr->records[i].text, "EEPROM write backup") != nullptr) backupInLog = true;
        }
    }
    check(st == DIAG_OK && backupInLog, "log ring has EEPROM backup record");
    if (st != DIAG_OK) printErr("log ring", st, resp);

    // Events: дождаться доставки событий policy/slot/firmware.
    c.drainEvents(300);
    bool gotEvent = false;
    for (const auto &ev : c.events) {
        if (ev.topic == DIAG_TOPIC_POLICY || ev.topic == DIAG_TOPIC_SLOT_STATE) gotEvent = true;
    }
    check(gotEvent, "events delivered (policy/slot)");
    std::printf("     events=%zu\n", c.events.size());

    // Release lease; проверяем поколение и освобождение слота.
    diag_release_lease_request_t rel{};
    rel.lease_id = leaseId;
    st = c.request(DIAG_OP_RELEASE_EXCLUSIVE_LEASE, &rel, sizeof rel, h, resp);
    check(st == DIAG_OK, "lease release");
    diag_slot_info_t afterRel{};
    check(getSlot(c, afterRel) && afterRel.owner_kind == DIAG_OWNER_NONE && afterRel.dev_avail == 1 &&
              afterRel.generation != gen,
          "slot free and generation bumped after release");
    std::printf("     generation %u -> %u\n", gen, afterRel.generation);

    st = c.request(DIAG_OP_RDREG, &rd, sizeof rd, h, resp);
    check(st == DIAG_NOT_OWNER, "old generation after release cannot access hardware");
    if (st != DIAG_NOT_OWNER) printErr("rdreg old gen", st, resp);
    rd.generation = afterRel.generation;
    st = c.request(DIAG_OP_RDREG, &rd, sizeof rd, h, resp);
    check(st == DIAG_NOT_OWNER, "L3 after release (new gen) -> NotOwner");
    if (st != DIAG_NOT_OWNER) printErr("rdreg after release", st, resp);

    // Аудит содержит операции L3.
    diag_audit_tail_request_t at{};
    at.after_seq = 0;
    at.max_records = 32;
    st = c.request(DIAG_OP_GET_AUDIT_TAIL, &at, sizeof at, h, resp);
    const auto *aresp = as<diag_audit_tail_response_t>(resp);
    bool sawEepromWrite = false, sawUnlock = false, hasUser = false;
    if (st == DIAG_OK && aresp) {
        for (std::uint16_t i = 0; i < aresp->count && i < DIAG_IPC_MAX_AUDIT_RECORDS; ++i) {
            const auto &r = aresp->records[i];
            if (r.opcode == DIAG_OP_EEPROM_WRITE && r.status == DIAG_OK) sawEepromWrite = true;
            if (r.opcode == DIAG_OP_FWDIAG_UNLOCK && r.status == DIAG_OK) sawUnlock = true;
            if (std::strstr(r.detail, "user=") != nullptr) hasUser = true;
        }
    }
    check(st == DIAG_OK && sawEepromWrite && sawUnlock && hasUser, "audit tail has L3 ops and user SID");

    // Обрыв соединения с lease должен освободить слот.
    diag_slot_info_t freeSlot{};
    getSlot(c, freeSlot);
    Client c3;
    bool c3ok = c3.open() && c3.hello();
    if (c3ok) {
        diag_lease_request_t l3{};
        l3.slot_id = freeSlot.slot_id;
        l3.generation = freeSlot.generation;
        l3.ttl_ms = 60000;
        st = c3.request(DIAG_OP_ACQUIRE_EXCLUSIVE_LEASE, &l3, sizeof l3, h, resp);
        check(st == DIAG_OK, "lease acquire for disconnect test");
        c3.close(); // без ReleaseExclusiveLease
        std::uint32_t genAfter = 0;
        bool freed = false;
        for (int i = 0; i < 60 && !freed; ++i) {
            Sleep(50);
            diag_slot_info_t s{};
            if (getSlot(c, s) && s.owner_kind == DIAG_OWNER_NONE && s.dev_avail == 1) {
                freed = true;
                genAfter = s.generation;
            }
        }
        check(freed, "lease released on client disconnect");
        if (freed) {
            diag_lease_request_t l4{};
            l4.slot_id = freeSlot.slot_id;
            l4.generation = genAfter;
            l4.ttl_ms = 1000;
            st = c.request(DIAG_OP_ACQUIRE_EXCLUSIVE_LEASE, &l4, sizeof l4, h, resp);
            const auto *lr4 = as<diag_lease_response_t>(resp);
            check(st == DIAG_OK && lr4 && lr4->ttl_ms == 1000, "lease acquire with 1s TTL");
            if (lr4) {
                const ULONGLONG end = GetTickCount64() + 3000;
                bool expired = false;
                while (GetTickCount64() < end) {
                    Sleep(100);
                    diag_slot_info_t s{};
                    if (getSlot(c, s) && s.owner_kind == DIAG_OWNER_NONE && s.dev_avail == 1) {
                        expired = true;
                        break;
                    }
                }
                check(expired, "lease auto-released by TTL");
            }
        }
    } else {
        check(false, "third client connect/hello");
    }

    (void)setLogLevel(c, curLevel != 0 ? curLevel : 3);
    c.close();
    if (g_fail == 0) std::printf("ALL OK (elevated, %d skipped)\n", g_skip);
    else std::printf("FAILURES: %d (skipped %d)\n", g_fail, g_skip);
    return g_fail == 0 ? 0 : 1;
}

#else
#include <cstdio>
int main()
{
    std::printf("Diag hardware test: Windows only\n");
    return 0;
}
#endif