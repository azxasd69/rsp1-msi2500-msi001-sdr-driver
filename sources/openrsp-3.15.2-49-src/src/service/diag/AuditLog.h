// SPDX-License-Identifier: GPL-3.0-or-later
// Copyright (C) 2026 the OpenRSP authors
//
// This file is part of OpenRSP.

// Кольцо записей аудита Diag/Control v2 (L3-действия, отказы политики, lease/unlock).
#pragma once

#include "diag_ipc_v2.h"

#include <cstdint>
#include <deque>
#include <mutex>
#include <string>

namespace sdrplay {
namespace service {
namespace diag {

class AuditLog {
public:
    void append(std::uint32_t pid, std::uint16_t opcode, std::uint16_t status, std::uint16_t slot,
                std::uint8_t level, const std::string &detail);
    void tail(std::uint64_t afterSeq, std::uint16_t maxRecords, diag_audit_tail_response_t &out) const;
    void clear();

private:
    mutable std::mutex mtx_;
    std::deque<diag_audit_record_t> ring_;
    std::uint64_t nextSeq_ = 1;
};

} // namespace diag
} // namespace service
} // namespace sdrplay
