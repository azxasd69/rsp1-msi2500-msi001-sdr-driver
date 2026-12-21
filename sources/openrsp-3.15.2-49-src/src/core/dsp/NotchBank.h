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

#pragma once

#include <cstddef>
#include <cstdint>
#include <memory>
#include <string>
#include <vector>

namespace sdrplay::dsp {

struct NotchConfig {
    bool enabled = false;
    double bandwidthHz = 100.0;
    std::vector<double> offsetsHz;
    std::vector<double> rfHz;
};

struct NotchConfigSnapshot {
    NotchConfig cfg;
    std::uint64_t epoch = 1;
};

inline constexpr std::size_t kMaxNotchLines = 1024;

NotchConfig defaultNotchConfig();
void setNotchConfig(const NotchConfig &cfg);
NotchConfigSnapshot notchConfigSnapshot();
bool validateNotchConfig(const NotchConfig &cfg, std::string &err);
bool formatNotchConfig(const NotchConfig &cfg, std::string &out, std::string &err);
bool loadNotchConfigFile(const std::string &path, NotchConfig &cfg, std::string &err);
// Атомарно записывает notch.conf (через временный файл в том же каталоге и обратную проверку).
bool saveNotchConfigFile(const std::string &path, const NotchConfig &cfg, std::string &err);

class NotchBank {
public:
    NotchBank();
    ~NotchBank();
    NotchBank(const NotchBank &) = delete;
    NotchBank &operator=(const NotchBank &) = delete;

    bool enabled() const { return !lines_.empty(); }
    std::size_t lineCount() const { return lines_.size(); }
    void configure(double fsHz, double rfHz, bool reset);
    void process(std::int16_t *xi, std::int16_t *xq, std::uint32_t n);

private:
    struct Line {
        double b0 = 0.0, b1 = 0.0, b2 = 0.0, a1 = 0.0, a2 = 0.0;
        double s1i = 0.0, s2i = 0.0, s1q = 0.0, s2q = 0.0;
    };

    struct Worker;
    void processLines(std::int16_t *xi, std::int16_t *xq, std::uint32_t n);
    void startWorker();

    std::vector<Line> lines_;
    std::vector<double> scratch_;
    std::unique_ptr<Worker> worker_;
    double fsHz_ = 0.0;
    double rfHz_ = 0.0;
    bool hasRf_ = false;
    bool configured_ = false;
    std::uint64_t epoch_ = 0;
};

} // namespace sdrplay::dsp
