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

// Аппаратный тест диагностики перегрузки на реальном RSP1 через установленную службу.
// Поток поднимается через legacy API (sdrplay_api.dll, L2), снимки читаются через
// Diag/Control IPC v2 (секция OVERLOAD). Проверяются: capability overload_diag, секция
// и VALID-флаг, поля усиления/АРУ, рост счётчиков блоков, снижение уровня при ослаблении
// gRdB 0 → 59, переключение АГЦ, классификация состояний при сканировании частот.
//
// Сборка (x64, MinGW, из корня проекта):
//   g++ -std=c++20 -O2 -Wall -Wextra -Wpedantic -static
//       -I sources/openrsp-3.15.2-49-src/include
//       analysis/tests/test_overload_hardware.cpp -o build/tests/hardware/test_overload_hardware.exe
// Запуск: test_overload_hardware.exe ["C:\Program Files\SDRplay\API\x64\sdrplay_api.dll"]
#if defined(_WIN32)
#define NOMINMAX
#define WIN32_LEAN_AND_MEAN
#include <windows.h>

#include "diag_ipc_v2.h"
#include "sdrplay_api.h"

#include <atomic>
#include <cmath>
#include <cstdio>
#include <cstring>
#include <string>
#include <vector>

namespace {

int g_fail = 0;

void check(bool ok, const char *what)
{
    std::printf("%s %s\n", ok ? "ok  " : "FAIL", what);
    if (!ok) ++g_fail;
}

void note(const char *what) { std::printf("info %s\n", what); }

// ------------------------------------------------------------------ Diag IPC client

struct Client {
    HANDLE h = INVALID_HANDLE_VALUE;
    std::uint64_t nextReq = 1;

    bool open()
    {
        for (int i = 0; i < 200; ++i) {
            h = CreateFileW(DIAG_IPC_PIPE_NAME_W,
                            FILE_READ_DATA | FILE_WRITE_DATA | FILE_READ_ATTRIBUTES | FILE_WRITE_ATTRIBUTES |
                                SYNCHRONIZE,
                            0, nullptr, OPEN_EXISTING, SECURITY_SQOS_PRESENT | SECURITY_IDENTIFICATION, nullptr);
            if (h != INVALID_HANDLE_VALUE) break;
            Sleep(10);
        }
        if (h == INVALID_HANDLE_VALUE) return false;
        DWORD mode = PIPE_READMODE_MESSAGE;
        SetNamedPipeHandleState(h, &mode, nullptr, nullptr);
        return true;
    }

    void close()
    {
        if (h != INVALID_HANDLE_VALUE) CloseHandle(h);
        h = INVALID_HANDLE_VALUE;
    }

    bool sendFrame(std::uint16_t msgType, std::uint16_t opcode, std::uint64_t reqId, const void *payload,
                   std::size_t len)
    {
        std::vector<std::uint8_t> buf(DIAG_IPC_HEADER_SIZE + len);
        diag_frame_header_t hdr{};
        hdr.magic = DIAG_IPC_MAGIC;
        hdr.proto_major = DIAG_IPC_VERSION_MAJOR;
        hdr.proto_minor = DIAG_IPC_VERSION_MINOR;
        hdr.msg_type = msgType;
        hdr.opcode = opcode;
        hdr.request_id = reqId;
        hdr.payload_len = static_cast<std::uint32_t>(len);
        std::memcpy(buf.data(), &hdr, sizeof hdr);
        if (len) std::memcpy(buf.data() + DIAG_IPC_HEADER_SIZE, payload, len);
        DWORD written = 0;
        return WriteFile(h, buf.data(), static_cast<DWORD>(buf.size()), &written, nullptr) &&
               written == buf.size();
    }

