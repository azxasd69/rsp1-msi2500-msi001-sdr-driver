// SPDX-License-Identifier: GPL-3.0-or-later
// Copyright (C) 2026 the OpenRSP authors
//
// This file is part of OpenRSP.

#include "service/diag/Policy.h"

#include "platform/Clock.h"

#include <algorithm>

namespace sdrplay {
namespace service {
namespace diag {

namespace {
constexpr std::size_t kMaxExpiredMarks = 256;
}

std::uint64_t PolicyEngine::nowMs() { return platform::monotonicNanos() / 1000000ull; }

void PolicyEngine::markExpiredLocked(std::uint32_t connId, std::uint16_t slot, std::uint32_t generation)
{
    for (const ExpiredMark &m : expired_)
        if (m.connId == connId && m.slot == slot && m.generation == generation) return;
    if (expired_.size() >= kMaxExpiredMarks) expired_.erase(expired_.begin());
    ExpiredMark m;
    m.connId = connId;
    m.slot = slot;
    m.generation = generation;
    expired_.push_back(m);
}

std::uint32_t PolicyEngine::createUnlock(std::uint32_t connId, std::uint16_t slot, std::uint32_t generation,
                                         std::uint32_t ttlMs, std::uint64_t now)
{
    std::lock_guard<std::mutex> lk(mtx_);
    // Замена существующей сессии того же соединения/слота и защита от роста списка.
    for (auto it = unlocks_.begin(); it != unlocks_.end();) {
        if (it->connId == connId && it->slot == slot)
            it = unlocks_.erase(it);
        else
            ++it;
    }
    for (auto it = expired_.begin(); it != expired_.end();) {
        if (it->connId == connId && it->slot == slot && it->generation == generation)
            it = expired_.erase(it);
        else
            ++it;
    }
    while (unlocks_.size() >= kMaxUnlockSessions) {
        markExpiredLocked(unlocks_.front().connId, unlocks_.front().slot, unlocks_.front().generation);
        unlocks_.erase(unlocks_.begin());
    }
    UnlockSession s;
    s.id = nextUnlockId_++;
    if (nextUnlockId_ == 0) nextUnlockId_ = 1;
    s.connId = connId;
    s.slot = slot;
    s.generation = generation;
    s.expiresMs = now + ttlMs;
    unlocks_.push_back(s);
    return s.id;
}

bool PolicyEngine::unlockActive(std::uint32_t connId, std::uint16_t slot, std::uint32_t generation,
                                std::uint64_t now) const
{
    std::lock_guard<std::mutex> lk(mtx_);
    for (const UnlockSession &s : unlocks_)
        if (s.connId == connId && s.slot == slot && s.generation == generation && s.expiresMs > now) return true;
    return false;
}

bool PolicyEngine::unlockSlotActive(std::uint16_t slot, std::uint32_t generation, std::uint64_t now) const
{
    std::lock_guard<std::mutex> lk(mtx_);
    for (const UnlockSession &s : unlocks_)
        if (s.slot == slot && s.generation == generation && s.expiresMs > now) return true;
    return false;
}

bool PolicyEngine::wasUnlockExpired(std::uint32_t connId, std::uint16_t slot, std::uint32_t generation) const
{
    std::lock_guard<std::mutex> lk(mtx_);
    for (const ExpiredMark &m : expired_)
        if (m.connId == connId && m.slot == slot && m.generation == generation) return true;
    return false;
}

bool PolicyEngine::removeUnlock(std::uint32_t id, std::uint32_t connId, UnlockSession &out)
{
    std::lock_guard<std::mutex> lk(mtx_);
    for (auto it = unlocks_.begin(); it != unlocks_.end(); ++it) {
        if (it->id != id) continue;
        if (it->connId != connId) return false;
        out = *it;
        unlocks_.erase(it);
        markExpiredLocked(out.connId, out.slot, out.generation);
        return true;
    }
    return false;
}

bool PolicyEngine::removeUnlocksForSlot(std::uint16_t slot, std::uint32_t generation)
{
    std::lock_guard<std::mutex> lk(mtx_);
    bool any = false;
    for (auto it = unlocks_.begin(); it != unlocks_.end();) {
        if (it->slot == slot && it->generation == generation) {
            markExpiredLocked(it->connId, it->slot, it->generation);
            it = unlocks_.erase(it);
            any = true;
        } else {
            ++it;
        }
    }
    return any;
}

std::uint32_t PolicyEngine::createLease(std::uint32_t connId, std::uint16_t slot, std::uint32_t generation,
                                        std::uint32_t ttlMs, std::uint64_t now)
{
    std::lock_guard<std::mutex> lk(mtx_);
    Lease l;
    l.id = nextLeaseId_++;
    if (nextLeaseId_ == 0) nextLeaseId_ = 1;
    l.connId = connId;
    l.slot = slot;
    l.generation = generation;
    l.expiresMs = now + ttlMs;
    leases_.push_back(l);
    return l.id;
}

bool PolicyEngine::findLease(std::uint32_t id, std::uint32_t connId, Lease &out) const
{
    std::lock_guard<std::mutex> lk(mtx_);
    for (const Lease &l : leases_) {
        if (l.id != id) continue;
        if (l.connId != connId) return false;
        out = l;
        return true;
    }
    return false;
}

bool PolicyEngine::leaseOwnedBy(std::uint32_t connId, std::uint16_t slot, std::uint32_t generation,
                                std::uint64_t now) const
{
    std::lock_guard<std::mutex> lk(mtx_);
    for (const Lease &l : leases_)
        if (l.connId == connId && l.slot == slot && l.generation == generation && l.expiresMs > now) return true;
    return false;
}

bool PolicyEngine::leaseActiveForSlot(std::uint16_t slot, std::uint64_t now, std::uint32_t &leaseId) const
{
    std::lock_guard<std::mutex> lk(mtx_);
    for (const Lease &l : leases_) {
        if (l.slot != slot || l.expiresMs <= now) continue;
        leaseId = l.id;
        return true;
    }
    return false;
}

bool PolicyEngine::removeLease(std::uint32_t id, std::uint32_t connId, Lease &out)
{
    std::lock_guard<std::mutex> lk(mtx_);
    for (auto it = leases_.begin(); it != leases_.end(); ++it) {
        if (it->id != id) continue;
        if (it->connId != connId) return false;
        out = *it;
        leases_.erase(it);
        return true;
    }
    return false;
}

PolicyEngine::Expired PolicyEngine::expire(std::uint64_t now)
{
    Expired e;
    std::lock_guard<std::mutex> lk(mtx_);
    for (auto it = unlocks_.begin(); it != unlocks_.end();) {
        if (it->expiresMs <= now) {
            e.unlocks.push_back(*it);
            markExpiredLocked(it->connId, it->slot, it->generation);
            it = unlocks_.erase(it);
        } else {
            ++it;
        }
    }
    for (auto it = leases_.begin(); it != leases_.end();) {
        if (it->expiresMs <= now) {
            e.leases.push_back(*it);
            it = leases_.erase(it);
        } else {
            ++it;
        }
    }
    return e;
}

PolicyEngine::Expired PolicyEngine::releaseConnection(std::uint32_t connId)
{
    Expired e;
    std::lock_guard<std::mutex> lk(mtx_);
    for (auto it = unlocks_.begin(); it != unlocks_.end();) {
        if (it->connId == connId) {
            e.unlocks.push_back(*it);
            it = unlocks_.erase(it);
        } else {
            ++it;
        }
    }
    for (auto it = leases_.begin(); it != leases_.end();) {
        if (it->connId == connId) {
            e.leases.push_back(*it);
            it = leases_.erase(it);
        } else {
            ++it;
        }
    }
    for (auto it = expired_.begin(); it != expired_.end();) {
        if (it->connId == connId)
            it = expired_.erase(it);
        else
            ++it;
    }
    return e;
}

PolicyEngine::Expired PolicyEngine::removeSlot(std::uint16_t slot)
{
    Expired e;
    std::lock_guard<std::mutex> lk(mtx_);
    for (auto it = unlocks_.begin(); it != unlocks_.end();) {
        if (it->slot == slot) {
            e.unlocks.push_back(*it);
            it = unlocks_.erase(it);
        } else {
            ++it;
        }
    }
    for (auto it = leases_.begin(); it != leases_.end();) {
        if (it->slot == slot) {
            e.leases.push_back(*it);
            it = leases_.erase(it);
        } else {
            ++it;
        }
    }
    return e;
}

void PolicyEngine::clear()
{
    std::lock_guard<std::mutex> lk(mtx_);
    unlocks_.clear();
    leases_.clear();
    expired_.clear();
}

} // namespace diag
} // namespace service
} // namespace sdrplay
