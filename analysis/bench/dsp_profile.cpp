// dsp_profile.cpp - StreamProcessor DSP stage profiler and packet unpacking
// scaling across 1–4 threads. Links to libsdrplay_core.a.
// Build (x64, MinGW):
//   g++ -O3 -std=c++20 -I sources\openrsp-3.15.2-49-src\src -I sources\openrsp-3.15.2-49-src\include ^
//       analysis\bench\dsp_profile.cpp -o analysis\bench\dsp_profile.exe ^
//       -L build\windows\x64 -lsdrplay_core -lsdrplay_platform

#include "core/dsp/StreamProcessor.h"
#include "core/dsp/StageTimes.h"
#include "core/dsp/Kernels.h"
#include "core/dsp/Packet.h"
#include "core/dsp/DcIq.h"
#include "core/dsp/DspCommon.h"
#include "core/device/rsp1b/Rsp1bCalc.h"

#include <sdrplay_api.h>

#include <chrono>
#include <cstdio>
#include <cstdlib>
#include <cstring>
#include <memory>
#include <string>
#include <thread>
#include <vector>

using namespace sdrplay;

static double nowNs()
{
    return static_cast<double>(std::chrono::duration_cast<std::chrono::nanoseconds>(
                                   std::chrono::steady_clock::now().time_since_epoch())
                                   .count());
}

static int autoBwKHz(double fs)
{
    static const int vals[] = {200, 300, 600, 1536, 5000, 6000, 7000, 8000};
    int best = 200;
    for (int v : vals)
        if (v <= fs / 1000.0) best = v;
    return best;
}

struct Setup {
    double fsHz = 2000000.0;
    int spp = 252;
    bool ok = false;
};

static Setup makeSetup(double fsHz)
{
    Setup s;
    s.fsHz = fsHz;
    device::rsp1b::FsState st{};
    if (device::rsp1b::fsState(fsHz, false, false, st) != sdrplay_api_Success) return s;
    s.spp = st.spp;
    s.ok = true;
    return s;
}

static std::vector<std::uint8_t> makePackets(std::size_t npk, int spp)
{
    std::vector<std::uint8_t> buf(npk * dsp::kPacketBytes, 0);
    std::uint32_t s = 0;
    for (std::size_t i = 0; i < npk; ++i) {
        std::uint8_t *p = buf.data() + i * dsp::kPacketBytes;
        std::memcpy(p, &s, 4);
        std::uint16_t w = 0;
        std::memcpy(p + 4, &w, 2);
        s += static_cast<std::uint32_t>(spp);
        for (std::size_t k = dsp::kPacketHeaderBytes; k < dsp::kPacketBytes; ++k) p[k] = static_cast<std::uint8_t>((i * 131 + k * 17) & 0xFF);
    }
    return buf;
}

