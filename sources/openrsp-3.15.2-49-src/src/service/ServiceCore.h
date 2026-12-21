// SPDX-License-Identifier: GPL-3.0-or-later
// Copyright (C) 2026 the OpenRSP authors
//
// This file is part of OpenRSP.
//
// OpenRSP is free software: you can redistribute it and/or modify it under the terms of the
// GNU General Public License as published by the Free Software Foundation, either version 3
// of the License, or (at your option) any later version.
//
// OpenRSP is distributed in the hope that it will be useful, but WITHOUT ANY WARRANTY; without
// even the implied warranty of MERCHANTABILITY or FITNESS FOR A PARTICULAR PURPOSE. See the
// GNU General Public License for more details.
//
// You should have received a copy of the GNU General Public License along with OpenRSP. If
// not, see <https://www.gnu.org/licenses/>.

// The service engine as a LIBRARY (part of target sdrplay_core): hosted by the
// sdrplay_apiService daemon (src/service/main.cpp) on Linux/Windows/macOS, and
// embeddable in-process (Android, unit/integration tests).
//
// It is the service worker thread plus the device control:
//   start()  the worker thread's entry log line, the 4 global objects,
//            the watchdog thread and the registration thread (kept for its Entry/Exit log lines; it does no work).
//   run()    global commands (ipc::GlobalCmd) until stopped, then the shutdown:
//            devices released, registration and watchdog threads exit, global
//            objects unlinked, "...service worker thread: Exit".
//
// Portable: talks to the OS only through src/platform/*.h interfaces.
#pragma once

#include "core/device/Device.h"
#include "core/log/Logger.h"
#include "platform/LogSink.h"
#include "platform/Thread.h"
#include "platform/Usb.h"
#include "service/Enumerator.h"
#include "service/GlobalChannel.h"
#include "service/diag/DiagHost.h"
#include "service/diag/LogHub.h"
#include "service/stream/UsbEventThread.h"

#include <array>
#include <atomic>
#include <condition_variable>
#include <functional>
#include <memory>
#include <mutex>
#include <string>
#include <vector>

namespace sdrplay {
namespace service {

namespace diag {
class DiagService;
} // namespace diag

struct ServiceConfig {
    platform::LogSink *logSink = nullptr;       // required
    platform::UsbEnumerator *usb = nullptr;     // may be null (no USB: GetDevices returns 0 devices)
    std::string firmwareDir;                    // firmware images; default kDefaultFirmwareDir
    // Sleep used by the firmware re-enumeration wait (tests inject a fake clock).
    std::function<void(std::uint32_t)> sleepMs;
    // false: no watchdog/registration/device threads; tests call watchdogOnce()
    // and drive the device channels by hand.
    bool backgroundThreads = true;
    // Firmware set selection: the raw SDRPLAY_FIRMWARE value ("" = unset). A valid set
    // name (isFirmwareSetName) overrides the compiled-in kDefaultFirmwareSet; any other
    // value logs a warning and keeps the default. The embedded (app) services leave it empty.
    std::string firmwareSelection;
    // Own images' directory (SDRPLAY_OWN_FIRMWARE_DIR); empty = firmwareDir + "/own".
    std::string ownFirmwareDir;
    // Diag/Control IPC v2 server (named pipe on Windows). Default off: embedded services
    // and tests opt in explicitly (the daemon enables it).
    bool diagIpc = false;
    // Notch configuration file reloaded by Diag v2 ReloadNotchConfig; empty = default path.
    std::string notchConfigPath;
};

class ServiceCore : public diag::DiagHost {
public:
    explicit ServiceCore(ServiceConfig cfg);
    ~ServiceCore() override;

    // Logs Entry, creates the global IPC objects, starts the watchdog thread and
    // registration thread. false on failure (objects already released).
    bool start();

    // Runs the global worker on the calling thread until stopRequested()
    // returns true or requestStop() is called, then shuts down. Returns 0
    // (the worker exit code after a normal stop).
    int run(const std::function<bool()> &stopRequested);

    void requestStop();

    // One watchdog period (watchdog thread body without its 1000 ms sleep).
    void watchdogOnce();

    // Windows power callback (the daemon wires them to
    // platform::windows::setPowerEventHandler). Portable.
    // suspendAllDevices: PBT_APMSUSPEND, stops every streaming device.
    // resumeAllDevices: PBT_APMRESUMESUSPEND, restarts them, or releases a device
    // that disappeared while suspended.
    void suspendAllDevices();
    void resumeAllDevices();

    log::Logger &logger() { return log_; }
    GlobalChannel &globalChannel() { return *global_; }
    Enumerator &enumerator() { return enumerator_; }
    diag::LogHub *logHub() { return logHub_.get(); }

