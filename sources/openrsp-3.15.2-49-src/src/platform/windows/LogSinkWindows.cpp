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

// Windows LogSink: OutputDebugStringA always; a file sink whose path comes from
// SDRPLAY_LOG_FILE (environment), then HKLM\SOFTWARE\SdrplayServiceApi\Log_File (REG_SZ),
// then the default C:\ProgramData\OpenRSP\logs\service.log. On service start the sink
// ensures the parent directory and syncs the effective path back to HKLM, so the GUI can
// read it without admin rights.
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

const char kDefaultServiceLogPath[] = "C:\\ProgramData\\OpenRSP\\logs\\service.log";

std::wstring utf8ToWide(const char *s)
{
    if (!s || !*s) return std::wstring();
    const int n = MultiByteToWideChar(CP_UTF8, 0, s, -1, nullptr, 0);
    if (n <= 1) return std::wstring();
    std::wstring out(static_cast<std::size_t>(n), L'\0');
    MultiByteToWideChar(CP_UTF8, 0, s, -1, out.data(), n);
    out.resize(static_cast<std::size_t>(n - 1));
    return out;
}

std::string wideToUtf8(const wchar_t *s)
{
    if (!s || !*s) return std::string();
    const int n = WideCharToMultiByte(CP_UTF8, 0, s, -1, nullptr, 0, nullptr, nullptr);
    if (n <= 1) return std::string();
    std::string out(static_cast<std::size_t>(n), '\0');
    WideCharToMultiByte(CP_UTF8, 0, s, -1, out.data(), n, nullptr, nullptr);
    out.resize(static_cast<std::size_t>(n - 1));
    return out;
}

std::string resolveFileLogPath()
{
    if (const char *env = std::getenv("SDRPLAY_LOG_FILE"); env && *env) return env;
    wchar_t buf[1024];
    DWORD sz = sizeof(buf);
    if (RegGetValueW(HKEY_LOCAL_MACHINE, L"SOFTWARE\\SdrplayServiceApi", L"Log_File", RRF_RT_REG_SZ, nullptr,
                     buf, &sz) != ERROR_SUCCESS)
        return kDefaultServiceLogPath;
    const std::string v = wideToUtf8(buf);
    return v.empty() ? kDefaultServiceLogPath : v;
}

void ensureLogDirectory(const std::wstring &filePath)
{
    std::wstring accum;
    const std::size_t lastSlash = filePath.find_last_of(L'\\');
    if (lastSlash == std::wstring::npos) return;
    std::size_t pos = 0;
    while (pos <= lastSlash) {
        const std::size_t next = filePath.find(L'\\', pos);
        if (next == std::wstring::npos || next > lastSlash) break;
        accum += filePath.substr(pos, next - pos + 1);
        CreateDirectoryW(accum.c_str(), nullptr);
        pos = next + 1;
    }
}

bool ensureRegistryLogFile(const std::wstring &path)
{
    HKEY k = nullptr;
    if (RegCreateKeyExW(HKEY_LOCAL_MACHINE, L"SOFTWARE\\SdrplayServiceApi", 0, nullptr, 0, KEY_SET_VALUE,
                        nullptr, &k, nullptr) != ERROR_SUCCESS)
        return false;
    const DWORD cb = static_cast<DWORD>((path.size() + 1) * sizeof(wchar_t));
    const LSTATUS st = RegSetValueExW(k, L"Log_File", 0, REG_SZ, reinterpret_cast<const BYTE *>(path.c_str()), cb);
    RegCloseKey(k);
    return st == ERROR_SUCCESS;
}

class DebugOutputSink final : public LogSink {
public:
    DebugOutputSink()
    {
        const std::string path = resolveFileLogPath();
        if (path.empty()) return;
        std::wstring wpath = utf8ToWide(path.c_str());
        if (wpath.empty()) return;
        ensureLogDirectory(wpath);
        f_ = _wfopen(wpath.c_str(), L"a");
        if (!f_) {
            const std::wstring wdefault = utf8ToWide(kDefaultServiceLogPath);
            if (wpath != wdefault) {
                ensureLogDirectory(wdefault);
                f_ = _wfopen(wdefault.c_str(), L"a");
                if (f_) wpath = wdefault;
            }
        }
        if (f_) ensureRegistryLogFile(wpath);
    }
    ~DebugOutputSink() override
    {
        if (f_) std::fclose(f_);
    }
    bool reconfigureFileLog(const std::string &path, std::string &err) override
    {
        if (path.empty() || path.size() > 512) {
            err = "invalid log path";
            return false;
        }
        const std::wstring wpath = utf8ToWide(path.c_str());
        if (wpath.empty()) {
            err = "invalid log path";
            return false;
        }
        ensureLogDirectory(wpath);
        std::FILE *nf = _wfopen(wpath.c_str(), L"a");
        if (!nf) {
            err = "cannot open log file: " + path;
            return false;
        }
        if (!ensureRegistryLogFile(wpath)) {
            std::fclose(nf);
            err = "cannot update registry log path";
            return false;
        }
        std::lock_guard<std::mutex> lk(m_);
        if (f_) std::fclose(f_);
        f_ = nf;
        return true;
    }
    void write(LogPriority, const std::string &line) override
    {
        OutputDebugStringA(line.c_str() + tidTagLength(line));
        std::lock_guard<std::mutex> lk(m_);
        if (!f_) return;
        SYSTEMTIME st{};
        GetLocalTime(&st);
        std::fprintf(f_, "%04u-%02u-%02u %02u:%02u:%02u.%03u %s\n", st.wYear, st.wMonth, st.wDay, st.wHour,
                     st.wMinute, st.wSecond, st.wMilliseconds, line.c_str());
        std::fflush(f_);
    }

private:
    std::FILE *f_ = nullptr;
    std::mutex m_;
};
} // namespace

std::unique_ptr<LogSink> createSystemLogSink() { return std::make_unique<DebugOutputSink>(); }

} // namespace platform
} // namespace sdrplay
