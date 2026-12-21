// SPDX-License-Identifier: GPL-3.0-or-later
// Copyright (C) 2026 the OpenRSP authors
//
// This file is part of OpenRSP.

#include "service/diag/DiagIpcServer.h"

#include "platform/Clock.h"
#include "platform/Thread.h"
#include "service/diag/DiagService.h"

#if defined(_WIN32)

#ifndef WIN32_LEAN_AND_MEAN
#define WIN32_LEAN_AND_MEAN
#endif
#ifndef NOMINMAX
#define NOMINMAX
#endif
#ifndef _WIN32_WINNT
#define _WIN32_WINNT 0x0600
#endif
#ifndef PROCESS_QUERY_LIMITED_INFORMATION
#define PROCESS_QUERY_LIMITED_INFORMATION 0x1000
#endif
#ifndef PIPE_REJECT_REMOTE_CLIENTS
#define PIPE_REJECT_REMOTE_CLIENTS 0x00000008
#endif
#include <windows.h>
#include <sddl.h>

#include "platform/windows/WinCommon.h"

#include <atomic>
#include <chrono>
#include <condition_variable>
#include <cstdio>
#include <cstring>
#include <deque>
#include <exception>
#include <memory>
#include <mutex>
#include <thread>
#include <vector>

namespace sdrplay {
namespace service {
namespace diag {

namespace {

constexpr DWORD kPipeBuffer = DIAG_IPC_HEADER_SIZE + DIAG_IPC_SERVER_MAX_PAYLOAD;
constexpr int kMaxInstances = 16;
constexpr std::size_t kMaxQueuedFrames = 128;
constexpr std::size_t kMaxQueuedBytes = 512 * 1024;
constexpr DWORD kHandshakeTimeoutMs = 5000;
constexpr DWORD kIdleTimeoutMs = 60000;
constexpr DWORD kWriteTimeoutMs = 2000;

struct ServerImpl;
struct Conn;

const char *statusMessage(diag_status st)
{
    switch (st) {
    case DIAG_OK: return "ok";
    case DIAG_INVALID_REQUEST: return "invalid request";
    case DIAG_PROTOCOL_ERROR: return "protocol error";
    case DIAG_UNSUPPORTED_OPCODE: return "unsupported opcode";
    case DIAG_UNSUPPORTED_VERSION: return "unsupported protocol version";
    case DIAG_NOT_FOUND: return "not found";
    case DIAG_BUSY: return "busy";
    case DIAG_NOT_OWNER: return "not owner";
    case DIAG_STREAM_ACTIVE: return "stream active";
    case DIAG_FEATURE_UNSUPPORTED: return "feature unsupported";
    case DIAG_POLICY_DENIED: return "policy denied";
    case DIAG_ELEVATION_REQUIRED: return "elevation required";
    case DIAG_UNLOCK_REQUIRED: return "unlock required";
    case DIAG_UNLOCK_EXPIRED: return "unlock expired";
    case DIAG_TIMEOUT: return "timeout";
    case DIAG_LIMIT_EXCEEDED: return "limit exceeded";
    case DIAG_IO_ERROR: return "i/o error";
    case DIAG_FIRMWARE_ERROR: return "firmware error";
    case DIAG_GENERATION_MISMATCH: return "generation mismatch";
    case DIAG_INTERNAL_ERROR: return "internal error";
    default: return "error";
    }
}

// Перекрытый (OVERLAPPED) обмен с событием остановки и таймаутом (0 = бесконечно).
bool waitOverlappedIo(HANDLE pipe, bool isRead, const void *cbuf, DWORD len, HANDLE stopEvent, DWORD timeoutMs,
                      DWORD &transferred)
{
    transferred = 0;
    HANDLE ev = CreateEventW(nullptr, TRUE, FALSE, nullptr);
    if (!ev) return false;
    OVERLAPPED ov{};
    ov.hEvent = ev;
    // Win32 ReadFile/WriteFile принимают не-const указатель буфера (сами его не меняют
    // при записи): единственный const_cast локализован в этом низкоуровневом помощнике.
    void *buf = const_cast<void *>(cbuf);
    const BOOL ok = isRead ? ReadFile(pipe, buf, len, nullptr, &ov) : WriteFile(pipe, buf, len, nullptr, &ov);
    bool success = false;
    if (ok) {
        success = GetOverlappedResult(pipe, &ov, &transferred, FALSE) != 0;
    } else {
        const DWORD e = GetLastError();
        if (e == ERROR_IO_PENDING) {
            HANDLE waits[2] = {ev, stopEvent};
            const DWORD w = WaitForMultipleObjects(2, waits, FALSE, timeoutMs == 0 ? INFINITE : timeoutMs);
            if (w == WAIT_OBJECT_0) {
                success = GetOverlappedResult(pipe, &ov, &transferred, FALSE) != 0;
            } else {
                CancelIoEx(pipe, &ov);
                DWORD dummy = 0;
                (void)GetOverlappedResult(pipe, &ov, &dummy, TRUE);
                success = false;
            }
        } else {
            success = false;
        }
    }
    CloseHandle(ev);
    return success;
}

bool tokenMember(HANDLE token, WELL_KNOWN_SID_TYPE type)
{
    alignas(DWORD) BYTE sid[SECURITY_MAX_SID_SIZE] = {};
    DWORD size = sizeof sid;
    BOOL member = FALSE;
    return CreateWellKnownSid(type, nullptr, sid, &size) &&
           CheckTokenMembership(token, sid, &member) && member;
}

// Query the token associated with the actual pipe message, not a process
// selected via a reusable client PID. No privileged action occurs while impersonating.
AuthInfo authenticateClient(HANDLE pipe)
{
    AuthInfo a;
    ULONG pid = 0;
    if (!GetNamedPipeClientProcessId(pipe, &pid) || pid == 0) return a;
    if (!ImpersonateNamedPipeClient(pipe)) return a;
    HANDLE token = nullptr;
    const BOOL opened = OpenThreadToken(GetCurrentThread(), TOKEN_QUERY, TRUE, &token);
    // Continuing without reverting could execute the service under a client token.
    if (!RevertToSelf()) std::terminate();
    if (!opened) return a;
    if (tokenMember(token, WinAuthenticatedUserSid)) {
        DWORD len = 0;
        TOKEN_ELEVATION elevation{};
        a.bits = DIAG_AUTH_AUTHENTICATED;
        if (GetTokenInformation(token, TokenElevation, &elevation, sizeof elevation, &len) &&
            elevation.TokenIsElevated && tokenMember(token, WinBuiltinAdministratorsSid))
            a.bits |= DIAG_AUTH_ELEVATED;
        DWORD session = 0;
        if (GetTokenInformation(token, TokenSessionId, &session, sizeof session, &len)) {
            const DWORD active = WTSGetActiveConsoleSessionId();
            if (active != 0xFFFFFFFFu && session == active) a.bits |= DIAG_AUTH_INTERACTIVE;
        }
        DWORD userLen = 0;
        (void)GetTokenInformation(token, TokenUser, nullptr, 0, &userLen);
        if (userLen > 0) {
            std::vector<std::uint64_t> buf((userLen + sizeof(std::uint64_t) - 1) / sizeof(std::uint64_t));
            if (GetTokenInformation(token, TokenUser, buf.data(), userLen, &userLen)) {
                const TOKEN_USER *tu = reinterpret_cast<const TOKEN_USER *>(buf.data());
                LPWSTR sidStr = nullptr;
                if (ConvertSidToStringSidW(tu->User.Sid, &sidStr)) {
                    a.user = platform::win::toUtf8(sidStr);
                    LocalFree(sidStr);
                }
            }
        }
        if (a.user.empty()) a.bits = 0;
        else a.pid = static_cast<std::uint32_t>(pid);
    }
    CloseHandle(token);
    return a;
}

struct ServerImpl final : std::enable_shared_from_this<ServerImpl> {
    ServerImpl(DiagService &s, const wchar_t *name)
        : service(s), pipeName(name && *name ? name : DIAG_IPC_PIPE_NAME_W)
    {
    }
    ~ServerImpl();
    bool start();
    void requestStop();
    void removeConn(std::uint32_t id);
    void acceptLoop();
    HANDLE createPipe(bool first);

