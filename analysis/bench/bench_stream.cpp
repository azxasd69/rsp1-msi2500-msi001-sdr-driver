// bench_stream.cpp - SDRplay API 3.15 (OpenRSP) baseline benchmark.
// Streams at a selected fsHz, tracks service/client CPU, packet losses from
// firstSampleNum gaps and per-second stability.
// Build (x64, MinGW):
//   g++ -O2 -std=c++20 -I sources\openrsp-3.15.2-49-src\include bench_stream.cpp -o bench_stream.exe
// Run:
//   bench_stream.exe --fs 2000000 --seconds 30 --dll "C:\Program Files\SDRplay\API\x64\sdrplay_api.dll"
//   [--out summary.jsonl] [--events events.jsonl] [--series series.jsonl] [--label name]
// Writes one JSON line to stdout and the optional --out file.
// --events — run events and errors (append JSONL): reset, gap, overlap,
//   api_event (GainChange/PowerOverloadChange/DeviceRemoved/DeviceFailure), api_error,
//   run_end; each record uses relative time t (s) from the start of measurement.
// --series — one-second intervals (append JSONL): t, rate_hz, lost, gaps, resets,
//   svc_cpu_pct, cli_cpu_pct.

#define NOMINMAX
#define WIN32_LEAN_AND_MEAN
#include <windows.h>
#include <tlhelp32.h>

#include "sdrplay_api.h"

#include <algorithm>
#include <atomic>
#include <chrono>
#include <cmath>
#include <cstdint>
#include <cstdio>
#include <cstdlib>
#include <cstring>
#include <fstream>
#include <mutex>
#include <string>
#include <thread>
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
    sdrplay_api_DebugEnable_t DebugEnable = nullptr;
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
    a.DebugEnable = sym<sdrplay_api_DebugEnable_t>(a.mod, "sdrplay_api_DebugEnable"); // optional
    if (!a.Open || !a.Close || !a.ApiVersion || !a.GetDevices || !a.SelectDevice || !a.ReleaseDevice ||
        !a.GetErrorString || !a.GetDeviceParams || !a.Init || !a.Uninit) {
        err = "missing export in sdrplay_api.dll";
        return false;
    }
    return true;
}

struct Stats {
    std::atomic<uint64_t> blocks{0};
    std::atomic<uint64_t> samples{0};
    std::atomic<int64_t> lostSamples{0};
    std::atomic<uint64_t> gapEvents{0};
    std::atomic<uint64_t> overlapEvents{0};
    std::atomic<uint32_t> maxGap{0};
    std::atomic<uint32_t> firstSample{0};
    std::atomic<uint32_t> lastSample{0};
    std::atomic<uint32_t> maxSamplesPerBlock{0};
    std::atomic<uint64_t> resets{0};
    std::atomic<uint64_t> overloadEvents{0};
    std::atomic<uint64_t> gainChanges{0};
    std::atomic<uint64_t> deviceRemoved{0};
    std::atomic<uint64_t> deviceFailures{0};

    void reset()
    {
        blocks = 0;
        samples = 0;
        lostSamples = 0;
        gapEvents = 0;
        overlapEvents = 0;
        maxGap = 0;
        firstSample = 0;
        lastSample = 0;
        maxSamplesPerBlock = 0;
        resets = 0;
        overloadEvents = 0;
        gainChanges = 0;
        deviceRemoved = 0;
        deviceFailures = 0;
    }
};

struct Ctx {
    Stats s;
    bool have = false;
    uint32_t expect = 0;
    double fsHz = 0; // for the event journal
    std::atomic<int64_t> t0ns{0}; // measurement origin (steady_clock); 0 until the window starts
    std::atomic<bool> stop{false};
    std::mutex evMtx;
    std::vector<std::string> events;

