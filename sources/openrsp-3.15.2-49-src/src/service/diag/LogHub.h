// SPDX-License-Identifier: GPL-3.0-or-later
// Copyright (C) 2026 the OpenRSP authors
//
// This file is part of OpenRSP.

// Структурированный кольцевой журнал службы (Diag v2). Decorator над LogSink:
// пишет в исходный системный sink и в ограниченное кольцо записей.
#pragma once

#include "diag_ipc_v2.h"
#include "platform/LogSink.h"

#include <cstdint>
#include <deque>
#include <mutex>
#include <string>
#include <vector>

namespace sdrplay {
namespace service {
namespace diag {

struct LogTailResult {
    std::vector<diag_log_record_t> records;
    uint64_t next_seq = 0;
    uint64_t first_seq = 0;
    uint64_t last_seq = 0;
    uint32_t dropped = 0;
};

class LogHub final : public platform::LogSink {
public:
    explicit LogHub(platform::LogSink *inner);
    ~LogHub() override = default;

    void write(platform::LogPriority prio, const std::string &line) override;
    bool reconfigureFileLog(const std::string &path, std::string &err) override;
    LogTailResult tail(uint64_t after_seq, uint16_t max_records, uint8_t min_level,
                       uint32_t component_mask, uint16_t slot_filter) const;
    uint64_t firstSeq() const;
    uint64_t lastSeq() const;
    void clear();
    // Удаляет записи одного слота (scope == 1 в ClearLogRing).
    void clearSlot(uint16_t slot);

private:
    struct Rec {
        uint64_t seq = 0;
        uint64_t ts_mono_ns = 0;
        uint64_t ts_wall_ms = 0;
        uint8_t level = 1;
        uint16_t component = 0;
        uint16_t slot_id = DIAG_IPC_SLOT_NONE;
        uint32_t event_code = 0;
        bool truncated = false;
        std::string text;
    };
    platform::LogSink *inner_;
    mutable std::mutex mtx_;
    std::deque<Rec> ring_;
    uint64_t nextSeq_ = 1;
    uint32_t dropped_ = 0;
};

} // namespace diag
} // namespace service
} // namespace sdrplay
