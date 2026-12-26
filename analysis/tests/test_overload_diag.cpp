// SPDX-License-Identifier: GPL-3.0-or-later
// Copyright (C) 2026 the OpenRSP authors
//
// Autonomous test of the overload diagnostics (dsp::agc::OverloadMonitor).
// Build from the repository root (MinGW-w64 GCC, C++20):
//   g++ -std=c++20 -O2 -Wall -Wextra -Wpedantic -static
//       -I sources/openrsp-3.15.2-49-src/src -I sources/openrsp-3.15.2-49-src/include
//       analysis/tests/test_overload_diag.cpp
//       sources/openrsp-3.15.2-49-src/src/core/dsp/agc/OverloadDiagnostics.cpp
//       -o build/tests/doc-audit/test_overload_diag.exe
#include "core/dsp/agc/OverloadDiagnostics.h"

#include <cmath>
#include <cstdio>
#include <cstring>
#include <vector>

using namespace sdrplay::dsp;
using namespace sdrplay::dsp::agc;

namespace {

int failures = 0;

void check(bool ok, const char *what)
{
    if (!ok) {
        ++failures;
        std::printf("FAIL: %s\n", what);
    } else {
        std::printf("ok:   %s\n", what);
    }
}

struct Fixture {
    OverloadMonitor om;
    std::vector<std::int16_t> xi, xq;

    Fixture() : xi(64, 0), xq(64, 0) {}