    DiagService &service;
    std::wstring pipeName;
    std::atomic<bool> stop{false};
    HANDLE stopEvent = nullptr;
    PSECURITY_DESCRIPTOR sd = nullptr;
    HANDLE firstPipe = INVALID_HANDLE_VALUE;
    std::thread acceptThread;
    std::atomic<std::uint32_t> nextConnId{1};
    std::mutex mtx;
    std::condition_variable cv;
    std::vector<std::shared_ptr<Conn>> active;
};

struct Conn final : DiagEventSink, std::enable_shared_from_this<Conn> {
    std::shared_ptr<ServerImpl> owner;
    std::uint32_t id = 0;
    HANDLE pipe = INVALID_HANDLE_VALUE;
    AuthInfo auth;
    std::atomic<bool> closed{false};
    std::atomic<std::uint32_t> droppedFrames{0};
    std::mutex hMtx;
    std::mutex qMtx;
    std::condition_variable qCv;
    std::deque<std::vector<std::uint8_t>> queue;
    std::size_t queuedBytes = 0;

    Conn(std::shared_ptr<ServerImpl> o, std::uint32_t i, HANDLE h)
        : owner(std::move(o)), id(i), pipe(h)
    {
    }

    void enqueueFrame(std::vector<std::uint8_t> &&f, bool event)
    {
        std::lock_guard<std::mutex> lk(qMtx);
        if (closed.load()) return;
        if (queue.size() >= kMaxQueuedFrames || f.size() > kMaxQueuedBytes - queuedBytes) {
            if (event) {
                droppedFrames.fetch_add(1, std::memory_order_relaxed);
                return;
            }
            // Never silently drop a command response. Disconnect a slow client.
            closed.store(true);
            cancel();
            qCv.notify_all();
            return;
        }
        queuedBytes += f.size();
        queue.push_back(std::move(f));
        qCv.notify_one();
    }

