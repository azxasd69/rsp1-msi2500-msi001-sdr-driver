// SPDX-License-Identifier: GPL-3.0-or-later
// Copyright (C) 2026 the OpenRSP authors
//
// This file is part of OpenRSP.

// Политика доступа Diag/Control v2: уровни L0-L3, capability-биты, сессии unlock и
// диагностические lease с TTL. Состояние защищено внутренним мьютексом; само железо
// не трогает — действия по истечении срока возвращаются вызывающему коду.
#pragma once

#include "diag_ipc_v2.h"

#include <cstdint>
#include <mutex>
#include <string>
#include <vector>

namespace sdrplay {
namespace service {
namespace diag {

struct AuthInfo {
    std::uint32_t pid = 0;
    std::uint32_t bits = 0; // DIAG_AUTH_*
    std::string user;       // SID клиента в строковом виде (для аудита)
};

// Read-only diagnostics are available to authenticated clients. Mutation and
// raw hardware operations require an elevated administrator token.
inline std::uint8_t policyLevelFor(std::uint32_t authBits)
{
    constexpr auto required = DIAG_AUTH_AUTHENTICATED | DIAG_AUTH_ELEVATED;
    return (authBits & required) == required ? 3 : 0;
}

class PolicyEngine {
public:
    static constexpr std::uint64_t kServiceCaps = DIAG_CAP_MASK(DIAG_CAP_SERVICE_V2) |
                                                  DIAG_CAP_MASK(DIAG_CAP_SERVICE_SNAPSHOTS) |
                                                  DIAG_CAP_MASK(DIAG_CAP_SLOT_TABLE) |
                                                  DIAG_CAP_MASK(DIAG_CAP_DEVICE_STATS) |
                                                  DIAG_CAP_MASK(DIAG_CAP_TRANSPORT_STATS) |
                                                  DIAG_CAP_MASK(DIAG_CAP_DSP_STAGE_TIMING) |
                                                  DIAG_CAP_MASK(DIAG_CAP_FWDIAG_BASIC) |
                                                  DIAG_CAP_MASK(DIAG_CAP_FWDIAG_LOG) |
                                                  DIAG_CAP_MASK(DIAG_CAP_FWDIAG_SELFTEST) |
                                                  DIAG_CAP_MASK(DIAG_CAP_FWDIAG_BATCH) |
                                                  DIAG_CAP_MASK(DIAG_CAP_FWDIAG_EEPROM_WRITE) |
                                                  DIAG_CAP_MASK(DIAG_CAP_RAW_REGISTERS) |
                                                  DIAG_CAP_MASK(DIAG_CAP_NOTCH_STATUS) |
                                                  DIAG_CAP_MASK(DIAG_CAP_NOTCH_RELOAD) |
                                                  DIAG_CAP_MASK(DIAG_CAP_LOG_RING) |
                                                  DIAG_CAP_MASK(DIAG_CAP_EVENTS) |
                                                  DIAG_CAP_MASK(DIAG_CAP_CONFIG_SNAPSHOT) |
                                                  DIAG_CAP_MASK(DIAG_CAP_PRIVILEGED_POLICY) |
                                                  DIAG_CAP_MASK(DIAG_CAP_EXCLUSIVE_LEASE) |
                                                  DIAG_CAP_MASK(DIAG_CAP_AUDIT_TAIL) |
                                                  DIAG_CAP_MASK(DIAG_CAP_EXTENDED_EXPERIMENTAL) |
                                                  DIAG_CAP_MASK(DIAG_CAP_CONFIG_APPLY) |
                                                  DIAG_CAP_MASK(DIAG_CAP_LOG_FILE_PATH) |
                                                  DIAG_CAP_MASK(DIAG_CAP_OVERLOAD_DIAG);
    static constexpr std::uint32_t kUnlockTtlMs = 30000;
    static constexpr std::uint32_t kLeaseDefaultTtlMs = 60000;
    static constexpr std::uint32_t kLeaseMaxTtlMs = 300000;
    static constexpr std::size_t kMaxUnlockSessions = 64;

    struct UnlockSession {
        std::uint32_t id = 0;
        std::uint32_t connId = 0;
        std::uint16_t slot = DIAG_IPC_SLOT_NONE;
        std::uint32_t generation = 0;
        std::uint64_t expiresMs = 0;
    };
    struct Lease {
        std::uint32_t id = 0;
        std::uint32_t connId = 0;
        std::uint16_t slot = DIAG_IPC_SLOT_NONE;
        std::uint32_t generation = 0;
        std::uint64_t expiresMs = 0;
    };
    struct Expired {
        std::vector<UnlockSession> unlocks;
        std::vector<Lease> leases;
    };

    PolicyEngine() = default;
    static std::uint64_t nowMs();

    // Одна активная unlock-сессия на (connId, slot): предыдущая заменяется.
    std::uint32_t createUnlock(std::uint32_t connId, std::uint16_t slot, std::uint32_t generation,
                               std::uint32_t ttlMs, std::uint64_t now);
    bool unlockActive(std::uint32_t connId, std::uint16_t slot, std::uint32_t generation, std::uint64_t now) const;
    bool unlockSlotActive(std::uint16_t slot, std::uint32_t generation, std::uint64_t now) const;
    bool wasUnlockExpired(std::uint32_t connId, std::uint16_t slot, std::uint32_t generation) const;
    bool removeUnlock(std::uint32_t id, std::uint32_t connId, UnlockSession &out);
    // Снимает все unlock-сессии слота (например, при освобождении lease).
    bool removeUnlocksForSlot(std::uint16_t slot, std::uint32_t generation);

    std::uint32_t createLease(std::uint32_t connId, std::uint16_t slot, std::uint32_t generation,
                              std::uint32_t ttlMs, std::uint64_t now);
    bool findLease(std::uint32_t id, std::uint32_t connId, Lease &out) const;
    bool leaseOwnedBy(std::uint32_t connId, std::uint16_t slot, std::uint32_t generation, std::uint64_t now) const;
    bool leaseActiveForSlot(std::uint16_t slot, std::uint64_t now, std::uint32_t &leaseId) const;
    bool removeLease(std::uint32_t id, std::uint32_t connId, Lease &out);

    Expired expire(std::uint64_t now);
    Expired releaseConnection(std::uint32_t connId);
    // Удаляет состояние слота без вызова железа (устройство физически удалено).
    Expired removeSlot(std::uint16_t slot);
    void clear();

private:
    struct ExpiredMark {
        std::uint32_t connId = 0;
        std::uint16_t slot = DIAG_IPC_SLOT_NONE;
        std::uint32_t generation = 0;
    };
    void markExpiredLocked(std::uint32_t connId, std::uint16_t slot, std::uint32_t generation);

    mutable std::mutex mtx_;
    std::vector<UnlockSession> unlocks_;
    std::vector<Lease> leases_;
    std::vector<ExpiredMark> expired_;
    std::uint32_t nextUnlockId_ = 1;
    std::uint32_t nextLeaseId_ = 1;
};

} // namespace diag
} // namespace service
} // namespace sdrplay
