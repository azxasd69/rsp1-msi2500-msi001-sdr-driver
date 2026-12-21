"""Package and independently verify the Windows release archives and source bundle."""

import argparse
import hashlib
import io
import json
from pathlib import Path, PurePosixPath
import re
import runpy
import subprocess
import tempfile
import tomllib
import zipfile

import pefile


ROOT = Path(__file__).resolve().parents[1]
PREFIX = "rsp1-msi2500-msi001-sdr-driver"
FIRMWARE_NAMES = ("fw_common.bin", "fw_rsp1.bin", "fw_rspduo.bin", "manifest.sha256")
MACHINES = {"x64": 0x8664, "x86": 0x014C}
PANEL_TARGETS = {"x64": "x86_64-pc-windows-msvc", "x86": "i686-pc-windows-msvc"}
PANEL = ROOT / "tools/service-panel"
LIBUSB_SHA = "fea36f34f9156400209595e300840767ab1a385ede1dc7ee893015aea9c6dbaf"
INF_SHA = "d462378f0229a6e081217e95bba2b9f9b3dbc721e07eee56c7935028063e82e6"


def sha256(data):
    return hashlib.sha256(data).hexdigest()


def manifest(files):
    return "".join(f"{sha256(data)}  {name}\n" for name, data in sorted(files.items())).encode("ascii")


def checked_archive(path, files):
    contents = dict(files)
    contents["SHA256SUMS.txt"] = manifest(files)
    with zipfile.ZipFile(path, "w", compression=zipfile.ZIP_DEFLATED, compresslevel=9) as archive:
        for name, data in sorted(contents.items()):
            rel = PurePosixPath(name)
            if rel.is_absolute() or ".." in rel.parts or "\\" in name:
                raise ValueError(f"Unsafe ZIP entry: {name}")
            entry = zipfile.ZipInfo(name, date_time=(2020, 1, 1, 0, 0, 0))
            entry.compress_type = zipfile.ZIP_DEFLATED
            archive.writestr(entry, data, compresslevel=9)
    with zipfile.ZipFile(path) as archive:
        if archive.testzip() is not None or len(archive.namelist()) != len(contents):
            raise ValueError(f"Archive integrity failure: {path}")
        for name, data in contents.items():
            if archive.read(name) != data:
                raise ValueError(f"Archive content mismatch: {path}: {name}")
    print(f"Verified ZIP: {path.name} ({len(contents)} entries, {path.stat().st_size} bytes)")


def check_pe_data(data, architecture):
    pe = pefile.PE(data=data, fast_load=True)
    try:
        if pe.FILE_HEADER.Machine != MACHINES[architecture]:
            raise ValueError(f"Unexpected PE architecture: {architecture}")
    finally:
        pe.close()


def panel_files(architecture):
    target = PANEL_TARGETS[architecture]
    prefix = "payload/Panel"
    binary = ROOT / "build/rust/service-panel" / target / "release/rsp-service-panel.exe"
    data = binary.read_bytes()
    check_pe_data(data, architecture)
    with pefile.PE(data=data) as pe:
        imports = [entry.dll.decode("ascii").lower() for entry in pe.DIRECTORY_ENTRY_IMPORT]
        if any(name.startswith(("vcruntime", "msvcp", "msvcr")) and name != "msvcrt.dll" for name in imports):
            raise ValueError(f"Panel requires an external VC runtime: {binary}. Build with static CRT.")
    runtime = {
        f"{prefix}/rsp-service-panel.exe": data,
        f"{prefix}/LICENSE": (ROOT / "LICENSE").read_bytes(),
        f"{prefix}/README.md": (PANEL / "README.md").read_bytes(),
    }
    notices, source = panel_dependencies(target)
    runtime.update(notices)
    return runtime, source


