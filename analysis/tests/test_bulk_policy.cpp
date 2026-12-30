// SPDX-License-Identifier: GPL-3.0-or-later
// Exercise the policy lifecycle on the real transport without opening USB.
#include "service/stream/StreamTransport.h"

#include <cstdio>
#include <cstring>
#include <memory>
#include <vector>

namespace platform = sdrplay::platform;
namespace stream = sdrplay::service::stream;

namespace {
struct Receiver final : platform::UsbDevice {
    int policyResult = 0;
    int failAt = -1;
    int submits = 0;
    int pending = 0;
    bool valid = true;
    int clears = 0;
    int clearResult = 0;
    std::vector<platform::UsbTransfer *> queued;
    int clearHalt(std::uint8_t ep) override
    {
        valid &= pending == 0 && ep == stream::kStreamEndpoint;
        ++clears;
        return clearResult;
    }
    void complete(int code)
    {
        auto *t = queued.back();
        queued.pop_back();
        --pending;
        t->status = code;
        t->callback(*t);
    }
    void drain(int first)
    {
        complete(first);
        while (!queued.empty()) complete(platform::kXferCancelled);
    }
    std::vector<int> policy;

    int controlTransfer(std::uint8_t, std::uint8_t, std::uint16_t, std::uint16_t, std::uint8_t *,
                        std::uint16_t, std::uint32_t) override { return 0; }
    int claimInterface(int) override { return 0; }
    int releaseInterface(int) override { return 0; }
    int setAltSetting(int, int) override { return 0; }

    int setRawBulkIn(int iface, int alt, std::uint8_t endpoint, int length) override
    {
        valid &= pending == 0 && iface == 0 && alt == stream::kBulkAlt && endpoint == stream::kStreamEndpoint;
        policy.push_back(length);
        return policyResult;
    }
    std::unique_ptr<platform::UsbTransfer> allocTransfer(int n) override
    {
        auto x = std::make_unique<platform::UsbTransfer>();
        x->iso.resize(static_cast<std::size_t>(n));
        return x;
    }
    int submitTransfer(platform::UsbTransfer &t) override
    {
        if (t.type == platform::UsbTransferType::Bulk)
            valid &= !policy.empty() && policy.back() == t.length;
        if (submits++ == failAt) return -1;
        queued.push_back(&t);
        ++pending;
        return 0;
    }
    int cancelTransfer(platform::UsbTransfer &t) override
    {
        --pending;
        for (auto &slot : queued) {
            if (slot != &t) continue;
            slot = queued.back();
            queued.pop_back();
            break;
        }
        t.status = platform::kXferCancelled;
        t.callback(t);
        return 0;
    }
};
} // namespace

int main()
{
    const int size = stream::geometryForAlt(stream::kBulkAlt).transferLength;
    Receiver dev;
    stream::StreamTransport transport(&dev);
    stream::StreamTransport::Timing timing{};
    timing.uninitPollMs = timing.uninitTimeoutMs = 1;
    transport.setTiming(timing);
    transport.selectAlt(stream::kBulkAlt);
    if (transport.streamInit() || dev.pending != stream::kRawTransfers) return 1;
    if (transport.stats().maxInFlight != stream::kRawTransfers) return 23;
    auto *read = dev.queued.back();
    if (read->length != size) return 21;
    std::memset(read->buffer, 0, size);
    read->actualLength = size;
    // The reader can be asleep when a full USB queue completes.
    constexpr int burst = stream::kRawTransfers + 1;
    for (int i = 0; i < burst; ++i) dev.complete(platform::kXferCompleted);
    const auto stats = transport.stats();
    if (stats.bytesQueued != static_cast<std::uint64_t>(size) * burst ||
        stats.bytesDropped || stats.overflows || transport.streamUninit()) return 22;
    if (!dev.valid || dev.pending || dev.policy != std::vector<int>{size, 0}) return 2;

    dev.policy.clear();
    transport.selectAlt(1);
    if (transport.streamInit() || transport.streamUninit() || !dev.policy.empty()) return 3;

    transport.selectAlt(stream::kBulkAlt);
    dev.policyResult = platform::UsbDevice::kErrNotSupported;
    if (transport.streamInit() || dev.pending != stream::kNumTransfers || transport.streamUninit() ||
        dev.policy != std::vector<int>{size}) return 4;

    dev.policy.clear();
    dev.policyResult = 0;
    dev.failAt = dev.submits + 2;
    if (!transport.streamInit() || dev.pending || dev.policy != std::vector<int>{size, 0}) return 5;
    if (transport.streamInit() || transport.streamUninit() || !dev.valid || dev.pending) return 6;
    if (dev.policy != std::vector<int>{size, 0, size, 0}) return 7;
    // One STALL plus peer cancellations must not strand an active reader.
    std::uint8_t buf[stream::kPacketBytes]{};
    stream::PacketRing::Spans spans{};
    if (transport.streamInit()) return 8;
    dev.complete(platform::kXferStall);
    dev.complete(platform::kXferCompleted);
    transport.peekPackets(1, 0, spans);
    if (dev.clears || dev.pending != stream::kRawTransfers - 2) return 9;
    while (dev.pending) dev.complete(platform::kXferCancelled);
    if (dev.clears || transport.readPackets(buf, 1, 0) != 0) return 10;
    if (dev.clears != 1 || dev.pending != stream::kRawTransfers || !dev.valid) return 11;
    dev.drain(platform::kXferStall);
    transport.peekPackets(1, 0, spans);
    if (dev.clears != 1 || dev.pending || transport.streamUninit()) return 12;
    if (transport.streamInit()) return 13;
    dev.drain(platform::kXferStall);
    dev.clearResult = -1;
    transport.peekPackets(1, 0, spans);
    if (dev.clears != 2 || dev.pending || transport.streamUninit()) return 14;
    if (transport.streamInit()) return 15;
    dev.clearResult = 0;
    dev.failAt = dev.submits + 3;
    dev.drain(platform::kXferStall);
    transport.readPackets(buf, 1, 0);
    if (dev.pending || dev.clears != 3 || transport.streamUninit()) return 16;
    if (transport.streamInit()) return 17;
    dev.drain(platform::kXferNoDevice);
    if (transport.readPackets(buf, 1, 0) != -1 || dev.clears != 3 || transport.streamUninit()) return 18;
    if (transport.streamInit()) return 19;
    dev.drain(platform::kXferStall);
    if (transport.streamUninit() || dev.clears != 3 || !dev.valid) return 20;
    std::puts("OK: bulk policy, partial startup, bounded STALL recovery, unplug and shutdown");
    return 0;
}