    void sendFrameHeader(std::uint16_t msgType, std::uint16_t opcode, std::uint16_t status,
                         std::uint64_t requestId, const void *payload, std::size_t payloadLen)
    {
        std::vector<std::uint8_t> frame(DIAG_IPC_HEADER_SIZE + payloadLen);
        diag_frame_header_t h{};
        h.magic = DIAG_IPC_MAGIC;
        h.proto_major = DIAG_IPC_VERSION_MAJOR;
        h.proto_minor = DIAG_IPC_VERSION_MINOR;
        h.msg_type = msgType;
        h.flags = 0;
        h.opcode = opcode;
        h.status = status;
        h.request_id = requestId;
        h.payload_len = static_cast<std::uint32_t>(payloadLen);
        h.reserved = 0;
        std::memcpy(frame.data(), &h, sizeof h);
        if (payloadLen && payload) std::memcpy(frame.data() + DIAG_IPC_HEADER_SIZE, payload, payloadLen);
        enqueueFrame(std::move(frame), msgType == DIAG_MSG_EVENT);
    }

    void sendError(std::uint16_t opcode, std::uint64_t requestId, diag_status st)
    {
        diag_error_detail_t ed{};
        ed.os_code = 0;
        ed.detail = static_cast<std::uint32_t>(st);
        std::snprintf(ed.message, sizeof ed.message, "%s", statusMessage(st));
        sendFrameHeader(DIAG_MSG_RESPONSE, opcode, static_cast<std::uint16_t>(st), requestId, &ed, sizeof ed);
    }

