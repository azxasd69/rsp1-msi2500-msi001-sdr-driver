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

// Windows LogSink: OutputDebugStringA always; an optional file sink when
// SDRPLAY_LOG_FILE (environment) or HKLM\SOFTWARE\SdrplayServiceApi\Log_File (REG_SZ) is set.
// The file gets a local timestamp with milliseconds and a trailing newline, so service-side
// events can be correlated with the bench timeline (OutputDebugString of a service runs in
// session 0 and is not visible to a user-session listener).
//
// Windows log lines use the API's Windows format, without a thread tag
// ("sdrplay_apiService: %s: %s" in the service, "sdrplay_api: %s: %s" in the client), so the
// sink strips the "[%d]: " tag the portable core Logger prepends. No newline is added (the
// formatted buffer is passed as is).
#include "platform/LogSink.h"
#include "platform/windows/WinCommon.h"

#include <cstdio>
#include <cstdlib>
#include <mutex>
#include <string>

namespace sdrplay {
namespace platform {

namespace {
// Length of a leading "[<digits>]: " (optionally "-<digits>"), 0 if the line has none.
std::size_t tidTagLength(const std::string &s)
{
    if (s.size() < 4 || s[0] != '[') return 0;
    std::size_t i = 1;
    if (i < s.size() && s[i] == '-') ++i;
    const std::size_t digits = i;
    while (i < s.size() && s[i] >= '0' && s[i] <= '9') ++i;
    if (i == digits || s.compare(i, 3, "]: ") != 0) return 0;
    return i + 3;
}

std::string fileLogPath()
{
    if (const char *env = std::getenv("SDRPLAY_LOG_FILE"); env && *env) return env;
    wchar_t buf[1024];
    DWORD sz = sizeof(buf);
    if (RegGetValueW(HKEY_LOCAL_MACHINE, L"SOFTWARE\\SdrplayServiceApi", L"Log_File", RRF_RT_REG_SZ, nullptr,
                     buf, &sz) != ERROR_SUCCESS)
        return std::string();
    const int n = WideCharToMultiByte(CP_UTF8, 0, buf, -1, nullptr, 0, nullptr, nullptr);
    if (n <= 1) return std::string();
    std::string out(static_cast<std::size_t>(n - 1), '\0');
    WideCharToMultiByte(CP_UTF8, 0, buf, -1, out.data(), n, nullptr, nullptr);
    return out;
}

class DebugOutputSink final : public LogSink {
public:
    DebugOutputSink()
    {
        const std::string path = fileLogPath();
        if (!path.empty()) f_ = std::fopen(path.c_str(), "a");
    }
    ~DebugOutputSink() override
    {
        if (f_) std::fclose(f_);
    }
    void write(LogPriority, const std::string &line) override
    {
        OutputDebugStringA(line.c_str() + tidTagLength(line));
        if (f_) {
            SYSTEMTIME st{};
            GetLocalTime(&st);
            std::lock_guard<std::mutex> lk(m_);
            std::fprintf(f_, "%04u-%02u-%02u %02u:%02u:%02u.%03u %s\n", st.wYear, st.wMonth, st.wDay, st.wHour,
                         st.wMinute, st.wSecond, st.wMilliseconds, line.c_str());
            std::fflush(f_);
        }
    }

private:
    std::FILE *f_ = nullptr;
    std::mutex m_;
};
} // namespace

std::unique_ptr<LogSink> createSystemLogSink() { return std::make_unique<DebugOutputSink>(); }

} // namespace platform
} // namespace sdrplay
