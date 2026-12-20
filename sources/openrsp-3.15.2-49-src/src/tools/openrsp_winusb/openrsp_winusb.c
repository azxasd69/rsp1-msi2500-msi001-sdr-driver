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
//
// The catalog creation, the self-signed certificate and the signing follow libwdi's pki.c
// (https://github.com/pbatard/libwdi), Copyright (c) 2010-2023 Pete Batard <pete@akeo.ie>,
// GNU LGPL 3.0 or later, whose terms allow this use under the GPL.

// openrsp_winusb - installs and removes OpenRSP's WinUSB driver package for RSP receivers
// (its INF is openrsp_winusb.inf, installed next to it).
//
// Windows 10/11 install a driver package only if its catalog is signed by a trusted publisher.
// The driver itself is the inbox, Microsoft-signed winusb.sys, so a catalog that this one PC
// trusts is enough. As libwdi/Zadig do, `install`:
//   1. removes any earlier OpenRSP package and certificate;
//   2. builds openrsp_winusb.cat over the INF;
//   3. creates a self-signed code-signing certificate, adds it to the machine's Root and
//      TrustedPublisher stores, and signs the catalog with it;
//   4. deletes the private key at once (whatever happened in 3): the certificate can never sign
//      anything else, so trusting it trusts only this catalog;
//   5. adds the package to the driver store and installs it on RSPs that are plugged in, with
//      the native pnputil (a 32-bit process cannot install drivers on 64-bit Windows).
// `uninstall` removes our packages (and with them their devices' binding) and the certificate.
// Packages are told apart with SetupAPI (the INF's own Provider and CatalogFile), never from
// pnputil's output, which is translated.
//
// usage:
//   openrsp_winusb auto <dir>      install, unless an SDRplay driver package is present
//   openrsp_winusb install <dir>   install (replacing any earlier OpenRSP package)
//   openrsp_winusb uninstall       remove every OpenRSP package and the certificate
//   openrsp_winusb status          list the RSP driver packages and our certificate
//   openrsp_winusb sign <dir>      only create and sign the catalog (diagnostics)
// <dir> holds openrsp_winusb.inf; the catalog is written next to it.
// Exit codes: 0 done, 1 failed, 2 usage, 3 done but Windows wants a restart,
//             4 skipped by `auto` (SDRplay's package is present).

#ifndef UNICODE
#define UNICODE
#endif
#ifndef _UNICODE
#define _UNICODE
#endif
#include <windows.h>
#include <wincrypt.h>
#include <wintrust.h>
#include <mssip.h>
#include <mscat.h>
#include <setupapi.h>

#include <stdarg.h>
#include <stdio.h>
#include <stdlib.h>
#include <string.h>
#include <wchar.h>

enum { EXIT_DONE = 0, EXIT_FAILED = 1, EXIT_USAGE = 2, EXIT_REBOOT = 3, EXIT_SKIPPED = 4 };

#define INF_NAME L"openrsp_winusb.inf"
#define CAT_NAME L"openrsp_winusb.cat"
#define PROVIDER L"OpenRSP"
#define CERT_SUBJECT L"CN=OpenRSP WinUSB driver package (created on this PC)"
#define CERT_FRIENDLY L"OpenRSP WinUSB"
#define KEY_CONTAINER L"OpenRSP WinUSB catalog signing key"

// Same list as the INF (packaging/windows/check_layout.sh compares them).
static const wchar_t *const kHwids[] = {
    L"USB\\VID_1DF7&PID_2500", L"USB\\VID_1DF7&PID_3000", L"USB\\VID_1DF7&PID_3010",
    L"USB\\VID_1DF7&PID_3020", L"USB\\VID_1DF7&PID_3030", L"USB\\VID_1DF7&PID_3050",
    L"USB\\VID_1DF7&PID_3060",
};
static const wchar_t *const kCertStores[] = {L"Root", L"TrustedPublisher"};

// ------------------------------------------------------------------ output

static void say(const char *fmt, ...)
{
    va_list ap;
    va_start(ap, fmt);
    vprintf(fmt, ap);
    va_end(ap);
    fflush(stdout);
}

static void failed(const char *what, DWORD err)
{
    wchar_t *msg = NULL;
    FormatMessageW(FORMAT_MESSAGE_ALLOCATE_BUFFER | FORMAT_MESSAGE_FROM_SYSTEM | FORMAT_MESSAGE_IGNORE_INSERTS,
                   NULL, err, 0, (wchar_t *)&msg, 0, NULL);
    if (msg) {
        size_t n = wcslen(msg);
        while (n && (msg[n - 1] == L'\r' || msg[n - 1] == L'\n' || msg[n - 1] == L' ')) msg[--n] = 0;
    }
    say("openrsp_winusb: %s failed: 0x%08lX%s%ls\n", what, (unsigned long)err, msg ? " " : "", msg ? msg : L"");
    LocalFree(msg);
}