    // Relative time (s) since the measurement window start.
    double nowT() const
    {
        const int64_t t0 = t0ns.load(std::memory_order_relaxed);
        if (!t0) return -1.0;
        const int64_t ns = std::chrono::steady_clock::now().time_since_epoch().count();
        return static_cast<double>(ns - t0) * 1e-9;
    }
    // Appends one JSONL event: {"t":<s>,"type":"<type>",<fields>}.
    void addEvent(const char* type, const char* fields)
    {
        const double t = nowT();
        if (t < 0.0) return; // warmup: not yet in the measured window
        char head[128];
        snprintf(head, sizeof(head), "{\"t\":%.3f,\"fs_hz\":%.0f,\"type\":\"%s\"", t, fsHz, type);
        std::string line = head;
        if (fields && *fields) {
            line += ',';
            line += fields;
        }
        line += '}';
        std::lock_guard<std::mutex> lk(evMtx);
        events.push_back(std::move(line));
    }
};

void streamCb(short* xi, short* xq, sdrplay_api_StreamCbParamsT* p, unsigned int n, unsigned int reset, void* c)
{
    (void)xi;
    (void)xq;
    Ctx* ctx = static_cast<Ctx*>(c);
    const uint32_t fs = p ? p->firstSampleNum : 0;
    const bool had = ctx->have;
    const uint32_t prevExpect = ctx->expect;
    if (reset) ctx->s.resets++;
    if (!had || reset) {
        ctx->have = true;
        ctx->s.firstSample.store(fs);
        ctx->expect = fs + n;
        if (reset) {
            char f[192];
            if (had) {
                snprintf(f, sizeof(f), "\"fs\":%u,\"n\":%u,\"prev_expect\":%u,\"jump\":%d", fs, n, prevExpect,
                         static_cast<int32_t>(fs - prevExpect));
            } else {
                snprintf(f, sizeof(f), "\"fs\":%u,\"n\":%u,\"first\":1", fs, n);
            }
            ctx->addEvent("reset", f);
        }
    } else {
        const int32_t d = static_cast<int32_t>(fs - prevExpect);
        if (d > 0) {
            ctx->s.lostSamples += d;
            ctx->s.gapEvents++;
            uint32_t ad = static_cast<uint32_t>(d);
            uint32_t cur = ctx->s.maxGap.load();
            while (ad > cur && !ctx->s.maxGap.compare_exchange_weak(cur, ad)) {}
            char f[192];
            snprintf(f, sizeof(f), "\"d\":%d,\"fs\":%u,\"n\":%u,\"expect\":%u", d, fs, n, prevExpect);
            ctx->addEvent("gap", f);
        } else if (d < 0) {
            ctx->s.overlapEvents++;
            char f[192];
            snprintf(f, sizeof(f), "\"d\":%d,\"fs\":%u,\"n\":%u,\"expect\":%u", d, fs, n, prevExpect);
            ctx->addEvent("overlap", f);
        }
        ctx->expect = fs + n;
    }
    ctx->s.lastSample.store(fs);
    ctx->s.blocks++;
    ctx->s.samples += n;
    uint32_t cur = ctx->s.maxSamplesPerBlock.load();
    while (n > cur && !ctx->s.maxSamplesPerBlock.compare_exchange_weak(cur, n)) {}
}

void eventCb(sdrplay_api_EventT id, sdrplay_api_TunerSelectT tuner, sdrplay_api_EventParamsT* params, void* c)
{
    (void)tuner;
    Ctx* ctx = static_cast<Ctx*>(c);
    char f[192];
    switch (id) {
    case sdrplay_api_GainChange: {
        ctx->s.gainChanges++;
        const unsigned g = params ? params->gainParams.gRdB : 0;
        const unsigned lg = params ? params->gainParams.lnaGRdB : 0;
        const double cg = params ? params->gainParams.currGain : 0.0;
        snprintf(f, sizeof(f), "\"event\":\"GainChange\",\"gr_db\":%u,\"lna_gr_db\":%u,\"curr_gain\":%.2f", g, lg, cg);
        ctx->addEvent("api_event", f);
        break;
    }
    case sdrplay_api_PowerOverloadChange: {
        ctx->s.overloadEvents++;
        const int typ = params ? static_cast<int>(params->powerOverloadParams.powerOverloadChangeType) : -1;
        snprintf(f, sizeof(f), "\"event\":\"PowerOverloadChange\",\"overload_type\":%d", typ);
        ctx->addEvent("api_event", f);
        break;
    }
    case sdrplay_api_DeviceRemoved:
        ctx->s.deviceRemoved++;
        ctx->addEvent("api_event", "\"event\":\"DeviceRemoved\"");
        ctx->stop.store(true);
        break;
    case sdrplay_api_RspDuoModeChange:
        snprintf(f, sizeof(f), "\"event\":\"RspDuoModeChange\",\"mode_change_type\":%d",
                 params ? static_cast<int>(params->rspDuoModeParams.modeChangeType) : -1);
        ctx->addEvent("api_event", f);
        break;
    case sdrplay_api_DeviceFailure:
        ctx->s.deviceFailures++;
        ctx->addEvent("api_event", "\"event\":\"DeviceFailure\"");
        ctx->stop.store(true);
        break;
    default: break;
    }
}

