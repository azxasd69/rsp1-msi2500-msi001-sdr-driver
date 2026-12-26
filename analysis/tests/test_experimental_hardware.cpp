// SPDX-License-Identifier: GPL-3.0-or-later
// Experimental profile hardware benchmark. Requires the enhanced service and an idle RSP1.
#define NOMINMAX
#define WIN32_LEAN_AND_MEAN
#include <windows.h>
#include "sdrplay_api.h"
#include "diag_ipc_v2.h"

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
    std::wstring w(n > 0 ? n : 0, L'\0');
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


class DiagClient {
public:
    ~DiagClient() { if (pipe_ != INVALID_HANDLE_VALUE) CloseHandle(pipe_); }
    bool open()
    {
        constexpr DWORD access = FILE_READ_DATA | FILE_WRITE_DATA | FILE_READ_ATTRIBUTES |
                                 FILE_WRITE_ATTRIBUTES | SYNCHRONIZE;
        pipe_ = CreateFileW(DIAG_IPC_PIPE_NAME_W, access, 0, nullptr, OPEN_EXISTING,
                            SECURITY_SQOS_PRESENT | SECURITY_IDENTIFICATION, nullptr);
        if (pipe_ == INVALID_HANDLE_VALUE) return false;
        DWORD mode = PIPE_READMODE_MESSAGE;
        if (!SetNamedPipeHandleState(pipe_, &mode, nullptr, nullptr)) return false;
        diag_hello_request_t hello{};
        std::snprintf(hello.client_name, sizeof hello.client_name, "%s", "experimental hardware test");
        hello.proto_major = DIAG_IPC_VERSION_MAJOR;
        hello.proto_minor = DIAG_IPC_VERSION_MINOR;
        hello.desired_features = DIAG_CAP_MASK(DIAG_CAP_OVERLOAD_DIAG);
        std::vector<std::uint8_t> reply;
        if (request(DIAG_OP_HELLO, &hello, sizeof hello, reply) != DIAG_OK ||
            reply.size() != sizeof(diag_welcome_response_t)) return false;
        diag_welcome_response_t welcome{};
        std::memcpy(&welcome, reply.data(), sizeof welcome);
        std::printf("policy=%u caps=0x%llx\n", welcome.policy_level,
                    static_cast<unsigned long long>(welcome.service_caps));
        return true;
    }

    int request(std::uint16_t opcode, const void *payload, std::size_t length,
                std::vector<std::uint8_t> &response)
    {
        diag_frame_header_t header{};
        header.magic = DIAG_IPC_MAGIC;
        header.proto_major = DIAG_IPC_VERSION_MAJOR;
        header.proto_minor = DIAG_IPC_VERSION_MINOR;
        header.msg_type = DIAG_MSG_REQUEST;
        header.opcode = opcode;
        header.request_id = next_++;
        header.payload_len = static_cast<std::uint32_t>(length);
        std::vector<std::uint8_t> data(sizeof header + length);
        std::memcpy(data.data(), &header, sizeof header);
        if (length) std::memcpy(data.data() + sizeof header, payload, length);
        DWORD written = 0;
        if (!WriteFile(pipe_, data.data(), static_cast<DWORD>(data.size()), &written, nullptr) ||
            written != data.size()) return -1;

        const auto deadline = GetTickCount64() + 10000;
        while (GetTickCount64() < deadline) {
            DWORD available = 0;
            if (!PeekNamedPipe(pipe_, nullptr, 0, nullptr, &available, nullptr)) return -1;
            if (!available) { Sleep(10); continue; }
            data.resize(sizeof header + DIAG_IPC_SERVER_MAX_PAYLOAD);
            DWORD received = 0;
            if (!ReadFile(pipe_, data.data(), static_cast<DWORD>(data.size()), &received, nullptr) ||
                received < sizeof header) return -1;
            diag_frame_header_t result{};
            std::memcpy(&result, data.data(), sizeof result);
            if (result.magic != DIAG_IPC_MAGIC || result.payload_len != received - sizeof result ||
                result.msg_type != DIAG_MSG_RESPONSE || result.request_id != header.request_id ||
                result.opcode != opcode) return -1;
            response.assign(data.begin() + sizeof result, data.begin() + received);
            return result.status;
        }
        return -1;
    }