// ------------------------------------------------------------------ system

static BOOL isElevated(void)
{
    SID_IDENTIFIER_AUTHORITY nt = {SECURITY_NT_AUTHORITY};
    PSID admins = NULL;
    BOOL member = FALSE;
    if (AllocateAndInitializeSid(&nt, 2, SECURITY_BUILTIN_DOMAIN_RID, DOMAIN_ALIAS_RID_ADMINS, 0, 0, 0, 0, 0, 0,
                                 &admins)) {
        if (!CheckTokenMembership(NULL, admins, &member)) member = FALSE;
        FreeSid(admins);
    }
    return member;
}

// Runs the native pnputil with `args`; its output goes to our stdout. Returns its exit code, or
// (DWORD)-1 if it could not be started.
static DWORD runPnputil(const wchar_t *args)
{
    wchar_t win[MAX_PATH], exe[MAX_PATH + 32], cmd[2 * MAX_PATH + 64];
    BOOL wow64 = FALSE;
    if (!GetSystemWindowsDirectoryW(win, MAX_PATH)) return (DWORD)-1;
    IsWow64Process(GetCurrentProcess(), &wow64);
    // A 32-bit process on 64-bit Windows (x64, or ARM64 emulating x86) reaches the native
    // System32 only through Sysnative.
    _snwprintf(exe, sizeof exe / sizeof exe[0], L"%ls\\%ls\\pnputil.exe", win, wow64 ? L"Sysnative" : L"System32");
    exe[sizeof exe / sizeof exe[0] - 1] = 0;
    _snwprintf(cmd, sizeof cmd / sizeof cmd[0], L"\"%ls\" %ls", exe, args);
    cmd[sizeof cmd / sizeof cmd[0] - 1] = 0;
    say("> pnputil %ls\n", args);

    STARTUPINFOW si;
    PROCESS_INFORMATION pi;
    memset(&si, 0, sizeof si);
    si.cb = sizeof si;
    si.dwFlags = STARTF_USESTDHANDLES;
    si.hStdInput = GetStdHandle(STD_INPUT_HANDLE);
    si.hStdOutput = GetStdHandle(STD_OUTPUT_HANDLE);
    si.hStdError = GetStdHandle(STD_ERROR_HANDLE);
    // Under the installer (no console) pnputil gets none either, rather than a window of its own;
    // run from a command prompt it shares ours, so its output shows there.
    DWORD flags = GetConsoleWindow() ? 0 : CREATE_NO_WINDOW;
    if (!CreateProcessW(exe, cmd, NULL, NULL, TRUE, flags, NULL, NULL, &si, &pi)) {
        failed("starting pnputil", GetLastError());
        return (DWORD)-1;
    }
    DWORD code = (DWORD)-1;
    WaitForSingleObject(pi.hProcess, INFINITE);
    GetExitCodeProcess(pi.hProcess, &code);
    CloseHandle(pi.hThread);
    CloseHandle(pi.hProcess);
    say("  pnputil exit code %lu\n", (unsigned long)code);
    return code;
}

// Asks Windows to look for devices again. Removing a package with /uninstall also removes the
// devices bound to it, and they stay gone until a rescan or a replug: after the rescan they
// come back and get the best driver in the store. (pnputil /scan-devices: Windows 10 2004 and
// later; on older builds pnputil refuses it and replugging the RSP does the same.)
static void rescanDevices(void)
{
    runPnputil(L"/scan-devices");
}

// ------------------------------------------------------------------ driver store

enum PackageKind { PKG_OTHER, PKG_OURS, PKG_SDRPLAY };

static BOOL infVersionValue(HINF inf, const wchar_t *key, wchar_t *out, DWORD n)
{
    INFCONTEXT ctx;
    out[0] = 0;
    return SetupFindFirstLineW(inf, L"Version", key, &ctx) && SetupGetStringFieldW(&ctx, 1, out, n, NULL);
}

// Ours: Provider "OpenRSP" and CatalogFile openrsp_winusb.cat. SDRplay's: Provider "SDRplay...".
// SetupAPI resolves the %strings% and reads ANSI and UTF-16 INFs alike.
static enum PackageKind packageKind(const wchar_t *infPath)
{
    HINF inf = SetupOpenInfFileW(infPath, NULL, INF_STYLE_WIN4, NULL);
    if (inf == INVALID_HANDLE_VALUE) return PKG_OTHER;
    wchar_t provider[256], catalog[MAX_PATH];
    enum PackageKind kind = PKG_OTHER;
    if (infVersionValue(inf, L"Provider", provider, 256)) {
        if (_wcsicmp(provider, PROVIDER) == 0 && infVersionValue(inf, L"CatalogFile", catalog, MAX_PATH) &&
            _wcsicmp(catalog, CAT_NAME) == 0)
            kind = PKG_OURS;
        else if (_wcsnicmp(provider, L"SDRplay", 7) == 0)
            kind = PKG_SDRPLAY;
    }
    SetupCloseInfFile(inf);
    return kind;
}