def panel_dependencies(target):
    metadata = json.loads(subprocess.check_output([
        "cargo", "metadata", "--format-version", "1", "--locked", "--offline",
        "--filter-platform", target,
    ], cwd=PANEL))
    lock = tomllib.loads((PANEL / "Cargo.lock").read_text(encoding="utf-8"))
    checksums = {(p["name"], p["version"], p.get("source")): p.get("checksum") for p in lock["package"]}
    prefix = "payload/Panel"
    runtime = {}
    source = {}
    index = ["Rust dependency notices", f"Target: {target}", "", "Each crate retains its license; multiple licensing choices are as declared in Cargo metadata.", "The release source archive includes these exact crates.", ""]
    supplement_root = ROOT / "packaging/windows/panel-notices"
    supplements = {"ecolor": "egui", "eframe": "egui", "egui-winit": "egui", "egui_glow": "egui",
                   "emath": "egui", "epaint": "egui", "epaint_default_fonts": "egui"}
    notice_words = ("license", "licence", "copying", "notice", "copyright", "authors", "unlicense", "ofl")
    for package in sorted(metadata["packages"], key=lambda p: (p["name"], p["version"])):
        if not package["source"]:
            continue  # Workspace sources and GPL license are already in the source bundle.
        name, version = package["name"], package["version"]
        crate = f"{name}-{version}"
        directory = Path(package["manifest_path"]).parent
        cache = directory.parent.parent.parent / "cache" / directory.parent.name
        archive = (cache / f"{crate}.crate").read_bytes()
        if sha256(archive) != checksums[(name, version, package["source"])]:
            raise ValueError(f"Cargo lock checksum mismatch: {crate}")
        source[f"third_party/cargo/{crate}.crate"] = archive
        notices = {}
        for path in directory.rglob("*"):
            if not path.is_file():
                continue
            font_notice = name == "epaint_default_fonts" and path.suffix.lower() == ".txt" and "fonts" in path.parts
            declared_license = package.get("license_file")
            if (any(word in path.name.lower() for word in notice_words) or font_notice or
                    (declared_license and path == directory / declared_license)):
                notices[path.relative_to(directory).as_posix()] = path.read_bytes()
        supplement = supplement_root / supplements.get(name, name)
        if supplement.is_dir():
            for path in supplement.iterdir():
                if path.is_file():
                    notices[f"upstream/{path.name}"] = path.read_bytes()
        if not notices:
            raise ValueError(f"No distributable license notice found for {crate}")
        index.append(f"{crate}: {package.get('license') or package.get('license_file')}  {package.get('repository') or ''}")
        for path, contents in sorted(notices.items()):
            runtime[f"{prefix}/LICENSES/{crate}/{path}"] = contents
    runtime[f"{prefix}/LICENSES/DEPENDENCIES.txt"] = ("\n".join(index) + "\n").encode("utf-8")
    runtime[f"{prefix}/LICENSES/UPSTREAM.md"] = (supplement_root / "README.md").read_bytes()
    return runtime, source


def runtime_files(architecture, version, authors, panel):
    files = {
        "INSTALL.md": (ROOT / "packaging/windows/INSTALL.md").read_bytes(),
        "Install.ps1": (ROOT / "packaging/windows/Install.ps1").read_bytes(),
        "Setup.ps1": (ROOT / "packaging/windows/Setup.ps1").read_bytes(),
        "Verify-Package.ps1": (ROOT / "packaging/windows/Verify-Package.ps1").read_bytes(),
        "SOURCE.md": (ROOT / "packaging/windows/SOURCE.md").read_bytes(),
        "LICENSE": (ROOT / "LICENSE").read_bytes(),
        "LICENSES/LGPL-2.1.txt": (ROOT / "LICENSES/LGPL-2.1.txt").read_bytes(),
        "LICENSES/InnoSetup.txt": (ROOT / "LICENSES/InnoSetup.txt").read_bytes(),
        "LICENSES/libusb-AUTHORS.txt": authors,
        "NOTICE.md": (ROOT / "NOTICE.md").read_bytes(),
        "PACKAGE.json": (json.dumps({"version": version, "architecture": architecture, "api": "3.15", "firmware": "diag1",
                                     "panel": PANEL_TARGETS[architecture]}, indent=2) + "\n").encode(),
        "tools/enum_rsp.py": (ROOT / "analysis/tools/enum_rsp.py").read_bytes(),
        "driver/openrsp_winusb.inf": (ROOT / "packaging/windows/openrsp_winusb.inf").read_bytes(),
    }
    if sha256(files["driver/openrsp_winusb.inf"]) != INF_SHA:
        raise ValueError("OpenRSP INF checksum mismatch")
    folder = ROOT / "build/windows" / architecture
    for path, target in (("sdrplay_apiService.exe", "payload/sdrplay_apiService.exe"), ("openrsp_winusb.exe", "driver/openrsp_winusb.exe")):
        data = (folder / path).read_bytes()
        check_pe_data(data, architecture)
        files[target] = data
    for client in ("x86", "x64") if architecture == "x64" else ("x86",):
        client_folder = ROOT / "build/windows" / client
        data = (client_folder / "sdrplay_api.dll").read_bytes()
        check_pe_data(data, client)
        files[f"payload/API/{client}/sdrplay_api.dll"] = data
        files[f"payload/API/{client}/sdrplay_api.lib"] = (client_folder / "sdrplay_api.lib").read_bytes()
    include = ROOT / "sources/openrsp-3.15.2-49-src/include"
    headers = sorted(include.glob("*.h"))
    if len(headers) != 11 or not (include / "diag_ipc_v2.h").is_file():
        raise ValueError("Unexpected API header count")
    for header in headers:
        files[f"payload/API/inc/{header.name}"] = header.read_bytes()
    firmware = ROOT / "build/firmware/diag1"
    for name in FIRMWARE_NAMES:
        files[f"payload/firmware/own/{name}"] = (firmware / name).read_bytes()
    files.update(panel)
    return files