double fileTimeSec(const FILETIME& f)
{
    return static_cast<double>((static_cast<uint64_t>(f.dwHighDateTime) << 32) | f.dwLowDateTime) * 1e-7;
}

bool getCpu(HANDLE h, double& sec)
{
    FILETIME c, e, k, u;
    if (!h || !GetProcessTimes(h, &c, &e, &k, &u)) return false;
    sec = fileTimeSec(k) + fileTimeSec(u);
    return true;
}

bool getThreadCpu(HANDLE h, double& sec)
{
    FILETIME c, e, k, u;
    if (!h || !GetThreadTimes(h, &c, &e, &k, &u)) return false;
    sec = fileTimeSec(k) + fileTimeSec(u);
    return true;
}

DWORD findPid(const wchar_t* exeName)
{
    HANDLE snap = CreateToolhelp32Snapshot(TH32CS_SNAPPROCESS, 0);
    if (snap == INVALID_HANDLE_VALUE) return 0;
    PROCESSENTRY32W pe{};
    pe.dwSize = sizeof(pe);
    DWORD pid = 0;
    if (Process32FirstW(snap, &pe)) {
        do {
            if (_wcsicmp(pe.szExeFile, exeName) == 0) {
                pid = pe.th32ProcessID;
                break;
            }
        } while (Process32NextW(snap, &pe));
    }
    CloseHandle(snap);
    return pid;
}

struct ThreadCpu {
    DWORD tid;
    double sec;
};

std::vector<ThreadCpu> snapshotThreads(DWORD pid)
{
    std::vector<ThreadCpu> out;
    HANDLE snap = CreateToolhelp32Snapshot(TH32CS_SNAPTHREAD, 0);
    if (snap == INVALID_HANDLE_VALUE) return out;
    THREADENTRY32 te{};
    te.dwSize = sizeof(te);
    if (Thread32First(snap, &te)) {
        do {
            if (te.th32OwnerProcessID != pid) continue;
            HANDLE h = OpenThread(THREAD_QUERY_LIMITED_INFORMATION, FALSE, te.th32ThreadID);
            if (!h) h = OpenThread(THREAD_QUERY_INFORMATION, FALSE, te.th32ThreadID);
            if (!h) continue;
            double c = 0.0;
            if (getThreadCpu(h, c)) out.push_back({te.th32ThreadID, c});
            CloseHandle(h);
        } while (Thread32Next(snap, &te));
    }
    CloseHandle(snap);
    return out;
}

std::string jsonEsc(const std::string& s)
{
    std::string o;
    for (char ch : s) {
        switch (ch) {
        case '"': o += "\\\""; break;
        case '\\': o += "\\\\"; break;
        case '\n': o += "\\n"; break;
        case '\r': o += "\\r"; break;
        case '\t': o += "\\t"; break;
        default:
            if (static_cast<unsigned char>(ch) < 0x20) {
                char b[8];
                snprintf(b, sizeof(b), "\\u%04x", static_cast<unsigned>(static_cast<unsigned char>(ch)));
                o += b;
            } else {
                o += ch;
            }
        }
    }
    return o;
}