// Calls fn(published name, e.g. "oem12.inf") for each driver-store INF of the given kind, after
// the directory has been read (fn may delete packages). Returns how many there were.
#define MAX_PACKAGES 64
static int forEachPackage(enum PackageKind want, void (*fn)(const wchar_t *oem, void *arg), void *arg)
{
    wchar_t win[MAX_PATH], pattern[MAX_PATH + 32], path[MAX_PATH + 64];
    static wchar_t found[MAX_PACKAGES][MAX_PATH];
    if (!GetWindowsDirectoryW(win, MAX_PATH)) return 0;
    _snwprintf(pattern, sizeof pattern / sizeof pattern[0], L"%ls\\INF\\oem*.inf", win);
    pattern[sizeof pattern / sizeof pattern[0] - 1] = 0;
    WIN32_FIND_DATAW fd;
    HANDLE h = FindFirstFileW(pattern, &fd);
    if (h == INVALID_HANDLE_VALUE) return 0;
    int n = 0;
    do {
        if (fd.dwFileAttributes & FILE_ATTRIBUTE_DIRECTORY) continue;
        _snwprintf(path, sizeof path / sizeof path[0], L"%ls\\INF\\%ls", win, fd.cFileName);
        path[sizeof path / sizeof path[0] - 1] = 0;
        if (packageKind(path) == want && n < MAX_PACKAGES) {
            wcsncpy(found[n], fd.cFileName, MAX_PATH - 1);
            found[n][MAX_PATH - 1] = 0;
            n++;
        }
    } while (FindNextFileW(h, &fd));
    FindClose(h);
    for (int i = 0; fn && i < n; i++) fn(found[i], arg);
    return n;
}

static void printPackage(const wchar_t *oem, void *arg)
{
    say("  %s package: %ls\n", (const char *)arg, oem);
}

static void deletePackage(const wchar_t *oem, void *arg)
{
    wchar_t args[MAX_PATH + 64];
    _snwprintf(args, sizeof args / sizeof args[0], L"/delete-driver %ls /uninstall /force", oem);
    args[sizeof args / sizeof args[0] - 1] = 0;
    DWORD code = runPnputil(args);
    if (code == 3010) *(BOOL *)arg = TRUE;
}

// Removes every OpenRSP package from the driver store (devices bound to one are uninstalled
// with it and are bound again when replugged). Returns FALSE if any is left.
static BOOL removePackages(BOOL *reboot)
{
    BOOL r = FALSE;
    forEachPackage(PKG_OURS, deletePackage, &r);
    if (reboot && r) *reboot = TRUE;
    int left = forEachPackage(PKG_OURS, NULL, NULL);
    if (left) say("openrsp_winusb: %d OpenRSP driver package(s) could not be removed\n", left);
    return left == 0;
}

// ------------------------------------------------------------------ certificate

static BOOL encodeName(const wchar_t *x500, CERT_NAME_BLOB *blob)
{
    blob->cbData = 0;
    blob->pbData = NULL;
    if (!CertStrToNameW(X509_ASN_ENCODING, x500, CERT_X500_NAME_STR, NULL, NULL, &blob->cbData, NULL)) return FALSE;
    blob->pbData = (BYTE *)malloc(blob->cbData);
    return blob->pbData &&
           CertStrToNameW(X509_ASN_ENCODING, x500, CERT_X500_NAME_STR, NULL, blob->pbData, &blob->cbData, NULL);
}

static HCERTSTORE openMachineStore(const wchar_t *name, BOOL readOnly)
{
    return CertOpenStore(CERT_STORE_PROV_SYSTEM_W, 0, 0,
                         CERT_SYSTEM_STORE_LOCAL_MACHINE | (readOnly ? CERT_STORE_READONLY_FLAG : 0), name);
}

// Counts (and unless countOnly, deletes) our certificates in Root and TrustedPublisher.
static int ourCertificates(BOOL countOnly)
{
    CERT_NAME_BLOB name;
    int n = 0;
    if (!encodeName(CERT_SUBJECT, &name)) {
        failed("encoding the certificate name", GetLastError());
        free(name.pbData);
        return 0;
    }
    for (size_t i = 0; i < sizeof kCertStores / sizeof kCertStores[0]; i++) {
        HCERTSTORE store = openMachineStore(kCertStores[i], countOnly);
        if (!store) continue;
        PCCERT_CONTEXT c = NULL;
        if (countOnly) {
            while ((c = CertFindCertificateInStore(store, X509_ASN_ENCODING, 0, CERT_FIND_SUBJECT_NAME, &name, c)))
                n++;
        } else {
            // Deleting frees the context, so each search starts again from the top.
            while ((c = CertFindCertificateInStore(store, X509_ASN_ENCODING, 0, CERT_FIND_SUBJECT_NAME, &name, NULL))) {
                if (!CertDeleteCertificateFromStore(c)) {
                    failed("removing the OpenRSP certificate", GetLastError());
                    break;
                }
                say("  removed the OpenRSP certificate from %ls\n", kCertStores[i]);
                n++;
            }
        }
        CertCloseStore(store, 0);
    }
    free(name.pbData);
    return n;
}

