#!/usr/bin/env python3
"""Put the RSP1 into ROM-loader mode: unlock 0x5B (cookie 0x4F525350), reboot 0x40 wValue=0."""
import ctypes
import sys

from libusb_util import find_libusb

VID, PID = 0x1DF7, 0x2500


def main():
    lib = ctypes.CDLL(find_libusb())
    lib.libusb_init.argtypes = [ctypes.POINTER(ctypes.c_void_p)]
    lib.libusb_open_device_with_vid_pid.argtypes = [ctypes.c_void_p, ctypes.c_uint16, ctypes.c_uint16]
    lib.libusb_open_device_with_vid_pid.restype = ctypes.c_void_p
    lib.libusb_claim_interface.argtypes = [ctypes.c_void_p, ctypes.c_int]
    lib.libusb_release_interface.argtypes = [ctypes.c_void_p, ctypes.c_int]
    lib.libusb_close.argtypes = [ctypes.c_void_p]
    lib.libusb_exit.argtypes = [ctypes.c_void_p]
    lib.libusb_control_transfer.argtypes = [
        ctypes.c_void_p, ctypes.c_uint8, ctypes.c_uint8, ctypes.c_uint16,
        ctypes.c_uint16, ctypes.c_void_p, ctypes.c_uint16, ctypes.c_uint]
    lib.libusb_control_transfer.restype = ctypes.c_int

    ctx = ctypes.c_void_p()
    if lib.libusb_init(ctypes.byref(ctx)) != 0:
        raise SystemExit("libusb_init failed")
    h = lib.libusb_open_device_with_vid_pid(ctx, VID, PID)
    if not h:
        lib.libusb_exit(ctx)
        raise SystemExit("device 1df7:2500 not found")
    rc = lib.libusb_claim_interface(h, 0)
    if rc != 0:
        lib.libusb_close(h)
        lib.libusb_exit(ctx)
        raise SystemExit(f"claim_interface failed: {rc}")

    buf = ctypes.create_string_buffer(1)
    rc = lib.libusb_control_transfer(h, 0x40, 0x5B, 0x5350, 0x4F52, buf, 0, 2000)
    print(f"unlock rc={rc} (failed is ok on firmware without 0x5B)")
    rc = lib.libusb_control_transfer(h, 0x40, 0x40, 0, 0, buf, 0, 2000)
    print(f"reboot rc={rc}")
    if rc < 0:
        raise SystemExit("reboot failed")
    lib.libusb_release_interface(h, 0)
    lib.libusb_close(h)
    lib.libusb_exit(ctx)


if __name__ == "__main__":
    sys.exit(main())
