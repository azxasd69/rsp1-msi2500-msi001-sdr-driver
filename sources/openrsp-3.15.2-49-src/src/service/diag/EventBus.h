// SPDX-License-Identifier: GPL-3.0-or-later
// Copyright (C) 2026 the OpenRSP authors
//
// This file is part of OpenRSP.

// Шина событий Diag/Control v2: монотонный sequence, темы, подписчики с фильтрами.
#pragma once

#include "diag_ipc_v2.h"

#include <cstdint>
#include <functional>
#include <mutex>
#include <vector>

namespace sdrplay {
namespace service {
namespace diag {

class EventBus {
public:
    using Deliver = std::function<void(const diag_event_record_t &)>;

    EventBus() = default;

    // Возвращает id подписчика (0 — ошибка). topicsMask — биты (1 << topic).
    std::uint32_t addSubscriber(std::uint32_t topicsMask, std::uint8_t minSeverity, std::uint16_t slotFilter,
                                Deliver deliver);
    bool removeSubscriber(std::uint32_t id);
    void publish(std::uint16_t topic, std::uint8_t severity, std::uint16_t slot, std::uint32_t generation,
                 std::uint32_t code, const void *payload = nullptr, std::size_t payloadLen = 0);
    static std::uint16_t opcodeForTopic(std::uint16_t topic);

private:
    struct Sub {
        std::uint32_t id = 0;
        std::uint32_t topicsMask = 0;
        std::uint8_t minSeverity = 0;
        std::uint16_t slotFilter = DIAG_IPC_SLOT_NONE;
        Deliver deliver;
    };
    std::mutex publishMtx_; // сериализует публикацию: порядок доставки == порядку seq
    std::mutex mtx_;
    std::uint32_t nextId_ = 1;
    std::uint64_t nextSeq_ = 1;
    std::vector<Sub> subs_;
};

} // namespace diag
} // namespace service
} // namespace sdrplay
