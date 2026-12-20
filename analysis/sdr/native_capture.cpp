// native_capture.cpp - native IQ capture via SDRplay API 3.15 (OpenRSP).
// Build (x64, MinGW):
//   g++ -O2 -std=c++20 -I sources\openrsp-3.15.2-49-src\include analysis\sdr\native_capture.cpp -o analysis\sdr\bin\native_capture.exe
// Run:
//   native_capture.exe --freq 288150000 --rate 1536000 --samples 2097152 --out out.iq16
//   [--warmup 2.0] [--gr 55] [--lna 0] [--dll "C:\Program Files\SDRplay\API\x64\sdrplay_api.dll"]

#define NOMINMAX
#define WIN32_LEAN_AND_MEAN
#include <windows.h>

#include "sdrplay_api.h"

#include <algorithm>
#include <atomic>
#include <chrono>
#include <cmath>
#include <cstdint>
#include <cstdio>
#include <cstdlib>
#include <cstring>
#include <mutex>
#include <string>
#include <vector>

namespace {

struct Api {
    HMODULE mod = nullptr;
    sdrplay_api_Open_t Open = nullptr;
    sdrplay_api_Close_t Close = nullptr;
    sdrplay_api_ApiVersion_t ApiVersion = nullptr;
    sdrplay_api_GetDevices_t GetDevices = nullptr;
    sdrplay_api_SelectDevice_t SelectDevice = nullptr;
    sdrplay_api_ReleaseDevice_t ReleaseDevice = nullptr;
    sdrplay_api_GetErrorString_t GetErrorString = nullptr;
    sdrplay_api_GetDeviceParams_t GetDeviceParams = nullptr;
    sdrplay_api_Init_t Init = nullptr;
    sdrplay_api_Uninit_t Uninit = nullptr;
};

template <class T>
T sym(HMODULE m, const char* name)
{
    return reinterpret_cast<T>(reinterpret_cast<void*>(GetProcAddress(m, name)));
}

bool loadApi(Api& a, const std::string& path, std::string& err)
{
    int n = MultiByteToWideChar(CP_UTF8, 0, path.c_str(), -1, nullptr, 0);
    std::wstring w(n > 0 ? n - 1 : 0, L'\0');
    if (n > 0) MultiByteToWideChar(CP_UTF8, 0, path.c_str(), -1, w.data(), n);
    a.mod = LoadLibraryW(w.c_str());
    if (!a.mod) {
        char b[256];
        snprintf(b, sizeof(b), "LoadLibrary failed: %lu", GetLastError());
        err = b;
        return false;
    }
    a.Open = sym<sdrplay_api_Open_t>(a.mod, "sdrplay_api_Open");
    a.Close = sym<sdrplay_api_Close_t>(a.mod, "sdrplay_api_Close");
    a.ApiVersion = sym<sdrplay_api_ApiVersion_t>(a.mod, "sdrplay_api_ApiVersion");
    a.GetDevices = sym<sdrplay_api_GetDevices_t>(a.mod, "sdrplay_api_GetDevices");
    a.SelectDevice = sym<sdrplay_api_SelectDevice_t>(a.mod, "sdrplay_api_SelectDevice");
    a.ReleaseDevice = sym<sdrplay_api_ReleaseDevice_t>(a.mod, "sdrplay_api_ReleaseDevice");
    a.GetErrorString = sym<sdrplay_api_GetErrorString_t>(a.mod, "sdrplay_api_GetErrorString");
    a.GetDeviceParams = sym<sdrplay_api_GetDeviceParams_t>(a.mod, "sdrplay_api_GetDeviceParams");
    a.Init = sym<sdrplay_api_Init_t>(a.mod, "sdrplay_api_Init");
    a.Uninit = sym<sdrplay_api_Uninit_t>(a.mod, "sdrplay_api_Uninit");
    if (!a.Open || !a.Close || !a.ApiVersion || !a.GetDevices || !a.SelectDevice || !a.ReleaseDevice ||
        !a.GetErrorString || !a.GetDeviceParams || !a.Init || !a.Uninit) {
        err = "missing export in sdrplay_api.dll";
        return false;
    }
    return true;
}

struct Ctx {
    std::mutex m;
    std::vector<int16_t> iq;
    std::atomic<bool> capturing{false};
    std::atomic<uint64_t> callbacks{0};
    std::atomic<uint64_t> resets{0};
    std::atomic<uint64_t> targetSamples{0};
};

void streamCb(short* xi, short* xq, sdrplay_api_StreamCbParamsT* p, unsigned int n, unsigned int reset, void* c)
{
    (void)p;
    Ctx* ctx = static_cast<Ctx*>(c);
    ctx->callbacks.fetch_add(1, std::memory_order_relaxed);
    if (reset) ctx->resets.fetch_add(1, std::memory_order_relaxed);
    if (!ctx->capturing.load(std::memory_order_relaxed)) return;
    std::lock_guard<std::mutex> lk(ctx->m);
    const uint64_t have = ctx->iq.size() / 2;
    const uint64_t target = ctx->targetSamples.load(std::memory_order_relaxed);
    if (have >= target) return;
    const uint64_t take = std::min<uint64_t>(n, target - have);
    const std::size_t base = ctx->iq.size();
    ctx->iq.resize(base + static_cast<std::size_t>(take) * 2);
    for (uint64_t i = 0; i < take; ++i) {
        ctx->iq[base + 2 * i] = static_cast<int16_t>(xi[i]);
        ctx->iq[base + 2 * i + 1] = static_cast<int16_t>(xq[i]);
    }
}

void eventCb(sdrplay_api_EventT id, sdrplay_api_TunerSelectT tuner, sdrplay_api_EventParamsT* params, void* c)
{
    (void)id; (void)tuner; (void)params; (void)c;
}

} // namespace