    void sendEventRecord(const diag_event_record_t &ev) override
    {
        if (closed.load()) return;
        diag_event_record_t copy = ev;
        if (droppedFrames.exchange(0, std::memory_order_relaxed) != 0) copy.flags |= DIAG_EVENT_FLAG_DROPPED;
        sendFrameHeader(DIAG_MSG_EVENT, EventBus::opcodeForTopic(copy.topic), 0, 0, &copy, sizeof copy);
    }

    void cancel()
    {
        std::lock_guard<std::mutex> lk(hMtx);
        if (pipe != INVALID_HANDLE_VALUE) CancelIoEx(pipe, nullptr);
    }

    void closePipe()
    {
        HANDLE h = INVALID_HANDLE_VALUE;
        {
            std::lock_guard<std::mutex> lk(hMtx);
            h = pipe;
            pipe = INVALID_HANDLE_VALUE;
        }
        if (h != INVALID_HANDLE_VALUE) {
            DisconnectNamedPipe(h);
            CloseHandle(h);
        }
    }

    bool readMessage(std::vector<std::uint8_t> &msg, DWORD timeoutMs)
    {
        msg.resize(kPipeBuffer);
        DWORD got = 0;
        const bool ok = waitOverlappedIo(pipe, true, msg.data(), kPipeBuffer, owner->stopEvent, timeoutMs, got);
        if (!ok) return false;
        msg.resize(got);
        return true;
    }

    bool writeMessage(const std::vector<std::uint8_t> &msg)
    {
        if (msg.size() > kPipeBuffer) return false;
        DWORD written = 0;
        const bool ok = waitOverlappedIo(pipe, false, msg.data(), static_cast<DWORD>(msg.size()),
                                         owner->stopEvent, kWriteTimeoutMs, written);
        return ok && written == msg.size();
    }

    void writerLoop()
    {
        for (;;) {
            std::vector<std::uint8_t> frame;
            {
                std::unique_lock<std::mutex> lk(qMtx);
                qCv.wait(lk, [this] { return closed.load() || !queue.empty(); });
                if (closed.load()) break;
                if (queue.empty()) continue;
                frame = std::move(queue.front());
                queue.pop_front();
                queuedBytes -= frame.size();
            }
            if (!writeMessage(frame)) {
                closed.store(true);
                cancel();
                break;
            }
        }
    }

