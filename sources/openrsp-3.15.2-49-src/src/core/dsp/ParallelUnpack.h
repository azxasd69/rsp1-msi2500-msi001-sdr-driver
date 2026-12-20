// SPDX-License-Identifier: GPL-3.0-or-later
// Copyright (C) 2026 the OpenRSP authors
//
// This file is part of OpenRSP.
//
// OpenRSP is free software: you can redistribute it and/or modify it under the
// terms of the GNU General Public License as published by the Free Software
// Foundation, either version 3 of the License, or (at your option) any later
// version.

// Four-thread pool for the packet-unpack stage of StreamProcessor::processBlock.
// One pool per StreamProcessor (per device / stream thread), not a process-wide
// singleton: several devices in one service each get their own helpers and the
// pool is destroyed (threads joined) with its StreamProcessor. The unpack kernels
// are stateless per packet, so the packets of one block can be converted to xi/xq
// in parallel. The calling (stream) thread participates as worker 0; helpers wait
// with a short spin and then on a condition variable, so an idle stream does not
// burn cores. Every helper executes the same kernel as the serial path, so the
// result is bit-identical. run() is serialized by an internal mutex.
#pragma once

#include <cstdint>
#include <memory>

namespace sdrplay {
namespace dsp {

class ParallelUnpackPool {
public:
    static constexpr int kThreads = 4;
    using Fn = void (*)(void *ctx, int i);

    ParallelUnpackPool();
    ~ParallelUnpackPool();
    ParallelUnpackPool(const ParallelUnpackPool &) = delete;
    ParallelUnpackPool &operator=(const ParallelUnpackPool &) = delete;

    // Calls fn(ctx, i) for i in [0, count): the calling thread takes i = 0, kThreads,
    // ... and the helpers take the rest (stride kThreads). Returns when all are done.
    void run(int count, Fn fn, void *ctx);

private:
    struct Impl;
    std::unique_ptr<Impl> impl_;
};

} // namespace dsp
} // namespace sdrplay
