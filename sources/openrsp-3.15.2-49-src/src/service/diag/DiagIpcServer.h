// SPDX-License-Identifier: GPL-3.0-or-later
// Copyright (C) 2026 the OpenRSP authors
//
// This file is part of OpenRSP.

// Транспорт Diag/Control v2: Windows named pipe (message mode, несколько клиентов).
// На других платформах — заглушка (канал v2 недоступен; legacy IPC не затрагивается).
#pragma once

#include "diag_ipc_v2.h"

#include <cstdint>
#include <memory>

namespace sdrplay {
namespace service {
namespace diag {

class DiagService;

class DiagIpcServer {
public:
    // pipeName — имя named pipe (по умолчанию DIAG_IPC_PIPE_NAME_W); отдельное имя
    // используется автономными тестами, чтобы не пересекаться с установленной службой.
    explicit DiagIpcServer(DiagService &service, const wchar_t *pipeName = DIAG_IPC_PIPE_NAME_W);
    ~DiagIpcServer();
    DiagIpcServer(const DiagIpcServer &) = delete;
    DiagIpcServer &operator=(const DiagIpcServer &) = delete;

    bool start();
    void stop();
    bool stopping() const;

private:
    struct Impl;
    std::unique_ptr<Impl> impl_;
};

} // namespace diag
} // namespace service
} // namespace sdrplay