    bool recvFrame(diag_frame_header_t &hdr, std::vector<std::uint8_t> &payload)
    {
        std::vector<std::uint8_t> buf(1 + DIAG_IPC_SERVER_MAX_PAYLOAD);
        DWORD got = 0;
        if (!ReadFile(h, buf.data(), static_cast<DWORD>(buf.size()), &got, nullptr)) return false;
        if (got < DIAG_IPC_HEADER_SIZE) return false;
        std::memcpy(&hdr, buf.data(), sizeof hdr);
        if (hdr.payload_len > DIAG_IPC_SERVER_MAX_PAYLOAD) return false;
        payload.assign(buf.begin() + DIAG_IPC_HEADER_SIZE, buf.begin() + DIAG_IPC_HEADER_SIZE + hdr.payload_len);
        return true;
    }

    int request(std::uint16_t opcode, const void *payload, std::size_t len, diag_frame_header_t &hdr,
                std::vector<std::uint8_t> &resp)
    {
        const std::uint64_t id = nextReq++;
        if (!sendFrame(DIAG_MSG_REQUEST, opcode, id, payload, len)) return -1;
        for (;;) {
            if (!recvFrame(hdr, resp)) return -1;
            if (hdr.msg_type == DIAG_MSG_EVENT) continue;
            if (hdr.request_id != id) return -1;
            return static_cast<int>(hdr.status);
        }
    }
};

template <typename T> const T *as(const std::vector<std::uint8_t> &v)
{
    return v.size() == sizeof(T) ? reinterpret_cast<const T *>(v.data()) : nullptr;
}

bool getSlot(Client &c, diag_slot_info_t &out)
{
    diag_frame_header_t h{};
    std::vector<std::uint8_t> resp;
    if (c.request(DIAG_OP_GET_SLOTS, nullptr, 0, h, resp) != DIAG_OK) return false;
    if (resp.size() % sizeof(diag_slot_info_t) != 0) return false;
    const std::size_t n = resp.size() / sizeof(diag_slot_info_t);
    const auto *slots = reinterpret_cast<const diag_slot_info_t *>(resp.data());
    for (std::size_t i = 0; i < n; ++i) {
        if (slots[i].present && slots[i].serial[0] != '\0') {
            out = slots[i];
            return true;
        }
    }
    return false;
}

bool readSnapshot(Client &c, std::uint16_t slot, std::uint32_t gen, diag_device_snapshot_t &out)
{
    diag_slot_request_t req{};
    req.slot_id = slot;
    req.generation = gen;
    diag_frame_header_t h{};
    std::vector<std::uint8_t> resp;
    const int st = c.request(DIAG_OP_GET_DEVICE_SNAPSHOT, &req, sizeof req, h, resp);
    const auto *d = as<diag_device_snapshot_t>(resp);
    if (st != DIAG_OK || !d) return false;
    out = *d;
    return true;
}

const char *stateName(std::uint8_t state)
{
    switch (state) {
    case DIAG_OVERLOAD_STATE_HIGH_INPUT: return "HighInput";
    case DIAG_OVERLOAD_STATE_ADC_CLIP: return "AdcClip";
    case DIAG_OVERLOAD_STATE_FRONT_END: return "FrontEnd";
    default: return "Normal";
    }
}

void printOverload(const char *tag, const diag_overload_stats_t &o)
{
    std::printf("     [%s] state=%s flags=0x%02x rms=%.1f peak=%.1f max=%.1f dBFS gRdB=%d minGr=%d "
                "lna=%u/%u agc=%u blocks=%llu overload=%llu high=%llu clip_blocks=%llu clip_samples=%llu "
                "transitions=%u\n",
                tag, stateName(o.state), o.flags, o.rms_dbfs_x10 / 10.0, o.peak_dbfs_x10 / 10.0,
                o.max_rms_dbfs_x10 / 10.0, o.gain_gr_db, o.min_gr_db, o.lna_state, o.lna_max, o.agc_mode,
                static_cast<unsigned long long>(o.blocks), static_cast<unsigned long long>(o.overload_blocks),
                static_cast<unsigned long long>(o.high_input_blocks),
                static_cast<unsigned long long>(o.clip_blocks),
                static_cast<unsigned long long>(o.clip_samples), o.transitions);
    std::fflush(stdout);
}

// ------------------------------------------------------------------ legacy API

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
    sdrplay_api_Update_t Update = nullptr;
};