static void deleteKeyContainer(void)
{
    HCRYPTPROV p = 0;
    // CRYPT_DELETEKEYSET deletes the container; the handle is not valid afterwards.
    CryptAcquireContextW(&p, KEY_CONTAINER, NULL, PROV_RSA_FULL, CRYPT_MACHINE_KEYSET | CRYPT_DELETEKEYSET | CRYPT_SILENT);
}

// What createCertificate allocates, freed by it whatever buildCertificate returns.
struct CertParts {
    HCRYPTPROV prov;
    HCRYPTKEY key;
    BYTE *eku;
    CERT_NAME_BLOB name;
};

static PCCERT_CONTEXT buildCertificate(struct CertParts *p)
{
    DWORD ekuSize = 0;
    if (!CryptAcquireContextW(&p->prov, KEY_CONTAINER, NULL, PROV_RSA_FULL,
                              CRYPT_NEWKEYSET | CRYPT_MACHINE_KEYSET | CRYPT_SILENT)) {
        failed("creating the key container", GetLastError());
        return NULL;
    }
    // RSA 4096 (the size is in the upper 16 bits), not exportable.
    if (!CryptGenKey(p->prov, AT_SIGNATURE, 4096U << 16, &p->key)) {
        failed("generating the signing key", GetLastError());
        return NULL;
    }

    // Enhanced key usage: code signing only (critical).
    LPSTR codeSigning = (LPSTR)szOID_PKIX_KP_CODE_SIGNING;
    CERT_ENHKEY_USAGE usage = {1, &codeSigning};
    if (!CryptEncodeObject(X509_ASN_ENCODING, X509_ENHANCED_KEY_USAGE, &usage, NULL, &ekuSize) ||
        !(p->eku = (BYTE *)malloc(ekuSize)) ||
        !CryptEncodeObject(X509_ASN_ENCODING, X509_ENHANCED_KEY_USAGE, &usage, p->eku, &ekuSize)) {
        failed("encoding the key usage", GetLastError());
        return NULL;
    }
    CERT_EXTENSION ext;
    ext.pszObjId = (LPSTR)szOID_ENHANCED_KEY_USAGE;
    ext.fCritical = TRUE;
    ext.Value.cbData = ekuSize;
    ext.Value.pbData = p->eku;
    CERT_EXTENSIONS exts = {1, &ext};

    if (!encodeName(CERT_SUBJECT, &p->name)) {
        failed("encoding the certificate name", GetLastError());
        return NULL;
    }
    CRYPT_KEY_PROV_INFO keyInfo;
    memset(&keyInfo, 0, sizeof keyInfo);
    keyInfo.pwszContainerName = (LPWSTR)KEY_CONTAINER;
    keyInfo.dwProvType = PROV_RSA_FULL;
    keyInfo.dwFlags = CRYPT_MACHINE_KEYSET;
    keyInfo.dwKeySpec = AT_SIGNATURE;
    CRYPT_ALGORITHM_IDENTIFIER alg;
    memset(&alg, 0, sizeof alg);
    alg.pszObjId = (LPSTR)szOID_RSA_SHA256RSA;
    // Valid from now to the end of 2049 (the last year of the X.509 UTCTime form). The catalog
    // carries no timestamp, so its signature is only as good as this certificate's validity.
    SYSTEMTIME end = {2049, 12, 0, 31, 23, 59, 59, 0};
    PCCERT_CONTEXT cert = CertCreateSelfSignCertificate(0, &p->name, 0, &keyInfo, &alg, NULL, &end, &exts);
    if (!cert) failed("creating the certificate", GetLastError());
    return cert;
}

// A new key pair in a machine key container, and a self-signed certificate for it whose only
// use is code signing. The caller deletes the key container (deleteKeyContainer) once signed.
static PCCERT_CONTEXT createCertificate(void)
{
    struct CertParts p;
    memset(&p, 0, sizeof p);
    deleteKeyContainer(); // a leftover from an interrupted run
    PCCERT_CONTEXT cert = buildCertificate(&p);
    free(p.eku);
    free(p.name.pbData);
    if (p.key) CryptDestroyKey(p.key);
    if (p.prov) CryptReleaseContext(p.prov, 0);
    return cert;
}

