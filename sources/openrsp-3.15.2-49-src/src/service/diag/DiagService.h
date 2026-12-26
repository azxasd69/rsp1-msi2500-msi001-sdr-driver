// SPDX-License-Identifier: GPL-3.0-or-later
// Copyright (C) 2026 the OpenRSP authors
//
// This file is part of OpenRSP.

// Точка входа канала Diag/Control v2 в службе: маршрутизация запросов, политика
// L0-L3, аудит, подписки на события и обслуживание TTL (unlock/lease).
#pragma once

#include "diag_ipc_v2.h"
#include "service/diag/AuditLog.h"
#include "service/diag/DiagHost.h"
#include "service/diag/EventBus.h"
#include "service/diag/LogHub.h"
#include "service/diag/Policy.h"

#include <atomic>
#include <cstdint>
#include <memory>
#include <mutex>
#include <string>
#include <vector>

namespace sdrplay {
namespace platform {
class Thread;
}
namespace service {
namespace diag {

class DiagIpcServer;

// Приёмник событий одного соединения (реализуется транспортом; неблокирующий).
class DiagEventSink {
public:
    virtual ~DiagEventSink() = default;
    virtual void sendEventRecord(const diag_event_record_t &ev) = 0;
};

class DiagService {
public:
    DiagService(DiagHost &host, LogHub &logHub);
    ~DiagService();
    DiagService(const DiagService &) = delete;
    DiagService &operator=(const DiagService &) = delete;

    // pipeName — имя named pipe v2 (nullptr — стандартное DIAG_IPC_PIPE_NAME_W).
    bool start(const wchar_t *pipeName = nullptr);
    void stop();
    bool running() const { return running_.load(); }

    // --- транспорт ---
    void connectionOpen(std::uint32_t connId, const AuthInfo &auth);
    void connectionClosed(std::uint32_t connId);
    void setEventSink(std::uint32_t connId, DiagEventSink *sink);
    // Устройство слота физически удалено/переподключено: снять lease/unlock из политики
    // без вызова железа (сессию уже разрушил ServiceCore).
    void slotRemoved(std::uint16_t slot);
    // Обработка одного кадра Request; response — payload ответа (может быть пуст).
    diag_status handleRequest(std::uint32_t connId, const diag_frame_header_t &hdr,
                              const std::uint8_t *payload, std::size_t payloadLen,
                              std::vector<std::uint8_t> &response);

    // --- события от ядра службы ---
    void publishEvent(std::uint16_t topic, std::uint8_t severity, std::uint16_t slot, std::uint32_t generation,
                      std::uint32_t code, const void *payload = nullptr, std::size_t payloadLen = 0);

    LogHub &logHub() { return logHub_; }
    AuditLog &auditLog() { return audit_; }
    EventBus &eventBus() { return events_; }
    PolicyEngine &policy() { return policy_; }

private:
    struct ConnState {
        std::uint32_t id = 0;
        AuthInfo auth;
        std::uint8_t level = 0;
        bool helloDone = false;
        bool extendedSnapshot = false;
        DiagEventSink *sink = nullptr;
        std::vector<std::uint32_t> subIds;
    };
    struct ConnEntry {
        std::uint32_t id = 0;
        ConnState st;
    };

    ConnState *findConnLocked(std::uint32_t connId);
    ConnState *findConn(std::uint32_t connId);
    void deliverEvent(std::uint32_t connId, const diag_event_record_t &ev);
    void applyExpired(const PolicyEngine::Expired &e);
    void tickLoop();
    void audit(std::uint32_t connId, std::uint16_t opcode, diag_status st, std::uint16_t slot,
               const std::string &what);
    diag_status checkLevel(std::uint32_t connId, std::uint8_t required);
    diag_status requireLease(std::uint32_t connId, std::uint16_t slot, std::uint32_t generation);
    diag_status requireUnlock(std::uint32_t connId, std::uint16_t slot, std::uint32_t generation,
                              std::uint64_t now);

    DiagHost &host_;
    LogHub &logHub_;
    AuditLog audit_;
    EventBus events_;
    PolicyEngine policy_;

    // Serialize policy checks with hardware calls, expiry and disconnect cleanup.
    std::mutex operationMtx_;
    std::mutex stateMtx_;
    std::vector<std::unique_ptr<ConnEntry>> conns_;

    std::atomic<bool> stop_{false};
    std::atomic<bool> running_{false};
    std::unique_ptr<platform::Thread> tickThread_;
    std::unique_ptr<DiagIpcServer> server_;
};

} // namespace diag
} // namespace service
} // namespace sdrplay
