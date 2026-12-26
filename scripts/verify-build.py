"""Verify built Windows PE architectures, API ordinals and firmware manifests."""

import argparse
import hashlib
import re
from pathlib import Path
import pefile


def sha256(path):
    return hashlib.sha256(path.read_bytes()).hexdigest()


def expected_exports(machine):
    definition = (Path(__file__).resolve().parents[1] /
                  "sources/openrsp-3.15.2-49-src/cmake/sdrplay_api.def")
    exports = {}
    for line in definition.read_text(encoding="utf-8").splitlines():
        match = re.fullmatch(r'\s*(.*?)\s+@(\d+)\s*', line)
        if match and not line.lstrip().startswith(";"):
            name = match[1].split(" = ", 1)[0].strip('"')
            if machine == 0x014C:
                name = name.replace("@@PEAXPEAPEAU", "@@PAXPAPAU")
            exports[int(match[2])] = name.encode("ascii")
    if sorted(exports) != list(range(1, 25)):
        raise ValueError("Invalid API export definition")
    return exports


def check_pe(directory, machine):
    for name in ("sdrplay_api.dll", "sdrplay_apiService.exe"):
        path = directory / name
        pe = pefile.PE(str(path))
        try:
            if pe.FILE_HEADER.Machine != machine:
                raise ValueError(f"Unexpected architecture: {path}")
            imports = {entry.dll.decode("ascii").lower() for entry in pe.DIRECTORY_ENTRY_IMPORT}
            unexpected = sorted(lib for lib in imports if lib.startswith(("libwinpthread", "libgcc_s", "libstdc++")))
            if unexpected:
                raise ValueError(f"{path} requires a MinGW runtime DLL: {', '.join(unexpected)}")
            if name.endswith(".dll"):
                exports = {symbol.ordinal: symbol.name for symbol in pe.DIRECTORY_ENTRY_EXPORT.symbols}
                if exports != expected_exports(machine):
                    raise ValueError(f"Unexpected API export names or ordinals: {path}")
        finally:
            pe.close()
        print(f"OK  {path.name}  machine=0x{machine:04x}  sha256={sha256(path)}")


def check_firmware(directory):
    expected_names = {f"fw_{variant}.bin" for variant in ("common", "rsp1", "rspduo")}
    entries = {}
    for line in (directory / "manifest.sha256").read_text(encoding="utf-8").splitlines():
        digest, name = line.split()
        if name in entries or name not in expected_names:
            raise ValueError(f"Unexpected manifest entry: {name}")
        entries[name] = digest.lower()
    if entries.keys() != expected_names:
        raise ValueError(f"Incomplete firmware set: {directory}")
    for name, digest in entries.items():
        image = directory / name
        if not 0 < image.stat().st_size <= 6144 or sha256(image) != digest:
            raise ValueError(f"Invalid image size or checksum: {image}")
        print(f"OK  {directory.name}/{name}  sha256={digest}")


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--architecture", choices=("auto", "x64", "x86", "all"), default="auto")
    parser.add_argument("--build-root", type=Path, default=Path(__file__).resolve().parents[1] / "build")
    args = parser.parse_args()
    architectures = {"x64": 0x8664, "x86": 0x014C}
    selected = [a for a in architectures if args.architecture in (a, "all") or
                (args.architecture == "auto" and (args.build_root / "windows" / a).is_dir())]
    if not selected:
        raise SystemExit("No Windows build found")
    for arch in selected:
        check_pe(args.build_root / "windows" / arch, architectures[arch])
    firmware = sorted((args.build_root / "firmware").glob("diag*/manifest.sha256"))
    if not firmware:
        raise SystemExit("No firmware manifest found")
    for manifest in firmware:
        check_firmware(manifest.parent)
    print("Build verification passed")


if __name__ == "__main__":
    main()
