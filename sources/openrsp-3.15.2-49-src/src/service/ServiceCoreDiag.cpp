// SPDX-License-Identifier: GPL-3.0-or-later
// Copyright (C) 2026 the OpenRSP authors
//
// This file is part of OpenRSP.

// Реализация DiagHost в ServiceCore: снимки службы/слотов/устройств, конфигурация,
// L1-управление и L3-операции над диагностической сессией слота (ExclusiveLease).
#include "service/ServiceCore.h"

#include "core/device/DefaultParams.h"
#include "core/device/Experimental.h"
#include "core/dsp/NotchBank.h"
#include "core/dsp/StageTimes.h"
#include "core/ipc/Commands.h"
#include "platform/Clock.h"
#include "service/ServiceDevice.h"
#include "service/diag/DiagService.h"
#include "service/diag/LogHub.h"
#include "service/stream/StreamTransport.h"
#include "service/stream/UsbStreamAdapter.h"

#include <algorithm>
#include <cstdio>
#include <cstring>
#include <fstream>
#include <string>

#if defined(_WIN32)
#include "platform/windows/WindowsService.h"
#include "platform/windows/WinCommon.h"
#endif

namespace sdrplay {
namespace service {

namespace {

template <typename E> std::int32_t rawEnum(const E &e)
{
    std::int32_t v = 0;
    const std::size_t n = sizeof(E) < sizeof(v) ? sizeof(E) : sizeof(v);
    std::memcpy(&v, &e, n);
    return v;
}

void copyStr(char *dst, std::size_t cap, const char *src)
{
    if (!cap) return;
    if (!src) {
        dst[0] = '\0';
        return;
    }
    std::size_t n = 0;
    while (n + 1 < cap && src[n] != '\0') ++n;
    std::memcpy(dst, src, n);
    dst[n] = '\0';
}

void copyStr(char *dst, std::size_t cap, const std::string &src) { copyStr(dst, cap, src.c_str()); }

void fillParams(const ipc::CmdMap &m, sdrplay_api_TunerSelectT tuner, diag_device_params_summary_t &p)
{
    p = diag_device_params_summary_t{};
    p.valid = 1;
    p.rf_hz = m.rxChannelA.tunerParams.rfFreq.rfHz;
    p.fs_hz = m.devParams.fsFreq.fsHz;
    p.bw_type = static_cast<std::uint32_t>(rawEnum(m.rxChannelA.tunerParams.bwType));
    p.if_type = static_cast<std::uint32_t>(rawEnum(m.rxChannelA.tunerParams.ifType));
    p.gain_gr_db = m.rxChannelA.tunerParams.gain.gRdB;
    p.lna_state = m.rxChannelA.tunerParams.gain.LNAstate;
    p.agc_mode = static_cast<std::uint8_t>(rawEnum(m.rxChannelA.ctrlParams.agc.enable) & 0xFF);
    p.lo_mode = static_cast<std::uint8_t>(rawEnum(m.rxChannelA.tunerParams.loMode) & 0xFF);
    p.decimation = m.rxChannelA.ctrlParams.decimation.enable
                       ? static_cast<std::uint16_t>(m.rxChannelA.ctrlParams.decimation.decimationFactor)
                       : 1u;
    p.tuner = static_cast<std::uint32_t>(tuner);
    p.flags = DIAG_PARAMS_FLAG_EXTENDED;
    p.ext_flags = static_cast<std::uint8_t>(
        (m.rxChannelA.ctrlParams.dcOffset.DCenable ? DIAG_PARAMS_EXT_DC_ENABLE : 0u) |
        (m.rxChannelA.ctrlParams.dcOffset.IQenable ? DIAG_PARAMS_EXT_IQ_ENABLE : 0u));
    p.adsb_mode = static_cast<std::uint16_t>(rawEnum(m.rxChannelA.ctrlParams.adsbMode) & 0xFFFF);
    p.ppm = static_cast<float>(m.devParams.ppm);
}

void fillDeviceStats(const device::common::DeviceStats &s, diag_device_stats_t &d)
{
    d = diag_device_stats_t{};
    d.blocks = s.blocks;
    d.published = s.published;
    d.dropped = s.dropped;
    d.read_errors = s.readErrors;
    d.discarded = s.discarded;
    d.agc_writes = s.agcWrites;
    d.header_only = s.headerOnly;
    d.hdr_blocks = s.hdrBlocks;
    d.hdr_dsp_resets = s.hdrDspResets;
    d.gap_blocks = s.gapBlocks;
    d.header_gaps = s.headerGaps;
    d.last_gap = s.lastGap;
    d.gap_samples = s.gapSamples;
    d.max_gap_samples = s.maxGapSamples;
    d.fw_diag_valid = s.fwDiagValid ? 1u : 0u;
    d.fw_variant = s.fwVariant;
    d.fw_features = s.fwFeatures;
    d.fw_bcd_device = s.fwBcdDevice;
    d.fw_polls = s.fwPolls;
    d.fw_poll_errors = s.fwPollErrors;
    d.fw_last_error = s.fwLastError;
    d.fw_spi_timeout = s.fwSpiTimeout;
    d.fw_ep0_stall = s.fwEp0Stall;
    d.fw_unknown_req = s.fwUnknownReq;
    d.fw_eeprom_err = s.fwEepromErr;
    d.fw_flags = s.fwFlags;
    d.fw_ep1_txcsr = s.fwEp1Txcsr;
    d.fw_ep1_underrun = s.fwEp1Underrun;
    d.fw_reset = s.fwReset;
    d.fw_suspend = s.fwSuspend;
    d.fw_resume = s.fwResume;
}

void fillOverloadStats(const device::common::DeviceStats &s, diag_overload_stats_t &d)
{
    d = diag_overload_stats_t{};
    d.state = s.overloadState;
    d.lna_state = s.overloadLnaState;
    d.lna_max = s.overloadLnaMax;
    d.agc_mode = s.overloadAgcMode;
    d.flags = s.overloadFlags;
    d.rms_dbfs_x10 = s.overloadRmsDbX10;
    d.peak_dbfs_x10 = s.overloadPeakDbX10;
    d.gain_gr_db = s.overloadGainGrDb;
    d.min_gr_db = s.overloadMinGrDb;
    d.max_rms_dbfs_x10 = s.overloadMaxRmsDbX10;
    d.transitions = s.overloadTransitions;
    d.clip_samples = s.overloadClipSamples;
    d.clip_blocks = s.overloadClipBlocks;
    d.overload_blocks = s.overloadBlocks;
    d.high_input_blocks = s.overloadHighInputBlocks;
    d.blocks = s.overloadBlocksSeen;
    d.last_change_ms = s.overloadLastChangeMs;
}

void fillTransportStats(const stream::StreamTransport::Stats &s, diag_transport_stats_t &d)
{
    d = diag_transport_stats_t{};
    d.submits = s.submits;
    d.completions = s.completions;
    d.retired = s.retired;
    d.iso_packets_with_data = s.isoPacketsWithData;
    d.bytes_queued = s.bytesQueued;
    d.bytes_dropped = s.bytesDropped;
    d.overflows = s.overflows;
    d.realignments = s.realignments;
    d.iso_packets = s.isoPackets;
    d.iso_empty = s.isoEmpty;
    d.iso_short = s.isoShort;
    d.iso_unaligned = s.isoUnaligned;
    d.iso_errors = s.isoErrors;
    d.iso_bytes_skipped = s.isoBytesSkipped;
    for (int i = 0; i < 8; ++i) d.status_counts[i] = s.statusCounts[i];
    d.max_in_flight = s.maxInFlight;
}

void fillFwInfo(const device::fwdiag::Info &i, diag_fwdiag_info_t &d)
{
    d = diag_fwdiag_info_t{};
    d.valid = i.valid ? 1u : 0u;
    d.variant = i.variant;
    d.proto = i.proto;
    d.features = i.features;
    d.batch_addr = i.batchAddr;
    d.batch_max = i.batchMax;
    d.log_entries = i.logEntries;
    d.log_total = i.logTotal;
    d.bcd_device = i.bcdDevice;
}

void fillFwStatus(const device::fwdiag::Status &s, diag_fwdiag_status_t &d)
{
    d = diag_fwdiag_status_t{};
    d.br_status = s.brStatus;
    d.br_straps = s.brStraps;
    d.br_spirx = s.brSpirx;
    for (int i = 0; i < 4; ++i) {
        d.gpio_shadow[i] = s.gpioShadow[i];
        d.adcpll_shadow[i] = s.adcpllShadow[i];
    }
    d.usb_flags = s.usbFlags;
    d.cur_alt = s.curAlt;
    d.cur_config = s.curConfig;
    d.ep0_state = s.ep0State;
    d.ep0_src = s.ep0Src;
    d.self_test = s.selfTest;
    d.last_error = s.lastError;
}

void fillFwStats(const device::fwdiag::Stats &s, diag_fwdiag_stats_t &d)
{
    d = diag_fwdiag_stats_t{};
    d.ticks = s.ticks;
    d.ep0_setup = s.ep0Setup;
    d.vendor_req = s.vendorReq;
    d.std_req = s.stdReq;
    d.reset = s.reset;
    d.suspend = s.suspend;
    d.resume = s.resume;
    d.spi_timeout = s.spiTimeout;
    d.ep0_stall = s.ep0Stall;
    d.unknown_req = s.unknownReq;
    d.eeprom_err = s.eepromErr;
    d.last_error = s.lastError;
    d.self_test = s.selfTest;
    d.flags = s.flags;
    d.max_usb_isr = s.maxUsbIsr;
    d.ep1_txcsr = s.ep1Txcsr;
    d.ep1_underrun = s.ep1Underrun;
}

void fillFwLog(const device::fwdiag::Log &l, diag_fwdiag_log_t &d)
{
    d = diag_fwdiag_log_t{};
    d.head = l.head;
    d.count = l.count;
    for (int i = 0; i < 5; ++i) {
        d.entries[i].type = l.entries[i].type;
        d.entries[i].code = l.entries[i].code;
        d.entries[i].arg = l.entries[i].arg;
        d.entries[i].ticks = l.entries[i].ticks;
    }
}

void fillNotch(diag_device_snapshot_t &out)
{
    const dsp::NotchConfigSnapshot snap = dsp::notchConfigSnapshot();
    out.notch = diag_notch_status_t{};
    out.notch.enabled = snap.cfg.enabled ? 1u : 0u;
    out.notch.bandwidth_hz = snap.cfg.bandwidthHz;
    out.notch.offsets_count = static_cast<std::uint32_t>(snap.cfg.offsetsHz.size());
    out.notch.rf_count = static_cast<std::uint32_t>(snap.cfg.rfHz.size());
    out.notch.epoch = snap.epoch;
}

void fillDspTiming(diag_device_snapshot_t &out)
{
    // peek(): снимок только читает счётчики и не взводит профилирование стадий.
    const dsp::stages::Snapshot s = dsp::stages::peek();
    out.dsp_timing = diag_dsp_stage_times_t{};
    for (unsigned i = 0; i < DIAG_DSP_STAGE_COUNT; ++i)
        out.dsp_timing.ns[i] = i < static_cast<unsigned>(dsp::stages::kCount) ? s.ns[i] : 0;
    out.dsp_timing.blocks = s.blocks;
}

} // namespace

void ServiceCore::emitDiagEvent(std::uint16_t topic, std::uint8_t severity, std::uint16_t slot,
                                std::uint32_t generation, std::uint32_t code)
{
    if (diag_) diag_->publishEvent(topic, severity, slot, generation, code);
}

// ------------------------------------------------------------------ служба
std::uint32_t ServiceCore::diagProcessId() const
{
    return static_cast<std::uint32_t>(platform::currentProcessId());
}

std::uint64_t ServiceCore::diagUptimeMs() const
{
    if (platform::monotonicNanos() <= startMonoNs_) return 0;
    return (platform::monotonicNanos() - startMonoNs_) / 1000000ull;
}

std::uint32_t ServiceCore::diagApiVersionBits() const
{
    const float v = ipc::kClientApiVersion;
    std::uint32_t bits = 0;
    std::memcpy(&bits, &v, sizeof bits);
    return bits;
}

void ServiceCore::diagBuildTag(char out[32]) const { copyStr(out, 32, "OpenRSP 3.15.2-49"); }

std::uint64_t ServiceCore::diagConfigEpoch() const { return dsp::notchConfigSnapshot().epoch; }

void ServiceCore::diagLogSeqs(std::uint64_t &first, std::uint64_t &last) const
{
    first = logHub_ ? logHub_->firstSeq() : 0;
    last = logHub_ ? logHub_->lastSeq() : 0;
}

std::uint16_t ServiceCore::diagSlotCount()
{
    std::lock_guard<std::recursive_mutex> lk(enumerator_.mutex());
    std::uint16_t n = 0;
    for (int i = 0; i < static_cast<int>(ipc::kMaxDeviceSlots); ++i)
        if (!enumerator_.slot(i).rec.empty()) ++n;
    return n;
}

diag_status ServiceCore::diagListSlots(diag_slot_info_t *out, std::uint16_t max, std::uint16_t &count)
{
    count = 0;
    if (!out) return DIAG_INVALID_REQUEST;
    std::lock_guard<std::recursive_mutex> lk(enumerator_.mutex());
    for (int i = 0; i < static_cast<int>(ipc::kMaxDeviceSlots) && count < max; ++i) {
        DeviceSlot &s = enumerator_.slot(i);
        if (s.rec.empty()) continue;
        diag_slot_info_t &d = out[count++];
        d = diag_slot_info_t{};
        d.slot_id = static_cast<std::uint16_t>(i);
        d.present = 1;
        d.dev_avail = s.rec.devAvail;
        d.hw_ver = s.rec.hwVer;
        d.tuner_in_use = s.rec.tuner;
        d.rsp_duo_mode = s.rec.rspDuoMode;
        const bool leased = leases_[static_cast<std::size_t>(i)] != nullptr;
        const bool legacy = s.dev != nullptr;
        d.selected = (leased || legacy) ? 1u : 0u;
        d.owner_kind = leased ? DIAG_OWNER_DIAG_LEASE : (legacy ? DIAG_OWNER_LEGACY : DIAG_OWNER_NONE);
        d.stream_state = (legacy && s.dev->channel().streaming()) ? 1u : 0u;
        d.lease_id = leased ? leases_[static_cast<std::size_t>(i)]->leaseId : 0u;
        d.generation = gen_[static_cast<std::size_t>(i)];
        d.bus = s.rec.bus;
        d.port = s.rec.port;
        copyStr(d.serial, sizeof d.serial, s.rec.serNo);
        d.flags = (s.rec.hbDisabled ? 1u : 0u) | (s.rec.masterDisconnected ? 2u : 0u);
    }
    return DIAG_OK;
}

void ServiceCore::diagConfigSnapshot(diag_config_snapshot_t &out) const
{
    out = diag_config_snapshot_t{};
    out.log_level = static_cast<std::uint8_t>(log_.level());
    const dsp::NotchConfigSnapshot snap = dsp::notchConfigSnapshot();
    out.notch_enabled = snap.cfg.enabled ? 1u : 0u;
    out.flags = 0;
    copyStr(out.firmware_set, sizeof out.firmware_set, resolvedFirmwareSet_);
    copyStr(out.firmware_dir, sizeof out.firmware_dir, cfg_.firmwareDir);
    const std::string own = cfg_.ownFirmwareDir.empty() ? cfg_.firmwareDir + "/own" : cfg_.ownFirmwareDir;
    copyStr(out.own_firmware_dir, sizeof out.own_firmware_dir, own);
    copyStr(out.notch_config_path, sizeof out.notch_config_path, notchConfigPath_);
    out.notch_bandwidth_hz = snap.cfg.bandwidthHz;
    out.notch_offsets = static_cast<std::uint32_t>(snap.cfg.offsetsHz.size());
    out.notch_rf = static_cast<std::uint32_t>(snap.cfg.rfHz.size());
    out.notch_epoch = snap.epoch;
}

void ServiceCore::fillDeviceSnapshotFromLease(LeaseSession &sess, diag_device_snapshot_t &out)
{
    out.lease_id = sess.leaseId;
    out.state = 1;
    fillParams(sess.cmdMap, sdrplay_api_Tuner_A, out.params);
    out.sections_mask |= DIAG_SNAP_SECTION_PARAMS;
    device::Device *m = sess.model.get();
    if (m) {
        device::common::DeviceStats ds;
        if (m->diagStats(ds)) {
            fillDeviceStats(ds, out.dstats);
            fillOverloadStats(ds, out.overload);
            out.sections_mask |= DIAG_SNAP_SECTION_DEVICE_STATS;
            out.sections_mask |= DIAG_SNAP_SECTION_OVERLOAD;
        }
        device::fwdiag::Info fi;
        if (m->diagFwInfo(fi, true)) {
            fillFwInfo(fi, out.fw_info);
            out.dstats.fw_diag_valid = 1;
            out.dstats.fw_variant = fi.variant;
            out.dstats.fw_features = fi.features;
            out.dstats.fw_bcd_device = fi.bcdDevice;
            out.sections_mask |= DIAG_SNAP_SECTION_FWDIAG;
            if ((fi.features & device::fwdiag::kFeatInfo) != 0) {
                device::fwdiag::Status fst;
                if (m->diagFwStatus(fst) == 0) fillFwStatus(fst, out.fw_status);
            }
            if ((fi.features & device::fwdiag::kFeatStats) != 0) {
                device::fwdiag::Stats fstt;
                if (m->diagFwStats(fstt) == 0) fillFwStats(fstt, out.fw_stats);
            }
            if ((fi.features & device::fwdiag::kFeatLog) != 0) {
                device::fwdiag::Log fl;
                if (m->diagFwLog(fl) == 0) fillFwLog(fl, out.fw_log);
            }
        }
    }
    fillDspTiming(out);
    out.sections_mask |= DIAG_SNAP_SECTION_DSP_TIMING;
    fillNotch(out);
    out.sections_mask |= DIAG_SNAP_SECTION_NOTCH;
}

void ServiceCore::fillDeviceSnapshotFromDevice(const std::shared_ptr<ServiceDevice> &dev, diag_device_snapshot_t &out)
{
    std::lock_guard<std::mutex> api(dev->channel().apiMutex());
    std::lock_guard<std::mutex> gr(dev->channel().grMutex());
    const bool streaming = dev->channel().streaming();
    out.streaming = streaming ? 1u : 0u;
    out.suspended = dev->suspended() ? 1u : 0u;
    out.state = streaming ? 2u : 1u;
    const ipc::CmdMap *m = dev->channel().cmdMap();
    if (m) {
        fillParams(*m, dev->tuner(), out.params);
        out.sections_mask |= DIAG_SNAP_SECTION_PARAMS;
    }
    if (stream::UsbStreamAdapter *ua = dev->usbStream()) {
        stream::StreamTransport &tr = ua->transport();
        fillTransportStats(tr.stats(), out.tstats);
        out.alt = static_cast<std::uint8_t>(tr.alt() & 0xFF);
        out.stream_mode = tr.alt() == stream::kBulkAlt ? 1u : 0u;
        out.sections_mask |= DIAG_SNAP_SECTION_TRANSPORT_STATS;
    }
    device::Device *model = dev->model();
    if (model) {
        device::common::DeviceStats ds;
        if (model->diagStats(ds)) {
            fillDeviceStats(ds, out.dstats);
            fillOverloadStats(ds, out.overload);
            out.sections_mask |= DIAG_SNAP_SECTION_DEVICE_STATS;
            out.sections_mask |= DIAG_SNAP_SECTION_OVERLOAD;
        }
        device::fwdiag::Info fi;
        if (model->diagFwInfo(fi, true)) {
            fillFwInfo(fi, out.fw_info);
            out.dstats.fw_diag_valid = 1;
            out.dstats.fw_variant = fi.variant;
            out.dstats.fw_features = fi.features;
            out.dstats.fw_bcd_device = fi.bcdDevice;
            out.sections_mask |= DIAG_SNAP_SECTION_FWDIAG;
            if (!streaming) {
                if ((fi.features & device::fwdiag::kFeatInfo) != 0) {
                    device::fwdiag::Status fst;
                    if (model->diagFwStatus(fst) == 0) fillFwStatus(fst, out.fw_status);
                }
                if ((fi.features & device::fwdiag::kFeatStats) != 0) {
                    device::fwdiag::Stats fstt;
                    if (model->diagFwStats(fstt) == 0) fillFwStats(fstt, out.fw_stats);
                }
                if ((fi.features & device::fwdiag::kFeatLog) != 0) {
                    device::fwdiag::Log fl;
                    if (model->diagFwLog(fl) == 0) fillFwLog(fl, out.fw_log);
                }
            }
        }
    }
    fillDspTiming(out);
    out.sections_mask |= DIAG_SNAP_SECTION_DSP_TIMING;
    fillNotch(out);
    out.sections_mask |= DIAG_SNAP_SECTION_NOTCH;
}

diag_status ServiceCore::diagDeviceSnapshot(const diag_slot_request_t &req, diag_device_snapshot_t &out)
{
    out = diag_device_snapshot_t{};
    if (req.slot_id >= ipc::kMaxDeviceSlots) return DIAG_NOT_FOUND;
    const int slot = req.slot_id;
    std::shared_ptr<LeaseSession> lease;
    std::shared_ptr<ServiceDevice> dev;
    DeviceRecord rec;
    std::uint32_t gen = 0;
    {
        std::lock_guard<std::recursive_mutex> lk(enumerator_.mutex());
        DeviceSlot &s = enumerator_.slot(slot);
        if (s.rec.empty()) return DIAG_NOT_FOUND;
        lease = leases_[static_cast<std::size_t>(slot)];
        dev = s.dev;
        rec = s.rec;
        gen = gen_[static_cast<std::size_t>(slot)];
    }
    if (!lease && !dev) return DIAG_NOT_FOUND;
    out.slot_id = req.slot_id;
    out.generation = gen; // заполняется и при GenerationMismatch (ErrorDetail.detail)
    out.hw_ver = rec.hwVer;
    copyStr(out.serial, sizeof out.serial, rec.serNo);
    out.ts_wall_ms = platform::realtimeMicros() / 1000ull;
    out.ts_mono_ns = platform::monotonicNanos();
    if (req.generation != 0 && req.generation != gen) return DIAG_GENERATION_MISMATCH;
    if (lease) {
        std::lock_guard<std::mutex> sl(lease->mtx);
        if (lease->closing || !lease->model) return DIAG_NOT_FOUND;
        fillDeviceSnapshotFromLease(*lease, out);
        return DIAG_OK;
    }
    fillDeviceSnapshotFromDevice(dev, out);
    return DIAG_OK;
}

diag_status ServiceCore::diagSetLogLevel(const diag_set_log_level_request_t &req,
                                         diag_set_log_level_response_t &out)
{
    out = diag_set_log_level_response_t{};
    if (req.level > 4) return DIAG_INVALID_REQUEST;
    switch (req.component) {
    case 0:
    case 1:
        log_.setLevel(static_cast<log::Level>(req.level));
        out.applied_level = req.level;
        out.slot_id = DIAG_IPC_SLOT_NONE;
        return DIAG_OK;
    case 2: {
        const int slot = req.slot_id;
        if (slot < 0 || slot >= static_cast<int>(ipc::kMaxDeviceSlots)) return DIAG_NOT_FOUND;
        std::shared_ptr<ServiceDevice> dev;
        {
            std::lock_guard<std::recursive_mutex> lk(enumerator_.mutex());
            dev = enumerator_.slot(slot).dev;
        }
        if (!dev) return DIAG_NOT_FOUND;
        dev->logger().setLevel(static_cast<log::Level>(req.level));
        out.applied_level = req.level;
        out.slot_id = req.slot_id;
        return DIAG_OK;
    }
    default: return DIAG_INVALID_REQUEST;
    }
}

diag_status ServiceCore::diagReloadNotch(diag_reload_notch_response_t &out)
{
    out = diag_reload_notch_response_t{};
    std::lock_guard<std::mutex> lk(configMtx_);
    dsp::NotchConfig cfg;
#if defined(_WIN32)
    if (!platform::win::protectedServiceDataPath(platform::win::toWide(notchConfigPath_), false, true))
        return DIAG_POLICY_DENIED;
#endif
    std::string err;
    if (!dsp::loadNotchConfigFile(notchConfigPath_, cfg, err)) {
        std::ifstream chk(notchConfigPath_);
        if (chk.good()) {
            log_.log(log::Level::Warning, __func__, "notch config reload failed: %s", err.c_str());
            return DIAG_INVALID_REQUEST;
        }
        cfg = dsp::defaultNotchConfig(); // нет файла — встроенный конфиг (как при старте)
    }
    dsp::setNotchConfig(cfg);
    const dsp::NotchConfigSnapshot snap = dsp::notchConfigSnapshot();
    out.epoch = snap.epoch;
    out.bandwidth_hz = snap.cfg.bandwidthHz;
    out.lines = static_cast<std::uint32_t>(snap.cfg.offsetsHz.size() + snap.cfg.rfHz.size());
    out.enabled = snap.cfg.enabled ? 1u : 0u;
    log_.log(log::Level::Message, __func__, "notch config reloaded: enabled=%u lines=%u bandwidth_hz=%.1f",
             static_cast<unsigned>(out.enabled), static_cast<unsigned>(out.lines), out.bandwidth_hz);
    return DIAG_OK;
}

void ServiceCore::diagClearLogRing(std::uint8_t scope, std::uint16_t slot)
{
    if (!logHub_) return;
    if (scope == 1 && slot != DIAG_IPC_SLOT_NONE)
        logHub_->clearSlot(slot);
    else
        logHub_->clear();
}

diag_status ServiceCore::diagSetLogFilePath(const diag_set_log_path_request_t &req,
                                            diag_set_log_path_response_t &out)
{
    out = diag_set_log_path_response_t{};
    std::string path;
    if ((req.flags & DIAG_LOG_PATH_DEFAULT) != 0) {
#if defined(_WIN32)
        path = platform::windows::kDefaultServiceLogPath;
#else
        path = "/var/log/openrsp/service.log";
#endif
    } else {
        // Диспетчер уже проверяет req.path_len <= DIAG_LOG_PATH_MAX-1; здесь не усекаем,
        // а отвергаем некорректный размер, чтобы не принимать путь с потерянными байтами.
        if (req.path_len == 0 || req.path_len > DIAG_LOG_PATH_MAX - 1) return DIAG_INVALID_REQUEST;
        if (std::memchr(req.path, '\0', req.path_len) != nullptr) return DIAG_INVALID_REQUEST;
        path.assign(req.path, req.path_len);
        while (!path.empty() && (path.back() == '\0' || path.back() == ' ')) path.pop_back();
    }
    if (path.empty() || path.size() > DIAG_LOG_PATH_MAX - 1) return DIAG_INVALID_REQUEST;
    if (!cfg_.logSink) return DIAG_INTERNAL_ERROR;

    std::string err;
    if (!cfg_.logSink->reconfigureFileLog(path, err)) {
        log_.log(log::Level::Warning, __func__, "log file path rejected: %s", err.c_str());
        return DIAG_IO_ERROR;
    }
    copyStr(out.path, sizeof out.path, path);
    out.path_len = static_cast<std::uint32_t>(path.size());
    out.applied = 1;
    log_.log(log::Level::Message, __func__, "service log file set: %s", path.c_str());
    return DIAG_OK;
}

diag_status ServiceCore::diagGetNotchConfig(diag_notch_config_t &out, std::vector<double> &offsets,
                                            std::vector<double> &rf)
{
    out = diag_notch_config_t{};
    const dsp::NotchConfigSnapshot snap = dsp::notchConfigSnapshot();
    out.enabled = snap.cfg.enabled ? 1u : 0u;
    out.bandwidth_hz = snap.cfg.bandwidthHz;
    out.epoch = snap.epoch;
    offsets = snap.cfg.offsetsHz;
    rf = snap.cfg.rfHz;
    if (offsets.size() + rf.size() > DIAG_IPC_MAX_NOTCH_LINES) {
        offsets.clear();
        rf.clear();
        return DIAG_LIMIT_EXCEEDED;
    }
    return DIAG_OK;
}

diag_status ServiceCore::diagApplyConfig(const diag_config_apply_request_t &req, const std::vector<double> &offsets,
                                         const std::vector<double> &rf, diag_config_apply_response_t &out,
                                         std::string &err)
{
    out = diag_config_apply_response_t{};
    constexpr std::uint32_t kKnownFlags = DIAG_CONFIG_FLAG_DRY_RUN | DIAG_CONFIG_FLAG_RESTORE_DEFAULTS;
    if ((req.flags & ~kKnownFlags) != 0) {
        err = "unknown flags";
        return DIAG_INVALID_REQUEST;
    }
    const bool dryRun = (req.flags & DIAG_CONFIG_FLAG_DRY_RUN) != 0;
    const bool restoreDefaults = (req.flags & DIAG_CONFIG_FLAG_RESTORE_DEFAULTS) != 0;
    const bool changeLog = req.log_level != DIAG_CONFIG_LOG_LEVEL_KEEP;
    if (changeLog && req.log_level > 4) {
        err = "bad log_level";
        return DIAG_INVALID_REQUEST;
    }
    if (offsets.size() + rf.size() > DIAG_IPC_MAX_NOTCH_LINES) {
        err = "too many notch lines (max " + std::to_string(DIAG_IPC_MAX_NOTCH_LINES) + ")";
        return DIAG_LIMIT_EXCEEDED;
    }
    dsp::NotchConfig cfg;
    if (restoreDefaults) {
        if (!offsets.empty() || !rf.empty()) {
            err = "restore defaults takes no lines";
            return DIAG_INVALID_REQUEST;
        }
        cfg = dsp::defaultNotchConfig();
    } else {
        cfg.enabled = req.notch_enabled != 0;
        cfg.bandwidthHz = req.notch_bandwidth_hz;
        cfg.offsetsHz = offsets;
        cfg.rfHz = rf;
    }
    std::string verr;
    if (!dsp::validateNotchConfig(cfg, verr)) {
        err = verr;
        log_.log(log::Level::Warning, __func__, "config rejected: %s", verr.c_str());
        return DIAG_INVALID_REQUEST;
    }

    std::lock_guard<std::mutex> lk(configMtx_);
    if (dryRun) {
        const dsp::NotchConfigSnapshot snap = dsp::notchConfigSnapshot();
        out.epoch = snap.epoch;
        out.applied = 0;
        out.notch_enabled = cfg.enabled ? 1u : 0u;
        out.log_level = changeLog ? req.log_level : static_cast<std::uint8_t>(log_.level());
        out.lines = static_cast<std::uint32_t>(cfg.offsetsHz.size() + cfg.rfHz.size());
        out.bandwidth_hz = cfg.bandwidthHz;
        return DIAG_OK;
    }

#if defined(_WIN32)
    if (!platform::win::protectedServiceDataPath(platform::win::toWide(notchConfigPath_), false, true)) {
        err = "notch config must be in protected OpenRSP data directory";
        return DIAG_POLICY_DENIED;
    }
#endif
    std::string werr;
    if (!dsp::saveNotchConfigFile(notchConfigPath_, cfg, werr)) {
        err = werr;
        log_.log(log::Level::Warning, __func__, "notch config write failed: %s", werr.c_str());
        return DIAG_IO_ERROR;
    }
    dsp::setNotchConfig(cfg);
    if (changeLog) log_.setLevel(static_cast<log::Level>(req.log_level));
    const dsp::NotchConfigSnapshot snap = dsp::notchConfigSnapshot();
    out.epoch = snap.epoch;
    out.applied = 1;
    out.notch_enabled = snap.cfg.enabled ? 1u : 0u;
    out.log_level = static_cast<std::uint8_t>(log_.level());
    out.lines = static_cast<std::uint32_t>(snap.cfg.offsetsHz.size() + snap.cfg.rfHz.size());
    out.bandwidth_hz = snap.cfg.bandwidthHz;
    log_.log(log::Level::Message, __func__,
             "config applied: notch enabled=%u lines=%u bandwidth_hz=%.1f epoch=%llu log_level=%u",
             static_cast<unsigned>(out.notch_enabled), static_cast<unsigned>(out.lines), out.bandwidth_hz,
             static_cast<unsigned long long>(out.epoch), static_cast<unsigned>(out.log_level));
    return DIAG_OK;
}

// ------------------------------------------------------------------ lease
std::shared_ptr<ServiceCore::LeaseSession> ServiceCore::findLeaseSession(const diag_slot_request_t &req,
                                                                         diag_status &st)
{
    st = DIAG_OK;
    if (req.slot_id >= ipc::kMaxDeviceSlots) {
        st = DIAG_NOT_FOUND;
        return nullptr;
    }
    std::lock_guard<std::recursive_mutex> lk(enumerator_.mutex());
    DeviceSlot &s = enumerator_.slot(req.slot_id);
    if (s.rec.empty()) {
        st = DIAG_NOT_FOUND;
        return nullptr;
    }
    if (req.generation != 0 && req.generation != gen_[req.slot_id]) {
        st = DIAG_GENERATION_MISMATCH;
        return nullptr;
    }
    auto sess = leases_[req.slot_id];
    if (!sess) {
        // Поток legacy-владельца активен -> StreamActive, иначе чужой владелец -> NotOwner.
        if (s.dev && s.dev->channel().streaming())
            st = DIAG_STREAM_ACTIVE;
        else
            st = DIAG_NOT_OWNER;
        return nullptr;
    }
    return sess;
}

std::shared_ptr<ServiceCore::LeaseSession> ServiceCore::lockLeaseSession(const diag_slot_request_t &req,
                                                                         diag_status &st,
                                                                         std::unique_lock<std::mutex> &lk)
{
    auto sess = findLeaseSession(req, st);
    if (!sess) return nullptr;
    lk = std::unique_lock<std::mutex>(sess->mtx);
    if (sess->closing || !sess->model) {
        st = DIAG_NOT_FOUND;
        return nullptr;
    }
    return sess;
}

void ServiceCore::destroyLeaseSession(int slot, const std::shared_ptr<LeaseSession> &sess)
{
    if (!sess) return;
    {
        std::unique_lock<std::mutex> sl(sess->mtx);
        sess->closing = true;
        if (sess->model) {
            // Автолок прошивки и закрытие диагностического моста перед разрушением модели.
            (void)sess->model->diagFwLock();
            sess->model->releaseHardware();
            sess->model.reset(); // модель держит ctx.usb: разрушаем до закрытия хэндла
        }
    }
    std::lock_guard<std::recursive_mutex> lk(enumerator_.mutex());
    enumerator_.closeDriver(slot);
    DeviceSlot &s = enumerator_.slot(slot);
    if (!s.rec.empty()) {
        s.rec.devAvail = 1;
        s.rec.tuner = 0;
        s.rec.rspDuoMode = 0;
        s.rec.hbDisabled = 0;
        s.rec.missMaster = 0;
        s.rec.missSlave = 0;
        s.rec.masterDisconnected = 0;
    }
    ++gen_[static_cast<std::size_t>(slot)];
    log_.log(log::Level::Message, __func__, "DevIdx%d: diagnostic lease %u released", slot, sess->leaseId);
}

void ServiceCore::dropLease(int slot)
{
    if (slot < 0 || slot >= static_cast<int>(ipc::kMaxDeviceSlots)) return;
    std::shared_ptr<LeaseSession> sess;
    {
        std::lock_guard<std::recursive_mutex> lk(enumerator_.mutex());
        sess = leases_[static_cast<std::size_t>(slot)];
        if (!sess) return;
        leases_[static_cast<std::size_t>(slot)].reset();
    }
    destroyLeaseSession(slot, sess);
    if (diag_) diag_->slotRemoved(static_cast<std::uint16_t>(slot));
}

void ServiceCore::onSlotRemoved(int slot)
{
    destroyDevice(slot);
    dropLease(slot); // уведомляет DiagService, если lease был
}

diag_status ServiceCore::diagLeaseAcquire(const diag_slot_request_t &req, std::uint32_t leaseId)
{
    if (req.slot_id >= ipc::kMaxDeviceSlots) return DIAG_NOT_FOUND;
    const int slot = req.slot_id;
    std::lock_guard<std::recursive_mutex> lk(enumerator_.mutex());
    DeviceSlot &s = enumerator_.slot(slot);
    if (s.rec.empty()) return DIAG_NOT_FOUND;
    if (req.generation != 0 && req.generation != gen_[static_cast<std::size_t>(slot)])
        return DIAG_GENERATION_MISMATCH;
    if (leases_[static_cast<std::size_t>(slot)]) return DIAG_BUSY;
    if (s.dev || s.rec.devAvail != 1) return DIAG_NOT_OWNER;
    if (const int rc = enumerator_.openDriver(slot); rc != 0) {
        log_.log(log::Level::Error, __func__, "DevIdx%d: diagnostic lease USB open failed (hwVer=%u, rc=%d)",
                 slot, static_cast<unsigned>(s.rec.hwVer), rc);
        return DIAG_IO_ERROR;
    }
    auto sess = std::make_shared<LeaseSession>();
    sess->generation = gen_[static_cast<std::size_t>(slot)];
    sess->leaseId = leaseId;
    (void)device::writeDefaultParams(sess->cmdMap, 0, 0.0, false);
    device::DeviceContext ctx;
    ctx.usb = s.handle.get();
    ctx.params = &sess->cmdMap;
    ctx.events = nullptr;
    ctx.log = &log_;
    ctx.lastError = &sess->lastError;
    ctx.tuner = sdrplay_api_Tuner_A;
    ctx.stream = nullptr;
    ctx.sink = nullptr;
    ctx.recordMutex = nullptr;
    ctx.rspDuoMode = 0;
    ctx.rspDuoSampleFreq = 0.0;
    ctx.slaveParams = nullptr;
    ctx.slaveSink = nullptr;
    std::unique_ptr<device::Device> model = device::createDevice(s.rec.hwVer, ctx);
    if (!model) {
        enumerator_.closeDriver(slot);
        return DIAG_FEATURE_UNSUPPORTED;
    }
    if (model->diagPrepare() != 0) {
        model->releaseHardware();
        enumerator_.closeDriver(slot);
        log_.log(log::Level::Error, __func__, "DevIdx%d: diagnostic lease hardware prepare failed", slot);
        return DIAG_IO_ERROR;
    }
    sess->model = std::move(model);
    leases_[static_cast<std::size_t>(slot)] = sess;
    s.rec.devAvail = 0; // пока слот в аренде, legacy SelectDevice считает устройство занятым
    s.rec.tuner = 0;
    log_.log(log::Level::Message, __func__, "DevIdx%d: diagnostic lease %u acquired", slot, leaseId);
    return DIAG_OK;
}

void ServiceCore::diagLeaseRelease(std::uint16_t slotId, std::uint32_t leaseId)
{
    if (slotId >= ipc::kMaxDeviceSlots) return;
    const int slot = slotId;
    std::shared_ptr<LeaseSession> sess;
    {
        std::lock_guard<std::recursive_mutex> lk(enumerator_.mutex());
        sess = leases_[static_cast<std::size_t>(slot)];
        if (!sess || sess->leaseId != leaseId) return;
        leases_[static_cast<std::size_t>(slot)].reset();
    }
    destroyLeaseSession(slot, sess);
}

// ------------------------------------------------------------------ L3
diag_status ServiceCore::diagFwLogGet(const diag_slot_request_t &req, diag_fwdiag_log_t &out)
{
    out = diag_fwdiag_log_t{};
    diag_status st = DIAG_OK;
    std::unique_lock<std::mutex> sl;
    auto sess = lockLeaseSession(req, st, sl);
    if (!sess) return st;
    device::fwdiag::Info info;
    if (!sess->model->diagFwInfo(info)) return DIAG_FEATURE_UNSUPPORTED;
    if ((info.features & device::fwdiag::kFeatLog) == 0) return DIAG_FEATURE_UNSUPPORTED;
    device::fwdiag::Log log;
    if (sess->model->diagFwLog(log) != 0) return DIAG_FIRMWARE_ERROR;
    fillFwLog(log, out);
    return DIAG_OK;
}

diag_status ServiceCore::diagFwLogClear(const diag_slot_request_t &req)
{
    diag_status st = DIAG_OK;
    std::unique_lock<std::mutex> sl;
    auto sess = lockLeaseSession(req, st, sl);
    if (!sess) return st;
    device::fwdiag::Info info;
    if (!sess->model->diagFwInfo(info)) return DIAG_FEATURE_UNSUPPORTED;
    if ((info.features & device::fwdiag::kFeatLog) == 0) return DIAG_FEATURE_UNSUPPORTED;
    if (sess->model->diagFwLogClear() != 0) return DIAG_FIRMWARE_ERROR;
    return DIAG_OK;
}

diag_status ServiceCore::diagFwSelfTest(const diag_fwdiag_selftest_request_t &req,
                                        diag_fwdiag_selftest_response_t &out)
{
    out = diag_fwdiag_selftest_response_t{};
    diag_slot_request_t sreq{};
    sreq.slot_id = req.slot_id;
    sreq.generation = req.generation;
    diag_status st = DIAG_OK;
    std::unique_lock<std::mutex> sl;
    auto sess = lockLeaseSession(sreq, st, sl);
    if (!sess) return st;
    device::fwdiag::Info info;
    if (!sess->model->diagFwInfo(info)) return DIAG_FEATURE_UNSUPPORTED;
    if ((info.features & device::fwdiag::kFeatSelfTest) == 0) return DIAG_FEATURE_UNSUPPORTED;
    std::uint8_t pass = 0, run = 0;
    if (sess->model->diagFwSelfTest(req.mask, pass, run) != 0) return DIAG_FIRMWARE_ERROR;
    out.pass = pass;
    out.run = run;
    return DIAG_OK;
}

diag_status ServiceCore::diagFwUnlock(const diag_slot_request_t &req)
{
    diag_status st = DIAG_OK;
    std::unique_lock<std::mutex> sl;
    auto sess = lockLeaseSession(req, st, sl);
    if (!sess) return st;
    device::fwdiag::Info info;
    if (!sess->model->diagFwInfo(info)) return DIAG_FEATURE_UNSUPPORTED;
    if (sess->model->diagFwUnlock() != 0) return DIAG_FIRMWARE_ERROR;
    return DIAG_OK;
}

diag_status ServiceCore::diagFwLock(const diag_slot_request_t &req)
{
    diag_status st = DIAG_OK;
    std::unique_lock<std::mutex> sl;
    auto sess = lockLeaseSession(req, st, sl);
    if (!sess) return st;
    if (sess->model->diagFwLock() != 0) return DIAG_FIRMWARE_ERROR;
    return DIAG_OK;
}

diag_status ServiceCore::diagWreg(const diag_wreg_request_t &req, diag_wreg_response_t &out)
{
    out = diag_wreg_response_t{};
    diag_slot_request_t sreq{};
    sreq.slot_id = req.slot_id;
    sreq.generation = req.generation;
    diag_status st = DIAG_OK;
    std::unique_lock<std::mutex> sl;
    auto sess = lockLeaseSession(sreq, st, sl);
    if (!sess) return st;
    std::uint32_t oldValue = 0;
    if (sess->model->diagWreg(req.reg, req.sync_flags, req.value, &oldValue) != 0) return DIAG_FIRMWARE_ERROR;
    out.old_value = oldValue;
    return DIAG_OK;
}

diag_status ServiceCore::diagRdreg(const diag_rdreg_request_t &req, diag_rdreg_response_t &out)
{
    out = diag_rdreg_response_t{};
    diag_slot_request_t sreq{};
    sreq.slot_id = req.slot_id;
    sreq.generation = req.generation;
    diag_status st = DIAG_OK;
    std::unique_lock<std::mutex> sl;
    auto sess = lockLeaseSession(sreq, st, sl);
    if (!sess) return st;
    std::uint32_t value = 0;
    if (sess->model->diagRdreg(req.reg, value) != 0) return DIAG_FIRMWARE_ERROR;
    out.value = value;
    return DIAG_OK;
}

diag_status ServiceCore::diagBatchWreg(const diag_batch_wreg_request_t &req, diag_batch_wreg_response_t &out)
{
    out = diag_batch_wreg_response_t{};
    if (req.count == 0 || req.count > DIAG_IPC_MAX_BATCH) return DIAG_INVALID_REQUEST;
    diag_slot_request_t sreq{};
    sreq.slot_id = req.slot_id;
    sreq.generation = req.generation;
    diag_status st = DIAG_OK;
    std::unique_lock<std::mutex> sl;
    auto sess = lockLeaseSession(sreq, st, sl);
    if (!sess) return st;
    device::fwdiag::Info info;
    if (!sess->model->diagFwInfo(info)) return DIAG_FEATURE_UNSUPPORTED;
    if ((info.features & device::fwdiag::kFeatBatch) == 0) return DIAG_FEATURE_UNSUPPORTED;
    std::uint8_t applied = 0, error = 0;
    if (sess->model->diagBatchWreg(req.words, req.count, applied, error) != 0) {
        out.applied = applied;
        out.error = error;
        return DIAG_FIRMWARE_ERROR;
    }
    out.applied = applied;
    out.error = error;
    return DIAG_OK;
}

diag_status ServiceCore::diagSpiTuner(const diag_spi_tuner_request_t &req)
{
    diag_slot_request_t sreq{};
    sreq.slot_id = req.slot_id;
    sreq.generation = req.generation;
    diag_status st = DIAG_OK;
    std::unique_lock<std::mutex> sl;
    auto sess = lockLeaseSession(sreq, st, sl);
    if (!sess) return st;
    if (sess->model->diagSpiTuner(req.word, req.sync_flags) != 0) return DIAG_FIRMWARE_ERROR;
    return DIAG_OK;
}

diag_status ServiceCore::diagEepromRead(const diag_eeprom_read_request_t &req, diag_eeprom_read_response_t &out)
{
    out = diag_eeprom_read_response_t{};
    if (req.len == 0 || req.len > DIAG_IPC_MAX_EEPROM) return DIAG_LIMIT_EXCEEDED;
    diag_slot_request_t sreq{};
    sreq.slot_id = req.slot_id;
    sreq.generation = req.generation;
    diag_status st = DIAG_OK;
    std::unique_lock<std::mutex> sl;
    auto sess = lockLeaseSession(sreq, st, sl);
    if (!sess) return st;
    if (sess->model->diagEepromRead(req.addr, out.data, req.len) != 0) return DIAG_FIRMWARE_ERROR;
    out.len = req.len;
    return DIAG_OK;
}

namespace {
void formatHex(const std::uint8_t *data, std::size_t len, char *out)
{
    static const char kHex[] = "0123456789abcdef";
    for (std::size_t i = 0; i < len; ++i) {
        out[i * 2] = kHex[(data[i] >> 4) & 0x0F];
        out[i * 2 + 1] = kHex[data[i] & 0x0F];
    }
    out[len * 2] = '\0';
}
} // namespace

diag_status ServiceCore::diagEepromWrite(const diag_eeprom_write_request_t &req)
{
    if (req.len == 0 || req.len > DIAG_IPC_MAX_EEPROM) return DIAG_LIMIT_EXCEEDED;
    diag_slot_request_t sreq{};
    sreq.slot_id = req.slot_id;
    sreq.generation = req.generation;
    diag_status st = DIAG_OK;
    std::unique_lock<std::mutex> sl;
    auto sess = lockLeaseSession(sreq, st, sl);
    if (!sess) return st;
    device::fwdiag::Info info;
    if (!sess->model->diagFwInfo(info)) return DIAG_FEATURE_UNSUPPORTED;
    if ((info.features & device::fwdiag::kFeatEepromWrite) == 0) return DIAG_FEATURE_UNSUPPORTED;
    // Предварительный бэкап: чтение старого содержимого и запись в журнал (LogRing/аудит).
    std::uint8_t old[DIAG_IPC_MAX_EEPROM] = {};
    char oldHex[DIAG_IPC_MAX_EEPROM * 2 + 1] = {};
    if (sess->model->diagEepromRead(req.addr, old, req.len) == 0) {
        formatHex(old, req.len, oldHex);
        log_.log(log::Level::Message, __func__, "EEPROM write backup addr=0x%04x len=%u old=%s",
                 static_cast<unsigned>(req.addr), static_cast<unsigned>(req.len), oldHex);
    } else {
        log_.log(log::Level::Warning, __func__, "EEPROM write addr=0x%04x len=%u old=<unreadable>",
                 static_cast<unsigned>(req.addr), static_cast<unsigned>(req.len));
    }
    if (sess->model->diagEepromWrite(req.addr, req.data, req.len) != 0) return DIAG_FIRMWARE_ERROR;
    return DIAG_OK;
}

diag_status ServiceCore::diagRebootToLoader(const diag_reboot_request_t &req)
{
    diag_slot_request_t sreq{};
    sreq.slot_id = req.slot_id;
    sreq.generation = req.generation;
    diag_status st = DIAG_OK;
    std::unique_lock<std::mutex> sl;
    auto sess = lockLeaseSession(sreq, st, sl);
    if (!sess) return st;
    std::uint8_t boot[17] = {};
    if (sess->model->diagEepromRead(0, boot, sizeof boot) == 0) {
        char hex[sizeof boot * 2 + 1] = {};
        formatHex(boot, sizeof boot, hex);
        log_.log(log::Level::Message, __func__, "boot record before reboot: %s", hex);
    }
    if (sess->model->diagRebootToLoader() != 0) return DIAG_FIRMWARE_ERROR;
    return DIAG_OK;
}

// ------------------------------------------------------------------ experimental profile
diag_status ServiceCore::diagGetExperimental(const diag_slot_request_t &req,
                                             diag_experimental_get_response_t &out)
{
    out = diag_experimental_get_response_t{};
    if (req.slot_id >= ipc::kMaxDeviceSlots) return DIAG_NOT_FOUND;
    std::lock_guard<std::recursive_mutex> lk(enumerator_.mutex());
    DeviceSlot &s = enumerator_.slot(req.slot_id);
    if (s.rec.empty()) return DIAG_NOT_FOUND;
    if (req.generation != 0 && req.generation != gen_[req.slot_id]) return DIAG_GENERATION_MISMATCH;
    if (!s.dev) return DIAG_NOT_OWNER;
    DeviceChannel &ch = s.dev->channel();
    std::lock_guard<std::mutex> api(ch.apiMutex());
    std::lock_guard<std::mutex> gr(ch.grMutex());
    const ipc::CmdMap *m = ch.cmdMap();
    if (!m) return DIAG_NOT_FOUND;
    out.config = m->reserved;
    return DIAG_OK;
}

diag_status ServiceCore::diagSetExperimental(const diag_experimental_set_request_t &req)
{
    if (req.slot_id >= ipc::kMaxDeviceSlots) return DIAG_NOT_FOUND;
    if (req.config & ~device::kExpValidMask) return DIAG_INVALID_REQUEST;
    if (((req.config & device::kExpFormatMask) >> device::kExpFormatShift) > 5u) return DIAG_INVALID_REQUEST;
    const std::uint32_t iflp = (req.config & device::kExpIfLpMask) >> device::kExpIfLpShift;
    if (iflp != 0u && iflp != 1u && iflp != 2u && iflp != 4u) return DIAG_INVALID_REQUEST;
    std::lock_guard<std::recursive_mutex> lk(enumerator_.mutex());
    DeviceSlot &s = enumerator_.slot(req.slot_id);
    if (s.rec.empty()) return DIAG_NOT_FOUND;
    if (req.generation != 0 && req.generation != gen_[req.slot_id]) return DIAG_GENERATION_MISMATCH;
    if (!s.dev) return DIAG_NOT_OWNER;
    if (s.rec.hwVer != device::kHwRsp1 && s.rec.hwVer != device::kHwRsp1A)
        return DIAG_FEATURE_UNSUPPORTED;
    DeviceChannel &ch = s.dev->channel();
    std::lock_guard<std::mutex> api(ch.apiMutex());
    std::lock_guard<std::mutex> gr(ch.grMutex());
    if (ch.streaming()) return DIAG_STREAM_ACTIVE;
    ipc::CmdMap *m = ch.cmdMap();
    if (!m) return DIAG_NOT_FOUND;
    m->reserved = req.config;
    log_.log(log::Level::Message, __func__, "DevIdx%u: experimental profile config=0x%08x",
             static_cast<unsigned>(req.slot_id), static_cast<unsigned>(req.config));
    return DIAG_OK;
}

} // namespace service
} // namespace sdrplay