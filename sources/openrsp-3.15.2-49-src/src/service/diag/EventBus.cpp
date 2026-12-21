// SPDX-License-Identifier: GPL-3.0-or-later
// Copyright (C) 2026 the OpenRSP authors
//
// This file is part of OpenRSP.

#include "service/diag/EventBus.h"

#include "platform/Clock.h"

#include <cstring>
#include <vector>

namespace sdrplay {
namespace service {
namespace diag {

std::uint32_t EventBus::addSubscriber(std::uint32_t topicsMask, std::uint8_t minSeverity, std::uint16_t slotFilter,
                                      Deliver deliver)
{
    if (!deliver) return 0;
    std::lock_guard<std::mutex> lk(mtx_);
    Sub s;
    s.id = nextId_++;
    if (nextId_ == 0) nextId_ = 1;
    s.topicsMask = topicsMask;
    s.minSeverity = minSeverity;
    s.slotFilter = slotFilter;
    s.deliver = std::move(deliver);
    subs_.push_back(std::move(s));
    return subs_.back().id;
}

bool EventBus::removeSubscriber(std::uint32_t id)
{
    std::lock_guard<std::mutex> lk(mtx_);
    for (auto it = subs_.begin(); it != subs_.end(); ++it) {
        if (it->id == id) {
            subs_.erase(it);
            return true;
        }
    }
    return false;
}

std::uint16_t EventBus::opcodeForTopic(std::uint16_t topic)
{
    return static_cast<std::uint16_t>(DIAG_OP_EVT_SERVICE_STATE + topic);
}

void EventBus::publish(std::uint16_t topic, std::uint8_t severity, std::uint16_t slot, std::uint32_t generation,
                       std::uint32_t code, const void *payload, std::size_t payloadLen)
{
    std::lock_guard<std::mutex> pub(publishMtx_);
    diag_event_record_t ev{};
    std::vector<Deliver> targets;
    {
        std::lock_guard<std::mutex> lk(mtx_);
        ev.seq = nextSeq_++;
        ev.ts_mono_ns = platform::monotonicNanos();
        ev.topic = topic;
        ev.severity = severity;
        ev.slot_id = slot;
        ev.generation = generation;
        ev.code = code;
        if (payload && payloadLen) {
            std::size_t n = payloadLen > sizeof ev.payload ? sizeof ev.payload : payloadLen;
            std::memcpy(ev.payload, payload, n);
        }
        if (topic < 32) {
            for (const Sub &s : subs_) {
                if ((s.topicsMask & (1u << topic)) == 0) continue;
                if (severity < s.minSeverity) continue;
                if (s.slotFilter != DIAG_IPC_SLOT_NONE && s.slotFilter != slot) continue;
                targets.push_back(s.deliver);
            }
        }
    }
    for (const Deliver &d : targets) d(ev);
}

} // namespace diag
} // namespace service
} // namespace sdrplay
