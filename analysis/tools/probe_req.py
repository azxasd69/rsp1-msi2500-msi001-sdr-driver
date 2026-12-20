#!/usr/bin/env python3
"""Single raw vendor control transfer, then GET_STATUS liveness check.
usage: probe_req.py <rt_hex> <req_hex> [value_hex] [index_hex] [len_out=<n> | data_hex=<hex>]
"""
import ctypes
import sys

from libusb_util import find_libusb

VID, PID = 0x1DF7, 0x2500


class Usb:
    def __init__(self):
        self.lib = ctypes.CDLL(find_libusb())
        self.lib.libusb_init.argtypes = [ctypes.POINTER(ctypes.c_void_p)]
        self.lib.libusb_open_device_with_vid_pid.argtypes = [ctypes.c_void_p, ctypes.c_uint16, ctypes.c_uint16]
        self.lib.libusb_open_device_with_vid_pid.restype = ctypes.c_void_p
        self.lib.libusb_claim_interface.argtypes = [ctypes.c_void_p, ctypes.c_int]
        self.lib.libusb_release_interface.argtypes = [ctypes.c_void_p, ctypes.c_int]
        self.lib.libusb_close.argtypes = [ctypes.c_void_p]
        self.lib.libusb_exit.argtypes = [ctypes.c_void_p]
        self.lib.libusb_control_transfer.argtypes = [
            ctypes.c_void_p, ctypes.c_uint8, ctypes.c_uint8, ctypes.c_uint16,
            ctypes.c_uint16, ctypes.c_void_p, ctypes.c_uint16, ctypes.c_uint]
        self.lib.libusb_control_transfer.restype = ctypes.c_int
        self.ctx = ctypes.c_void_p()
        assert self.lib.libusb_init(ctypes.byref(self.ctx)) == 0
        self.h = self.lib.libusb_open_device_with_vid_pid(self.ctx, VID, PID)
        if not self.h:
            raise SystemExit("device not found")
        rc = self.lib.libusb_claim_interface(self.h, 0)
        if rc != 0:
            raise SystemExit(f"claim failed {rc}")

    def xfer(self, rt, req, value=0, index=0, length=0, data=None, timeout=2000):
        if data is not None:
            buf = ctypes.create_string_buffer(bytes(data), max(1, len(data)))
        else:
            buf = ctypes.create_string_buffer(max(1, length))
        rc = self.lib.libusb_control_transfer(self.h, rt, req, value, index, buf, length, timeout)
        return rc, buf.raw

    def close(self):
        self.lib.libusb_release_interface(self.h, 0)
        self.lib.libusb_close(self.h)
        self.lib.libusb_exit(self.ctx)


def status(usb):
    rc, d = usb.xfer(0xC0, 0x4D, length=18)
    if rc == 18:
        print(f"  GET_STATUS rc=18 ep0_state={d[14]} ep0_src={d[15]} "
              f"selftest=0x{d[16]:02x} last_error=0x{d[17]:02x}")
    else:
        print(f"  GET_STATUS rc={rc}")


def main():
    rt = int(sys.argv[1], 16)
    req = int(sys.argv[2], 16)
    value = int(sys.argv[3], 16) if len(sys.argv) > 3 else 0
    index = int(sys.argv[4], 16) if len(sys.argv) > 4 else 0
    spec = sys.argv[5] if len(sys.argv) > 5 else "len=0"
    usb = Usb()
    if spec.startswith("data="):
        data = bytes.fromhex(spec[5:])
        rc, _ = usb.xfer(rt, req, value, index, length=len(data), data=data)
    else:
        length = int(spec.split("=", 1)[1], 16)
        rc, d = usb.xfer(rt, req, value, index, length=length)
        if rc > 0:
            print(f"  data={d[:rc].hex(' ')}")
    print(f"req 0x{req:02x} rt 0x{rt:02x} -> rc={rc}")
    status(usb)
    usb.close()


if __name__ == "__main__":
    main()
