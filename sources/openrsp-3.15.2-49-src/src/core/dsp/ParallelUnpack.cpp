// SPDX-License-Identifier: GPL-3.0-or-later
// Copyright (C) 2026 the OpenRSP authors
//
// This file is part of OpenRSP.
//
// OpenRSP is free software: you can redistribute it and/or modify it under the
// terms of the GNU General Public License as published by the Free Software
// Foundation, either version 3 of the License, or (at your option) any later
// version.

#include "core/dsp/ParallelUnpack.h"

#include <atomic>
#include <condition_variable>
#include <mutex>
#include <thread>

#if defined(__x86_64__) || defined(__i386__) || defined(_M_X64) || defined(_M_IX86)
#include <immintrin.h>
#define OPENRSP_CPU_RELAX() _mm_pause()
#else
#define OPENRSP_CPU_RELAX() ((void)0)
#endif

namespace sdrplay {
namespace dsp {

struct ParallelUnpackPool::Impl {
    using Fn = ParallelUnpackPool::Fn;
    static constexpr int kThreads = ParallelUnpackPool::kThreads;
    // Pause loops before a helper parks on the condition variable. Only a burst of
    // back-to-back blocks keeps the helpers hot; an idle stream lets them sleep.
    static constexpr int kSpin = 4000;

    std::thread th_[kThreads - 1];
    std::mutex runMtx_; // one run() at a time (defence in depth: one pool per stream thread)
    std::mutex m_;
    std::condition_variable cv_;
    std::atomic<std::uint64_t> seq_{0};
    std::atomic<std::uint64_t> done_[kThreads]{};
    std::atomic<bool> quit_{false};
    Fn fn_ = nullptr;
    void *ctx_ = nullptr;
    int count_ = 0;

    Impl()
    {
        for (int w = 1; w < kThreads; ++w)
            th_[w - 1] = std::thread([this, w] { workerLoop(w); });
    }

    ~Impl()
    {
        {
            std::lock_guard<std::mutex> lk(m_);
            quit_.store(true, std::memory_order_release);
            seq_.fetch_add(1, std::memory_order_release);
        }
        cv_.notify_all();
        for (auto &t : th_) {
            if (t.joinable()) t.join();
        }
    }

    void run(int count, Fn fn, void *ctx)
    {
        if (count <= 0) return;
        std::lock_guard<std::mutex> runLk(runMtx_);
        if (count == 1) {
            fn(ctx, 0);
            return;
        }
        std::uint64_t seq;
        {
            std::lock_guard<std::mutex> lk(m_);
            fn_ = fn;
            ctx_ = ctx;
            count_ = count;
            seq = seq_.load(std::memory_order_relaxed) + 1;
            seq_.store(seq, std::memory_order_release);
        }
        cv_.notify_all();
        for (int i = 0; i < count; i += kThreads) fn(ctx, i);
        for (int w = 1; w < kThreads; ++w) {
            while (done_[w].load(std::memory_order_acquire) != seq) OPENRSP_CPU_RELAX();
        }
    }

    void workerLoop(int w)
    {
        std::uint64_t seen = 0;
        for (;;) {
            std::uint64_t s = seq_.load(std::memory_order_acquire);
            if (s == seen) {
                for (int k = 0; k < kSpin; ++k) {
                    s = seq_.load(std::memory_order_acquire);
                    if (s != seen) break;
                    OPENRSP_CPU_RELAX();
                }
                if (s == seen) {
                    std::unique_lock<std::mutex> lk(m_);
                    cv_.wait(lk, [&] {
                        return quit_.load(std::memory_order_acquire) || seq_.load(std::memory_order_acquire) != seen;
                    });
                    s = seq_.load(std::memory_order_acquire);
                    if (quit_.load(std::memory_order_acquire)) return;
                }
            }
            if (quit_.load(std::memory_order_acquire)) return;
            seen = s;
            Fn f = fn_;
            void *c = ctx_;
            const int n = count_;
            for (int i = w; i < n; i += kThreads) f(c, i);
            done_[w].store(seen, std::memory_order_release);
        }
    }
};

ParallelUnpackPool::ParallelUnpackPool() : impl_(std::make_unique<Impl>()) {}

ParallelUnpackPool::~ParallelUnpackPool() = default;

void ParallelUnpackPool::run(int count, Fn fn, void *ctx)
{
    impl_->run(count, fn, ctx);
}

} // namespace dsp
} // namespace sdrplay