// Adds the certificate, without its key, to Root and TrustedPublisher (local machine).
static BOOL trustCertificate(PCCERT_CONTEXT cert)
{
    CRYPT_DATA_BLOB friendly = {(DWORD)sizeof CERT_FRIENDLY, (BYTE *)CERT_FRIENDLY};
    for (size_t i = 0; i < sizeof kCertStores / sizeof kCertStores[0]; i++) {
        HCERTSTORE store = openMachineStore(kCertStores[i], FALSE);
        if (!store) {
            failed("opening a certificate store", GetLastError());
            return FALSE;
        }
        PCCERT_CONTEXT added = NULL;
        BOOL ok = CertAddEncodedCertificateToStore(store, X509_ASN_ENCODING, cert->pbCertEncoded, cert->cbCertEncoded,
                                                   CERT_STORE_ADD_REPLACE_EXISTING, &added);
        if (!ok) failed("adding the certificate", GetLastError());
        if (added) {
            CertSetCertificateContextProperty(added, CERT_FRIENDLY_NAME_PROP_ID, 0, &friendly);
            CertFreeCertificateContext(added);
        }
        CertCloseStore(store, 0);
        if (!ok) return FALSE;
        say("  added the OpenRSP certificate to %ls (local machine)\n", kCertStores[i]);
    }
    return TRUE;
}

// ------------------------------------------------------------------ catalog

static BOOL putCatAttr(HANDLE cat, const wchar_t *name, const wchar_t *value)
{
    return CryptCATPutCatAttrInfo(cat, (LPWSTR)name,
                                  CRYPTCAT_ATTR_AUTHENTICATED | CRYPTCAT_ATTR_NAMEASCII | CRYPTCAT_ATTR_DATAASCII,
                                  (DWORD)(2 * (wcslen(value) + 1)), (BYTE *)value) != NULL;
}

// What createCatalog opens, closed by it whatever fillCatalog returns.
struct CatParts {
    HCRYPTPROV prov;
    HANDLE cat;
    HANDLE file;
};

static BOOL fillCatalog(struct CatParts *p, const wchar_t *infPath, const wchar_t *catPath)
{
    // The subject GUID libwdi uses for INF members, and the "<<<Obsolete>>>" file link that
    // Authenticode still expects in each entry.
    static const GUID infSubject = {0xDE351A42, 0x8E59, 0x11D0, {0x8C, 0x47, 0x00, 0xC0, 0x4F, 0xC2, 0x95, 0xEE}};
    if (!CryptAcquireContextW(&p->prov, NULL, NULL, PROV_RSA_FULL, CRYPT_VERIFYCONTEXT)) {
        failed("CryptAcquireContext", GetLastError());
        return FALSE;
    }
    p->cat = CryptCATOpen((LPWSTR)catPath, CRYPTCAT_OPEN_CREATENEW, p->prov, 0, 0);
    if (p->cat == INVALID_HANDLE_VALUE) {
        failed("creating the catalog", GetLastError());
        return FALSE;
    }
    for (size_t i = 0; i < sizeof kHwids / sizeof kHwids[0]; i++) {
        wchar_t name[16], value[64];
        _snwprintf(name, 16, L"HWID%u", (unsigned)(i + 1));
        name[15] = 0;
        wcsncpy(value, kHwids[i], 63);
        value[63] = 0;
        _wcslwr(value);
        if (!putCatAttr(p->cat, name, value)) {
            failed("adding a hardware ID to the catalog", GetLastError());
            return FALSE;
        }
    }
    if (!putCatAttr(p->cat, L"OS", L"10_X86,10_X64,10_ARM64")) {
        failed("adding the OS attribute to the catalog", GetLastError());
        return FALSE;
    }

    BYTE hash[20];
    DWORD hashSize = sizeof hash;
    p->file = CreateFileW(infPath, GENERIC_READ, FILE_SHARE_READ, NULL, OPEN_EXISTING, FILE_ATTRIBUTE_NORMAL, NULL);
    if (p->file == INVALID_HANDLE_VALUE) {
        failed("opening the INF", GetLastError());
        return FALSE;
    }
    if (!CryptCATAdminCalcHashFromFileHandle(p->file, &hashSize, hash, 0) || hashSize != sizeof hash) {
        failed("hashing the INF", GetLastError());
        return FALSE;
    }
    wchar_t tag[2 * sizeof hash + 1];
    for (DWORD i = 0; i < hashSize; i++) _snwprintf(&tag[2 * i], 3, L"%02X", hash[i]);
    tag[2 * hashSize] = 0;

    SPC_LINK link;
    memset(&link, 0, sizeof link);
    link.dwLinkChoice = SPC_FILE_LINK_CHOICE;
    link.pwszFile = (LPWSTR)L"<<<Obsolete>>>";
    BYTE encoded[64];
    DWORD encodedSize = sizeof encoded;
    if (!CryptEncodeObject(X509_ASN_ENCODING, SPC_CAB_DATA_OBJID, &link, encoded, &encodedSize)) {
        failed("encoding the catalog link", GetLastError());
        return FALSE;
    }
    SIP_INDIRECT_DATA sip;
    memset(&sip, 0, sizeof sip);
    sip.Data.pszObjId = (LPSTR)SPC_CAB_DATA_OBJID;
    sip.Data.Value.cbData = encodedSize;
    sip.Data.Value.pbData = encoded;
    sip.DigestAlgorithm.pszObjId = (LPSTR)szOID_OIWSEC_sha1;
    sip.Digest.cbData = hashSize;
    sip.Digest.pbData = hash;
    CRYPTCATMEMBER *member =
        CryptCATPutMemberInfo(p->cat, NULL, tag, (GUID *)&infSubject, 0x200, (DWORD)sizeof sip, (BYTE *)&sip);
    if (!member) {
        failed("adding the INF to the catalog", GetLastError());
        return FALSE;
    }
    static const wchar_t fileName[] = L"openrsp_winusb.inf"; // lower case, as catalogs keep it
    static const wchar_t osAttr[] = L"2:5.1,2:5.2,2:6.0,2:6.1"; // libwdi's value, proven on 10/11
    const DWORD flags = CRYPTCAT_ATTR_AUTHENTICATED | CRYPTCAT_ATTR_NAMEASCII | CRYPTCAT_ATTR_DATAASCII;
    if (!CryptCATPutAttrInfo(p->cat, member, (LPWSTR)L"File", flags, (DWORD)sizeof fileName, (BYTE *)fileName) ||
        !CryptCATPutAttrInfo(p->cat, member, (LPWSTR)L"OSAttr", flags, (DWORD)sizeof osAttr, (BYTE *)osAttr)) {
        failed("adding the INF attributes to the catalog", GetLastError());
        return FALSE;
    }
    if (!CryptCATPersistStore(p->cat)) {
        failed("writing the catalog", GetLastError());
        return FALSE;
    }
    return TRUE;
}

