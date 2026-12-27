// SPDX-License-Identifier: GPL-3.0-or-later
// Check every runnable SIMD unpacker against the scalar implementation.
#include "core/dsp/Kernels.h"

#include <array>
#include <cstdio>

int main()
{
    using namespace sdrplay::dsp;
    std::array<std::uint8_t, 1024> packet{};
    std::uint32_t state = 1;
    for (auto &byte : packet) {
        state = state * 1664525u + 1013904223u;
        byte = static_cast<std::uint8_t>(state >> 24);
    }

    for (const Kernels *table : availableKernels()) {
        std::printf("Checking %s\\n", table->name);
        for (int format = 0; format < kPacketFormatCount; ++format) {
            std::array<std::int16_t, 504> refI{}, refQ{}, i{}, q{};
            scalarKernels().unpack[format](packet.data(), refI.data(), refQ.data());
            table->unpack[format](packet.data(), i.data(), q.data());
            if (i != refI || q != refQ) {
                std::printf("Unpack mismatch for format %d\\n", format);
                return 1;
            }
        }
    }
    return 0;
}
