#include "core/device/common/FwDiag.h"

#include "core/device/rsp1b/Rsp1bProtocol.h"

#include <algorithm>

namespace sdrplay {
namespace device {
namespace fwdiag {
namespace {

std::uint16_t rd16(const std::uint8_t *p) { return static_cast<std::uint16_t>(p[0] | std::uint16_t(p[1]) << 8); }

std::uint32_t rd32(const std::uint8_t *p)
{
    return static_cast<std::uint32_t>(p[0]) | static_cast<std::uint32_t>(p[1]) << 8 |
           static_cast<std::uint32_t>(p[2]) << 16 | static_cast<std::uint32_t>(p[3]) << 24;
}

} // namespace

FwDiag::FwDiag(rsp1b::Io &io) : io_(io) {}

void FwDiag::reset()
{
    info_ = Info{};
    unlocked_ = false;
}

int FwDiag::controlIn(std::uint8_t req, std::uint16_t wValue, std::uint16_t wIndex, std::uint8_t *out,
                      std::uint16_t len)
{
    if (len > rsp1b::ControlTransfer{}.data.size()) return 1;
    rsp1b::ControlTransfer t;
    t.bmRequestType = 0xC0;
    t.bRequest = req;
    t.wValue = wValue;
    t.wIndex = wIndex;
    t.wLength = len;
    t.timeoutMs = kCtrlTimeoutMs;
    if (io_.control(t) != 0) return 1;
    std::copy_n(t.data.begin(), len, out);
    return 0;
}

int FwDiag::controlOut(std::uint8_t req, std::uint16_t wValue, std::uint16_t wIndex)
{
    rsp1b::ControlTransfer t;
    t.bmRequestType = 0x40;
    t.bRequest = req;
    t.wValue = wValue;
    t.wIndex = wIndex;
    t.wLength = 0;
    t.timeoutMs = kCtrlTimeoutMs;
    return io_.control(t) == 0 ? 0 : 1;
}

int FwDiag::probe()
{
    info_ = Info{};
    unlocked_ = false;
    std::uint8_t b[12] = {};
    if (controlIn(kReqInfo, 0, 0, b, sizeof b) != 0) return 1;
    if (b[0] != kMagic || b[1] != kProto) return 1;
    Info info;
    info.valid = true;
    info.proto = b[1];
    info.variant = b[2];
    info.features = rd16(b + 3);
    info.batchAddr = rd16(b + 5);
    info.batchMax = static_cast<std::uint8_t>(b[7] & 0x0F);
    info.logEntries = static_cast<std::uint8_t>(b[7] >> 4);
    info.logTotal = b[8];
    info.bcdDevice = rd16(b + 9);
    info_ = info;
    return 0;
}

int FwDiag::getStatus(Status &out)
{
    if (!valid()) return 1;
    std::uint8_t b[18] = {};
    if (controlIn(kReqStatus, 0, 0, b, sizeof b) != 0) return 1;
    Status s;
    s.brStatus = b[0];
    s.brStraps = b[1];
    s.brSpirx = b[2];
    for (int i = 0; i < 4; ++i) {
        s.gpioShadow[i] = b[3 + i];
        s.adcpllShadow[i] = b[7 + i];
    }
    s.usbFlags = b[11];
    s.curAlt = b[12];
    s.curConfig = b[13];
    s.ep0State = b[14];
    s.ep0Src = b[15];
    s.selfTest = b[16];
    s.lastError = b[17];
    out = s;
    return 0;
}

int FwDiag::getStats(Stats &out)
{
    if (!valid()) return 1;
    std::uint8_t b[24] = {};
    if (controlIn(kReqStats, 0, 0, b, sizeof b) != 0) return 1;
    Stats s;
    s.ticks = rd32(b);
    s.ep0Setup = rd16(b + 4);
    s.vendorReq = rd16(b + 6);
    s.stdReq = rd16(b + 8);
    s.reset = b[10];
    s.suspend = b[11];
    s.resume = b[12];
    s.spiTimeout = b[13];
    s.ep0Stall = b[14];
    s.unknownReq = b[15];
    s.eepromErr = b[16];
    s.lastError = b[17];
    s.selfTest = b[18];
    s.flags = b[19];
    s.maxUsbIsr = rd16(b + 20);
    s.ep1Txcsr = b[22];
    s.ep1Underrun = b[23];
    out = s;
    return 0;
}

int FwDiag::getLog(Log &out)
{
    if (!has(kFeatLog)) return 1;
    std::uint8_t b[32] = {};
    if (controlIn(kReqLog, 0, 0, b, sizeof b) != 0) return 1;
    Log l;
    l.head = b[0];
    l.count = b[1];
    if (l.head >= 5 || l.count > 5) return 1;
    for (int i = 0; i < 5; ++i) {
        const std::uint8_t *e = b + 2 + 6 * i;
        l.entries[i].type = e[0];
        l.entries[i].code = e[1];
        l.entries[i].arg = rd16(e + 2);
        l.entries[i].ticks = rd16(e + 4);
    }
    out = l;
    return 0;
}

int FwDiag::clearLog()
{
    if (!has(kFeatLog)) return 1;
    return controlOut(kReqLog, 1, 0);
}

int FwDiag::selfTest(std::uint8_t mask, std::uint8_t &pass, std::uint8_t &run)
{
    if (!has(kFeatSelfTest)) return 1;
    std::uint8_t b[2] = {};
    if (controlIn(kReqSelfTest, static_cast<std::uint16_t>(mask & 0x1F), 0, b, sizeof b) != 0) return 1;
    pass = b[0];
    run = b[1];
    return 0;
}

int FwDiag::unlock()
{
    if (controlOut(kReqUnlock, static_cast<std::uint16_t>(kUnlockCookie & 0xFFFFu),
                   static_cast<std::uint16_t>(kUnlockCookie >> 16)) != 0)
        return 1;
    unlocked_ = true;
    return 0;
}

int FwDiag::lock()
{
    const int r = controlOut(kReqLock, 0, 0);
    unlocked_ = false;
    return r;
}

} // namespace fwdiag
} // namespace device
} // namespace sdrplay
