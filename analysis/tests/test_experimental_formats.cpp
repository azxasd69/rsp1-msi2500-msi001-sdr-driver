// SPDX-License-Identifier: GPL-3.0-or-later
// These assertions are the test, including in Release builds.
#undef NDEBUG
#include "core/device/rsp1b/Rsp1bCalc.h"
#include "sdrplay_api.h"
#include "core/device/rsp1a/Rsp1aCalc.h"

#include <cassert>
#include <cstdio>
#include <limits>

using namespace sdrplay::device::rsp1b;

int main()
{
    using sdrplay::device::rsp1a::Model;
    using sdrplay::device::rsp1a::standard12Msps;
    static_assert(standard12Msps(Model::Rsp1, 12e6, true, true));
    static_assert(!standard12Msps(Model::Rsp1A, 12e6, true, true));
    static_assert(!standard12Msps(Model::Rsp1, 12e6, false, true));
    static_assert(!standard12Msps(Model::Rsp1, 12e6, true, false));
    static_assert(!standard12Msps(Model::Rsp1, 11999999, true, true));
    static_assert(!standard12Msps(Model::Rsp1, 12000001, true, true));
    BandState band{};
    band.band = 0;
    band.rsp1bSub = 4;
    assert(maxLnaState(band) == 6);
    band.rsp1bSub = 5;
    assert(maxLnaState(band) == 9);
    band.band = 5;
    assert(maxLnaState(band) == 8);

    FsState state{};
    const auto valid = [&](double fs, bool lowIf, bool bulk, unsigned fmt, int spp,
                           unsigned alt, unsigned reg) {
        assert(fsState(fs, lowIf, bulk, state, fmt) == sdrplay_api_Success);
        assert(state.spp == spp && state.alt == alt && state.reg7 == reg);
    };
    const auto invalid = [&](double fs, bool lowIf, bool bulk, unsigned fmt) {
        assert(fsState(fs, lowIf, bulk, state, fmt) == sdrplay_api_OutOfRange);
    };
    valid(2e6, false, false, 1, 252, 2, kPktFmtWord16);
    valid(3e6, false, false, 1, 252, 1, kPktFmtWord16 | kPktFmtBurst3);
    valid(4e6, false, true, 2, 336, 3, kPktFmtPacked12 | kPktFmtBurst3);
    valid(6e6, false, false, 3, 384, 1, kPktFmtPacked10Exp | kPktFmtBurst3);
    valid(12e6, false, true, 0, 504, 3,
          kPktFmtWord16 | kPktFmtSpp504 | kPktFmtIq8 | kPktFmtBurst3);
    valid(12e6, false, false, 4, 504, 1,
          kPktFmtWord16 | kPktFmtSpp504 | kPktFmtIq8 | kPktFmtBurst3);
    valid(12083904, true, false, 5, 504, 1,
          kPktFmtWord16 | kPktFmtSpp504 | kPktFmtBurst3);
    valid(2e6, true, true, 5, 504, 3, kPktFmtWord16 | kPktFmtSpp504);
    valid(15.95e6, false, true, 4, 504, 3,
          kPktFmtWord16 | kPktFmtSpp504 | kPktFmtIq8 | kPktFmtBurst3);
    valid(15.95e6, false, true, 0, 504, 3,
          kPktFmtWord16 | kPktFmtSpp504 | kPktFmtIq8 | kPktFmtBurst3);
    invalid(8e6, false, false, 1);
    invalid(10e6, false, true, 2);
    invalid(2e6, true, true, 4);
    invalid(2e6, false, true, 5);
    invalid(12083905, false, false, 4);
    invalid(15.950001e6, false, true, 4);
    invalid(2e6, false, true, 6);
    invalid(std::numeric_limits<double>::quiet_NaN(), false, true, 0);
    invalid(0, false, true, 0);

    AdcPll pll{};
    assert(adcPll(12e6, 0, 4, 7, 0, pll, true) == sdrplay_api_Success);
    assert(adcPll(12083904, 0, 4, 7, 0, pll, true) == sdrplay_api_Success);
    assert(adcPll(15950000, 0, 4, 7, 0, pll, true) == sdrplay_api_OutOfRange);
    assert(adcPll(15950000, 0, 4, 7, 0, pll, false) == sdrplay_api_OutOfRange);
    std::puts("ALL OK: experimental packet formats and rate bounds");
}
