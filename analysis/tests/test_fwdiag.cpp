#include "core/device/common/FwDiag.h"
#include "core/device/rsp1b/Rsp1bProtocol.h"

#include <cstdio>
#include <deque>
#include <vector>

namespace {

int failures = 0;

void check(bool ok, const char *what)
{
    if (!ok) {
        std::printf("FAIL: %s\n", what);
        ++failures;
    }
}

std::vector<std::uint8_t> bytes(std::initializer_list<unsigned> v)
{
    std::vector<std::uint8_t> out;
    for (unsigned x : v) out.push_back(static_cast<std::uint8_t>(x));
    return out;
}

struct Reply {
    std::vector<std::uint8_t> data;
    int rc = 0;
};

struct FakeIo : sdrplay::device::rsp1b::Io {
    std::deque<Reply> replies;
    int calls = 0;
    sdrplay::device::rsp1b::ControlTransfer last{};

    int control(sdrplay::device::rsp1b::ControlTransfer &t) override
    {
        ++calls;
        last = t;
        if (replies.empty()) return 1;
        Reply r = replies.front();
        replies.pop_front();
        if (r.rc != 0) return r.rc;
        const std::size_t n = r.data.size() < t.data.size() ? r.data.size() : t.data.size();
        for (std::size_t i = 0; i < n; ++i) t.data[i] = r.data[i];
        return 0;
    }
};

using sdrplay::device::fwdiag::FwDiag;

void testProbeInfo()
{
    FakeIo io;
    io.replies.push_back({bytes({0xD1, 1, 2, 0x47, 0x00, 0x34, 0x12, 0x75, 32, 0x02, 0x03, 0}), 0});
    FwDiag d(io);
    check(d.probe() == 0, "probe ok");
    check(d.valid(), "probe valid");
    check(d.info().proto == 1 && d.info().variant == 2, "proto/variant");
    check(d.info().features == 0x0047, "features");
    check(d.info().batchAddr == 0x1234, "batchAddr");
    check(d.info().batchMax == 5 && d.info().logEntries == 7, "nibbles");
    check(d.info().logTotal == 32, "logTotal");
    check(d.info().bcdDevice == 0x0302, "bcdDevice");
    check(io.last.bmRequestType == 0xC0 && io.last.bRequest == 0x4C, "GET_INFO request");
    check(io.last.wLength == 12 && io.last.timeoutMs == 200, "GET_INFO length/timeout");
}

void testStatusStats()
{
    FakeIo io;
    io.replies.push_back({bytes({0xD1, 1, 2, 0x47, 0, 0x10, 0, 0, 32, 0x02, 0x03, 0}), 0});
    FwDiag d(io);
    check(d.probe() == 0, "probe for status");

    io.replies.push_back({bytes({0x31, 0x0B, 0xFF, 8, 0x80, 0x62, 0, 3, 7, 0x89, 1, 0x12, 1, 1, 0, 0, 0x5A, 0x07}), 0});
    sdrplay::device::fwdiag::Status st;
    check(d.getStatus(st) == 0, "getStatus ok");
    check(st.brStatus == 0x31 && st.brStraps == 0x0B && st.brSpirx == 0xFF, "status basics");
    check(st.gpioShadow[0] == 8 && st.gpioShadow[3] == 0, "gpio shadow");
    check(st.adcpllShadow[0] == 3 && st.adcpllShadow[3] == 1, "adcpll shadow");
    check(st.usbFlags == 0x12 && st.curAlt == 1 && st.curConfig == 1 && st.ep0State == 0 && st.ep0Src == 0, "status usb");
    check(st.selfTest == 0x5A && st.lastError == 7, "status tail");
    check(io.last.bRequest == 0x4D && io.last.wLength == 18 && io.last.timeoutMs == 200, "status request");

    io.replies.push_back({bytes({0x11, 0x22, 0x33, 0x44, 17, 0, 2, 0, 3, 0, 1, 2, 3, 4, 5, 6, 7, 9, 0x0F, 0x01,
                                 0x22, 0x00, 0x44, 0x19}), 0});
    sdrplay::device::fwdiag::Stats ss;
    check(d.getStats(ss) == 0, "getStats ok");
    check(ss.ticks == 0x44332211u, "ticks");
    check(ss.ep0Setup == 17 && ss.vendorReq == 2 && ss.stdReq == 3, "counters16");
    check(ss.reset == 1 && ss.suspend == 2 && ss.resume == 3 && ss.spiTimeout == 4 && ss.ep0Stall == 5 &&
              ss.unknownReq == 6 && ss.eepromErr == 7 && ss.lastError == 9,
          "counters8");
    check(ss.selfTest == 0x0F && ss.flags == 0x01 && ss.maxUsbIsr == 0x22, "stats mid");
    check(ss.ep1Txcsr == 0x44 && ss.ep1Underrun == 0x19, "ep1 telemetry");
    check(io.last.bRequest == 0x4E && io.last.wLength == 24 && io.last.timeoutMs == 200, "stats request");
}

void testFeatureGates()
{
    FakeIo io;
    io.replies.push_back({bytes({0xD1, 1, 2, 0x47, 0, 0x10, 0, 0, 32, 0x02, 0x03, 0}), 0});
    FwDiag d(io);
    check(d.probe() == 0, "probe diag1");
    const int base = io.calls;
    sdrplay::device::fwdiag::Log lg;
    check(d.getLog(lg) == 1, "log gated");
    check(d.clearLog() == 1, "clear gated");
    std::uint8_t pass = 0, run = 0;
    check(d.selfTest(0, pass, run) == 1, "selftest gated");
    check(io.calls == base, "no usb for gated requests");

    FakeIo io2;
    io2.replies.push_back({bytes({0xD1, 1, 2, 0x7F, 0, 0x10, 0, 0x75, 32, 0x02, 0x03, 0}), 0});
    FwDiag d2(io2);
    check(d2.probe() == 0, "probe diag2");
    io2.replies.push_back({bytes({2, 1, 1, 5, 1, 2, 10, 0, 3, 2, 0, 0, 0, 0,
                                  0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0}), 0});
    check(d2.getLog(lg) == 0, "getLog diag2");
    check(lg.head == 2 && lg.count == 1 && lg.entries[0].type == 1 && lg.entries[0].code == 5 &&
              lg.entries[0].arg == 0x0201 && lg.entries[0].ticks == 0x000A,
          "log entry0");
    check(lg.entries[1].type == 3 && lg.entries[1].code == 2, "log entry1");
    check(io2.last.bRequest == 0x4F && io2.last.wLength == 32, "log request");

    io2.replies.push_back({bytes({0x0F, 0x0D}), 0});
    pass = 0;
    run = 0;
    check(d2.selfTest(0xFF, pass, run) == 0, "selftest diag2");
    check(io2.last.bRequest == 0x50 && io2.last.wValue == 0x1F && io2.last.wLength == 2, "selftest request mask");
    check(pass == 0x0F && run == 0x0D, "selftest reply");
}

void testUnlock()
{
    FakeIo io;
    io.replies.push_back({bytes({0xD1, 1, 2, 0x47, 0, 0x10, 0, 0, 32, 0x02, 0x03, 0}), 0});
    FwDiag d(io);
    check(d.probe() == 0, "probe unlock");
    io.replies.push_back({{}, 0});
    check(d.unlock() == 0, "unlock ack");
    check(io.last.bmRequestType == 0x40 && io.last.bRequest == 0x5B && io.last.wValue == 0x5350 &&
              io.last.wIndex == 0x4F52 && io.last.wLength == 0 && io.last.timeoutMs == 200,
          "unlock fields");
    io.replies.push_back({{}, 0});
    check(d.lock() == 0, "lock ack");
    check(io.last.bRequest == 0x5C && io.last.bmRequestType == 0x40, "lock fields");
}

void testOldFirmware()
{
    FakeIo io;
    io.replies.push_back({{}, 1});
    FwDiag d(io);
    check(d.probe() == 1, "probe stale fails");
    check(!d.valid(), "invalid after failed probe");
    const int calls = io.calls;
    sdrplay::device::fwdiag::Stats ss;
    sdrplay::device::fwdiag::Status st;
    check(d.getStats(ss) == 1 && d.getStatus(st) == 1, "no requests without probe");
    check(io.calls == calls, "no usb for invalid diag");
    d.reset();
    check(!d.valid(), "reset clears");
}

} // namespace

int main()
{
    testProbeInfo();
    testStatusStats();
    testFeatureGates();
    testUnlock();
    testOldFirmware();
    if (failures == 0)
        std::printf("OK: all FwDiag tests passed\n");
    else
        std::printf("FAILED: %d check(s)\n", failures);
    return failures == 0 ? 0 : 1;
}
