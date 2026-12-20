#!/usr/bin/env python3
"""P0 negative tests for the rsp1 diag firmware via raw libusb control transfers."""
import ctypes
import struct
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
        self.lib.libusb_clear_halt.argtypes = [ctypes.c_void_p, ctypes.c_uint8]
        self.lib.libusb_reset_device.argtypes = [ctypes.c_void_p]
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


def status(usb, label):
    rc, d = usb.xfer(0xC0, 0x4D, length=18)
    if rc != 18:
        print(f"  [{label}] GET_STATUS rc={rc}")
        return None
    print(f"  [{label}] GET_STATUS rc=18 ep0_state={d[14]} ep0_src={d[15]} "
          f"selftest=0x{d[16]:02x} last_error=0x{d[17]:02x}")
    return d


def main():
    usb = Usb()
    cases = []

    # 1. GET_INFO (IN) requested as OUT -> bmRequestType mismatch.
    rc, _ = usb.xfer(0x40, 0x4C)
    cases.append(("GET_INFO as OUT", rc))
    status(usb, "GET_INFO as OUT")

    # 2. GET_INFO with interface recipient (0xC1) -> recipient mismatch.
    rc, _ = usb.xfer(0xC1, 0x4C, length=12)
    cases.append(("GET_INFO recipient=iface", rc))
    status(usb, "GET_INFO recipient=iface")

    # 3. WREG (OUT, no data stage) requested IN with wLength=4.
    rc, _ = usb.xfer(0xC0, 0x41, length=4)
    cases.append(("WREG as IN len=4", rc))
    status(usb, "WREG as IN len=4")

    # 4. WREG with unexpected OUT data length (should be rejected: wLength != 0).
    rc, _ = usb.xfer(0x40, 0x41, value=0x1234, index=0, length=2, data=b"\xAA\xBB")
    cases.append(("WREG as OUT len=2", rc))
    status(usb, "WREG as OUT len=2")

    # 5. EEPROM_WRITE (0x47) while locked.
    rc, _ = usb.xfer(0x40, 0x47, value=0, index=0, length=1, data=b"\x00")
    cases.append(("EEPROM_WRITE locked", rc))
    dot = status(usb, "EEPROM_WRITE locked")

    # 6. REBOOT (0x40) while locked (must NOT reboot).
    rc, _ = usb.xfer(0x40, 0x40, value=0)
    cases.append(("REBOOT locked", rc))
    status(usb, "REBOOT locked")

    # 7. XDATA_WRITE (0x44) while locked.
    rc, _ = usb.xfer(0x40, 0x44, value=0xC000, index=0, length=4, data=b"\x00\x00\x00\x00")
    cases.append(("XDATA_WRITE locked", rc))
    status(usb, "XDATA_WRITE locked")

    # 8. SET_ADDRESS invalid (0x80) in standard request path.
    rc, _ = usb.xfer(0x00, 0x05, value=0x80)
    cases.append(("SET_ADDRESS 0x80", rc))
    status(usb, "SET_ADDRESS 0x80")

    # 9. GET_DESCRIPTOR wrong direction (OUT) -> STALL expected.
    rc, _ = usb.xfer(0x00, 0x06, value=0x0100, length=18)
    cases.append(("GET_DESCRIPTOR OUT (as IN ok control)", rc))

    # 10. Unknown vendor request.
    rc, _ = usb.xfer(0xC0, 0x77, length=4)
    cases.append(("unknown vendor 0x77 IN", rc))
    status(usb, "unknown vendor 0x77 IN")

    # 11. GET_INFO valid IN after all negative cases.
    rc, d = usb.xfer(0xC0, 0x4C, length=12)
    cases.append(("GET_INFO valid afterwards", rc))
    feat = 0
    if rc == 12 and len(d) >= 12:
        feat, baddr = struct.unpack_from("<HH", d, 3)
        print(f"  valid GET_INFO: magic=0x{d[0]:02x} proto={d[1]} variant={d[2]} features=0x{feat:04x} "
              f"batch_addr=0x{baddr:04x} bcd=0x{struct.unpack_from('<H', d, 9)[0]:04x}")

    # 12. Capability-gated diagnostics (Diag=1 lacks LOG/SELFTEST/BATCH) and unlock/lock.
    if rc == 12:
        for bit, name, rt, req, value, length in [
            (0x0008, "GET_LOG", 0xC0, 0x4F, 0, 32),
            (0x0010, "SELFTEST", 0xC0, 0x50, 0, 2),
            (0x0020, "BATCH", 0x40, 0x51, 1, 0),
        ]:
            if not feat & bit:
                rc2, _ = usb.xfer(rt, req, value=value, length=length)
                cases.append((f"{name} absent (STALL expected)", rc2))
                status(usb, f"{name} absent")
        rc2, _ = usb.xfer(0x40, 0x5B, value=0x5350, index=0x4F52)
        cases.append(("UNLOCK", rc2))
        status(usb, "UNLOCK")
        rc2, _ = usb.xfer(0x40, 0x5C)
        cases.append(("LOCK", rc2))
        status(usb, "LOCK")

    print("--- summary ---")
    for name, rc in cases:
        print(f"  {name:38s} rc={rc}")
    usb.close()


if __name__ == "__main__":
    main()