// A catalog with one member, the INF (its SHA-1 Authenticode hash), and the hardware IDs.
static BOOL createCatalog(const wchar_t *infPath, const wchar_t *catPath)
{
    struct CatParts p = {0, INVALID_HANDLE_VALUE, INVALID_HANDLE_VALUE};
    DeleteFileW(catPath);
    BOOL r = fillCatalog(&p, infPath, catPath);
    if (p.file != INVALID_HANDLE_VALUE) CloseHandle(p.file);
    if (p.cat != INVALID_HANDLE_VALUE) CryptCATClose(p.cat);
    if (p.prov) CryptReleaseContext(p.prov, 0);
    if (!r) DeleteFileW(catPath); // no partial catalog left behind
    return r;
}

// ------------------------------------------------------------------ signing (mssign32.dll)
// MinGW has no mssign32 header or import library: the declarations (from the Windows SDK
// documentation) are here and the DLL is loaded at run time from System32.

typedef struct {
    DWORD cbSize;
    LPCWSTR pwszFileName;
    HANDLE hFile;
} OrSignerFileInfo;
typedef struct {
    DWORD cbSize;
    DWORD *pdwIndex;
    DWORD dwSubjectChoice;
    union {
        OrSignerFileInfo *pSignerFileInfo;
        void *pSignerBlobInfo;
    };
} OrSignerSubjectInfo;
typedef struct {
    DWORD cbSize;
    PCCERT_CONTEXT pSigningCert;
    DWORD dwCertPolicy;
    HCERTSTORE hCertStore;
} OrSignerCertStoreInfo;
typedef struct {
    DWORD cbSize;
    DWORD dwCertChoice;
    union {
        LPCWSTR pwszSpcFile;
        OrSignerCertStoreInfo *pCertStoreInfo;
        void *pSpcChainInfo;
    };
    HWND hwnd;
} OrSignerCert;
typedef struct {
    DWORD cbSize;
    ALG_ID algidHash;
    DWORD dwAttrChoice;
    union {
        void *pAttrAuthcode;
    };
    PCRYPT_ATTRIBUTES psAuthenticated;
    PCRYPT_ATTRIBUTES psUnauthenticated;
} OrSignerSignatureInfo;
typedef struct {
    DWORD cbSize;
    DWORD cbBlob;
    BYTE *pbBlob;
} OrSignerContext;
typedef HRESULT(WINAPI *SignerSignExFn)(DWORD, OrSignerSubjectInfo *, OrSignerCert *, OrSignerSignatureInfo *,
                                        void *, LPCWSTR, PCRYPT_ATTRIBUTES, void *, OrSignerContext **);
typedef HRESULT(WINAPI *SignerFreeSignerContextFn)(OrSignerContext *);
#define OR_SIGNER_SUBJECT_FILE 1
#define OR_SIGNER_CERT_STORE 2
#define OR_SIGNER_CERT_POLICY_CHAIN 2
#define OR_SIGNER_NO_ATTR 0

