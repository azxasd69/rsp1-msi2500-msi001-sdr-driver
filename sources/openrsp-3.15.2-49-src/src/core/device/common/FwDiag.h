#pragma once

#include <cstdint>

namespace sdrplay {
namespace device {
namespace rsp1b {
class Io;
}
namespace fwdiag {

enum : std::uint8_t {
    kReqInfo = 0x4C,
    kReqStatus = 0x4D,
    kReqStats = 0x4E,
    kReqLog = 0x4F,
    kReqSelfTest = 0x50,
    kReqBatch = 0x51,
    kReqUnlock = 0x5B,
    kReqLock = 0x5C,
};

constexpr std::uint8_t kMagic = 0xD1;
constexpr std::uint8_t kProto = 1;

constexpr std::uint16_t kFeatTimeouts = 0x0001;
constexpr std::uint16_t kFeatInfo = 0x0002;
constexpr std::uint16_t kFeatStats = 0x0004;
constexpr std::uint16_t kFeatLog = 0x0008;
constexpr std::uint16_t kFeatSelfTest = 0x0010;
constexpr std::uint16_t kFeatBatch = 0x0020;
constexpr std::uint16_t kFeatEepromWrite = 0x0040;
constexpr std::uint16_t kFeatDev = 0x0080;
constexpr std::uint16_t kFeatProfile = 0x0100;

constexpr std::uint32_t kUnlockCookie = 0x4F525350u;
constexpr std::uint8_t kCtrlTimeoutMs = 200;

struct Info {
    bool valid = false;
    std::uint8_t variant = 0;
    std::uint8_t proto = 0;
    std::uint16_t features = 0;
    std::uint16_t batchAddr = 0;
    std::uint8_t batchMax = 0;
    std::uint8_t logEntries = 0;
    std::uint8_t logTotal = 0;
    std::uint16_t bcdDevice = 0;
};

struct Status {
    std::uint8_t brStatus = 0;
    std::uint8_t brStraps = 0;
    std::uint8_t brSpirx = 0;
    std::uint8_t gpioShadow[4] = {};
    std::uint8_t adcpllShadow[4] = {};
    std::uint8_t usbFlags = 0;
    std::uint8_t curAlt = 0;
    std::uint8_t curConfig = 0;
    std::uint8_t ep0State = 0;
    std::uint8_t ep0Src = 0;
    std::uint8_t selfTest = 0;
    std::uint8_t lastError = 0;
};

struct Stats {
    std::uint32_t ticks = 0;
    std::uint16_t ep0Setup = 0;
    std::uint16_t vendorReq = 0;
    std::uint16_t stdReq = 0;
    std::uint8_t reset = 0;
    std::uint8_t suspend = 0;
    std::uint8_t resume = 0;
    std::uint8_t spiTimeout = 0;
    std::uint8_t ep0Stall = 0;
    std::uint8_t unknownReq = 0;
    std::uint8_t eepromErr = 0;
    std::uint8_t lastError = 0;
    std::uint8_t selfTest = 0;
    std::uint8_t flags = 0;
    std::uint16_t maxUsbIsr = 0;
    std::uint8_t ep1Txcsr = 0;
    std::uint8_t ep1Underrun = 0;
};

struct LogEntry {
    std::uint8_t type = 0;
    std::uint8_t code = 0;
    std::uint16_t arg = 0;
    std::uint16_t ticks = 0;
};

struct Log {
    std::uint8_t head = 0;
    std::uint8_t count = 0;
    LogEntry entries[5] = {};
};

class FwDiag {
public:
    explicit FwDiag(rsp1b::Io &io);
    FwDiag(const FwDiag &) = delete;
    FwDiag &operator=(const FwDiag &) = delete;

    void reset();
    int probe();
    bool valid() const { return info_.valid; }
    bool has(std::uint16_t bit) const { return info_.valid && (info_.features & bit) != 0; }
    const Info &info() const { return info_; }

    int getStatus(Status &out);
    int getStats(Stats &out);
    int getLog(Log &out);
    int clearLog();
    int selfTest(std::uint8_t mask, std::uint8_t &pass, std::uint8_t &run);
    int unlock();
    int lock();

private:
    int controlIn(std::uint8_t req, std::uint16_t wValue, std::uint16_t wIndex, std::uint8_t *out,
                  std::uint16_t len);
    int controlOut(std::uint8_t req, std::uint16_t wValue, std::uint16_t wIndex);

    rsp1b::Io &io_;
    Info info_{};
    bool unlocked_ = false;
};

} // namespace fwdiag
} // namespace device
} // namespace sdrplay
