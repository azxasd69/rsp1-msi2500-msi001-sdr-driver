// SPDX-License-Identifier: GPL-3.0-or-later
// Copyright (C) 2026 the OpenRSP authors
//
// This file is part of OpenRSP.
//
// OpenRSP is free software: you can redistribute it and/or modify it under the terms of the
// GNU General Public License as published by the Free Software Foundation, either version 3 of
// the License, or (at your option) any later version.
//
// OpenRSP is distributed in the hope that it will be useful, but WITHOUT ANY WARRANTY; without
// even the implied warranty of MERCHANTABILITY or FITNESS FOR A PARTICULAR PURPOSE. See the
// GNU General Public License for more details.
//
// You should have received a copy of the GNU General Public License along with OpenRSP. If
// not, see <https://www.gnu.org/licenses/>.

// Per-device streaming / firmware diagnostics counters (canonical source for the Diag/Control
// IPC v2 DeviceStats section). Plain POD, no OS types.
#pragma once

#include <cstdint>

namespace sdrplay {
namespace device {
namespace common {

struct DeviceStats {
    std::uint64_t blocks = 0, published = 0, dropped = 0, readErrors = 0, discarded = 0;
    std::uint64_t agcWrites = 0;
    std::uint64_t headerOnly = 0;   // RSPduo Dual/Master iterations that only confirmed toggles
    std::uint64_t hdrBlocks = 0;    // RSPdx: blocks processed while the DSP is in the HDR path
    std::uint64_t hdrDspResets = 0; // RSPdx: HDR down-converter resets (HdrDspTracker)
    std::uint64_t gapBlocks = 0, headerGaps = 0, lastGap = 0;
    std::uint64_t gapSamples = 0, maxGapSamples = 0;
    bool fwDiagValid = false;
    std::uint16_t fwFeatures = 0, fwBcdDevice = 0;
    std::uint8_t fwVariant = 0;
    std::uint64_t fwPolls = 0, fwPollErrors = 0;
    std::uint8_t fwLastError = 0, fwSpiTimeout = 0, fwEp0Stall = 0, fwUnknownReq = 0;
    std::uint8_t fwEepromErr = 0, fwFlags = 0, fwEp1Txcsr = 0, fwEp1Underrun = 0;
    std::uint8_t fwReset = 0, fwSuspend = 0, fwResume = 0;

    // Overload diagnostics (dsp::agc::OverloadMonitor snapshot; Diag IPC section OVERLOAD).
    std::uint8_t overloadState = 0;
    std::uint8_t overloadLnaState = 0;
    std::uint8_t overloadLnaMax = 0;
    std::uint8_t overloadAgcMode = 0;
    std::uint32_t overloadFlags = 0;
    std::int32_t overloadRmsDbX10 = -2000;
    std::int32_t overloadPeakDbX10 = -2000;
    std::int32_t overloadGainGrDb = 0;
    std::int32_t overloadMinGrDb = 0;
    std::int32_t overloadMaxRmsDbX10 = -2000;
    std::uint32_t overloadTransitions = 0;
    std::uint64_t overloadClipSamples = 0;
    std::uint64_t overloadClipBlocks = 0;
    std::uint64_t overloadBlocks = 0;
    std::uint64_t overloadHighInputBlocks = 0;
    std::uint64_t overloadBlocksSeen = 0;
    std::uint64_t overloadLastChangeMs = 0;
};

} // namespace common
} // namespace device
} // namespace sdrplay