static BOOL signFile(const wchar_t *path, PCCERT_CONTEXT cert)
{
    HMODULE dll = LoadLibraryExW(L"mssign32.dll", NULL, LOAD_LIBRARY_SEARCH_SYSTEM32);
    if (!dll) {
        failed("loading mssign32.dll", GetLastError());
        return FALSE;
    }
    SignerSignExFn signEx = (SignerSignExFn)(void (*)(void))GetProcAddress(dll, "SignerSignEx");
    SignerFreeSignerContextFn freeCtx =
        (SignerFreeSignerContextFn)(void (*)(void))GetProcAddress(dll, "SignerFreeSignerContext");
    if (!signEx || !freeCtx) {
        failed("finding SignerSignEx", GetLastError());
        FreeLibrary(dll);
        return FALSE;
    }

    OrSignerFileInfo fileInfo = {sizeof fileInfo, path, NULL};
    DWORD index = 0;
    OrSignerSubjectInfo subject;
    memset(&subject, 0, sizeof subject);
    subject.cbSize = sizeof subject;
    subject.pdwIndex = &index;
    subject.dwSubjectChoice = OR_SIGNER_SUBJECT_FILE;
    subject.pSignerFileInfo = &fileInfo;
    OrSignerCertStoreInfo storeInfo = {sizeof storeInfo, cert, OR_SIGNER_CERT_POLICY_CHAIN, NULL};
    OrSignerCert signer;
    memset(&signer, 0, sizeof signer);
    signer.cbSize = sizeof signer;
    signer.dwCertChoice = OR_SIGNER_CERT_STORE;
    signer.pCertStoreInfo = &storeInfo;
    // The authenticated attributes Microsoft's signing tools add: SpOpusInfo (empty) and the
    // statement type "individual code signing".
    static BYTE opusInfo[] = {0x30, 0x00};
    static BYTE statementType[] = {0x30, 0x0c, 0x06, 0x0a, 0x2b, 0x06, 0x01, 0x04, 0x01, 0x82, 0x37, 0x02, 0x01, 0x15};
    CRYPT_ATTR_BLOB opusBlob = {sizeof opusInfo, opusInfo}, statementBlob = {sizeof statementType, statementType};
    CRYPT_ATTRIBUTE attrs[2] = {{(LPSTR) "1.3.6.1.4.1.311.2.1.12", 1, &opusBlob},
                                {(LPSTR) "1.3.6.1.4.1.311.2.1.11", 1, &statementBlob}};
    CRYPT_ATTRIBUTES attrArray = {2, attrs};
    OrSignerSignatureInfo sig;
    memset(&sig, 0, sizeof sig);
    sig.cbSize = sizeof sig;
    sig.algidHash = CALG_SHA_256;
    sig.dwAttrChoice = OR_SIGNER_NO_ATTR;
    sig.psAuthenticated = &attrArray;

    OrSignerContext *ctx = NULL;
    HRESULT hr = signEx(0, &subject, &signer, &sig, NULL, NULL, NULL, NULL, &ctx);
    if (ctx) freeCtx(ctx);
    FreeLibrary(dll);
    if (hr != S_OK) {
        failed("signing the catalog", (DWORD)hr);
        return FALSE;
    }
    return TRUE;
}

// Catalog, certificate, trust, signature; the private key is deleted on every path.
static BOOL makeSignedCatalog(const wchar_t *infPath, const wchar_t *catPath)
{
    say("Creating %ls\n", catPath);
    if (!createCatalog(infPath, catPath)) return FALSE;
    say("Creating a signing certificate for this PC (RSA 4096; its private key is deleted after signing)\n");
    PCCERT_CONTEXT cert = createCertificate();
    if (!cert) {
        deleteKeyContainer();
        return FALSE;
    }
    BOOL ok = trustCertificate(cert) && signFile(catPath, cert);
    CertFreeCertificateContext(cert);
    deleteKeyContainer();
    say("  private key deleted\n");
    if (ok) say("  catalog signed\n");
    return ok;
}

// ------------------------------------------------------------------ commands

static BOOL driverPaths(const wchar_t *dir, wchar_t *inf, wchar_t *cat)
{
    wchar_t full[MAX_PATH];
    DWORD n = GetFullPathNameW(dir, MAX_PATH, full, NULL);
    if (!n || n >= MAX_PATH - 32) {
        say("openrsp_winusb: bad directory %ls\n", dir);
        return FALSE;
    }
    while (n && (full[n - 1] == L'\\' || full[n - 1] == L'/')) full[--n] = 0;
    _snwprintf(inf, MAX_PATH, L"%ls\\%ls", full, INF_NAME);
    inf[MAX_PATH - 1] = 0;
    _snwprintf(cat, MAX_PATH, L"%ls\\%ls", full, CAT_NAME);
    cat[MAX_PATH - 1] = 0;
    if (GetFileAttributesW(inf) == INVALID_FILE_ATTRIBUTES) {
        say("openrsp_winusb: %ls not found\n", inf);
        return FALSE;
    }
    return TRUE;
}