template <class T> T sym(HMODULE m, const char *name)
{
    return reinterpret_cast<T>(reinterpret_cast<void *>(GetProcAddress(m, name)));
}

bool loadApi(Api &a, const wchar_t *path)
{
    a.mod = LoadLibraryW(path);
    if (!a.mod) {
        std::printf("FAIL LoadLibrary %ls: %lu\n", path, GetLastError());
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
    a.Update = sym<sdrplay_api_Update_t>(a.mod, "sdrplay_api_Update");
    return a.Open && a.Close && a.ApiVersion && a.GetDevices && a.SelectDevice && a.ReleaseDevice &&
           a.GetDeviceParams && a.Init && a.Uninit && a.Update;
}

struct StreamCtx {
    std::atomic<std::uint64_t> blocks{0};
    std::atomic<std::uint64_t> samples{0};
    std::atomic<std::uint64_t> overloadEvents{0};
    std::atomic<std::uint64_t> gainEvents{0};
};

void streamCb(short *, short *, sdrplay_api_StreamCbParamsT *, unsigned int n, unsigned int, void *c)
{
    auto *ctx = static_cast<StreamCtx *>(c);
    if (!ctx) return;
    ctx->blocks.fetch_add(1, std::memory_order_relaxed);
    ctx->samples.fetch_add(n, std::memory_order_relaxed);
}

void eventCb(sdrplay_api_EventT id, sdrplay_api_TunerSelectT, sdrplay_api_EventParamsT *, void *c)
{
    auto *ctx = static_cast<StreamCtx *>(c);
    if (!ctx) return;
    if (id == sdrplay_api_PowerOverloadChange) ctx->overloadEvents.fetch_add(1, std::memory_order_relaxed);
    else if (id == sdrplay_api_GainChange) ctx->gainEvents.fetch_add(1, std::memory_order_relaxed);
}

template <class F> bool waitFor(int ms, F pred)
{
    const ULONGLONG end = GetTickCount64() + static_cast<ULONGLONG>(ms);
    while (GetTickCount64() < end) {
        if (pred()) return true;
        Sleep(50);
    }
    return pred();
}

} // namespace

