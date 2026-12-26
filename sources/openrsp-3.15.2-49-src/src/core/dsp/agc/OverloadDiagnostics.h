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

// Receiver overload diagnostics (pure, portable).
//
// Diagnostics layer beside OverloadDetector (PowerEstimation.h): it classifies the block as
// Normal / HighInput / AdcClip / FrontEnd from the block RMS, the peak and the number of
// samples in the top code bin of the unpacked format, plus the current gain settings.
// It does not change the sdrplay_api_PowerOverloadChange events (those stay in OverloadDetector).
//
// Thresholds (dBFS) and hysteresis:
//   high input:  > -20 dBFS for 6 blocks, released below -24 dBFS for 25 blocks
//   overload:    > -14 dBFS for 6 blocks, released below -16 dBFS for 25 blocks
//   clipping:    at least one sample at the format's top code -> 2 blocks, released after
//                25 clean blocks
// State priority: AdcClip > FrontEnd (overload level, IF and LNA at limits) >
// HighInput (high level, gain still has range) > Normal.
// A block whose power is not valid (all zero samples) does not move the level state and
// leaves the kOverloadValid flag clear.
#pragma once

#include <cstdint>

#include "core/dsp/Packet.h"

namespace sdrplay {
namespace dsp {
namespace agc {

constexpr double kHighInputEnterDb = -20.0;
constexpr double kHighInputExitDb = -24.0;
constexpr double kOverloadDiagEnterDb = -14.0;
constexpr double kOverloadDiagExitDb = -16.0;
constexpr unsigned kOverloadDiagConfirmBlocks = 6;
constexpr unsigned kOverloadDiagReleaseBlocks = 25;
constexpr unsigned kClipConfirmBlocks = 2;
constexpr unsigned kClipReleaseBlocks = 25;
constexpr int kOverloadDbX10Invalid = -2000;

// Mirrors diag_overload_stats_t.state (include/diag_ipc_v2.h).
enum class OverloadState : std::uint8_t {
    Normal = 0,
    HighInput = 1,
    AdcClip = 2,
    FrontEnd = 3,
};

// Mirrors diag_overload_stats_t.flags (include/diag_ipc_v2.h).
constexpr std::uint32_t kOverloadFlagAgcEnabled = 1u << 0;
constexpr std::uint32_t kOverloadFlagGainAtLimit = 1u << 1;
constexpr std::uint32_t kOverloadFlagLnaAtMax = 1u << 2;
constexpr std::uint32_t kOverloadFlagClipping = 1u << 3;
constexpr std::uint32_t kOverloadFlagValid = 1u << 4;

// Positive full-scale code of the unpacked int16 sample for one packet format:
//   Iq14x252 / Real14x504: 8191 << 2 = 32764
//   Iq12x336:               2047 << 4 = 32752
//   Iq10x384:                511 << 6 = 32704 (top code with shift 0)
//   Iq8x504:                 127 << 8 = 32512
// The negative full-scale code is -32768 in every format.
std::uint16_t clipHiForFormat(PacketFormat format);

struct OverloadInput {
    PacketFormat format = PacketFormat::Iq14x252;
    int gRdB = 0;                          // IF gain reduction in use
    int minGr = 0;                         // tuner minGr
    int lnaState = 0;
    int lnaMax = 9;                        // highest LNAstate of the model (RSP1: 3)
    int agcEnable = 0;                     // ctrlParams.agc.enable (0 = off)
    std::uint64_t nowMs = 0;               // monotonic time for lastChangeMs
};

struct OverloadStatus {
    OverloadState state = OverloadState::Normal;
    std::uint32_t flags = 0;
    int rmsDbX10 = kOverloadDbX10Invalid;
    int peakDbX10 = kOverloadDbX10Invalid;
    int gainGrDb = 0;
    int minGrDb = 0;
    std::uint8_t lnaState = 0;
    std::uint8_t lnaMax = 9;
    std::uint8_t agcMode = 0;
    int maxRmsDbX10 = kOverloadDbX10Invalid;
    std::uint32_t transitions = 0;
    std::uint64_t clipSamples = 0;
    std::uint64_t clipBlocks = 0;
    std::uint64_t overloadBlocks = 0;
    std::uint64_t highInputBlocks = 0;
    std::uint64_t blocks = 0;
    std::uint64_t lastChangeMs = 0;
};

class OverloadMonitor {
public:
    // Channel init: state, streaks and counters cleared.
    void reset();

    // One processed block. xi (and xq when !ionly) hold n unpacked samples.
    void update(const std::int16_t *xi, const std::int16_t *xq, std::uint32_t n, bool ionly,
                const OverloadInput &in);

    const OverloadStatus &status() const { return st_; }

private:
    void levelStep(double powDb, double enterDb, double exitDb, unsigned confirm, unsigned release,
                   unsigned &up, unsigned &down, bool &active);

    OverloadStatus st_;
    OverloadState stateBefore_ = OverloadState::Normal;
    bool clipActive_ = false;
    bool overActive_ = false;
    bool highActive_ = false;
    unsigned clipStreak_ = 0;
    unsigned noClipStreak_ = 0;
    unsigned overUp_ = 0;
    unsigned overDown_ = 0;
    unsigned highUp_ = 0;
    unsigned highDown_ = 0;
};

} // namespace agc
} // namespace dsp
} // namespace sdrplay