    bool findSlot(const char *serial, diag_slot_info_t &slot, bool selected)
    {
        std::vector<std::uint8_t> reply;
        if (request(DIAG_OP_GET_SLOTS, nullptr, 0, reply) != DIAG_OK ||
            reply.size() % sizeof slot != 0) return false;
        for (std::size_t offset = 0; offset < reply.size(); offset += sizeof slot) {
            std::memcpy(&slot, reply.data() + offset, sizeof slot);
            if (slot.present && (!selected || slot.owner_kind == DIAG_OWNER_LEGACY) &&
                (!serial || std::strncmp(slot.serial, serial, sizeof slot.serial) == 0)) return true;
        }
        return false;
    }

    bool snapshot(const diag_slot_info_t &slot, diag_device_snapshot_t &out)
    {
        diag_slot_request_t req{};
        req.slot_id = slot.slot_id;
        req.generation = slot.generation;
        std::vector<std::uint8_t> reply;
        if (request(DIAG_OP_GET_DEVICE_SNAPSHOT, &req, sizeof req, reply) != DIAG_OK ||
            reply.size() != sizeof out) return false;
        std::memcpy(&out, reply.data(), sizeof out);
        return true;
    }

    int setProfile(const diag_slot_info_t &slot, std::uint32_t config)
    {
        diag_experimental_set_request_t requestData{};
        requestData.slot_id = slot.slot_id;
        requestData.generation = slot.generation;
        requestData.config = config;
        std::vector<std::uint8_t> reply;
        return request(DIAG_OP_SET_EXPERIMENTAL, &requestData, sizeof requestData, reply);
    }

private:
    HANDLE pipe_ = INVALID_HANDLE_VALUE;
    std::uint64_t next_ = 1;
};

struct Metrics {
    std::mutex mutex;
    bool measuring = false;
    bool haveFirst = false;
    std::uint32_t nextSample = 0;
    std::uint64_t samples = 0;
    std::uint64_t blocks = 0;
    std::uint64_t gaps = 0;
    std::uint64_t lost = 0;
    std::uint64_t resets = 0;
    std::uint64_t overlaps = 0;
    bool removed = false;
};

void stream(short *, short *, sdrplay_api_StreamCbParamsT *params, unsigned int count,
            unsigned int reset, void *context)
{
    auto &m = *static_cast<Metrics *>(context);
    std::lock_guard lock(m.mutex);
    if (!m.measuring || !params) return;
    if (reset) ++m.resets;
    if (m.haveFirst && !reset) {
        const auto diff = static_cast<std::int32_t>(params->firstSampleNum - m.nextSample);
        if (diff > 0) { ++m.gaps; m.lost += static_cast<std::uint64_t>(diff); }
        else if (diff < 0) ++m.overlaps;
    }
    m.haveFirst = true;
    m.nextSample = params->firstSampleNum + count;
    m.samples += count;
    ++m.blocks;
}

void event(sdrplay_api_EventT type, sdrplay_api_TunerSelectT, sdrplay_api_EventParamsT *, void *context)
{
    auto &m = *static_cast<Metrics *>(context);
    if (type == sdrplay_api_DeviceRemoved || type == sdrplay_api_DeviceFailure) {
        std::lock_guard lock(m.mutex);
        m.removed = true;
    }
}
} // namespace

