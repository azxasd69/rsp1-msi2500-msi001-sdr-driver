// SPDX-License-Identifier: GPL-3.0-or-later
// Copyright (C) 2026 the OpenRSP authors
//
// This file is part of OpenRSP.

#include "service/diag/AuditLog.h"

#include "platform/Clock.h"

#include <cstring>
#include <string>

namespace sdrplay {
namespace service {
namespace diag {

namespace {
constexpr std::size_t kAuditRingCapacity = 512;
}

void AuditLog::append(std::uint32_t pid, std::uint16_t opcode, std::uint16_t status, std::uint16_t slot,
                      std::uint8_t level, const std::string &detail)
{
    diag_audit_record_t r{};
    r.ts_wall_ms = platform::realtimeMicros() / 1000ull;
    r.client_pid = pid;
    r.opcode = opcode;
    r.status = status;
    r.slot_id = slot;
    r.level = level;
    std::size_t n = detail.size();
    if (n > sizeof r.detail - 1) n = sizeof r.detail - 1;
    if (n) std::memcpy(r.detail, detail.data(), n);
    r.detail[n] = '\0';
    std::lock_guard<std::mutex> lk(mtx_);
    r.seq = nextSeq_++;
    ring_.push_back(r);
    while (ring_.size() > kAuditRingCapacity) ring_.pop_front();
}

void AuditLog::tail(std::uint64_t afterSeq, std::uint16_t maxRecords, diag_audit_tail_response_t &out) const
{
    out = diag_audit_tail_response_t{};
    if (maxRecords == 0 || maxRecords > DIAG_IPC_MAX_AUDIT_RECORDS) maxRecords = DIAG_IPC_MAX_AUDIT_RECORDS;
    std::lock_guard<std::mutex> lk(mtx_);
    out.next_seq = afterSeq;
    for (const diag_audit_record_t &r : ring_) {
        if (afterSeq != 0 && r.seq <= afterSeq) continue;
        if (out.count >= maxRecords) break;
        out.records[out.count++] = r;
        out.next_seq = r.seq;
    }
}

void AuditLog::clear()
{
    std::lock_guard<std::mutex> lk(mtx_);
    ring_.clear();
}

} // namespace diag
} // namespace service
} // namespace sdrplay
