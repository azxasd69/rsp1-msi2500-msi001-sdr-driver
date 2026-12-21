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

#include "core/dsp/NotchBank.h"
#include "core/dsp/DefaultNotchLines.h"

#include <algorithm>
#include <atomic>
#include <cctype>
#include <cmath>
#include <condition_variable>
#include <cstdio>
#include <cstdlib>
#include <filesystem>
#include <fstream>
#include <mutex>
#include <system_error>
#include <thread>
#include <utility>

#if defined(__SSE2__) || defined(_M_X64) || (defined(_M_IX86_FP) && _M_IX86_FP >= 2)
#include <emmintrin.h>
#define OPENRSP_NOTCH_SSE2 1
#endif

namespace sdrplay::dsp {
namespace {
constexpr double kPi = 3.14159265358979323846;
constexpr std::size_t kMaxLines = kMaxNotchLines;

std::string formatNumber(double v)
{
    char buf[64];
    if (std::isfinite(v) && v == std::trunc(v) && std::fabs(v) < 1e15) {
        std::snprintf(buf, sizeof buf, "%.0f", v);
    } else {
        std::snprintf(buf, sizeof buf, "%.17g", v);
    }
    return buf;
}

std::mutex g_mutex;
NotchConfig g_cfg;
std::uint64_t g_epoch = 1;

std::string trim(const std::string &s)
{
    std::size_t a = 0;
    while (a < s.size() && std::isspace(static_cast<unsigned char>(s[a]))) ++a;
    std::size_t b = s.size();
    while (b > a && std::isspace(static_cast<unsigned char>(s[b - 1]))) --b;
    return s.substr(a, b - a);
}

bool parseDouble(const std::string &s, double &v)
{
    if (s.empty()) return false;
    char *end = nullptr;
    v = std::strtod(s.c_str(), &end);
    return end && *end == '\0' && std::isfinite(v);
}

bool parseBool(const std::string &s, bool &v)
{
    if (s == "1" || s == "true" || s == "on") {
        v = true;
        return true;
    }
    if (s == "0" || s == "false" || s == "off") {
        v = false;
        return true;
    }
    return false;
}
} // namespace

NotchConfig defaultNotchConfig()
{
    NotchConfig cfg;
    cfg.enabled = true;
    cfg.bandwidthHz = 100.0;
    cfg.rfHz.assign(kDefaultNotchRfHz, kDefaultNotchRfHz + kDefaultNotchRfHzCount);
    return cfg;
}

void setNotchConfig(const NotchConfig &cfg)
{
    std::lock_guard<std::mutex> l(g_mutex);
    g_cfg = cfg;
    ++g_epoch;
}

NotchConfigSnapshot notchConfigSnapshot()
{
    std::lock_guard<std::mutex> l(g_mutex);
    return NotchConfigSnapshot{g_cfg, g_epoch};
}

bool validateNotchConfig(const NotchConfig &cfg, std::string &err)
{
    if (!std::isfinite(cfg.bandwidthHz) || cfg.bandwidthHz <= 0.0 || cfg.bandwidthHz > 100000.0) {
        err = "bad bandwidth_hz";
        return false;
    }
    const std::size_t total = cfg.offsetsHz.size() + cfg.rfHz.size();
    if (total > kMaxLines) {
        err = "too many notch lines (max " + std::to_string(kMaxLines) + ")";
        return false;
    }
    for (double v : cfg.offsetsHz) {
        if (!std::isfinite(v)) {
            err = "bad offset_hz";
            return false;
        }
    }
    for (double v : cfg.rfHz) {
        if (!std::isfinite(v) || v <= 0.0) {
            err = "bad rf_hz";
            return false;
        }
    }
    if (cfg.enabled && total == 0) {
        err = "enabled but no offset_hz/rf_hz lines";
        return false;
    }
    return true;
}

bool formatNotchConfig(const NotchConfig &cfg, std::string &out, std::string &err)
{
    if (!validateNotchConfig(cfg, err)) return false;
    out.clear();
    out += "# OpenRSP notch bank configuration\n";
    out += "enabled = ";
    out += cfg.enabled ? "1\n" : "0\n";
    out += "bandwidth_hz = " + formatNumber(cfg.bandwidthHz) + "\n";
    for (double v : cfg.offsetsHz) out += "offset_hz = " + formatNumber(v) + "\n";
    for (double v : cfg.rfHz) out += "rf_hz = " + formatNumber(v) + "\n";
    return true;
}

bool sameNotchConfig(const NotchConfig &a, const NotchConfig &b)
{
    return a.enabled == b.enabled && a.bandwidthHz == b.bandwidthHz && a.offsetsHz == b.offsetsHz &&
           a.rfHz == b.rfHz;
}

bool saveNotchConfigFile(const std::string &path, const NotchConfig &cfg, std::string &err)
{
    std::string text;
    if (!formatNotchConfig(cfg, text, err)) return false;
    if (path.empty()) {
        err = "empty config path";
        return false;
    }
    namespace fs = std::filesystem;
    const fs::path target = fs::path(std::u8string(path.begin(), path.end()));
    std::error_code ec;
    if (target.has_parent_path()) {
        fs::create_directories(target.parent_path(), ec);
        if (ec) {
            err = "cannot create directory " + target.parent_path().string() + ": " + ec.message();
            return false;
        }
    }
    static std::atomic<std::uint64_t> tmpCounter{0};
    const fs::path tmp = target.parent_path() /
                         (target.filename().string() + ".tmp." +
                          std::to_string(std::hash<std::thread::id>{}(std::this_thread::get_id())) + "-" +
                          std::to_string(++tmpCounter));
    {
        std::ofstream out(tmp, std::ios::binary | std::ios::trunc);
        if (!out) {
            err = "cannot open " + tmp.string();
            return false;
        }
        out.write(text.data(), static_cast<std::streamsize>(text.size()));
        out.flush();
        if (!out.good()) {
            err = "write failed: " + tmp.string();
            out.close();
            fs::remove(tmp, ec);
            return false;
        }
    }
    // Обратная проверка: записанный файл обязан читаться парсером и давать тот же конфиг.
    NotchConfig check;
    if (!loadNotchConfigFile(tmp.string(), check, err)) {
        err = "verify failed: " + err;
        fs::remove(tmp, ec);
        return false;
    }
    if (!sameNotchConfig(check, cfg)) {
        err = "verify failed: parsed config differs";
        fs::remove(tmp, ec);
        return false;
    }
    ec.clear();
    fs::rename(tmp, target, ec);
    if (ec) {
        // Не удаляем исходный файл до успешной замены: если rename не перезаписал цель,
        // пробуем копированием поверх (при ошибке старый конфиг остаётся на месте).
        std::error_code ec2;
        fs::copy_file(tmp, target, fs::copy_options::overwrite_existing, ec2);
        if (ec2) {
            err = "cannot replace " + path + ": " + ec2.message();
            fs::remove(tmp, ec);
            return false;
        }
        fs::remove(tmp, ec2);
    }
    return true;
}

bool loadNotchConfigFile(const std::string &path, NotchConfig &cfg, std::string &err)
{
    cfg = NotchConfig{};
    namespace fs = std::filesystem;
    std::ifstream in(fs::path(std::u8string(path.begin(), path.end())));
    if (!in) {
        err = "cannot open " + path;
        return false;
    }
    std::string raw;
    int lineNo = 0;
    while (std::getline(in, raw)) {
        ++lineNo;
        const std::size_t hash = raw.find('#');
        if (hash != std::string::npos) raw.erase(hash);
        const std::string line = trim(raw);
        if (line.empty()) continue;
        const std::size_t eq = line.find('=');
        if (eq == std::string::npos) {
            err = "line " + std::to_string(lineNo) + ": missing '='";
            return false;
        }
        const std::string key = trim(line.substr(0, eq));
        const std::string val = trim(line.substr(eq + 1));
        if (key == "enabled") {
            if (!parseBool(val, cfg.enabled)) {
                err = "line " + std::to_string(lineNo) + ": bad enabled value";
                return false;
            }
        } else if (key == "bandwidth_hz") {
            double v = 0.0;
            if (!parseDouble(val, v) || v <= 0.0 || v > 100000.0) {
                err = "line " + std::to_string(lineNo) + ": bad bandwidth_hz";
                return false;
            }
            cfg.bandwidthHz = v;
        } else if (key == "offset_hz") {
            double v = 0.0;
            if (!parseDouble(val, v)) {
                err = "line " + std::to_string(lineNo) + ": bad offset_hz";
                return false;
            }
            if (cfg.offsetsHz.size() + cfg.rfHz.size() >= kMaxLines) {
                err = "too many notch lines (max " + std::to_string(kMaxLines) + ")";
                return false;
            }
            cfg.offsetsHz.push_back(v);
        } else if (key == "rf_hz") {
            double v = 0.0;
            if (!parseDouble(val, v) || v <= 0.0) {
                err = "line " + std::to_string(lineNo) + ": bad rf_hz";
                return false;
            }
            if (cfg.offsetsHz.size() + cfg.rfHz.size() >= kMaxLines) {
                err = "too many notch lines (max " + std::to_string(kMaxLines) + ")";
                return false;
            }
            cfg.rfHz.push_back(v);
        } else {
            err = "line " + std::to_string(lineNo) + ": unknown key '" + key + "'";
            return false;
        }
    }
    if (cfg.enabled && cfg.offsetsHz.empty() && cfg.rfHz.empty()) {
        err = "enabled but no offset_hz/rf_hz lines";
        return false;
    }
    return true;
}

void NotchBank::configure(double fsHz, double rfHz, bool reset)
{
    const NotchConfigSnapshot snap = notchConfigSnapshot();
    const bool rfChanged = hasRf_ && rfHz != rfHz_;
    if (!reset && configured_ && fsHz == fsHz_ && snap.epoch == epoch_ && !rfChanged) return;

    lines_.clear();
    hasRf_ = !snap.cfg.rfHz.empty();
    if (snap.cfg.enabled && std::isfinite(fsHz) && fsHz > 0.0) {
        const double bw = (std::isfinite(snap.cfg.bandwidthHz) && snap.cfg.bandwidthHz > 0.0)
                              ? snap.cfg.bandwidthHz
                              : 100.0;
        std::vector<double> used;
        auto addOffset = [&](double off) {
            if (!std::isfinite(off)) return;
            const double a = std::fabs(off);
            if (a < 500.0 || a >= fsHz * 0.5) return;
            for (double u : used)
                if (std::fabs(u - a) < 0.5) return;
            if (lines_.size() >= kMaxLines) return;
            used.push_back(a);
            const double w0 = 2.0 * kPi * a / fsHz;
            const double sw = std::sin(w0);
            const double half = std::min(bw * 0.5, a * 0.99);
            double alpha;
            if (half > 0.0 && sw > 1e-9) {
                const double bwOct = std::log2((a + half) / (a - half));
                alpha = sw * std::sinh((std::log(2.0) * 0.5) * bwOct * w0 / sw);
            } else {
                alpha = sw / (2.0 * std::max(a / bw, 0.5));
            }
            const double cw = std::cos(w0);
            const double inv = 1.0 / (1.0 + alpha);
            Line ln;
            ln.b0 = inv;
            ln.b1 = -2.0 * cw * inv;
            ln.b2 = inv;
            ln.a1 = ln.b1;
            ln.a2 = (1.0 - alpha) * inv;
            lines_.push_back(ln);
        };
        for (double off : snap.cfg.offsetsHz) addOffset(off);
        if (std::isfinite(rfHz) && rfHz > 0.0)
            for (double f : snap.cfg.rfHz) addOffset(f - rfHz);
    }
    fsHz_ = fsHz;
    rfHz_ = rfHz;
    epoch_ = snap.epoch;
    configured_ = true;
}

struct NotchBank::Worker {
    struct Job {
        std::int16_t *xi = nullptr;
        std::int16_t *xq = nullptr;
        std::uint32_t n = 0;
    };