    // ---- Diag/Control IPC v2: DiagHost ----
    std::uint32_t diagProcessId() const override;
    std::uint64_t diagUptimeMs() const override;
    std::uint32_t diagApiVersionBits() const override;
    void diagBuildTag(char out[32]) const override;
    std::uint64_t diagConfigEpoch() const override;
    void diagLogSeqs(std::uint64_t &first, std::uint64_t &last) const override;
    std::uint16_t diagSlotCount() override;
    diag_status diagListSlots(diag_slot_info_t *out, std::uint16_t max, std::uint16_t &count) override;
    void diagConfigSnapshot(diag_config_snapshot_t &out) const override;
    diag_status diagDeviceSnapshot(const diag_slot_request_t &req, diag_device_snapshot_t &out) override;
    diag_status diagSetLogLevel(const diag_set_log_level_request_t &req,
                                diag_set_log_level_response_t &out) override;
    diag_status diagReloadNotch(diag_reload_notch_response_t &out) override;
    void diagClearLogRing(std::uint8_t scope, std::uint16_t slot) override;
    diag_status diagGetNotchConfig(diag_notch_config_t &out, std::vector<double> &offsets,
                                   std::vector<double> &rf) override;
    diag_status diagApplyConfig(const diag_config_apply_request_t &req, const std::vector<double> &offsets,
                                const std::vector<double> &rf, diag_config_apply_response_t &out,
                                std::string &err) override;
    diag_status diagSetLogFilePath(const diag_set_log_path_request_t &req,
                                   diag_set_log_path_response_t &out) override;
    diag_status diagLeaseAcquire(const diag_slot_request_t &req, std::uint32_t leaseId) override;
    void diagLeaseRelease(std::uint16_t slot, std::uint32_t leaseId) override;
    diag_status diagFwLogGet(const diag_slot_request_t &req, diag_fwdiag_log_t &out) override;
    diag_status diagFwLogClear(const diag_slot_request_t &req) override;
    diag_status diagFwSelfTest(const diag_fwdiag_selftest_request_t &req,
                               diag_fwdiag_selftest_response_t &out) override;
    diag_status diagFwUnlock(const diag_slot_request_t &req) override;
    diag_status diagFwLock(const diag_slot_request_t &req) override;
    diag_status diagWreg(const diag_wreg_request_t &req, diag_wreg_response_t &out) override;
    diag_status diagRdreg(const diag_rdreg_request_t &req, diag_rdreg_response_t &out) override;
    diag_status diagBatchWreg(const diag_batch_wreg_request_t &req, diag_batch_wreg_response_t &out) override;
    diag_status diagSpiTuner(const diag_spi_tuner_request_t &req) override;
    diag_status diagEepromRead(const diag_eeprom_read_request_t &req, diag_eeprom_read_response_t &out) override;
    diag_status diagEepromWrite(const diag_eeprom_write_request_t &req) override;
    diag_status diagRebootToLoader(const diag_reboot_request_t &req) override;
    diag_status diagGetExperimental(const diag_slot_request_t &req,
                                   diag_experimental_get_response_t &out) override;
    diag_status diagSetExperimental(const diag_experimental_set_request_t &req) override;

private:
    struct LeaseSession {
        std::mutex mtx;
        bool closing = false;
        std::unique_ptr<device::Device> model;
        ipc::CmdMap cmdMap{};
        sdrplay_api_TimedErrorInfoT lastError{};
        std::uint32_t generation = 0;
        std::uint32_t leaseId = 0;
    };
    std::shared_ptr<LeaseSession> findLeaseSession(const diag_slot_request_t &req, diag_status &st);
    std::shared_ptr<LeaseSession> lockLeaseSession(const diag_slot_request_t &req, diag_status &st,
                                                   std::unique_lock<std::mutex> &lk);
    void onSlotRemoved(int slot);
    void dropLease(int slot);
    void destroyLeaseSession(int slot, const std::shared_ptr<LeaseSession> &sess);
    void emitDiagEvent(std::uint16_t topic, std::uint8_t severity, std::uint16_t slot, std::uint32_t generation,
                       std::uint32_t code);
    void fillDeviceSnapshotFromDevice(const std::shared_ptr<ServiceDevice> &dev, diag_device_snapshot_t &out);
    void fillDeviceSnapshotFromLease(LeaseSession &sess, diag_device_snapshot_t &out);

    sdrplay_api_ErrT onGetDevices(ipc::ComShMem &c);
    sdrplay_api_ErrT onSelectDevice(ipc::ComShMem &c);
    sdrplay_api_ErrT onReleaseDevice(ipc::ComShMem &c);
    // A WARNING line that is written whatever the debug level.
    void warnAlways(const char *func, const std::string &msg);
    void errlog(const char *file, const char *func, int line, const char *fmt, ...)
#if defined(__GNUC__)
        __attribute__((format(printf, 5, 6)))
#endif
        ;
    // Destroys the device object of a slot (waits for in-flight users).
    void destroyDevice(int slot);
    void shutdown();
    bool waitStop(std::uint32_t ms);

    ServiceConfig cfg_;
    std::string resolvedFirmwareSet_; // set while building enumerator_ (declared before it)
    std::string notchConfigPath_;
    std::mutex configMtx_; // сериализует запись/применение конфигурации (L1 ApplyConfig)
    std::uint64_t startMonoNs_ = 0;
    std::unique_ptr<diag::LogHub> logHub_; // declares before log_ so log_ can use it as sink
    log::Logger log_;
    std::string firmwareSelectionWarning_; // set while building enumerator_ (declared before it)
    Enumerator enumerator_;
    std::unique_ptr<GlobalChannel> global_;
    std::unique_ptr<diag::DiagService> diag_;
    // Diagnostic lease sessions and per-slot generation counters; guarded by enumerator_.mutex().
    std::array<std::shared_ptr<LeaseSession>, ipc::kMaxDeviceSlots> leases_{};
    std::array<std::uint32_t, ipc::kMaxDeviceSlots> gen_{};

    std::unique_ptr<platform::Thread> watchdog_, registerDev_;
    // Global libusb event thread: started by the first
    // GetDevices with a USB backend and background threads, stopped at shutdown
    // after the devices are gone.
    std::unique_ptr<stream::UsbEventThread> usbEvents_;
    std::atomic<bool> stop_{false}; // worker loop
    bool wdStop_ = false;           // watchdog thread (guarded by stopMtx_)
    bool regStop_ = false;          // registration thread (guarded by regMtx_)
    std::mutex stopMtx_;
    std::condition_variable stopCv_;
    std::mutex regMtx_;
    std::condition_variable regCv_;
    bool regWake_ = false;
    bool started_ = false;
    bool shutDown_ = false;
};

} // namespace service
} // namespace sdrplay