int autoBwKHz(double fs)
{
    static const int vals[] = {200, 300, 600, 1536, 5000, 6000, 7000, 8000};
    int best = 200;
    for (int v : vals) {
        if (v <= fs / 1000.0) best = v;
    }
    return best;
}

void writeLine(const std::string& line, const std::string& outPath)
{
    printf("%s\n", line.c_str());
    fflush(stdout);
    if (!outPath.empty()) {
        std::ofstream f(outPath, std::ios::app);
        if (f) f << line << "\n";
    }
}

} // namespace

int main(int argc, char** argv)
{
    double fs = 2000000.0;
    double seconds = 30.0;
    double warmup = 1.0;
    double rf = 100000000.0;
    int bwKHz = 0;
    int ifKHz = 0;
    int agc = 0;
    int gr = 50;
    int lna = 0;
    std::string mode = "iso";
    std::string dll = "sdrplay_api.dll";
    std::string outPath;
    std::string eventsPath;
    std::string seriesPath;
    std::string label = "run";
    int dbgLvl = 0; // --debug N: sdrplay_api_DebugEnable(dev, N); 1 = verbose (device log + transport stats)

    for (int i = 1; i + 1 < argc; i += 2) {
        const char* k = argv[i];
        const char* v = argv[i + 1];
        if (!strcmp(k, "--fs")) fs = atof(v);
        else if (!strcmp(k, "--seconds")) seconds = atof(v);
        else if (!strcmp(k, "--warmup")) warmup = atof(v);
        else if (!strcmp(k, "--rf")) rf = atof(v);
        else if (!strcmp(k, "--bw")) bwKHz = atoi(v);
        else if (!strcmp(k, "--if")) ifKHz = atoi(v);
        else if (!strcmp(k, "--agc")) agc = atoi(v);
        else if (!strcmp(k, "--gr")) gr = atoi(v);
        else if (!strcmp(k, "--lna")) lna = atoi(v);
        else if (!strcmp(k, "--mode")) mode = v;
        else if (!strcmp(k, "--dll")) dll = v;
        else if (!strcmp(k, "--out")) outPath = v;
        else if (!strcmp(k, "--events")) eventsPath = v;
        else if (!strcmp(k, "--series")) seriesPath = v;
        else if (!strcmp(k, "--label")) label = v;
        else if (!strcmp(k, "--debug")) dbgLvl = atoi(v);
    }
    if (bwKHz <= 0) bwKHz = autoBwKHz(fs);

    auto errorOut = [&](const std::string& msg) {
        char b[1024];
        snprintf(b, sizeof(b),
                 "{\"label\":\"%s\",\"fs_hz\":%.0f,\"seconds\":%.1f,\"error\":\"%s\"}",
                 jsonEsc(label).c_str(), fs, seconds, jsonEsc(msg).c_str());
        writeLine(b, outPath);
        return 1;
    };

    Api api;
    std::string lerr;
    if (!loadApi(api, dll, lerr)) return errorOut(lerr);

    if (api.Open() != sdrplay_api_Success) {
        int e = static_cast<int>(api.Open());
        return errorOut(std::string("sdrplay_api_Open: ") + (api.GetErrorString ? api.GetErrorString(static_cast<sdrplay_api_ErrT>(e)) : "?"));
    }
    float ver = 0.0f;
    api.ApiVersion(&ver);

    sdrplay_api_DeviceT devs[4]{};
    unsigned int ndev = 0;
    sdrplay_api_ErrT e = api.GetDevices(devs, &ndev, 4);
    if (e != sdrplay_api_Success || ndev == 0) {
        api.Close();
        return errorOut("no device (GetDevices)");
    }
    sdrplay_api_DeviceT dev = devs[0];
    e = api.SelectDevice(&dev);
    if (e != sdrplay_api_Success) {
        api.Close();
        return errorOut("SelectDevice failed");
    }
    sdrplay_api_DeviceParamsT* dp = nullptr;
    e = api.GetDeviceParams(dev.dev, &dp);
    if (e != sdrplay_api_Success || !dp) {
        api.ReleaseDevice(&dev);
        api.Close();
        return errorOut("GetDeviceParams failed");
    }

    auto* dpv = dp->devParams;
    auto* rx = dp->rxChannelA;
    dpv->fsFreq.fsHz = fs;
    dpv->mode = (mode == "bulk") ? sdrplay_api_BULK : sdrplay_api_ISOCH;
    rx->tunerParams.rfFreq.rfHz = rf;
    rx->tunerParams.bwType = static_cast<sdrplay_api_Bw_MHzT>(bwKHz);
    rx->tunerParams.ifType = static_cast<sdrplay_api_If_kHzT>(ifKHz);
    rx->tunerParams.loMode = sdrplay_api_LO_Auto;
    rx->tunerParams.gain.gRdB = gr;
    rx->tunerParams.gain.LNAstate = static_cast<unsigned char>(lna);
    rx->tunerParams.gain.minGr = sdrplay_api_NORMAL_MIN_GR;
    rx->ctrlParams.agc.enable = static_cast<sdrplay_api_AgcControlT>(agc);
    rx->ctrlParams.dcOffset.DCenable = 1;
    rx->ctrlParams.dcOffset.IQenable = 1;
    rx->ctrlParams.decimation.enable = 0;
    rx->ctrlParams.decimation.decimationFactor = 1;
    rx->ctrlParams.adsbMode = sdrplay_api_ADSB_DECIMATION;

    Ctx ctx;
    sdrplay_api_CallbackFnsT cbs{};
    cbs.StreamACbFn = &streamCb;
    cbs.StreamBCbFn = nullptr;
    cbs.EventCbFn = &eventCb;

    ctx.fsHz = fs;
    if (dbgLvl > 0 && api.DebugEnable) {
        const sdrplay_api_ErrT de = api.DebugEnable(dev.dev, static_cast<sdrplay_api_DbgLvl_t>(dbgLvl));
        if (de != sdrplay_api_Success) fprintf(stderr, "DebugEnable failed: %d\n", static_cast<int>(de));
    }
    e = api.Init(dev.dev, &cbs, &ctx);
    if (e != sdrplay_api_Success) {
        api.ReleaseDevice(&dev);
        api.Close();
        char b[128];
        snprintf(b, sizeof(b), "sdrplay_api_Init failed: %d", static_cast<int>(e));
        return errorOut(b);
    }

    if (warmup > 0.0) Sleep(static_cast<DWORD>(warmup * 1000.0));
    ctx.have = false;
    ctx.expect = 0;
    ctx.s.reset();
    {
        std::lock_guard<std::mutex> lk(ctx.evMtx);
        ctx.events.clear(); // event log covers only the measurement window
    }
    ctx.stop.store(false);
    auto t0 = std::chrono::steady_clock::now();
    ctx.t0ns.store(t0.time_since_epoch().count(), std::memory_order_relaxed);

    DWORD spid = findPid(L"sdrplay_apiService.exe");
    HANDLE sh = nullptr;
    if (spid) {
        sh = OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, FALSE, spid);
        if (!sh) sh = OpenProcess(PROCESS_QUERY_INFORMATION, FALSE, spid);
    }
    HANDLE self = GetCurrentProcess();

    SYSTEM_INFO si{};
    GetSystemInfo(&si);
    int cores = static_cast<int>(si.dwNumberOfProcessors);

    double sCpu0 = 0.0, cCpu0 = 0.0;
    bool sOk0 = getCpu(sh, sCpu0);
    bool cOk0 = getCpu(self, cCpu0);
    std::vector<ThreadCpu> thr0 = (spid && sh) ? snapshotThreads(spid) : std::vector<ThreadCpu>{};

    struct SeriesPoint {
        double t, rate, svcCpu, cliCpu;
        uint64_t lost, gaps, resets;
    };
    std::vector<double> perSecSamples;
    std::vector<double> perSecSvcCpu;
    std::vector<SeriesPoint> series;
    auto lastTick = t0;
    uint64_t lastSamples = 0, lastLost = 0, lastGaps = 0, lastResets = 0;
    double sCpuPrev = sCpu0, cCpuPrev = cCpu0;

    for (;;) {
        auto now = std::chrono::steady_clock::now();
        double el = std::chrono::duration<double>(now - t0).count();
        if (el >= seconds) break;
        if (ctx.stop.load(std::memory_order_relaxed)) break; // DeviceRemoved / DeviceFailure
        double chunk = std::min(0.1, seconds - el);
        Sleep(static_cast<DWORD>(chunk * 1000.0) > 0 ? static_cast<DWORD>(chunk * 1000.0) : 1);
        auto t = std::chrono::steady_clock::now();
        double dtw = std::chrono::duration<double>(t - lastTick).count();
        if (dtw >= 1.0) {
            const uint64_t s = ctx.s.samples.load();
            const double rate = static_cast<double>(s - lastSamples) / dtw;
            perSecSamples.push_back(rate);
            lastSamples = s;
            const uint64_t l = ctx.s.lostSamples.load();
            const uint64_t g = ctx.s.gapEvents.load();
            const uint64_t r = ctx.s.resets.load();
            SeriesPoint sp{};
            sp.t = std::chrono::duration<double>(t - t0).count();
            sp.rate = rate;
            sp.lost = l - lastLost;
            sp.gaps = g - lastGaps;
            sp.resets = r - lastResets;
            lastLost = l;
            lastGaps = g;
            lastResets = r;
            lastTick = t;
            double sc = 0.0, cc = 0.0;
            if (sh && getCpu(sh, sc)) {
                sp.svcCpu = (sc - sCpuPrev) / dtw * 100.0;
                perSecSvcCpu.push_back(sp.svcCpu);
                sCpuPrev = sc;
            } else {
                sp.svcCpu = -1.0;
            }
            sp.cliCpu = getCpu(self, cc) ? (cc - cCpuPrev) / dtw * 100.0 : -1.0;
            if (sp.cliCpu >= 0.0) cCpuPrev = cc;
            series.push_back(sp);
        }
    }
    auto t1 = std::chrono::steady_clock::now();
    double wall = std::chrono::duration<double>(t1 - t0).count();
    // Add the final partial interval only to series (summary uses full intervals),
    // so totals across intervals match the event and summary totals.
    {
        const double dtw = std::chrono::duration<double>(t1 - lastTick).count();
        if (dtw > 0.02) {
            SeriesPoint sp{};
            sp.t = wall;
            const uint64_t s = ctx.s.samples.load();
            const uint64_t l = ctx.s.lostSamples.load();
            const uint64_t g = ctx.s.gapEvents.load();
            const uint64_t r = ctx.s.resets.load();
            sp.rate = static_cast<double>(s - lastSamples) / dtw;
            sp.lost = l - lastLost;
            sp.gaps = g - lastGaps;
            sp.resets = r - lastResets;
            double sc = 0.0, cc = 0.0;
            sp.svcCpu = (sh && getCpu(sh, sc)) ? (sc - sCpuPrev) / dtw * 100.0 : -1.0;
            sp.cliCpu = getCpu(self, cc) ? (cc - cCpuPrev) / dtw * 100.0 : -1.0;
            series.push_back(sp);
        }
    }

    double sCpu1 = 0.0, cCpu1 = 0.0;
    bool sOk = getCpu(sh, sCpu1);
    bool cOk = getCpu(self, cCpu1);
    std::vector<ThreadCpu> thr1 = (spid && sh) ? snapshotThreads(spid) : std::vector<ThreadCpu>{};
    std::vector<std::pair<DWORD, double>> threadPct;
    if (wall > 0 && !thr0.empty()) {
        for (const auto& a : thr0) {
            for (const auto& b : thr1) {
                if (b.tid == a.tid) {
                    const double pct = (b.sec - a.sec) / wall * 100.0;
                    if (pct > 0.01) threadPct.emplace_back(a.tid, pct);
                    break;
                }
            }
        }
        std::sort(threadPct.begin(), threadPct.end(), [](const auto& x, const auto& y) { return x.second > y.second; });
    }

    bool teardownFailed = false;
    {
        auto errEvent = [&](const char* call, sdrplay_api_ErrT code) {
            if (code == sdrplay_api_Success) return;
            teardownFailed = true;
            const char* msg = api.GetErrorString ? api.GetErrorString(code) : nullptr;
            char f[256];
            snprintf(f, sizeof(f), "\"call\":\"%s\",\"code\":%d,\"msg\":\"%s\"", call, static_cast<int>(code),
                     jsonEsc(msg ? msg : "?").c_str());
            ctx.addEvent("api_error", f);
        };
        errEvent("Uninit", api.Uninit(dev.dev));
        errEvent("ReleaseDevice", api.ReleaseDevice(&dev));
        errEvent("Close", api.Close());
    }
    if (sh) CloseHandle(sh);

    uint64_t recv = ctx.s.samples.load();
    uint64_t blocks = ctx.s.blocks.load();
    int64_t lost = ctx.s.lostSamples.load();
    uint64_t gapEvents = ctx.s.gapEvents.load();
    uint64_t overlapEvents = ctx.s.overlapEvents.load();
    uint32_t maxGap = ctx.s.maxGap.load();
    uint64_t resets = ctx.s.resets.load();
    uint32_t maxSpb = ctx.s.maxSamplesPerBlock.load();
    double expected = fs * wall;
    double effRate = wall > 0 ? static_cast<double>(recv) / wall : 0.0;

    double secMin = 0.0, secMax = 0.0, secMean = 0.0;
    int secBelow = 0;
    if (!perSecSamples.empty()) {
        secMin = *std::min_element(perSecSamples.begin(), perSecSamples.end());
        secMax = *std::max_element(perSecSamples.begin(), perSecSamples.end());
        double sum = 0.0;
        for (double v : perSecSamples) sum += v;
        secMean = sum / perSecSamples.size();
        for (double v : perSecSamples) {
            if (v < fs * 0.95) secBelow++;
        }
    }
    double svcCpuMax = 0.0, svcCpuMean = 0.0;
    if (!perSecSvcCpu.empty()) {
        svcCpuMax = *std::max_element(perSecSvcCpu.begin(), perSecSvcCpu.end());
        double sum = 0.0;
        for (double v : perSecSvcCpu) sum += v;
        svcCpuMean = sum / perSecSvcCpu.size();
    }
    double svcPct = (sOk0 && sOk && wall > 0) ? (sCpu1 - sCpu0) / wall * 100.0 : -1.0;
    double cliPct = (cOk0 && cOk && wall > 0) ? (cCpu1 - cCpu0) / wall * 100.0 : -1.0;

    std::string line;
    char b[2048];
    snprintf(b, sizeof(b),
             "{\"label\":\"%s\",\"dll\":\"%s\",\"api_version\":%.2f,\"fs_hz\":%.0f,\"seconds\":%.1f,\"wall_s\":%.2f,"
             "\"rf_hz\":%.0f,\"bw_khz\":%d,\"if_khz\":%d,\"agc\":%d,\"grdb\":%d,\"lna\":%d,\"mode\":\"%s\","
             "\"samples\":%llu,\"blocks\":%llu,\"expected_samples\":%.0f,\"effective_rate_hz\":%.0f,"
             "\"lost_samples\":%lld,\"gap_events\":%llu,\"max_gap\":%u,\"overlap_events\":%llu,\"resets\":%llu,"
             "\"max_samples_per_block\":%u,"
             "\"sec_buckets\":%zu,\"sec_min_samples\":%.0f,\"sec_max_samples\":%.0f,\"sec_mean_samples\":%.0f,"
             "\"seconds_below_95pct\":%d,"
             "\"service_cpu_pct\":%.2f,\"service_cpu_pct_sec_max\":%.2f,\"service_cpu_pct_sec_mean\":%.2f,"
             "\"client_cpu_pct\":%.2f,\"cores\":%d,"
             "\"overload_events\":%llu,\"gain_changes\":%llu,\"device_removed\":%llu,\"device_failures\":%llu,"
             "\"early_stop\":%d,\"warmup_s\":%.1f,"
             "\"service_threads_cpu\":[",
             jsonEsc(label).c_str(), jsonEsc(dll).c_str(), ver, fs, seconds, wall, rf, bwKHz, ifKHz, agc, gr, lna,
             jsonEsc(mode).c_str(), static_cast<unsigned long long>(recv), static_cast<unsigned long long>(blocks),
             expected, effRate, static_cast<long long>(lost), static_cast<unsigned long long>(gapEvents), maxGap,
             static_cast<unsigned long long>(overlapEvents), static_cast<unsigned long long>(resets), maxSpb,
             perSecSamples.size(), secMin, secMax, secMean, secBelow, svcPct, svcCpuMax, svcCpuMean, cliPct, cores,
             static_cast<unsigned long long>(ctx.s.overloadEvents.load()),
             static_cast<unsigned long long>(ctx.s.gainChanges.load()),
             static_cast<unsigned long long>(ctx.s.deviceRemoved.load()),
             static_cast<unsigned long long>(ctx.s.deviceFailures.load()),
             ctx.stop.load() ? 1 : 0, warmup);
    line = b;
    char tb[96];
    const std::size_t maxT = std::min<std::size_t>(threadPct.size(), 12);
    for (std::size_t i = 0; i < maxT; ++i) {
        snprintf(tb, sizeof(tb), "%s{\"tid\":%lu,\"pct\":%.2f}", i ? "," : "",
                 static_cast<unsigned long>(threadPct[i].first), threadPct[i].second);
        line += tb;
    }
    line += "]}";
    writeLine(line, outPath);

    // One-second intervals (append JSONL): identify and time throughput/CPU anomalies.
    if (!seriesPath.empty()) {
        std::ofstream f(seriesPath, std::ios::app);
        if (f) {
            for (const SeriesPoint& sp : series) {
                char sb[256];
                snprintf(sb, sizeof(sb),
                         "{\"label\":\"%s\",\"fs_hz\":%.0f,\"t\":%.2f,\"rate_hz\":%.0f,\"lost\":%llu,\"gaps\":%llu,"
                         "\"resets\":%llu,\"svc_cpu_pct\":%.2f,\"cli_cpu_pct\":%.2f}",
                         jsonEsc(label).c_str(), fs, sp.t, sp.rate,
                         static_cast<unsigned long long>(sp.lost), static_cast<unsigned long long>(sp.gaps),
                         static_cast<unsigned long long>(sp.resets), sp.svcCpu, sp.cliCpu);
                f << sb << "\n";
            }
        }
    }
    // Event and error log (append JSONL): reset, gap, overlap, api_event, api_error.
    if (!eventsPath.empty()) {
        std::ofstream f(eventsPath, std::ios::app);
        if (f) {
            char hb[256];
            snprintf(hb, sizeof(hb),
                     "{\"type\":\"run_start\",\"label\":\"%s\",\"fs_hz\":%.0f,\"seconds\":%.1f,\"warmup_s\":%.1f,\"mode\":\"%s\"}",
                     jsonEsc(label).c_str(), fs, seconds, warmup, jsonEsc(mode).c_str());
            f << hb << "\n";
            {
                std::lock_guard<std::mutex> lk(ctx.evMtx);
                for (const auto& ev : ctx.events) f << ev << "\n";
            }
            char eb[384];
            snprintf(eb, sizeof(eb),
                     "{\"t\":%.3f,\"type\":\"run_end\",\"wall_s\":%.2f,\"early_stop\":%d,\"lost_samples\":%lld,"
                     "\"gap_events\":%llu,\"resets\":%llu,\"device_removed\":%llu,\"device_failures\":%llu}",
                     wall, wall, ctx.stop.load() ? 1 : 0, static_cast<long long>(lost),
                     static_cast<unsigned long long>(gapEvents), static_cast<unsigned long long>(resets),
                     static_cast<unsigned long long>(ctx.s.deviceRemoved.load()),
                     static_cast<unsigned long long>(ctx.s.deviceFailures.load()));
            f << eb << "\n";
        }
    }
    return recv > 0 && !ctx.stop.load() && !teardownFailed ? 0 : 1;
}