    void run()
    {
        std::vector<std::uint8_t> msg;
        std::vector<std::uint8_t> response;
        if (!readMessage(msg, kHandshakeTimeoutMs)) {
            closePipe();
            owner->removeConn(id);
            return;
        }
        auth = authenticateClient(pipe);
        if ((auth.bits & DIAG_AUTH_AUTHENTICATED) == 0) {
            closePipe();
            owner->removeConn(id);
            return;
        }
        owner->service.connectionOpen(id, auth);
        owner->service.setEventSink(id, this);
        std::thread writer([self = shared_from_this()] { self->writerLoop(); });

        do {
            if (closed.load() || owner->stop.load()) break;
            if (msg.size() < DIAG_IPC_HEADER_SIZE) break;
            diag_frame_header_t h{};
            std::memcpy(&h, msg.data(), sizeof h);
            const bool framingOk = h.magic == DIAG_IPC_MAGIC && h.payload_len <= DIAG_IPC_SERVER_MAX_PAYLOAD &&
                                   msg.size() == DIAG_IPC_HEADER_SIZE + h.payload_len;
            if (!framingOk) {
                sendError(h.opcode, h.request_id, DIAG_PROTOCOL_ERROR);
                break;
            }
            diag_status st = DIAG_OK;
            response.clear();
            if (h.msg_type != DIAG_MSG_REQUEST) {
                st = DIAG_PROTOCOL_ERROR;
            } else {
                st = owner->service.handleRequest(id, h, msg.data() + DIAG_IPC_HEADER_SIZE, h.payload_len, response);
            }
            if (response.size() > DIAG_IPC_SERVER_MAX_PAYLOAD) {
                response.clear();
                st = DIAG_INTERNAL_ERROR;
            }
            if (st != DIAG_OK && response.empty())
                sendError(h.opcode, h.request_id, st);
            else
                sendFrameHeader(DIAG_MSG_RESPONSE, h.opcode, static_cast<std::uint16_t>(st), h.request_id,
                                response.empty() ? nullptr : response.data(), response.size());
            if (!readMessage(msg, kIdleTimeoutMs)) break;
            const AuthInfo current = authenticateClient(pipe);
            // Reject a change of identity or elevation on the same connection.
            constexpr auto identityBits = DIAG_AUTH_AUTHENTICATED | DIAG_AUTH_ELEVATED;
            if (current.user != auth.user || current.pid != auth.pid ||
                (current.bits & identityBits) != (auth.bits & identityBits)) break;
        } while (!closed.load() && !owner->stop.load());

        closed.store(true);
        cancel();
        qCv.notify_all();
        writer.join();
        owner->service.setEventSink(id, nullptr);
        owner->service.connectionClosed(id);
        closePipe();
        owner->removeConn(id);
    }
};

ServerImpl::~ServerImpl()
{
    requestStop();
    if (stopEvent) {
        CloseHandle(stopEvent);
        stopEvent = nullptr;
    }
    if (sd) {
        LocalFree(sd);
        sd = nullptr;
    }
}

bool ServerImpl::start()
{
    stop.store(false);
    stopEvent = CreateEventW(nullptr, TRUE, FALSE, nullptr);
    if (!stopEvent) return false;
    // Generic write includes FILE_CREATE_PIPE_INSTANCE. Grant only the
    // individual client rights, retaining full control for service/administrators.
    const wchar_t *sddl = L"D:P(A;;GA;;;SY)(A;;GA;;;BA)(A;;GA;;;OW)(A;;0x00100183;;;AU)";
    if (!ConvertStringSecurityDescriptorToSecurityDescriptorW(sddl, SDDL_REVISION_1, &sd, nullptr)) return false;
    firstPipe = createPipe(true);
    if (firstPipe == INVALID_HANDLE_VALUE) return false;
    auto self = shared_from_this();
    acceptThread = std::thread([self] { self->acceptLoop(); });
    return true;
}

void ServerImpl::requestStop()
{
    stop.store(true);
    if (stopEvent) SetEvent(stopEvent);
    if (acceptThread.joinable()) acceptThread.join();
    {
        std::lock_guard<std::mutex> lk(mtx);
        for (const auto &c : active) c->cancel();
    }
    std::unique_lock<std::mutex> lk(mtx);
    // Do not return while detached connections can still reference DiagService.
    cv.wait(lk, [this] { return active.empty(); });
}

void ServerImpl::removeConn(std::uint32_t id)
{
    std::lock_guard<std::mutex> lk(mtx);
    for (auto it = active.begin(); it != active.end(); ++it) {
        if ((*it)->id == id) {
            active.erase(it);
            break;
        }
    }
    cv.notify_all();
}

HANDLE ServerImpl::createPipe(bool first)
{
    SECURITY_ATTRIBUTES sa{};
    sa.nLength = sizeof sa;
    sa.lpSecurityDescriptor = sd;
    sa.bInheritHandle = FALSE;
    return CreateNamedPipeW(
        pipeName.c_str(), PIPE_ACCESS_DUPLEX | FILE_FLAG_OVERLAPPED |
            (first ? FILE_FLAG_FIRST_PIPE_INSTANCE : 0),
        PIPE_TYPE_MESSAGE | PIPE_READMODE_MESSAGE | PIPE_WAIT | PIPE_REJECT_REMOTE_CLIENTS, kMaxInstances,
        kPipeBuffer, kPipeBuffer, 0, &sa);
}

void ServerImpl::acceptLoop()
{
    HANDLE h = firstPipe;
    firstPipe = INVALID_HANDLE_VALUE;
    while (!stop.load()) {
        if (h == INVALID_HANDLE_VALUE) h = createPipe(false);
        if (h == INVALID_HANDLE_VALUE) {
            if (stop.load()) break;
            platform::sleepMs(50);
            continue;
        }
        bool connected = false;
        HANDLE ev = CreateEventW(nullptr, TRUE, FALSE, nullptr);
        if (ev) {
            OVERLAPPED ov{};
            ov.hEvent = ev;
            const BOOL ok = ConnectNamedPipe(h, &ov);
            if (ok) {
                connected = true;
            } else {
                const DWORD e = GetLastError();
                if (e == ERROR_PIPE_CONNECTED) {
                    connected = true;
                } else if (e == ERROR_IO_PENDING) {
                    HANDLE waits[2] = {ev, stopEvent};
                    const DWORD w = WaitForMultipleObjects(2, waits, FALSE, INFINITE);
                    if (w == WAIT_OBJECT_0) {
                        DWORD dummy = 0;
                        connected = GetOverlappedResult(h, &ov, &dummy, FALSE) != 0;
                    } else {
                        CancelIoEx(h, &ov);
                        DWORD dummy = 0;
                        (void)GetOverlappedResult(h, &ov, &dummy, TRUE);
                        connected = false;
                    }
                }
            }
            CloseHandle(ev);
        }
        if (!connected || stop.load()) {
            CloseHandle(h);
            h = INVALID_HANDLE_VALUE;
            if (stop.load()) break;
            continue;
        }
        std::uint32_t id = nextConnId.fetch_add(1);
        if (id == 0) id = nextConnId.fetch_add(1);
        auto c = std::make_shared<Conn>(shared_from_this(), id, h);
        h = INVALID_HANDLE_VALUE;
        {
            std::lock_guard<std::mutex> lk(mtx);
            active.push_back(c);
        }
        std::thread([c] { c->run(); }).detach();
    }
    if (h != INVALID_HANDLE_VALUE) CloseHandle(h);
}

} // namespace

struct DiagIpcServer::Impl {
    std::shared_ptr<ServerImpl> server;
};

DiagIpcServer::DiagIpcServer(DiagService &service, const wchar_t *pipeName) : impl_(std::make_unique<Impl>())
{
    impl_->server = std::make_shared<ServerImpl>(service, pipeName);
}

DiagIpcServer::~DiagIpcServer() { stop(); }

bool DiagIpcServer::start()
{
    if (!impl_ || !impl_->server) return false;
    if (!impl_->server->start()) return false;
    return true;
}

void DiagIpcServer::stop()
{
    if (!impl_ || !impl_->server) return;
    impl_->server->requestStop();
    impl_->server.reset(); // потоки держат shared_ptr<ServerImpl>, поэтому состояние живёт до их выхода
}

bool DiagIpcServer::stopping() const
{
    return !impl_ || !impl_->server ? true : impl_->server->stop.load();
}

} // namespace diag
} // namespace service
} // namespace sdrplay

#else // !_WIN32

namespace sdrplay {
namespace service {
namespace diag {

struct DiagIpcServer::Impl {
    explicit Impl(DiagService &s) : service(s) {}
    DiagService &service;
    bool stop = false;
};

DiagIpcServer::DiagIpcServer(DiagService &service, const wchar_t *) : impl_(std::make_unique<Impl>(service)) {}
DiagIpcServer::~DiagIpcServer() = default;
bool DiagIpcServer::start() { return false; }
void DiagIpcServer::stop() {}
bool DiagIpcServer::stopping() const { return true; }

} // namespace diag
} // namespace service
} // namespace sdrplay

#endif