    explicit Worker(NotchBank *owner) : owner_(owner), thread_([this] { loop(); }) {}

    ~Worker() { stop(); }

    void stop()
    {
        {
            std::lock_guard<std::mutex> lk(m_);
            quit_ = true;
        }
        cvWork_.notify_all();
        if (thread_.joinable()) thread_.join();
    }

    void run(std::int16_t *xi, std::int16_t *xq, std::uint32_t n)
    {
        std::unique_lock<std::mutex> lk(m_);
        job_ = Job{xi, xq, n};
        hasJob_ = true;
        done_ = false;
        cvWork_.notify_one();
        cvDone_.wait(lk, [this] { return done_; });
    }

private:
    void loop()
    {
        for (;;) {
            Job j;
            {
                std::unique_lock<std::mutex> lk(m_);
                cvWork_.wait(lk, [this] { return quit_ || hasJob_; });
                if (quit_) return;
                j = job_;
                hasJob_ = false;
            }
            owner_->processLines(j.xi, j.xq, j.n);
            {
                std::lock_guard<std::mutex> lk(m_);
                done_ = true;
            }
            cvDone_.notify_one();
        }
    }

    NotchBank *owner_;
    std::mutex m_;
    std::condition_variable cvWork_;
    std::condition_variable cvDone_;
    std::thread thread_;
    Job job_{};
    bool hasJob_ = false;
    bool done_ = false;
    bool quit_ = false;
};

NotchBank::NotchBank() = default;

NotchBank::~NotchBank() { worker_.reset(); }

void NotchBank::startWorker()
{
    if (worker_) return;
    try {
        worker_ = std::make_unique<Worker>(this);
    } catch (...) {
        worker_.reset();
    }
}

void NotchBank::process(std::int16_t *xi, std::int16_t *xq, std::uint32_t n)
{
    if (lines_.empty() || n == 0) return;
    if (!worker_) startWorker();
    if (worker_) worker_->run(xi, xq, n);
    else processLines(xi, xq, n);
}

void NotchBank::processLines(std::int16_t *xi, std::int16_t *xq, std::uint32_t n)
{
    if (lines_.empty() || n == 0) return;
    scratch_.resize(std::size_t(n) * 2);
    double *buf = scratch_.data();
    for (std::uint32_t k = 0; k < n; ++k) {
        buf[2 * k] = static_cast<double>(xi[k]);
        buf[2 * k + 1] = static_cast<double>(xq[k]);
    }
    for (Line &ln : lines_) {
        const double b0 = ln.b0;
        const double a1 = ln.a1; // b1 == a1 for the notch biquad
        const double a2 = ln.a2; // b2 == b0 for the notch biquad
        // Transposed form rewritten so the sample-to-sample recurrence is only
        // one multiply + one subtract; b1 == a1 and b2 == b0 make this possible.
        const double c1 = a1 * (1.0 - b0);
        const double c2 = b0 * (1.0 - a2);
#ifdef OPENRSP_NOTCH_SSE2
        __m128d s1 = _mm_set_pd(ln.s1q, ln.s1i);
        __m128d s2 = _mm_set_pd(ln.s2q, ln.s2i);
        const __m128d vb0 = _mm_set1_pd(b0);
        const __m128d va1 = _mm_set1_pd(a1);
        const __m128d va2 = _mm_set1_pd(a2);
        const __m128d vc1 = _mm_set1_pd(c1);
        const __m128d vc2 = _mm_set1_pd(c2);
        for (std::uint32_t k = 0; k < n; ++k) {
            double *p = buf + 2 * k;
            const __m128d x = _mm_loadu_pd(p);
            const __m128d s1old = s1;
            const __m128d y = _mm_add_pd(_mm_mul_pd(vb0, x), s1old);
            const __m128d u = _mm_add_pd(_mm_mul_pd(vc1, x), s2);
            s1 = _mm_sub_pd(u, _mm_mul_pd(va1, s1old));
            s2 = _mm_sub_pd(_mm_mul_pd(vc2, x), _mm_mul_pd(va2, s1old));
            _mm_storeu_pd(p, y);
        }
        alignas(16) double st[2];
        _mm_store_pd(st, s1);
        ln.s1i = st[0];
        ln.s1q = st[1];
        _mm_store_pd(st, s2);
        ln.s2i = st[0];
        ln.s2q = st[1];
#else
        double s1i = ln.s1i, s2i = ln.s2i, s1q = ln.s1q, s2q = ln.s2q;
        for (std::uint32_t k = 0; k < n; ++k) {
            const double vi = buf[2 * k];
            const double s1iOld = s1i;
            const double yi = b0 * vi + s1iOld;
            s1i = c1 * vi + s2i - a1 * s1iOld;
            s2i = c2 * vi - a2 * s1iOld;
            buf[2 * k] = yi;
            const double vq = buf[2 * k + 1];
            const double s1qOld = s1q;
            const double yq = b0 * vq + s1qOld;
            s1q = c1 * vq + s2q - a1 * s1qOld;
            s2q = c2 * vq - a2 * s1qOld;
            buf[2 * k + 1] = yq;
        }
        ln.s1i = s1i;
        ln.s2i = s2i;
        ln.s1q = s1q;
        ln.s2q = s2q;
#endif
    }
    for (std::uint32_t k = 0; k < n; ++k) {
        long long ri = std::llround(buf[2 * k]);
        long long rq = std::llround(buf[2 * k + 1]);
        if (ri < -32768LL) ri = -32768LL;
        else if (ri > 32767LL) ri = 32767LL;
        if (rq < -32768LL) rq = -32768LL;
        else if (rq > 32767LL) rq = 32767LL;
        xi[k] = static_cast<std::int16_t>(ri);
        xq[k] = static_cast<std::int16_t>(rq);
    }
}

} // namespace sdrplay::dsp