int main(int argc, char** argv)
{
    double freq = 0.0, rate = 1536000.0, warmup = 2.0;
    uint64_t samples = 2097152;
    int gr = 55, lna = 0;
    int dcEnable = 1, iqEnable = 1, ifType = 0;
    std::string outPath, dllPath = "C:\\Program Files\\SDRplay\\API\\x64\\sdrplay_api.dll";
    for (int i = 1; i + 1 < argc; i += 2) {
        const char* k = argv[i];
        const char* v = argv[i + 1];
        if (!strcmp(k, "--freq")) freq = atof(v);
        else if (!strcmp(k, "--rate")) rate = atof(v);
        else if (!strcmp(k, "--samples")) samples = static_cast<uint64_t>(atoll(v));
        else if (!strcmp(k, "--warmup")) warmup = atof(v);
        else if (!strcmp(k, "--gr")) gr = atoi(v);
        else if (!strcmp(k, "--lna")) lna = atoi(v);
        else if (!strcmp(k, "--dc-enable")) dcEnable = atoi(v) != 0 ? 1 : 0;
        else if (!strcmp(k, "--iq-enable")) iqEnable = atoi(v) != 0 ? 1 : 0;
        else if (!strcmp(k, "--if-type")) ifType = atoi(v);
        else if (!strcmp(k, "--out")) outPath = v;
        else if (!strcmp(k, "--dll")) dllPath = v;
    }
    if (freq <= 0.0 || rate <= 0.0 || samples == 0 || outPath.empty()) {
        fprintf(stderr, "usage: native_capture --freq Hz --rate Hz --samples N --out file [--gr 55 --lna 0 --dc-enable 1 --iq-enable 1 --warmup 2 --dll path]\n");
        return 2;
    }

    int decimation = 1;
    if (rate < 2000000.0) {
        while (rate * decimation < 2000000.0 && decimation < 8) decimation <<= 1;
    }
    const double devFs = rate * decimation;
    if (devFs < 2000000.0 || devFs > 10000000.0) {
        fprintf(stderr, "unsupported rate %.0f (device fs %.0f)\n", rate, devFs);
        return 2;
    }

    Api api;
    std::string err;
    if (!loadApi(api, dllPath, err)) { fprintf(stderr, "load: %s\n", err.c_str()); return 1; }
    if (api.Open() != sdrplay_api_Success) { fprintf(stderr, "Open failed\n"); return 1; }
    sdrplay_api_DeviceT devs[4]{};
    unsigned ndev = 0;
    sdrplay_api_ErrT e = api.GetDevices(devs, &ndev, 4);
    if (e != sdrplay_api_Success || ndev == 0) {
        fprintf(stderr, "no device (GetDevices)\n");
        api.Close();
        return 1;
    }
    sdrplay_api_DeviceT dev = devs[0];
    e = api.SelectDevice(&dev);
    if (e != sdrplay_api_Success) { fprintf(stderr, "SelectDevice failed %d\n", (int)e); api.Close(); return 1; }
    sdrplay_api_DeviceParamsT* dp = nullptr;
    e = api.GetDeviceParams(dev.dev, &dp);
    if (e != sdrplay_api_Success || !dp) { api.ReleaseDevice(&dev); api.Close(); fprintf(stderr, "GetDeviceParams failed\n"); return 1; }

    auto* dpv = dp->devParams;
    auto* rx = dp->rxChannelA;
    dpv->fsFreq.fsHz = devFs;
    dpv->mode = sdrplay_api_BULK;
    rx->tunerParams.rfFreq.rfHz = freq;
    sdrplay_api_Bw_MHzT bwType = sdrplay_api_BW_1_536;
    if (rate >= 8000000.0) bwType = sdrplay_api_BW_8_000;
    else if (rate >= 7000000.0) bwType = sdrplay_api_BW_7_000;
    else if (rate >= 6000000.0) bwType = sdrplay_api_BW_6_000;
    else if (rate >= 5000000.0) bwType = sdrplay_api_BW_5_000;
    rx->tunerParams.bwType = bwType;
    rx->tunerParams.ifType = static_cast<sdrplay_api_If_kHzT>(ifType);
    rx->tunerParams.loMode = sdrplay_api_LO_Auto;
    rx->tunerParams.gain.gRdB = static_cast<unsigned>(gr);
    rx->tunerParams.gain.LNAstate = static_cast<unsigned char>(lna);
    rx->tunerParams.gain.minGr = sdrplay_api_NORMAL_MIN_GR;
    rx->ctrlParams.agc.enable = sdrplay_api_AGC_DISABLE;
    rx->ctrlParams.dcOffset.DCenable = dcEnable;
    rx->ctrlParams.dcOffset.IQenable = iqEnable;
    rx->ctrlParams.decimation.enable = decimation != 1 ? 1 : 0;
    rx->ctrlParams.decimation.decimationFactor = static_cast<unsigned char>(decimation);
    rx->ctrlParams.decimation.wideBandSignal = 1;
    rx->ctrlParams.adsbMode = sdrplay_api_ADSB_DECIMATION;

    Ctx ctx;
    ctx.targetSamples.store(samples);
    ctx.iq.reserve(static_cast<std::size_t>(samples) * 2);
    sdrplay_api_CallbackFnsT cbs{};
    cbs.StreamACbFn = &streamCb;
    cbs.EventCbFn = &eventCb;
    e = api.Init(dev.dev, &cbs, &ctx);
    if (e != sdrplay_api_Success) {
        fprintf(stderr, "Init failed %d\n", (int)e);
        api.ReleaseDevice(&dev);
        api.Close();
        return 1;
    }

    if (warmup > 0.0) Sleep(static_cast<DWORD>(warmup * 1000.0));
    ctx.capturing.store(true, std::memory_order_release);
    auto t0 = std::chrono::steady_clock::now();
    for (;;) {
        {
            std::lock_guard<std::mutex> lk(ctx.m);
            if (ctx.iq.size() / 2 >= samples) break;
        }
        if (std::chrono::duration<double>(std::chrono::steady_clock::now() - t0).count() > 60.0) {
            fprintf(stderr, "capture timeout (callbacks=%llu resets=%llu)\n",
                    (unsigned long long)ctx.callbacks.load(), (unsigned long long)ctx.resets.load());
            break;
        }
        Sleep(10);
    }
    ctx.capturing.store(false, std::memory_order_release);
    api.Uninit(dev.dev);
    api.ReleaseDevice(&dev);
    api.Close();

    uint64_t got = 0;
    int maxAbs = 0;
    {
        std::lock_guard<std::mutex> lk(ctx.m);
        got = ctx.iq.size() / 2;
        for (int16_t v : ctx.iq) maxAbs = std::max(maxAbs, std::abs(static_cast<int>(v)));
    }
    if (got < samples) {
        fprintf(stderr, "captured %llu < %llu samples\n", (unsigned long long)got, (unsigned long long)samples);
        return 1;
    }
    FILE* f = fopen(outPath.c_str(), "wb");
    if (!f) { fprintf(stderr, "cannot open %s\n", outPath.c_str()); return 1; }
    const size_t wr = fwrite(ctx.iq.data(), sizeof(int16_t) * 2, static_cast<size_t>(samples), f);
    fclose(f);
    if (wr != static_cast<size_t>(samples)) { fprintf(stderr, "short write\n"); return 1; }

    printf("{\"freq_hz\":%.0f,\"rate_hz\":%.0f,\"device_fs_hz\":%.0f,\"decimation\":%d,"
           "\"gr_db\":%d,\"lna\":%d,\"dc_enable\":%d,\"iq_enable\":%d,"
           "\"samples\":%llu,\"max_abs\":%d,\"resets\":%llu,"
           "\"callbacks\":%llu}\n",
           freq, rate, devFs, decimation, gr, lna, dcEnable, iqEnable,
           (unsigned long long)samples, maxAbs,
           (unsigned long long)ctx.resets.load(), (unsigned long long)ctx.callbacks.load());
    return 0;
}