def build_setup(iscc, package, output, version, architecture):
    with tempfile.TemporaryDirectory(prefix="setup-", dir=output.parent) as temp:
        with zipfile.ZipFile(package) as archive:
            archive.extractall(temp)
        subprocess.run([
            str(iscc), f"/DVersion={version}", f"/DArch={architecture}",
            f"/DPackage={temp}", f"/DOutputDir={output.parent}", f"/DOutputName={output.stem}",
            str(ROOT / "packaging/windows/Setup.iss"),
        ], check=True, cwd=ROOT)
    check_pe_data(output.read_bytes(), architecture)
    print(f"Verified setup PE: {output.name} ({output.stat().st_size} bytes)")


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--version", default="v0.2.0")
    parser.add_argument("--output", type=Path)
    parser.add_argument("--iscc", type=Path, default=Path("ISCC.exe"))
    parser.add_argument("--libusb-archive", type=Path, default=ROOT / "build/_deps/libusb-1.0.30.tar.bz2")
    args = parser.parse_args()
    if not re.fullmatch(r"v\d+\.\d+\.\d+", args.version):
        parser.error("--version must be a version tag such as v0.1.1")
    checks = runpy.run_path(str(ROOT / "scripts/verify-build.py"))
    for arch, machine in MACHINES.items():
        checks["check_pe"](ROOT / "build/windows" / arch, machine)
    checks["check_firmware"](ROOT / "build/firmware/diag1")
    libusb = args.libusb_archive.read_bytes()
    if sha256(libusb) != LIBUSB_SHA:
        raise ValueError("libusb archive checksum mismatch")
    import tarfile
    with tarfile.open(fileobj=io.BytesIO(libusb), mode="r:bz2") as archive:
        authors_file = archive.extractfile("libusb-1.0.30/AUTHORS")
        if authors_file is None:
            raise ValueError("Missing libusb AUTHORS file")
        authors = authors_file.read()
    commit = subprocess.check_output(["git", "rev-parse", "HEAD"], cwd=ROOT, text=True).strip()
    tag_commit = subprocess.check_output(["git", "rev-parse", f"{args.version}^{{commit}}"], cwd=ROOT, text=True).strip()
    if commit != tag_commit or subprocess.check_output(["git", "status", "--porcelain"], cwd=ROOT).strip():
        raise ValueError("Create a clean commit and a matching release tag before packaging")
    output = (args.output or ROOT / f"build/release-{args.version}/assets").resolve()
    output.mkdir(parents=True, exist_ok=True)
    assets = []
    panel_sources = {}
    for architecture in MACHINES:
        path = output / f"{PREFIX}-{args.version}-windows-{architecture}.zip"
        panel, dependencies = panel_files(architecture)
        panel_sources.update(dependencies)
        files = runtime_files(architecture, args.version, authors, panel)
        checked_archive(path, files)
        assets.append(path)
        setup = output / f"{PREFIX}-{args.version}-windows-{architecture}-setup.exe"
        build_setup(args.iscc, path, setup, args.version, architecture)
        assets.append(setup)
    source_archive = subprocess.check_output(["git", "archive", "--format=zip", "--prefix=project/", commit], cwd=ROOT)
    with zipfile.ZipFile(io.BytesIO(source_archive)) as archive:
        sources = {i.filename: archive.read(i) for i in archive.infolist() if not i.is_dir()}
    sources["third_party/libusb-1.0.30.tar.bz2"] = libusb
    sources.update(panel_sources)
    sources["SOURCE.md"] = (ROOT / "packaging/windows/SOURCE.md").read_bytes()
    sources["COMMIT.txt"] = (commit + "\n").encode("ascii")
    source_path = output / f"{PREFIX}-{args.version}-corresponding-source.zip"
    checked_archive(source_path, sources)
    assets.append(source_path)
    (output / "SHA256SUMS.txt").write_bytes(manifest({p.name: p.read_bytes() for p in assets}))
    print("Asset checksums:")
    print((output / "SHA256SUMS.txt").read_text(encoding="ascii"), end="")


if __name__ == "__main__":
    main()
