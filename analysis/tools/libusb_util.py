"""Locate a libusb-1.0.dll matching the running Python interpreter."""
import ctypes.util
import os
import sys
import shutil


def _candidates():
    env = os.environ.get("LIBUSB_DLL")
    if env:
        yield env
    path = shutil.which("libusb-1.0.dll")
    if path:
        yield path
    program_files = os.environ.get("ProgramFiles", r"C:\Program Files")
    yield os.path.join(program_files, "SDRplay", "libusb-1.0.dll")
    found = ctypes.util.find_library("usb-1.0")
    if found:
        yield found


def _machine_ok(path):
    try:
        with open(path, "rb") as f:
            data = f.read(0x40)
            if len(data) < 0x40 or data[:2] != b"MZ":
                return False
            pe = int.from_bytes(data[0x3C:0x40], "little")
            f.seek(pe)
            hdr = f.read(6)
            if len(hdr) < 6:
                return False
            machine = int.from_bytes(hdr[4:6], "little")
        want = 0x8664 if sys.maxsize > 2**32 else 0x14C
        return machine == want
    except OSError:
        return False


def find_libusb():
    tried = []
    for path in _candidates():
        if path and os.path.isfile(path):
            if _machine_ok(path):
                return path
            tried.append(path)
    raise SystemExit("libusb-1.0.dll matching Python architecture not found; set LIBUSB_DLL"
                     + (" (tried: " + ", ".join(tried) + ")" if tried else ""))
