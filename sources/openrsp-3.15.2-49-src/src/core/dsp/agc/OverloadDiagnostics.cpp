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

// Overload diagnostics. See the header for the state contract.
#include "core/dsp/agc/OverloadDiagnostics.h"

#include <sdrplay_api.h>

#include <cmath>

namespace sdrplay {
namespace dsp {
namespace agc {

namespace {
int dbX10(double db)
{
    if (!(db > -199.0)) return kOverloadDbX10Invalid;
    const double v = std::lround(db * 10.0);
    if (v < -2000.0) return -2000;
    if (v > 2000.0) return 2000;
    return static_cast<int>(v);
}
} // namespace

std::uint16_t clipHiForFormat(PacketFormat format)
{
    switch (format) {
    case PacketFormat::Iq14x252:
    case PacketFormat::Real14x504: return 32764;
    case PacketFormat::Iq12x336: return 32752;
    case PacketFormat::Iq10x384: return 32704;
    case PacketFormat::Iq8x504: return 32512;
    }
    return 32764;
}

void OverloadMonitor::reset()
{
    st_ = OverloadStatus{};
    stateBefore_ = OverloadState::Normal;
    clipActive_ = false;
    overActive_ = false;
    highActive_ = false;
    clipStreak_ = 0;
    noClipStreak_ = 0;
    overUp_ = 0;
    overDown_ = 0;
    highUp_ = 0;
    highDown_ = 0;
}

void OverloadMonitor::levelStep(double powDb, double enterDb, double exitDb, unsigned confirm, unsigned release,
                                unsigned &up, unsigned &down, bool &active)
{
    if (powDb > enterDb) {
        if (up < 1000000u) ++up;
        down = 0;
        if (!active && up >= confirm) active = true;
    } else if (powDb < exitDb) {
        if (down < 1000000u) ++down;
        up = 0;
        if (active && down >= release) active = false;
    }
    // Hysteresis band: counters are kept as they are.
}

void OverloadMonitor::update(const std::int16_t *xi, const std::int16_t *xq, std::uint32_t n, bool ionly,
                             const OverloadInput &in)
{
    const std::int32_t clipHi = static_cast<std::int32_t>(clipHiForFormat(in.format));
    std::int32_t peak = 0;
    std::uint64_t clips = 0;
    // At most 2 * UINT32_MAX * 32768^2, so the sum fits even for an IQ block.
    std::uint64_t squares = 0;
    for (std::uint32_t k = 0; k < n; ++k) {
        const std::int32_t v = xi ? static_cast<std::int32_t>(xi[k]) : 0;
        const std::int32_t a = v < 0 ? -v : v;
        squares += static_cast<std::uint64_t>(v * v);
        if (a > peak) peak = a;
        if (v >= clipHi || v <= -32768) ++clips;
        if (!ionly && xq) {
            const std::int32_t w = static_cast<std::int32_t>(xq[k]);
            const std::int32_t b = w < 0 ? -w : w;
            squares += static_cast<std::uint64_t>(w * w);
            if (b > peak) peak = b;
            if (w >= clipHi || w <= -32768) ++clips;
        }
    }

    // Complex power is I^2 + Q^2 per sample, as in PowerEstimation.
    // The +/-0.5 dB bias for the legacy AGC integer conversion does not apply here.
    const bool valid = squares != 0;
    const double powDb = valid ? 10.0 * std::log10(static_cast<double>(squares) /
                                                   (static_cast<double>(n) * 0x1p30))
                               : -200.0;
    const bool clipNow = clips > 0;
    if (clipNow) {
        if (clipStreak_ < 1000000u) ++clipStreak_;
        noClipStreak_ = 0;
        if (!clipActive_ && clipStreak_ >= kClipConfirmBlocks) clipActive_ = true;
    } else {
        clipStreak_ = 0;
        if (noClipStreak_ < 1000000u) ++noClipStreak_;
        if (clipActive_ && noClipStreak_ >= kClipReleaseBlocks) clipActive_ = false;
    }

    if (valid) {
        levelStep(powDb, kOverloadDiagEnterDb, kOverloadDiagExitDb, kOverloadDiagConfirmBlocks,
                  kOverloadDiagReleaseBlocks, overUp_, overDown_, overActive_);
        levelStep(powDb, kHighInputEnterDb, kHighInputExitDb, kOverloadDiagConfirmBlocks,
                  kOverloadDiagReleaseBlocks, highUp_, highDown_, highActive_);
    }

    const bool gainAtLimit = in.gRdB >= MAX_BB_GR;
    const bool lnaAtMax = in.lnaMax > 0 && in.lnaState >= in.lnaMax;
    const bool agcOn = in.agcEnable != 0;

    OverloadState next = OverloadState::Normal;
    if (clipActive_)
        next = OverloadState::AdcClip;
    else if (overActive_ && gainAtLimit && lnaAtMax)
        next = OverloadState::FrontEnd;
    else if (overActive_ || highActive_)
        next = OverloadState::HighInput;

    ++st_.blocks;
    st_.state = next;
    st_.gainGrDb = in.gRdB;
    st_.minGrDb = in.minGr;
    st_.lnaState = static_cast<std::uint8_t>(in.lnaState < 0 ? 0 : in.lnaState);
    st_.lnaMax = static_cast<std::uint8_t>(in.lnaMax < 0 ? 0 : in.lnaMax);
    st_.agcMode = static_cast<std::uint8_t>(in.agcEnable < 0 ? 0 : in.agcEnable);
    st_.rmsDbX10 = valid ? dbX10(powDb) : kOverloadDbX10Invalid;
    st_.peakDbX10 = peak > 0 ? dbX10(20.0 * std::log10(static_cast<double>(peak) / 32768.0))
                             : kOverloadDbX10Invalid;
    if (valid) {
        const int r = st_.rmsDbX10;
        if (st_.maxRmsDbX10 == kOverloadDbX10Invalid || r > st_.maxRmsDbX10) st_.maxRmsDbX10 = r;
    }

    std::uint32_t flags = 0;
    if (agcOn) flags |= kOverloadFlagAgcEnabled;
    if (gainAtLimit) flags |= kOverloadFlagGainAtLimit;
    if (lnaAtMax) flags |= kOverloadFlagLnaAtMax;
    if (clipNow || clipActive_) flags |= kOverloadFlagClipping;
    if (valid) flags |= kOverloadFlagValid;
    st_.flags = flags;

    st_.clipSamples += clips;
    if (clipNow) ++st_.clipBlocks;
    if (next == OverloadState::AdcClip || next == OverloadState::FrontEnd)
        ++st_.overloadBlocks;
    else if (next == OverloadState::HighInput)
        ++st_.highInputBlocks;

    if (next != stateBefore_) {
        stateBefore_ = next;
        ++st_.transitions;
        st_.lastChangeMs = in.nowMs;
    }
}

} // namespace agc
} // namespace dsp
} // namespace sdrplay