static int cmdInstall(const wchar_t *dir, BOOL autoMode)
{
    wchar_t inf[MAX_PATH], cat[MAX_PATH], args[MAX_PATH + 64];
    BOOL reboot = FALSE;
    if (!driverPaths(dir, inf, cat)) return EXIT_FAILED;
    if (autoMode && forEachPackage(PKG_SDRPLAY, printPackage, (void *)"SDRplay")) {
        say("SDRplay's USB driver package is installed: it stays in place and OpenRSP's is not installed.\n");
        return EXIT_SKIPPED;
    }
    if (forEachPackage(PKG_OURS, NULL, NULL)) {
        say("Removing the earlier OpenRSP driver package\n");
        if (!removePackages(&reboot)) return EXIT_FAILED;
    }
    ourCertificates(FALSE);
    if (!makeSignedCatalog(inf, cat)) {
        ourCertificates(FALSE);
        return EXIT_FAILED;
    }
    _snwprintf(args, sizeof args / sizeof args[0], L"/add-driver \"%ls\" /install", inf);
    args[sizeof args / sizeof args[0] - 1] = 0;
    DWORD code = runPnputil(args);
    if (code == 3010) reboot = TRUE;
    // RSPs whose earlier OpenRSP binding was removed above are not present until a rescan; the
    // rescan brings them back onto the new package.
    rescanDevices();
    // The exit code alone is not trusted (it is also non-zero when no RSP is plugged in): the
    // package must be in the driver store.
    if (!forEachPackage(PKG_OURS, printPackage, (void *)"OpenRSP")) {
        say("openrsp_winusb: the driver package was not added to the driver store\n");
        ourCertificates(FALSE);
        return EXIT_FAILED;
    }
    say("OpenRSP's WinUSB driver package is installed. RSPs plugged in now use it; others will when plugged in.\n");
    return reboot ? EXIT_REBOOT : EXIT_DONE;
}

static int cmdUninstall(void)
{
    BOOL reboot = FALSE;
    BOOL ok = TRUE;
    if (forEachPackage(PKG_OURS, NULL, NULL)) {
        ok = removePackages(&reboot);
        rescanDevices(); // the RSPs come back unbound, or on SDRplay's or another WinUSB package
    }
    ourCertificates(FALSE);
    deleteKeyContainer();
    say(ok ? "OpenRSP's WinUSB driver package is removed.\n" : "openrsp_winusb: removal incomplete\n");
    return !ok ? EXIT_FAILED : reboot ? EXIT_REBOOT : EXIT_DONE;
}

static int cmdStatus(void)
{
    int ours = forEachPackage(PKG_OURS, printPackage, (void *)"OpenRSP");
    int sdrplay = forEachPackage(PKG_SDRPLAY, printPackage, (void *)"SDRplay");
    int certs = ourCertificates(TRUE);
    say("OpenRSP packages: %d, SDRplay packages: %d, OpenRSP certificates (Root + TrustedPublisher): %d\n", ours,
        sdrplay, certs);
    return EXIT_DONE;
}

static int usage(void)
{
    say("usage: openrsp_winusb auto <dir> | install <dir> | uninstall | status | sign <dir>\n"
        "  <dir> holds openrsp_winusb.inf; run as administrator.\n");
    return EXIT_USAGE;
}

int wmain(int argc, wchar_t **argv)
{
    if (argc < 2) return usage();
    const wchar_t *cmd = argv[1];
    if (_wcsicmp(cmd, L"status") == 0 && argc == 2) return cmdStatus();
    BOOL known = (argc == 3 && (_wcsicmp(cmd, L"auto") == 0 || _wcsicmp(cmd, L"install") == 0 ||
                                _wcsicmp(cmd, L"sign") == 0)) ||
                 (argc == 2 && _wcsicmp(cmd, L"uninstall") == 0);
    if (!known) return usage();
    if (!isElevated()) {
        say("openrsp_winusb: run this as administrator\n");
        return EXIT_FAILED;
    }
    if (_wcsicmp(cmd, L"uninstall") == 0) return cmdUninstall();
    if (_wcsicmp(cmd, L"sign") == 0) {
        wchar_t inf[MAX_PATH], cat[MAX_PATH];
        if (!driverPaths(argv[2], inf, cat)) return EXIT_FAILED;
        ourCertificates(FALSE);
        BOOL ok = makeSignedCatalog(inf, cat);
        if (ok) say("The certificate stays trusted until `openrsp_winusb uninstall`.\n");
        return ok ? EXIT_DONE : EXIT_FAILED;
    }
    return cmdInstall(argv[2], _wcsicmp(cmd, L"auto") == 0);
}