int main(int argc, char **argv)
{
    if (argc == 3 && std::strcmp(argv[1], "--observe") == 0) {
        const double seconds = std::strtod(argv[2], nullptr);
        if (!std::isfinite(seconds) || seconds <= 0 || seconds > 600) return 2;
        DiagClient diag;
        diag_slot_info_t slot{};
        diag_device_snapshot_t before{}, after{};
        if (!diag.open() || !diag.findSlot(nullptr, slot, false) || !diag.snapshot(slot, before)) return 1;
        Sleep(static_cast<DWORD>(seconds * 1000));
        if (!diag.snapshot(slot, after)) return 1;
        std::printf("{\"observe_seconds\":%.1f,\"owner_kind\":%u,\"streaming\":%u,\"mode\":%u,"
                    "\"fs_hz\":%.0f,\"alt\":%u,\"blocks_before\":%llu,\"blocks_after\":%llu,"
                    "\"published_before\":%llu,\"published_after\":%llu,\"gap_samples_before\":%llu,"
                    "\"gap_samples_after\":%llu,\"read_errors_before\":%llu,\"read_errors_after\":%llu}\n",
                    seconds, slot.owner_kind, after.streaming, after.stream_mode, after.params.fs_hz, after.alt,
                    static_cast<unsigned long long>(before.dstats.blocks),
                    static_cast<unsigned long long>(after.dstats.blocks),
                    static_cast<unsigned long long>(before.dstats.published),
                    static_cast<unsigned long long>(after.dstats.published),
                    static_cast<unsigned long long>(before.dstats.gap_samples),
                    static_cast<unsigned long long>(after.dstats.gap_samples),
                    static_cast<unsigned long long>(before.dstats.read_errors),
                    static_cast<unsigned long long>(after.dstats.read_errors));
        return 0;
    }
    if (argc != 7 && argc != 8) {
        std::fprintf(stderr, "Usage: test_experimental_hardware fs seconds bulk|iso if_khz profile_hex bw_khz [api_dll]\n");
        return 2;
    }
    const double fs = std::strtod(argv[1], nullptr);
    const double seconds = std::strtod(argv[2], nullptr);
    const std::string mode = argv[3];
    const int ifKHz = std::atoi(argv[4]);
    const auto config = static_cast<std::uint32_t>(std::strtoul(argv[5], nullptr, 16));
    const int bw = std::atoi(argv[6]);
    if (!std::isfinite(fs) || !std::isfinite(seconds) || fs < 2000000 || fs > 16000000 ||
        seconds <= 0 || seconds > 600 || (mode != "bulk" && mode != "iso")) return 2;
    Api api;
    std::string error;
    if (!loadApi(api, argc == 8 ? argv[7] : "C:\\Program Files\\SDRplay\\API\\x64\\sdrplay_api.dll", error)) {
        std::fprintf(stderr, "%s\n", error.c_str());
        return 1;
    }
    if (api.Open() != sdrplay_api_Success) return 1;
    sdrplay_api_DeviceT devices[4]{};
    unsigned int count = 0;
    if (api.GetDevices(devices, &count, 4) != sdrplay_api_Success || count != 1 || devices[0].hwVer != 1) {
        api.Close();
        std::fprintf(stderr, "Requires exactly one available RSP1\n");
        return 1;
    }
    auto &device = devices[0];
    if (api.SelectDevice(&device) != sdrplay_api_Success) {
        api.Close();
        std::fprintf(stderr, "Device is occupied or not available\n");
        return 1;
    }
    DiagClient diag;
    diag_slot_info_t slot{};
    bool changed = false;
    const auto close = [&] {
        bool ok = true;
        if (changed) {
            const int status = diag.setProfile(slot, 0);
            std::printf("reset_profile_status=%d\n", status);
            ok = status == DIAG_OK;
        }
        const auto release = api.ReleaseDevice(&device);
        const auto closed = api.Close();
        FreeLibrary(api.mod);
        return ok && release == sdrplay_api_Success && closed == sdrplay_api_Success;
    };
    sdrplay_api_DeviceParamsT *params = nullptr;
    if (api.GetDeviceParams(device.dev, &params) != sdrplay_api_Success || !params ||
        !params->devParams || !params->rxChannelA || !diag.open() ||
        !diag.findSlot(device.SerNo, slot, true)) {
        close();
        std::fprintf(stderr, "Device parameters or selected diagnostic slot unavailable\n");
        return 1;
    }
    const int set = diag.setProfile(slot, config);
    std::printf("profile=0x%x set_status=%d\n", config, set);
    if (set != DIAG_OK) { close(); return 1; }
    changed = true;

    auto &d = *params->devParams;
    auto &rx = *params->rxChannelA;
    d.fsFreq.fsHz = fs;
    d.mode = mode == "bulk" ? sdrplay_api_BULK : sdrplay_api_ISOCH;
    rx.tunerParams.rfFreq.rfHz = 100000000.0;
    rx.tunerParams.bwType = static_cast<sdrplay_api_Bw_MHzT>(bw);
    rx.tunerParams.ifType = static_cast<sdrplay_api_If_kHzT>(ifKHz);
    rx.tunerParams.loMode = sdrplay_api_LO_Auto;
    rx.tunerParams.gain.gRdB = 50;
    rx.tunerParams.gain.LNAstate = 0;
    rx.tunerParams.gain.minGr = sdrplay_api_NORMAL_MIN_GR;
    rx.ctrlParams.agc.enable = sdrplay_api_AGC_DISABLE;
    rx.ctrlParams.agc.setPoint_dBfs = -40;
    rx.ctrlParams.dcOffset.DCenable = 1;
    rx.ctrlParams.dcOffset.IQenable = 1;
    rx.ctrlParams.decimation.enable = 0;
    rx.ctrlParams.decimation.decimationFactor = 1;

    Metrics metrics;
    sdrplay_api_CallbackFnsT callbacks{};
    callbacks.StreamACbFn = stream;
    callbacks.EventCbFn = event;
    const auto init = api.Init(device.dev, &callbacks, &metrics);
    std::printf("init=%d %s spp=%u\n", init, api.GetErrorString(init), d.samplesPerPkt);
    if (init != sdrplay_api_Success) {
        close();
        return 3;
    }
    const auto spp = d.samplesPerPkt;
    Sleep(1000);
    using Clock = std::chrono::steady_clock;
    const auto start = Clock::now();
    {
        std::lock_guard lock(metrics.mutex);
        metrics.measuring = true;
    }
    Sleep(static_cast<DWORD>(seconds * 1000));
    double elapsed;
    {
        std::lock_guard lock(metrics.mutex);
        metrics.measuring = false;
        elapsed = std::chrono::duration<double>(Clock::now() - start).count();
    }
    const auto uninit = api.Uninit(device.dev);
    const bool cleanup = close();
    std::printf("{\"fs_hz\":%.0f,\"mode\":\"%s\",\"bw_khz\":%d,\"if_khz\":%d,\"profile\":%u,"
                "\"seconds\":%.3f,\"spp\":%u,\"samples\":%llu,\"rate_hz\":%.0f,\"blocks\":%llu,"
                "\"gaps\":%llu,\"lost\":%llu,\"overlaps\":%llu,\"resets\":%llu,\"removed\":%u,"
                "\"uninit\":%d,\"cleanup\":%u}\n",
                fs, mode.c_str(), bw, ifKHz, config, elapsed, spp,
                static_cast<unsigned long long>(metrics.samples), metrics.samples / elapsed,
                static_cast<unsigned long long>(metrics.blocks), static_cast<unsigned long long>(metrics.gaps),
                static_cast<unsigned long long>(metrics.lost), static_cast<unsigned long long>(metrics.overlaps),
                static_cast<unsigned long long>(metrics.resets), metrics.removed, uninit, cleanup);
    return metrics.samples > 0 && !metrics.removed && uninit == sdrplay_api_Success && cleanup ? 0 : 1;
}
