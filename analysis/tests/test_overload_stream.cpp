// SPDX-License-Identifier: GPL-3.0-or-later
// End-to-end block ordering test. No radio, service or USB access.
#include "core/dsp/StreamProcessor.h"
#include "core/dsp/agc/OverloadDiagnostics.h"

#include <array>
#include <cstdio>

namespace {
using namespace sdrplay::dsp;
struct Probe final : StreamHooks {
    agc::OverloadMonitor monitor;
    unsigned estimates = 0;
    bool corrected = false;
    void rawBlock(const BlockView &v) override
    {
        agc::OverloadInput in;
        in.format = v.format;
        monitor.update(v.xi, v.xq, v.n, v.ionly, in);
    }
    void powerEstimate(StreamProcessor &, const BlockView &v) override
    {
        ++estimates;
        if (v.xi[0] != 32764) corrected = true;
    }
    void agc(StreamProcessor &p, const BlockView &) override { p.params().agcEnable = 0; }
};
} // namespace

int main()
{
    using namespace sdrplay::dsp;
    StreamProcessor p;
    p.params().agcEnable = 1;
    p.params().dcEnable = true;
    p.params().iqEnable = false;
    p.initChannel(2.0);
    p.setConfirmedFsHz(2000000.);
    p.setSamplesPerPacket(252);
    p.setPacketsPerBlock(1);
    std::array<std::uint8_t, kPacketBytes> pkt{};
    for (unsigned j = kPacketHeaderBytes; j < kPacketBytes; j += 4) {
        pkt[j] = 0xff;
        pkt[j + 1] = 0x1f;
    }
    std::array<std::int16_t, kMaxBlockSamples> i{}, q{};
    const BlockBuffers buffers{i.data(), q.data(), i.size(), q.size()};
    BlockInfo info{};
    Probe probe;
    for (int k = 0; k < 2; ++k) {
        MemoryPacketSource packets(pkt.data(), 1);
        p.setAgcWaitGain(k == 0);
        p.processBlock(packets, buffers, info, &probe);
        if (probe.monitor.status().blocks != static_cast<unsigned>(k + 1)) return 1;
        if (k == 0 && probe.estimates != 0) return 2;
    }
    const auto &s = probe.monitor.status();
    if (probe.estimates != 2 || !probe.corrected) return 3;
    if (s.clipSamples != 504 || s.clipBlocks != 2 || s.state != agc::OverloadState::AdcClip) return 4;
    MemoryPacketSource empty(pkt.data(), 0);
    p.processBlock(empty, buffers, info, &probe);
    if (probe.monitor.status().blocks != 2) return 5;
    std::puts("ALL OK: raw ADC before DC, AGC wait, double estimate, unread packet");
    return 0;
}