static int runStages(double fsHz, std::uint32_t blocks, bool fastdc, bool parunpack, std::uint32_t blockPkts, bool printJson)
{
    Setup st = makeSetup(fsHz);
    if (!st.ok) {
        printf("{\"fs_hz\":%.0f,\"error\":\"fsState failed\"}\n", fsHz);
        return 1;
    }
    dsp::setFastDc(fastdc);
    dsp::setParallelUnpack(parunpack);

    const std::uint32_t N = blockPkts ? blockPkts : 4; // zero IF, no decimation: 4 packets per block
    auto pkts = makePackets(N, st.spp);
    const int bw = autoBwKHz(fsHz);

    dsp::StreamProcessor proc;
    proc.params().bwType = bw;
    proc.params().ifType = 0;
    proc.params().dcEnable = true;
    proc.params().iqEnable = true;
    proc.params().agcEnable = 0;
    proc.params().decEnable = false;
    proc.params().decFactor = 1;
    proc.params().lnaState = 0;
    proc.setSamplesPerPacket(static_cast<std::uint32_t>(st.spp));
    proc.setConfirmedFsHz(fsHz);
    proc.initChannel(fsHz / 1e6);
    if (blockPkts) proc.setPacketsPerBlock(N);
    proc.dcOffsetIqControl();
    proc.requestReset();

    std::vector<std::int16_t> xi(dsp::kMaxBlockSamples), xq(dsp::kMaxBlockSamples);
    const dsp::BlockBuffers bufs{xi.data(), xq.data(), xi.size(), xq.size()};
    dsp::BlockInfo info;

    // warmup
    for (int i = 0; i < 500; ++i) {
        dsp::MemoryPacketSource src(pkts.data(), N);
        proc.processBlock(src, bufs, info, nullptr);
    }

    dsp::stages::Snapshot s0 = dsp::stages::read(); // arms next kArmBlocks
    const double t0 = nowNs();
    for (std::uint32_t i = 0; i < blocks; ++i) {
        dsp::MemoryPacketSource src(pkts.data(), N);
        proc.processBlock(src, bufs, info, nullptr);
    }
    const double wallNs = nowNs() - t0;
    dsp::stages::Snapshot s1 = dsp::stages::read();

    double perBlock[dsp::stages::kCount];
    double sum = 0.0;
    for (unsigned i = 0; i < dsp::stages::kCount; ++i) {
        const std::uint64_t d = s1.ns[i] - s0.ns[i];
        perBlock[i] = static_cast<double>(d) / static_cast<double>(blocks);
        sum += perBlock[i];
    }
    const double totalPerBlock = wallNs / blocks;
    const double samplesPerBlock = static_cast<double>(N) * st.spp;
    if (printJson) {
        printf("{\"fs_hz\":%.0f,\"spp\":%d,\"bw_khz\":%d,\"blocks\":%u,\"blockpkts\":%u,\"fastdc\":%d,\"parunpack\":%d,", fsHz,
               st.spp, bw, blocks, N, fastdc ? 1 : 0, parunpack ? 1 : 0);
        printf("\"wall_ns_per_block\":%.1f,\"stage_sum_ns_per_block\":%.1f,\"ns_per_sample\":%.3f,", totalPerBlock, sum,
               totalPerBlock / samplesPerBlock);
        printf("\"stages_ns_per_block\":{");
        for (unsigned i = 0; i < dsp::stages::kCount; ++i) {
            printf("%s\"%s\":%.1f", i ? "," : "", dsp::stages::key(static_cast<dsp::stages::Stage>(i)), perBlock[i]);
        }
        printf("},\"stages_pct\":{");
        for (unsigned i = 0; i < dsp::stages::kCount; ++i) {
            printf("%s\"%s\":%.1f", i ? "," : "", dsp::stages::key(static_cast<dsp::stages::Stage>(i)),
                   sum > 0 ? perBlock[i] / sum * 100.0 : 0.0);
        }
        printf("}}\n");
    }
    return 0;
}

static int runUnpackScale(double fsHz, std::uint32_t totalPackets, int maxThreads)
{
    Setup st = makeSetup(fsHz);
    if (!st.ok) return 1;
    dsp::PacketFormat fmt{};
    if (!dsp::formatForSpp(st.spp, true, fmt)) {
        printf("formatForSpp failed\n");
        return 1;
    }
    auto pkts = makePackets(totalPackets, st.spp);
    const dsp::Kernels &kern = dsp::kernels();
    const auto unpackFn = kern.unpack[static_cast<int>(fmt)];
    std::vector<std::int16_t> xi(dsp::kMaxBlockSamples), xq(dsp::kMaxBlockSamples);

    double best1 = 1e30;
    for (int rep = 0; rep < 3; ++rep) {
        const double t0 = nowNs();
        for (std::uint32_t i = 0; i < totalPackets; ++i)
            unpackFn(pkts.data() + std::size_t(i) * dsp::kPacketBytes, xi.data(), xq.data());
        const double dt = nowNs() - t0;
        if (dt < best1) best1 = dt;
    }
    printf("{\"fs_hz\":%.0f,\"spp\":%d,\"kernel\":\"%s\",\"packets\":%u,\"threads\":[{\"n\":1,\"ns_per_packet\":%.1f,\"speedup\":1.0}",
           fsHz, st.spp, kern.name, totalPackets, best1 / totalPackets);
    for (int nt = 2; nt <= maxThreads; ++nt) {
        double best = 1e30;
        for (int rep = 0; rep < 3; ++rep) {
            std::vector<std::thread> th;
            const double t0 = nowNs();
            for (int t = 0; t < nt; ++t) {
                th.emplace_back([&, t]() {
                    const std::uint32_t begin = static_cast<std::uint32_t>((std::uint64_t(totalPackets) * t) / nt);
                    const std::uint32_t end = static_cast<std::uint32_t>((std::uint64_t(totalPackets) * (t + 1)) / nt);
                    std::vector<std::int16_t> xip(dsp::kMaxBlockSamples), xqp(dsp::kMaxBlockSamples);
                    for (std::uint32_t i = begin; i < end; ++i)
                        unpackFn(pkts.data() + std::size_t(i) * dsp::kPacketBytes, xip.data(), xqp.data());
                });
            }
            for (auto &x : th) x.join();
            const double dt = nowNs() - t0;
            if (dt < best) best = dt;
        }
        printf(",{\"n\":%d,\"ns_per_packet\":%.1f,\"speedup\":%.2f}", nt, best / totalPackets, best1 / best);
    }
    printf("]}\n");
    return 0;
}