    OverloadStatus run(double powDb, int blocks, int gRdB, int minGr, int lnaState, int lnaMax, int agcEnable,
                       PacketFormat fmt = PacketFormat::Iq14x252, std::int16_t sample = 0, bool ionly = false)
    {
        // Exercise the real dBFS conversion instead of injecting a synthetic power estimate.
        if (sample == 0 && powDb > -199.0)
            sample = static_cast<std::int16_t>(std::lround(32768.0 * std::pow(10.0, powDb / 20.0)));
        std::fill(xi.begin(), xi.end(), sample);
        std::fill(xq.begin(), xq.end(), 0);
        OverloadInput in;
        in.format = fmt;
        in.gRdB = gRdB;
        in.minGr = minGr;
        in.lnaState = lnaState;
        in.lnaMax = lnaMax;
        in.agcEnable = agcEnable;
        in.nowMs = 1000;
        for (int i = 0; i < blocks; ++i) {
            in.nowMs = static_cast<std::uint64_t>(1000 + i);
            om.update(xi.data(), xq.data(), static_cast<std::uint32_t>(xi.size()), ionly, in);
        }
        return om.status();
    }
};

void testClipThresholds()
{
    check(clipHiForFormat(PacketFormat::Iq14x252) == 32764, "clip threshold 14-bit IQ");
    check(clipHiForFormat(PacketFormat::Real14x504) == 32764, "clip threshold 14-bit real");
    check(clipHiForFormat(PacketFormat::Iq12x336) == 32752, "clip threshold 12-bit");
    check(clipHiForFormat(PacketFormat::Iq10x384) == 32704, "clip threshold 10-bit");
    check(clipHiForFormat(PacketFormat::Iq8x504) == 32512, "clip threshold 8-bit");
}

void testNormalAndHighInput()
{
    Fixture f;
    OverloadStatus s = f.run(-40.0, 10, 30, 0, 0, 3, 2);
    check(s.state == OverloadState::Normal, "normal level -> Normal");
    check((s.flags & kOverloadFlagValid) != 0, "valid flag set");
    check((s.flags & kOverloadFlagAgcEnabled) != 0, "AGC enabled flag");
    check(s.rmsDbX10 == -400 && s.peakDbX10 == -400, "rms/peak x10");
    check(s.blocks == 10 && s.transitions == 0, "blocks counted, no transitions");

    // High level while AGC still has gain-reduction range: HighInput after 6 blocks.
    s = f.run(-10.0, 5, 30, 0, 0, 3, 2);
    check(s.state == OverloadState::Normal, "high input needs 6 blocks (5 -> Normal)");
    s = f.run(-10.0, 1, 30, 0, 0, 3, 2);
    check(s.state == OverloadState::HighInput, "high input on 6th block -> HighInput");
    check(s.highInputBlocks == 1 && s.overloadBlocks == 0, "high input block counters");
    check(s.transitions == 1 && s.lastChangeMs == 1000, "state change counted");

    // Hysteresis: -18 dBFS is in the band between exit (-24) and enter (-20): stays HighInput.
    s = f.run(-18.0, 5, 30, 0, 0, 3, 2);
    check(s.state == OverloadState::HighInput, "hysteresis band keeps HighInput");

    // Release below -24 dBFS for 25 blocks.
    s = f.run(-40.0, 24, 30, 0, 0, 3, 2);
    check(s.state == OverloadState::HighInput, "release needs 25 blocks (24 -> HighInput)");
    s = f.run(-40.0, 1, 30, 0, 0, 3, 2);
    check(s.state == OverloadState::Normal, "released after 25 blocks -> Normal");
}

void testFrontEndOverload()
{
    Fixture f;
    // Level -10 dBFS, gRdB at 59 dB (no more attenuation): FrontEnd after 6 blocks.
    OverloadStatus s = f.run(-10.0, 6, 59, 0, 3, 3, 0);
    check(s.state == OverloadState::FrontEnd, "gain at 59 dB + high level -> FrontEnd");
    check((s.flags & kOverloadFlagGainAtLimit) != 0, "gain-at-limit flag");
    check((s.flags & kOverloadFlagLnaAtMax) != 0, "LNA-at-max flag");
    check(s.gainGrDb == 59 && s.minGrDb == 0 && s.lnaState == 3 && s.lnaMax == 3, "gain fields copied");
    check(s.overloadBlocks == 1, "FrontEnd counted as overload block");

    // AGC disabled, gRdB 30: HighInput (still has gain-reduction range), not overload.
    Fixture f2;
    s = f2.run(-10.0, 6, 30, 0, 0, 3, 0);
    check(s.state == OverloadState::HighInput, "AGC off with range -> HighInput");
    check((s.flags & kOverloadFlagAgcEnabled) == 0, "AGC disabled flag clear");
    check(s.overloadBlocks == 0, "HighInput is not an overload block");

    // LNA at max but gRdB not at limit: still range in IF gain -> HighInput.
    Fixture f3;
    s = f3.run(-10.0, 6, 30, 0, 3, 3, 2);
    check(s.state == OverloadState::HighInput, "LNA at max only -> HighInput");
    check((s.flags & kOverloadFlagLnaAtMax) != 0, "LNA-at-max flag without gain limit");
}

void testMargins()
{
    Fixture f;
    auto s = f.run(-18.0, 6, 59, 20, 0, 3, 0);
    check(s.state == OverloadState::HighInput, "IF limit alone at -18 is not a front-end overload");
    s = f.run(-18.0, 6, 59, 20, 3, 3, 0);
    check(s.state == OverloadState::HighInput, "both limits still require the overload threshold");
    s = f.run(-13.8, 6, 59, 20, 0, 3, 1);
    check(s.state == OverloadState::HighInput, "remaining LNA range prevents front-end warning");
    s = f.run(-13.8, 1, 59, 20, 3, 3, 1);
    check(s.state == OverloadState::FrontEnd, "both limits with confirmed overload");
    s = f.run(-13.8, 1, 58, 20, 3, 3, 1);
    check(s.state == OverloadState::HighInput, "gain range restored");
    Fixture below;
    s = below.run(-20.2, 6, 30, 20, 0, 3, 1);
    check(s.state == OverloadState::Normal, "just below -20 dBFS");
    s = below.run(-19.8, 6, 30, 20, 0, 3, 1);
    check(s.state == OverloadState::HighInput, "just above -20 dBFS");
    Fixture half;
    s = half.run(-6.02, 1, 30, 20, 0, 3, 0, PacketFormat::Iq14x252, 16384, true);
    check(s.rmsDbX10 == -60 && s.peakDbX10 == -60, "half scale RMS equals peak, no AGC rounding bias");
    std::int16_t i = -32768, q = -32768;
    OverloadMonitor iq;
    iq.update(&i, &q, 1, false, {});
    check(iq.status().rmsDbX10 == 30 && iq.status().clipSamples == 2, "IQ sum handles both negative rails");
}

void testAdcClip()
{
    Fixture f;
    // A 14-bit top-code sample: |x| = 32764 (raw 8191 << 2).
    OverloadStatus s = f.run(-30.0, 1, 30, 0, 0, 3, 2, PacketFormat::Iq14x252, 32764);
    check(s.state == OverloadState::Normal, "clip needs 2 blocks (1 clean of state yet)");
    check(s.clipSamples > 0 && s.clipBlocks == 1, "clip samples/blocks counted on first block");
    check((s.flags & kOverloadFlagClipping) != 0, "clipping flag on first clip block");

    s = f.run(-30.0, 1, 30, 0, 0, 3, 2, PacketFormat::Iq14x252, 32764);
    check(s.state == OverloadState::AdcClip, "clip on 2nd block -> AdcClip");
    check(s.overloadBlocks == 1, "AdcClip counted as overload block");

    // Clip wins over FrontEnd even at gain limit.
    s = f.run(-10.0, 3, 59, 0, 3, 3, 0, PacketFormat::Iq14x252, 32764);
    check(s.state == OverloadState::AdcClip, "AdcClip has priority over FrontEnd");

    // Negative full-scale is -32768 for every format.
    Fixture f2;
    s = f2.run(-30.0, 2, 30, 0, 0, 3, 2, PacketFormat::Iq8x504, -32768);
    check(s.state == OverloadState::AdcClip, "negative full-scale clip detected");

    // Below the 8-bit threshold: 32000 is not a clip in 8-bit format (max code 32512).
    Fixture f3;
    s = f3.run(-30.0, 3, 30, 0, 0, 3, 2, PacketFormat::Iq8x504, 32000);
    check(s.state == OverloadState::Normal, "32000 is not clip in 8-bit format");
    check(s.clipSamples == 0, "no clip samples counted below threshold");

    // Release after 25 clean blocks.
    s = f.run(-40.0, 24, 30, 0, 0, 3, 2);
    check(s.state == OverloadState::AdcClip, "clip stays during 24 clean blocks");
    s = f.run(-40.0, 1, 30, 0, 0, 3, 2);
    check(s.state == OverloadState::Normal, "clip released after 25 clean blocks");
}

void testPeakAndIOnly()
{
    Fixture f;
    // peak 16384 -> 20*log10(0.5) = -6.02 dB -> -60 x10
    OverloadStatus s = f.run(-20.0, 1, 30, 0, 0, 3, 2, PacketFormat::Iq14x252, 16384);
    check(s.peakDbX10 >= -61 && s.peakDbX10 <= -60, "peak 16384 -> about -6.0 dBFS");

    // ionly ignores xq for both peak and clipping.
    std::vector<std::int16_t> xi(16, 0), xq(16, 32767);
    OverloadMonitor m;
    OverloadInput in;
    in.format = PacketFormat::Real14x504;
    in.agcEnable = 0;
    in.nowMs = 5;
    m.update(xi.data(), xq.data(), 16, true, in);
    check(m.status().clipSamples == 0, "ionly ignores xq clipping");
    check(m.status().peakDbX10 == kOverloadDbX10Invalid, "ionly ignores xq peak");
}

void testInvalidPowerAndReset()
{
    Fixture f;
    OverloadStatus s = f.run(-10.0, 6, 30, 0, 0, 3, 2);
    check(s.state == OverloadState::HighInput, "fixture high input");
    s = f.run(-200.0, 10, 30, 0, 0, 3, 2);
    check((s.flags & kOverloadFlagValid) == 0, "invalid power clears Valid flag");
    check(s.state == OverloadState::HighInput, "invalid power does not move the level state");

    f.om.reset();
    s = f.om.status();
    check(s.state == OverloadState::Normal && s.blocks == 0 && s.transitions == 0 && s.clipSamples == 0,
          "reset clears state and counters");
    check(s.rmsDbX10 == kOverloadDbX10Invalid && s.peakDbX10 == kOverloadDbX10Invalid, "reset clears level");
}

} // namespace

int main()
{
    testClipThresholds();
    testNormalAndHighInput();
    testFrontEndOverload();
    testMargins();
    testAdcClip();
    testPeakAndIOnly();
    testInvalidPowerAndReset();
    if (failures == 0) {
        std::printf("ALL OK\n");
        return 0;
    }
    std::printf("FAILED: %d\n", failures);
    return 1;
}
