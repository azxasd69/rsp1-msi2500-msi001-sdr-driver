// SPDX-License-Identifier: GPL-3.0-or-later
// Copyright (C) 2026 the OpenRSP authors
//
// Experimental hardware profile for RSP1/RSP1A (stored in ipc::CmdMap::reserved).
// Only applied by the RSP1A protocol on an explicit L3 profile set before Init.
#pragma once

#include <cstdint>

namespace sdrplay {
namespace device {

constexpr std::uint32_t kExpBw14 = 1u << 0;        // 14 MHz: bw=8 MHz + reg13 data bit0
constexpr std::uint32_t kExpFsOver10 = 1u << 1;    // allow fs > 10 MHz within the validated packet-rate limit
// Temporary public limit while the ADC rate remains incorrect after a 15.95 MHz run
// on physical hardware. Keep the high-rate calculation for laboratory investigation.
constexpr double kExpMaxFsHz = 12083904.0;
constexpr std::uint32_t kExpSwapIq = 1u << 2;      // reg7 bit9: swap I/Q
constexpr std::uint32_t kExpBypassDecim = 1u << 3; // reg7 bit3: decimator bypass
constexpr unsigned kExpFormatShift = 4;            // bits 4..6: 0 auto, 1 252, 2 336, 3 384, 4 504 IQ8, 5 real504
constexpr std::uint32_t kExpFormatMask = 7u << kExpFormatShift;
constexpr unsigned kExpIfLpShift = 8;              // bits 8..10: IF_LPMODE (0,1,2,4)
constexpr std::uint32_t kExpIfLpMask = 7u << kExpIfLpShift;
constexpr unsigned kExpVcoLpShift = 11;            // bit 11: VCO_LPMODE
constexpr std::uint32_t kExpVcoLp = 1u << kExpVcoLpShift;
constexpr std::uint32_t kExpValidMask = 0x0F7Fu;   // bit 7 reserved

} // namespace device
} // namespace sdrplay