static int runCheck(double fsHz, int blocks)
{
    Setup st = makeSetup(fsHz);
    if (!st.ok) return 1;
    const std::uint32_t N = 4;
    auto pkts = makePackets(N, st.spp);
    const int bw = autoBwKHz(fsHz);
    auto make = [&]() {
        auto p = std::make_unique<dsp::StreamProcessor>();
        p->params().bwType = bw;
        p->params().ifType = 0;
        p->params().dcEnable = true;
        p->params().iqEnable = true;
        p->params().agcEnable = 0;
        p->params().decEnable = false;
        p->params().decFactor = 1;
        p->params().lnaState = 0;
        p->setSamplesPerPacket(static_cast<std::uint32_t>(st.spp));
        p->setConfirmedFsHz(fsHz);
        p->initChannel(fsHz / 1e6);
        p->dcOffsetIqControl();
        p->requestReset();
        return p;
    };
    auto pa = make();
    auto pb = make();
    std::vector<std::int16_t> xa(dsp::kMaxBlockSamples), xb(dsp::kMaxBlockSamples);
    std::vector<std::int16_t> ya(dsp::kMaxBlockSamples), yb(dsp::kMaxBlockSamples);
    const dsp::BlockBuffers bufa{xa.data(), ya.data(), xa.size(), ya.size()};
    const dsp::BlockBuffers bufb{xb.data(), yb.data(), xb.size(), yb.size()};
    dsp::BlockInfo ia{}, ib{};
    int mismatch = 0;
    for (int i = 0; i < blocks; ++i) {
        dsp::MemoryPacketSource sa(pkts.data(), N);
        dsp::MemoryPacketSource sb(pkts.data(), N);
        dsp::setParallelUnpack(false);
        pa->processBlock(sa, bufa, ia, nullptr);
        dsp::setParallelUnpack(true);
        pb->processBlock(sb, bufb, ib, nullptr);
        if (ia.numSamples != ib.numSamples || ia.reset != ib.reset ||
            std::memcmp(xa.data(), xb.data(), ia.numSamples * sizeof(std::int16_t)) != 0 ||
            std::memcmp(ya.data(), yb.data(), ia.numSamples * sizeof(std::int16_t)) != 0) {
            ++mismatch;
        }
    }
    dsp::setParallelUnpack(false);
    printf("{\"fs_hz\":%.0f,\"blocks\":%d,\"mismatches\":%d,\"bit_exact\":%s}\n", fsHz, blocks, mismatch,
           mismatch == 0 ? "true" : "false");
    return mismatch == 0 ? 0 : 1;
}

int main(int argc, char** argv)
{
    std::string mode = "stages";
    double fs = 10000000.0;
    std::uint32_t blocks = 40000;
    bool fastdc = false;
    bool parunpack = false;
    int maxThreads = 4;
    std::uint32_t blockPkts = 0;
    for (int i = 1; i + 1 < argc; i += 2) {
        if (!std::strcmp(argv[i], "--mode")) mode = argv[i + 1];
        else if (!std::strcmp(argv[i], "--fs")) fs = std::atof(argv[i + 1]);
        else if (!std::strcmp(argv[i], "--blocks")) blocks = static_cast<std::uint32_t>(std::atoi(argv[i + 1]));
        else if (!std::strcmp(argv[i], "--blockpkts")) blockPkts = static_cast<std::uint32_t>(std::atoi(argv[i + 1]));
        else if (!std::strcmp(argv[i], "--fastdc")) fastdc = std::atoi(argv[i + 1]) != 0;
        else if (!std::strcmp(argv[i], "--parunpack")) parunpack = std::atoi(argv[i + 1]) != 0;
        else if (!std::strcmp(argv[i], "--threads")) maxThreads = std::atoi(argv[i + 1]);
    }
    if (mode == "unpack") return runUnpackScale(fs, 200000, maxThreads);
    if (mode == "check") return runCheck(fs, 2000);
    return runStages(fs, blocks, fastdc, parunpack, blockPkts, true);
}
