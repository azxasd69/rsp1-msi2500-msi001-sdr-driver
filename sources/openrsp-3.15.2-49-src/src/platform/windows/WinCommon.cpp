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

// Windows platform helpers: object-name mapping, NULL-DACL attributes, ntdll queries.
#include "platform/windows/WinCommon.h"

#include <mutex>
#include <aclapi.h>
#include <sddl.h>

namespace sdrplay {
namespace platform {
namespace win {

namespace {
bool startsWith(const std::string &s, const char *p)
{
    const std::string pre(p);
    return s.compare(0, pre.size(), pre) == 0;
}

// ntdll information classes / structures (stable since NT 3.x; declared locally so no DDK
// headers are needed).
struct SemaphoreBasicInformation {
    LONG CurrentCount;
    LONG MaximumCount;
};
struct SectionBasicInformation {
    PVOID BaseAddress;
    ULONG AllocationAttributes;
    LARGE_INTEGER MaximumSize;
};
using NtQuerySemaphoreFn = LONG(WINAPI *)(HANDLE, int, PVOID, ULONG, PULONG);
using NtQuerySectionFn = LONG(WINAPI *)(HANDLE, int, PVOID, SIZE_T, PSIZE_T);

FARPROC ntdllProc(const char *name)
{
    HMODULE nt = GetModuleHandleW(L"ntdll.dll");
    return nt ? GetProcAddress(nt, name) : nullptr;
}
} // namespace

std::string objectName(const std::string &name)
{
    if (startsWith(name, "Global\\") || startsWith(name, "Local\\") || startsWith(name, "Session\\")) return name;
    if (startsWith(name, "Glbl\\")) return "Global\\" + name.substr(5);
    if (name.find('\\') == std::string::npos) return name;
    std::string n = name;
    for (char &c : n)
        if (c == '\\') c = '_';
    return "Local\\" + n;
}

SECURITY_ATTRIBUTES *nullDaclAttributes()
{
    // A security descriptor with a NULL DACL grants everyone access, so a client running as
    // another user can open the service's named objects. Handles are not inheritable.
    static SECURITY_DESCRIPTOR sd;
    static SECURITY_ATTRIBUTES sa;
    static std::once_flag once;
    static bool ok = false;
    std::call_once(once, [] {
        ok = InitializeSecurityDescriptor(&sd, SECURITY_DESCRIPTOR_REVISION) &&
             SetSecurityDescriptorDacl(&sd, TRUE, nullptr, FALSE);
        sa.nLength = sizeof sa;
        sa.lpSecurityDescriptor = &sd;
        sa.bInheritHandle = FALSE;
    });
    return ok ? &sa : nullptr;
}

namespace {

bool trustedFileSid(PSID sid)
{
    return IsWellKnownSid(sid, WinLocalSystemSid) || IsWellKnownSid(sid, WinBuiltinAdministratorsSid);
}

// Reject reparse points, writable ACLs (including inheritance), untrusted owners
// and multiply linked data files. An elevated actor is explicitly trusted.
bool protectedHandle(HANDLE h, bool directory)
{
    BY_HANDLE_FILE_INFORMATION info{};
    if (!GetFileInformationByHandle(h, &info) ||
        (info.dwFileAttributes & FILE_ATTRIBUTE_REPARSE_POINT) != 0 ||
        ((info.dwFileAttributes & FILE_ATTRIBUTE_DIRECTORY) != 0) != directory ||
        (!directory && info.nNumberOfLinks != 1)) return false;
    PSID owner = nullptr;
    PACL dacl = nullptr;
    PSECURITY_DESCRIPTOR sd = nullptr;
    const DWORD result = GetSecurityInfo(h, SE_FILE_OBJECT,
        OWNER_SECURITY_INFORMATION | DACL_SECURITY_INFORMATION, &owner, nullptr, &dacl, nullptr, &sd);
    if (result != ERROR_SUCCESS) return false;
    bool ok = owner && trustedFileSid(owner) && dacl;
    constexpr DWORD writeRights = FILE_WRITE_DATA | FILE_APPEND_DATA | FILE_WRITE_EA |
        FILE_WRITE_ATTRIBUTES | FILE_DELETE_CHILD | DELETE | WRITE_DAC | WRITE_OWNER |
        GENERIC_ALL | GENERIC_WRITE;
    for (DWORD i = 0; ok && i < dacl->AceCount; ++i) {
        void *raw = nullptr;
        if (!GetAce(dacl, i, &raw)) { ok = false; break; }
        const auto *header = static_cast<const ACE_HEADER *>(raw);
        // Keep the accepted ACL format explicit. Denials cannot grant writes.
        if (header->AceType == ACCESS_DENIED_ACE_TYPE) continue;
        if (header->AceType != ACCESS_ALLOWED_ACE_TYPE) { ok = false; break; }
        const auto *ace = static_cast<const ACCESS_ALLOWED_ACE *>(raw);
        if ((ace->Mask & writeRights) != 0 &&
            !trustedFileSid(const_cast<DWORD *>(&ace->SidStart))) ok = false;
    }
    LocalFree(sd);
    return ok;
}

bool ensureProtectedDirectory(const wchar_t *path, bool create)
{
    HANDLE h = CreateFileW(path, READ_CONTROL | FILE_READ_ATTRIBUTES, FILE_SHARE_READ | FILE_SHARE_WRITE,
                          nullptr, OPEN_EXISTING, FILE_FLAG_BACKUP_SEMANTICS | FILE_FLAG_OPEN_REPARSE_POINT, nullptr);
    if (h == INVALID_HANDLE_VALUE && create && GetLastError() == ERROR_FILE_NOT_FOUND) {
        PSECURITY_DESCRIPTOR sd = nullptr;
        // Protected DACL avoids inheriting create/write permissions from ProgramData.
        constexpr auto sddl = L"D:P(A;OICI;FA;;;SY)(A;OICI;FA;;;BA)(A;OICI;GRGX;;;AU)";
        if (!ConvertStringSecurityDescriptorToSecurityDescriptorW(sddl, SDDL_REVISION_1, &sd, nullptr)) return false;
        SECURITY_ATTRIBUTES sa{sizeof sa, sd, FALSE};
        const BOOL made = CreateDirectoryW(path, &sa);
        const DWORD error = GetLastError();
        LocalFree(sd);
        if (!made && error != ERROR_ALREADY_EXISTS) return false;
        h = CreateFileW(path, READ_CONTROL | FILE_READ_ATTRIBUTES, FILE_SHARE_READ | FILE_SHARE_WRITE,
                       nullptr, OPEN_EXISTING, FILE_FLAG_BACKUP_SEMANTICS | FILE_FLAG_OPEN_REPARSE_POINT, nullptr);
    }
    if (h == INVALID_HANDLE_VALUE) return false;
    const bool ok = protectedHandle(h, true);
    CloseHandle(h);
    return ok;
}

} // namespace

bool protectedServiceDataPath(const std::wstring &path, bool logFile, bool createDirectories)
{
    // One fixed configuration file and regular .log files directly below logs.
    // Avoid device namespace, alternate streams, relative names and remote targets.
    constexpr auto root = L"C:\\ProgramData\\OpenRSP";
    constexpr auto logs = L"C:\\ProgramData\\OpenRSP\\logs";
    if (logFile) {
        const std::wstring prefix = std::wstring(logs) + L"\\";
        if (!path.starts_with(prefix)) return false;
        const std::wstring name = path.substr(prefix.size());
        if (name.size() <= 4 || !name.ends_with(L".log")) return false;
        for (wchar_t ch : name.substr(0, name.size() - 4))
            if (!((ch >= L'a' && ch <= L'z') || (ch >= L'A' && ch <= L'Z') ||
                  (ch >= L'0' && ch <= L'9') || ch == L'-' || ch == L'_')) return false;
        // Reserved DOS device names remain reserved even with .log extension.
        const std::wstring stem = name.substr(0, name.size() - 4);
        for (const wchar_t *reserved : {L"CON", L"PRN", L"AUX", L"NUL", L"COM1", L"COM2", L"COM3", L"COM4",
                                        L"COM5", L"COM6", L"COM7", L"COM8", L"COM9", L"LPT1", L"LPT2", L"LPT3",
                                        L"LPT4", L"LPT5", L"LPT6", L"LPT7", L"LPT8", L"LPT9"})
            if (_wcsicmp(stem.c_str(), reserved) == 0) return false;
    } else if (path != std::wstring(root) + L"\\notch.conf") {
        return false;
    }

    if (!ensureProtectedDirectory(root, createDirectories)) return false;
    if (logFile && !ensureProtectedDirectory(logs, createDirectories)) return false;
    HANDLE h = CreateFileW(path.c_str(), READ_CONTROL | FILE_READ_ATTRIBUTES, FILE_SHARE_READ | FILE_SHARE_WRITE,
                          nullptr, OPEN_EXISTING, FILE_FLAG_OPEN_REPARSE_POINT, nullptr);
    if (h == INVALID_HANDLE_VALUE) return GetLastError() == ERROR_FILE_NOT_FOUND;
    const bool ok = protectedHandle(h, false);
    CloseHandle(h);
    return ok;
}

bool querySemaphore(HANDLE h, long *current, long *maximum)
{
    static const auto fn = reinterpret_cast<NtQuerySemaphoreFn>(
        reinterpret_cast<void (*)()>(ntdllProc("NtQuerySemaphore")));
    if (!fn || !h) return false;
    SemaphoreBasicInformation info{};
    ULONG len = 0;
    if (fn(h, 0 /* SemaphoreBasicInformation */, &info, sizeof info, &len) < 0) return false;
    if (current) *current = info.CurrentCount;
    if (maximum) *maximum = info.MaximumCount;
    return true;
}

bool querySectionSize(HANDLE h, std::uint64_t *size)
{
    static const auto fn = reinterpret_cast<NtQuerySectionFn>(
        reinterpret_cast<void (*)()>(ntdllProc("NtQuerySection")));
    if (!fn || !h) return false;
    SectionBasicInformation info{};
    SIZE_T len = 0;
    if (fn(h, 0 /* SectionBasicInformation */, &info, sizeof info, &len) < 0) return false;
    if (size) *size = static_cast<std::uint64_t>(info.MaximumSize.QuadPart);
    return true;
}

std::string toUtf8(const wchar_t *w)
{
    if (!w || !*w) return std::string();
    const int n = WideCharToMultiByte(CP_UTF8, 0, w, -1, nullptr, 0, nullptr, nullptr);
    if (n <= 1) return std::string();
    std::string s(static_cast<std::size_t>(n), '\0');
    WideCharToMultiByte(CP_UTF8, 0, w, -1, &s[0], n, nullptr, nullptr);
    s.resize(static_cast<std::size_t>(n - 1));
    return s;
}

std::wstring toWide(const std::string &s)
{
    if (s.empty()) return std::wstring();
    const int n = MultiByteToWideChar(CP_UTF8, 0, s.c_str(), -1, nullptr, 0);
    if (n <= 1) return std::wstring();
    std::wstring w(static_cast<std::size_t>(n), L'\0');
    MultiByteToWideChar(CP_UTF8, 0, s.c_str(), -1, &w[0], n);
    w.resize(static_cast<std::size_t>(n - 1));
    return w;
}

int handleToInt(HANDLE h)
{
    if (!h || h == INVALID_HANDLE_VALUE) return -1;
    return static_cast<int>(reinterpret_cast<std::intptr_t>(h));
}

} // namespace win
} // namespace platform
} // namespace sdrplay
