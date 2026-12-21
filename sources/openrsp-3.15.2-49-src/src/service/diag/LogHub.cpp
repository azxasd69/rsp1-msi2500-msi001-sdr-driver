// SPDX-License-Identifier: GPL-3.0-or-later
// Copyright (C) 2026 the OpenRSP authors
//
// This file is part of OpenRSP.

#include "service/diag/LogHub.h"

#include "platform/Clock.h"

#include <algorithm>
#include <cstring>

namespace sdrplay {
namespace service {
namespace diag {

namespace {
constexpr std::size_t kRingCapacity = 4096;

std::uint8_t levelFromPriority(platform::LogPriority prio, const std::string &line)
{
    if (prio == platform::LogPriority::Error) return 3;
    if (prio == platform::LogPriority::Warning) return 2;
    // Info: Logger::format marks explicit Message lines with ": MSG: ".
    if (line.find(": MSG: ") != std::string::npos) return 4;
    return 1;
}

void parseComponent(const std::string &line, std::uint16_t &component, std::uint16_t &slot)
{
    component = 0;
    slot = DIAG_IPC_SLOT_NONE;
    const std::size_t start = line.find("]: ");
    if (start == std::string::npos) return;
    std::size_t pos = start + 3;
    std::size_t end = line.find(':', pos);
    if (end == std::string::npos) end = line.size();
    const std::string name = line.substr(pos, end - pos);
    if (name == "sdrplay_apiService") {
        component = 1;
        return;
    }
    if (name == "sdrplay_api") {
        component = 3;
        return;
    }
    if (name.rfind("devIdx", 0) == 0) {
        component = 2;
        std::size_t i = 6;
        unsigned v = 0;
        bool any = false;
        while (i < name.size() && name[i] >= '0' && name[i] <= '9') {
            v = v * 10 + static_cast<unsigned>(name[i] - '0');
            any = true;
            ++i;
        }
        if (any && v < DIAG_IPC_MAX_SLOTS) slot = static_cast<std::uint16_t>(v);
        return;
    }
}

} // namespace

LogHub::LogHub(platform::LogSink *inner) : inner_(inner) {}

void LogHub::write(platform::LogPriority prio, const std::string &line)
{
    if (inner_) inner_->write(prio, line);
    Rec rec;
    rec.seq = 0;
    const std::uint64_t mono = platform::monotonicNanos();
    const std::uint64_t wallUs = platform::realtimeMicros();
    rec.ts_mono_ns = mono;
    rec.ts_wall_ms = wallUs / 1000;
    rec.level = levelFromPriority(prio, line);
    parseComponent(line, rec.component, rec.slot_id);
    std::size_t len = line.size();
    if (len > DIAG_IPC_LOG_TEXT_LEN - 1) len = DIAG_IPC_LOG_TEXT_LEN - 1;
    rec.text.assign(line.data(), len);
    rec.truncated = len < line.size();

    std::lock_guard<std::mutex> lk(mtx_);
    rec.seq = nextSeq_++;
    ring_.push_back(std::move(rec));
    while (ring_.size() > kRingCapacity) {
        ring_.pop_front();
        ++dropped_;
    }
}

bool LogHub::reconfigureFileLog(const std::string &path, std::string &err)
{
    if (!inner_) {
        err = "no system log sink";
        return false;
    }
    return inner_->reconfigureFileLog(path, err);
}

uint64_t LogHub::firstSeq() const
{
    std::lock_guard<std::mutex> lk(mtx_);
    return ring_.empty() ? nextSeq_ : ring_.front().seq;
}

uint64_t LogHub::lastSeq() const
{
    std::lock_guard<std::mutex> lk(mtx_);
    return ring_.empty() ? nextSeq_ - 1 : ring_.back().seq;
}

void LogHub::clear()
{
    std::lock_guard<std::mutex> lk(mtx_);
    ring_.clear();
    // keep nextSeq_ monotonic; dropped_ retained
}

void LogHub::clearSlot(uint16_t slot)
{
    std::lock_guard<std::mutex> lk(mtx_);
    for (auto it = ring_.begin(); it != ring_.end();) {
        if (it->slot_id == slot)
            it = ring_.erase(it);
        else
            ++it;
    }
}

LogTailResult LogHub::tail(uint64_t after_seq, uint16_t max_records, uint8_t min_level,
                           uint32_t component_mask, uint16_t slot_filter) const
{
    LogTailResult res;
    if (max_records == 0 || max_records > DIAG_IPC_MAX_LOG_RECORDS) max_records = DIAG_IPC_MAX_LOG_RECORDS;
    std::lock_guard<std::mutex> lk(mtx_);
    res.first_seq = ring_.empty() ? nextSeq_ : ring_.front().seq;
    res.last_seq = ring_.empty() ? nextSeq_ - 1 : ring_.back().seq;
    res.dropped = dropped_;
    res.next_seq = after_seq;

    std::vector<const Rec *> matched;
    matched.reserve(ring_.size());
    for (const Rec &r : ring_) {
        if (after_seq != 0 && r.seq <= after_seq) continue;
        if (min_level != 0 && r.level < min_level) continue;
        if (component_mask != 0 && r.component < 32 && (component_mask & (1u << r.component)) == 0) continue;
        if (slot_filter != DIAG_IPC_SLOT_NONE && r.slot_id != slot_filter) continue;
        matched.push_back(&r);
    }
    if (after_seq == 0 && matched.size() > max_records) {
        matched.erase(matched.begin(), matched.end() - static_cast<std::ptrdiff_t>(max_records));
    } else if (matched.size() > max_records) {
        matched.resize(max_records);
    }
    res.records.reserve(matched.size());
    for (const Rec *r : matched) {
        diag_log_record_t out{};
        out.seq = r->seq;
        out.ts_mono_ns = r->ts_mono_ns;
        out.ts_wall_ms = r->ts_wall_ms;
        out.level = r->level;
        out.component = r->component;
        out.slot_id = r->slot_id;
        out.event_code = r->event_code;
        std::size_t len = r->text.size();
        if (len > DIAG_IPC_LOG_TEXT_LEN - 1) len = DIAG_IPC_LOG_TEXT_LEN - 1;
        std::memcpy(out.text, r->text.data(), len);
        out.text[len] = '\0';
        out.text_len = static_cast<uint16_t>(len);
        out.flags = r->truncated ? 1u : 0u;
        res.records.push_back(out);
        res.next_seq = r->seq;
    }
    return res;
}

} // namespace diag
} // namespace service
} // namespace sdrplay