int main(int argc, char **argv)
{
    const wchar_t *dllPath = L"C:\\Program Files\\SDRplay\\API\\x64\\sdrplay_api.dll";
    if (argc > 1) {
        static std::wstring arg;
        const int n = MultiByteToWideChar(CP_UTF8, 0, argv[1], -1, nullptr, 0);
        if (n > 1) {
            arg.assign(static_cast<std::size_t>(n - 1), L'\0');
            MultiByteToWideChar(CP_UTF8, 0, argv[1], -1, arg.data(), n);
            dllPath = arg.c_str();
        }
    }

    Client c;
    if (!c.open()) {
        std::printf("FAIL pipe connect (is SDRplayAPIService running?)\n");
        return 1;
    }
    diag_frame_header_t h{};
    std::vector<std::uint8_t> resp;

    diag_hello_request_t hello{};
    std::snprintf(hello.client_name, sizeof hello.client_name, "%s", "test_overload_hardware");
    std::snprintf(hello.client_version, sizeof hello.client_version, "%s", "1.0");
    hello.proto_major = DIAG_IPC_VERSION_MAJOR;
    hello.proto_minor = DIAG_IPC_VERSION_MINOR;
    hello.desired_features = DIAG_CAP_MASK(DIAG_CAP_OVERLOAD_DIAG);
    const int hst = c.request(DIAG_OP_HELLO, &hello, sizeof hello, h, resp);
    const auto *w = as<diag_welcome_response_t>(resp);
    check(hst == DIAG_OK && w != nullptr, "hello/welcome");

    // 1. Capability-бит overload_diag (24) в Welcome.
    if (w) {
        check((w->service_caps & DIAG_CAP_MASK(DIAG_CAP_OVERLOAD_DIAG)) != 0,
              "welcome advertises overload_diag capability");
    }

    Api api;
    if (!loadApi(api, dllPath)) {
        c.close();
        return 1;
    }
    if (api.Open() != sdrplay_api_Success) {
        std::printf("FAIL sdrplay_api_Open\n");
        return 1;
    }
    float ver = 0.0f;
    api.ApiVersion(&ver);
    std::printf("info API version %.2f\n", static_cast<double>(ver));

    sdrplay_api_DeviceT devs[4]{};
    unsigned int ndev = 0;
    sdrplay_api_ErrT e = api.GetDevices(devs, &ndev, 4);
    if (e != sdrplay_api_Success || ndev == 0) {
        std::printf("FAIL no device\n");
        api.Close();
        return 1;
    }
    sdrplay_api_DeviceT dev = devs[0];
    check(dev.hwVer == 1 && std::strcmp(dev.SerNo, "0000000001") == 0, "RSP1 (hwVer=1, serial 0000000001)");
    e = api.SelectDevice(&dev);
    if (e != sdrplay_api_Success) {
        std::printf("FAIL SelectDevice: %d\n", static_cast<int>(e));
        api.Close();
        return 1;
    }

    sdrplay_api_DeviceParamsT *dp = nullptr;
    e = api.GetDeviceParams(dev.dev, &dp);
    if (e != sdrplay_api_Success || !dp || !dp->devParams || !dp->rxChannelA) {
        std::printf("FAIL GetDeviceParams\n");
        api.ReleaseDevice(&dev);
        api.Close();
        return 1;
    }
    sdrplay_api_DevParamsT *dpv = dp->devParams;
    sdrplay_api_RxChannelParamsT *rx = dp->rxChannelA;

    // 2. Максимальное усиление (gRdB 0, minGr 0, LNA 0), АРУ выключено, 2 Мвыб/с, zero-IF.
    dpv->fsFreq.fsHz = 2000000.0;
    dpv->mode = sdrplay_api_ISOCH;
    rx->tunerParams.rfFreq.rfHz = 100000000.0;
    rx->tunerParams.bwType = sdrplay_api_BW_0_200;
    rx->tunerParams.ifType = sdrplay_api_IF_Zero;
    rx->tunerParams.loMode = sdrplay_api_LO_Auto;
    rx->tunerParams.gain.minGr = sdrplay_api_EXTENDED_MIN_GR;
    rx->tunerParams.gain.gRdB = 0;
    rx->tunerParams.gain.LNAstate = 0;
    rx->ctrlParams.agc.enable = sdrplay_api_AGC_DISABLE;
    rx->ctrlParams.dcOffset.DCenable = 1;
    rx->ctrlParams.dcOffset.IQenable = 1;
    rx->ctrlParams.decimation.enable = 0;
    rx->ctrlParams.decimation.decimationFactor = 1;
    rx->ctrlParams.adsbMode = sdrplay_api_ADSB_DECIMATION;

    StreamCtx sctx;
    sdrplay_api_CallbackFnsT cbs{};
    cbs.StreamACbFn = &streamCb;
    cbs.StreamBCbFn = nullptr;
    cbs.EventCbFn = &eventCb;
    e = api.Init(dev.dev, &cbs, &sctx);
    if (e != sdrplay_api_Success) {
        std::printf("FAIL sdrplay_api_Init: %d\n", static_cast<int>(e));
        api.ReleaseDevice(&dev);
        api.Close();
        c.close();
        return 1;
    }
    check(waitFor(4000, [&] { return sctx.blocks.load() > 0; }), "stream delivers blocks");

    diag_slot_info_t slot{};
    check(getSlot(c, slot), "slot present");
    check(slot.owner_kind == DIAG_OWNER_LEGACY && slot.stream_state == 1, "slot owned by legacy stream");
    const std::uint16_t slotId = slot.slot_id;
    const std::uint32_t gen = slot.generation;

    diag_device_snapshot_t snap0{};
    check(readSnapshot(c, slotId, gen, snap0), "device snapshot while streaming");
    check((snap0.sections_mask & DIAG_SNAP_SECTION_OVERLOAD) != 0, "snapshot has OVERLOAD section");
    check((snap0.sections_mask & DIAG_SNAP_SECTION_DEVICE_STATS) != 0, "snapshot has DEVICE_STATS section");
    const diag_overload_stats_t &o0 = snap0.overload;
    printOverload("gain=0", o0);

    check((o0.flags & DIAG_OVERLOAD_FLAG_VALID) != 0, "overload VALID flag");
    check(o0.blocks > 0, "overload blocks > 0");
    check(o0.gain_gr_db == 0 && o0.min_gr_db == 0 && o0.lna_state == 0 && o0.lna_max == 3 && o0.agc_mode == 0,
          "overload fields match gain settings (gRdB=0 minGr=0 lna=0/3 agc=0)");
    check((o0.flags & DIAG_OVERLOAD_FLAG_AGC_ENABLED) == 0, "AGC disabled flag clear");
    check((o0.flags & DIAG_OVERLOAD_FLAG_GAIN_AT_LIMIT) == 0, "gain-at-limit clear at gRdB=0");
    check(o0.rms_dbfs_x10 > -1800 && o0.rms_dbfs_x10 < 50, "RMS in plausible range");
    if (o0.peak_dbfs_x10 > DIAG_OVERLOAD_DB_X10_INVALID + 1) {
        check(o0.peak_dbfs_x10 >= o0.rms_dbfs_x10 - 2, "peak >= RMS");
    }
    check(snap0.params.valid == 1 && snap0.params.gain_gr_db == 0, "params snapshot matches gain");

    Sleep(400);
    diag_device_snapshot_t snap1{};
    check(readSnapshot(c, slotId, gen, snap1), "second snapshot");
    check(snap1.overload.blocks > snap0.overload.blocks, "overload blocks counter advances");
    printOverload("t+400ms", snap1.overload);

    // 3. Ослабление gRdB 0 -> 59 (максимальное ослабление ПЧ).
    rx->tunerParams.gain.gRdB = 59;
    e = api.Update(dev.dev, sdrplay_api_Tuner_A, sdrplay_api_Update_Tuner_Gr, sdrplay_api_Update_Ext1_None);
    check(e == sdrplay_api_Success, "Update(Tuner_Gr=59) accepted");
    diag_device_snapshot_t snap59{};
    const bool got59 = waitFor(3000, [&] {
        return readSnapshot(c, slotId, gen, snap59) && snap59.overload.gain_gr_db == 59;
    });
    check(got59, "snapshot sees gain_gr_db=59");
    // Update() returns after the toggle is confirmed; give the DSP a few blocks to
    // publish a block processed with the new gain before reading the diagnostics.
    Sleep(700);
    check(readSnapshot(c, slotId, gen, snap59), "snapshot after gain settling");
    const diag_overload_stats_t &o59 = snap59.overload;
    printOverload("gain=59", o59);
    check(o59.gain_gr_db == 59, "snapshot gain_gr_db=59 after settling");
    check((o59.flags & DIAG_OVERLOAD_FLAG_GAIN_AT_LIMIT) != 0, "gain-at-limit flag at gRdB=59");
    if (snap1.overload.rms_dbfs_x10 > -1800 && o59.rms_dbfs_x10 > -1800) {
        check(o59.rms_dbfs_x10 <= snap1.overload.rms_dbfs_x10 - 50,
              "gain reduction 59 dB drops RMS by >= 5 dB");
    }
    // A single instantaneous reading cannot establish the six-block history.
    if (o59.state == DIAG_OVERLOAD_STATE_FRONT_END) {
        check(o59.lna_max > 0 && o59.lna_state >= o59.lna_max, "front-end warning also requires LNA limit");
    }

    // 4. АГЦ: включить 50 Гц, проверить agc_mode/flags, выключить.
    rx->tunerParams.gain.minGr = sdrplay_api_NORMAL_MIN_GR;
    rx->tunerParams.gain.gRdB = 30;
    e = api.Update(dev.dev, sdrplay_api_Tuner_A, sdrplay_api_Update_Tuner_GrLimits, sdrplay_api_Update_Ext1_None);
    check(e == sdrplay_api_Success, "Update(Tuner_GrLimits=NORMAL) accepted");
    e = api.Update(dev.dev, sdrplay_api_Tuner_A, sdrplay_api_Update_Tuner_Gr, sdrplay_api_Update_Ext1_None);
    check(e == sdrplay_api_Success, "Update(Tuner_Gr=30) accepted");
    rx->ctrlParams.agc.enable = sdrplay_api_AGC_50HZ;
    rx->ctrlParams.agc.setPoint_dBfs = -30;
    e = api.Update(dev.dev, sdrplay_api_Tuner_A, sdrplay_api_Update_Ctrl_Agc, sdrplay_api_Update_Ext1_None);
    check(e == sdrplay_api_Success, "Update(Ctrl_Agc=50Hz) accepted");
    diag_device_snapshot_t snapAgc{};
    const bool gotAgc = waitFor(3000, [&] {
        return readSnapshot(c, slotId, gen, snapAgc) && snapAgc.overload.agc_mode == 2;
    });
    check(gotAgc, "snapshot sees agc_mode=2 (50 Hz)");
    check(gotAgc && (snapAgc.overload.flags & DIAG_OVERLOAD_FLAG_AGC_ENABLED) != 0, "AGC enabled flag");
    printOverload("agc=50Hz", snapAgc.overload);

    rx->ctrlParams.agc.enable = sdrplay_api_AGC_DISABLE;
    e = api.Update(dev.dev, sdrplay_api_Tuner_A, sdrplay_api_Update_Ctrl_Agc, sdrplay_api_Update_Ext1_None);
    check(e == sdrplay_api_Success, "Update(Ctrl_Agc=off) accepted");
    rx->tunerParams.gain.minGr = sdrplay_api_EXTENDED_MIN_GR;
    rx->tunerParams.gain.gRdB = 0;
    e = api.Update(dev.dev, sdrplay_api_Tuner_A, sdrplay_api_Update_Tuner_GrLimits, sdrplay_api_Update_Ext1_None);
    e = api.Update(dev.dev, sdrplay_api_Tuner_A, sdrplay_api_Update_Tuner_Gr, sdrplay_api_Update_Ext1_None);
    diag_device_snapshot_t snapOff{};
    check(waitFor(3000, [&] {
              return readSnapshot(c, slotId, gen, snapOff) && snapOff.overload.agc_mode == 0 &&
                     snapOff.overload.gain_gr_db == 0 && snapOff.overload.min_gr_db == 0;
          }),
          "AGC off / gRdB=0 restored");

    // 5. Сканирование частот при максимальном усилении: уровень и классификация состояний.
    const double freqs[] = {1.0e6, 3.6e6, 7.1e6, 13.0e6, 21.0e6, 50.0e6, 100.0e6, 145.0e6, 200.0e6, 433.0e6, 700.0e6};
    double bestRms = -1e9;
    double bestFreq = 100.0e6;
    bool sawHigh = false;
    bool sawClip = false;
    bool sawFront = (o59.state == DIAG_OVERLOAD_STATE_FRONT_END);
    for (double f : freqs) {
        rx->tunerParams.rfFreq.rfHz = f;
        const sdrplay_api_ErrT ue =
            api.Update(dev.dev, sdrplay_api_Tuner_A, sdrplay_api_Update_Tuner_Frf, sdrplay_api_Update_Ext1_None);
        Sleep(650);
        diag_device_snapshot_t s{};
        if (ue != sdrplay_api_Success || !readSnapshot(c, slotId, gen, s)) {
            std::printf("FAIL scan %.3f MHz update=%d snapshot\n", f / 1e6, static_cast<int>(ue));
            ++g_fail;
            continue;
        }
        const diag_overload_stats_t &o = s.overload;
        std::printf("     scan %.3f MHz: rms=%.1f dBFS peak=%.1f state=%s clips=%llu\n", f / 1e6,
                    o.rms_dbfs_x10 / 10.0, o.peak_dbfs_x10 / 10.0, stateName(o.state),
                    static_cast<unsigned long long>(o.clip_samples));
        if ((o.flags & DIAG_OVERLOAD_FLAG_CLIPPING) != 0 || o.state == DIAG_OVERLOAD_STATE_ADC_CLIP) sawClip = true;
        if (o.state == DIAG_OVERLOAD_STATE_HIGH_INPUT) sawHigh = true;
        if (o.state == DIAG_OVERLOAD_STATE_FRONT_END) sawFront = true;
        if (o.rms_dbfs_x10 > -1800 && o.rms_dbfs_x10 / 10.0 > bestRms) {
            bestRms = o.rms_dbfs_x10 / 10.0;
            bestFreq = f;
        }
        // Инварианты классификации (после 650 мс устойчивого потока):
        if (o.state == DIAG_OVERLOAD_STATE_FRONT_END)
            check(o.gain_gr_db >= 59 && o.lna_max > 0 && o.lna_state >= o.lna_max,
                  "front-end state requires both limits during scan");
    }
    std::printf("info best frequency %.3f MHz, rms %.1f dBFS\n", bestFreq / 1e6, bestRms);

    // 6. Если на лучшей частоте уровень высокий, проверить переход в FrontEnd при gRdB=59.
    if (bestRms > -20.0) {
        rx->tunerParams.rfFreq.rfHz = bestFreq;
        api.Update(dev.dev, sdrplay_api_Tuner_A, sdrplay_api_Update_Tuner_Frf, sdrplay_api_Update_Ext1_None);
        Sleep(500);
        rx->tunerParams.gain.gRdB = 59;
        e = api.Update(dev.dev, sdrplay_api_Tuner_A, sdrplay_api_Update_Tuner_Gr, sdrplay_api_Update_Ext1_None);
        Sleep(900);
        diag_device_snapshot_t s{};
        if (readSnapshot(c, slotId, gen, s)) {
            printOverload("best@59", s.overload);
            if (s.overload.state == DIAG_OVERLOAD_STATE_FRONT_END) {
                check(s.overload.gain_gr_db >= 59 && s.overload.lna_max > 0 &&
                          s.overload.lna_state >= s.overload.lna_max,
                      "FrontEnd requires both attenuation limits");
            }
            if (s.overload.state == DIAG_OVERLOAD_STATE_FRONT_END) sawFront = true;
        }
    } else {
        note("ambient signal below -20 dBFS at max gain: HighInput/FrontEnd not triggered on hardware");
    }
    if (sawHigh) note("HighInput state observed on ambient signal");
    if (sawClip) note("ADC clipping observed on ambient signal");
    else note("ADC clipping (AdcClip) not triggered by ambient signal");
    if (sawFront) note("FrontEnd state observed on ambient signal");
    else note("FrontEnd not triggered: at gRdB=59 the ambient signal is below the overload level");

    std::printf("info API events: overload=%llu gain=%llu, stream blocks=%llu samples=%llu\n",
                static_cast<unsigned long long>(sctx.overloadEvents.load()),
                static_cast<unsigned long long>(sctx.gainEvents.load()),
                static_cast<unsigned long long>(sctx.blocks.load()),
                static_cast<unsigned long long>(sctx.samples.load()));

    // 7. Корректное завершение и освобождение устройства.
    const sdrplay_api_ErrT ue = api.Uninit(dev.dev);
    check(ue == sdrplay_api_Success, "Uninit");
    const sdrplay_api_ErrT re = api.ReleaseDevice(&dev);
    check(re == sdrplay_api_Success, "ReleaseDevice");
    api.Close();
    c.close();

    if (g_fail == 0) {
        std::printf("ALL OK\n");
        return 0;
    }
    std::printf("FAILED: %d\n", g_fail);
    return 1;
}
#else
int main() { return 0; }
#endif
