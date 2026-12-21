// SPDX-License-Identifier: GPL-3.0-or-later
// Copyright (C) 2026 the OpenRSP authors
//
// This file is part of OpenRSP.

// Интерфейс между DiagService (протокол/политика/аудит) и ядром службы (ServiceCore):
// снимки, конфигурация, L1-управление и L3-операции над диагностической сессией слота.
#pragma once

#include "diag_ipc_v2.h"

#include <cstdint>
#include <string>
#include <vector>

namespace sdrplay {
namespace service {
namespace diag {

class DiagHost {
public:
    virtual ~DiagHost() = default;

    // --- служба ---
    virtual std::uint32_t diagProcessId() const = 0;
    virtual std::uint64_t diagUptimeMs() const = 0;
    virtual std::uint32_t diagApiVersionBits() const = 0;
    virtual void diagBuildTag(char out[32]) const = 0;
    virtual std::uint64_t diagConfigEpoch() const = 0;
    virtual void diagLogSeqs(std::uint64_t &first, std::uint64_t &last) const = 0;
    virtual std::uint16_t diagSlotCount() = 0;
    virtual diag_status diagListSlots(diag_slot_info_t *out, std::uint16_t max, std::uint16_t &count) = 0;
    virtual void diagConfigSnapshot(diag_config_snapshot_t &out) const = 0;
    virtual diag_status diagDeviceSnapshot(const diag_slot_request_t &req, diag_device_snapshot_t &out) = 0;

    // --- L1 ---
    virtual diag_status diagSetLogLevel(const diag_set_log_level_request_t &req,
                                        diag_set_log_level_response_t &out) = 0;
    virtual diag_status diagReloadNotch(diag_reload_notch_response_t &out) = 0;
    virtual void diagClearLogRing(std::uint8_t scope, std::uint16_t slot) = 0;
    virtual diag_status diagGetNotchConfig(diag_notch_config_t &out, std::vector<double> &offsets,
                                           std::vector<double> &rf) = 0;
    virtual diag_status diagApplyConfig(const diag_config_apply_request_t &req, const std::vector<double> &offsets,
                                        const std::vector<double> &rf, diag_config_apply_response_t &out,
                                        std::string &err) = 0;
    virtual diag_status diagSetLogFilePath(const diag_set_log_path_request_t &req,
                                           diag_set_log_path_response_t &out) = 0;

    // --- диагностическая сессия (ExclusiveLease) ---
    virtual diag_status diagLeaseAcquire(const diag_slot_request_t &req, std::uint32_t leaseId) = 0;
    virtual void diagLeaseRelease(std::uint16_t slot, std::uint32_t leaseId) = 0;

    // --- L3: прошивка и «сырое» железо (сессия слота) ---
    virtual diag_status diagFwLogGet(const diag_slot_request_t &req, diag_fwdiag_log_t &out) = 0;
    virtual diag_status diagFwLogClear(const diag_slot_request_t &req) = 0;
    virtual diag_status diagFwSelfTest(const diag_fwdiag_selftest_request_t &req,
                                       diag_fwdiag_selftest_response_t &out) = 0;
    virtual diag_status diagFwUnlock(const diag_slot_request_t &req) = 0;
    virtual diag_status diagFwLock(const diag_slot_request_t &req) = 0;
    virtual diag_status diagWreg(const diag_wreg_request_t &req, diag_wreg_response_t &out) = 0;
    virtual diag_status diagRdreg(const diag_rdreg_request_t &req, diag_rdreg_response_t &out) = 0;
    virtual diag_status diagBatchWreg(const diag_batch_wreg_request_t &req, diag_batch_wreg_response_t &out) = 0;
    virtual diag_status diagSpiTuner(const diag_spi_tuner_request_t &req) = 0;
    virtual diag_status diagEepromRead(const diag_eeprom_read_request_t &req,
                                       diag_eeprom_read_response_t &out) = 0;
    virtual diag_status diagEepromWrite(const diag_eeprom_write_request_t &req) = 0;
    virtual diag_status diagRebootToLoader(const diag_reboot_request_t &req) = 0;
    // L3 experimental profile (RSP1/RSP1A, stream stopped).
    virtual diag_status diagGetExperimental(const diag_slot_request_t &, diag_experimental_get_response_t &)
    {
        return DIAG_FEATURE_UNSUPPORTED;
    }
    virtual diag_status diagSetExperimental(const diag_experimental_set_request_t &)
    {
        return DIAG_FEATURE_UNSUPPORTED;
    }
};

} // namespace diag
} // namespace service
} // namespace sdrplay
