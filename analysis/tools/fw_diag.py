#!/usr/bin/env python3
"""Diagnostics for the OpenRSP fw_rsp1 diagnostics firmware (vendor requests 0x4C..0x51).

The SDRplay service must be stopped while this tool talks to the device directly through
libusb/WinUSB:  sc stop SDRplayAPIService

Tested against the protocol described in docs/fw-rsp1-diag-protocol.md. No hardware is
required to inspect the offline build; commands contact the USB device only when run.
"""
import argparse
import ctypes
import ctypes.util
import os
import struct
import sys

VID, PID = 0x1DF7, 0x2500
VREQ_DIAG_INFO, VREQ_DIAG_STATUS, VREQ_DIAG_STATS = 0x4C, 0x4D, 0x4E
VREQ_DIAG_LOG, VREQ_DIAG_SELFTEST, VREQ_DIAG_BATCH = 0x4F, 0x50, 0x51
VREQ_XDATA_WRITE, VREQ_EEPROM_READ, VREQ_EEPROM_WRITE = 0x44, 0x46, 0x47
VREQ_UNLOCK, VREQ_LOCK = 0x5B, 0x5C
FW_UNLOCK_COOKIE = 0x4F525350  # "ORSP"
RT_OUT, RT_IN = 0x40, 0xC0


from libusb_util import find_libusb


class LibUsb:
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
        if self.lib.libusb_init(ctypes.byref(self.ctx)) != 0:
            raise SystemExit("libusb_init failed")
        self.h = self.lib.libusb_open_device_with_vid_pid(self.ctx, VID, PID)
        if not self.h:
            self.lib.libusb_exit(self.ctx)
            raise SystemExit("device 1df7:2500 not found (is SDRplayAPIService stopped?)")
        rc = self.lib.libusb_claim_interface(self.h, 0)
        if rc != 0:
            self.lib.libusb_close(self.h)
            self.lib.libusb_exit(self.ctx)
            raise SystemExit(f"libusb_claim_interface failed: {rc}")

    def close(self):
        self.lib.libusb_release_interface(self.h, 0)
        self.lib.libusb_close(self.h)
        self.lib.libusb_exit(self.ctx)

    def ctrl_out(self, req, wvalue=0, windex=0, data=b"", timeout=2000):
        buf = ctypes.create_string_buffer(bytes(data), max(1, len(data)))
        rc = self.lib.libusb_control_transfer(self.h, RT_OUT, req, wvalue, windex,
                                              buf, len(data), timeout)
        if rc != len(data):
            raise SystemExit(f"control OUT 0x{req:02x} failed: {rc}")
        return rc

    def ctrl_in(self, req, wvalue=0, windex=0, length=64, timeout=2000):
        buf = ctypes.create_string_buffer(length)
        rc = self.lib.libusb_control_transfer(self.h, RT_IN, req, wvalue, windex,
                                              buf, length, timeout)
        if rc < 0:
            raise SystemExit(f"control IN 0x{req:02x} failed: {rc}")
        return buf.raw[:rc]


def get_info(dev):
    try:
        d = dev.ctrl_in(VREQ_DIAG_INFO, length=12)
    except SystemExit:
        raise SystemExit("GET_INFO failed: diagnostic protocol is not available (old firmware or Diag=0)")
    if len(d) != 12 or d[0] != 0xD1:
        raise SystemExit(f"unexpected GET_INFO reply: {d.hex()}")
    feat, batch_addr = struct.unpack_from("<HH", d, 3)
    return {
        "magic": d[0], "proto": d[1], "variant": d[2], "features": feat,
        "batch_addr": batch_addr, "batch_max": d[7] & 0x0F,
        "log_entries": d[7] >> 4, "log_total": d[8],
        "bcd": struct.unpack_from("<H", d, 9)[0],
    }


def cmd_info(dev, args):
    i = get_info(dev)
    variants = {1: "common", 2: "rsp1", 3: "rspduo"}
    feats = []
    for bit, name in [(0, "timeouts"), (1, "info/status"), (2, "stats"), (3, "log"),
                      (4, "selftest"), (5, "batch"), (6, "eeprom_write"), (7, "dev"),
                      (8, "profile")]:
        if i["features"] & (1 << bit):
            feats.append(name)
    print(f"magic=0x{i['magic']:02x} proto={i['proto']} variant={variants.get(i['variant'], i['variant'])} "
          f"bcd=0x{i['bcd']:04x}")
    print(f"features=0x{i['features']:04x} ({', '.join(feats)})")
    print(f"batch_addr=0x{i['batch_addr']:04x} batch_max={i['batch_max']} "
          f"log_entries={i['log_entries']} log_total={i['log_total']}")


def cmd_status(dev, args):
    d = dev.ctrl_in(VREQ_DIAG_STATUS, length=18)
    if len(d) != 18:
        raise SystemExit(f"short STATUS: {d.hex()}")
    names = ["br_status", "br_straps", "br_spirx"]
    for n, v in zip(names, d[0:3]):
        print(f"{n:12s}=0x{v:02x}")
    print("gpio_shadow  =" + d[3:7].hex(" "))
    print("adcpll_shadow=" + d[7:11].hex(" "))
    f = d[11]
    flags = [n for bit, n in [(0, "fullspeed"), (1, "resume_pending"), (2, "ep1_halted"),
                              (3, "remote_wakeup"), (4, "stream_en"), (5, "ex0"),
                              (6, "reboot_pending"), (7, "testmode_pending")] if f & (1 << bit)]
    print("usb_flags    =0x%02x (%s)" % (f, ", ".join(flags)))
    print(f"cur_alt={d[12]} cur_config={d[13]} ep0_state={d[14]} ep0_src={d[15]}")
    print(f"selftest=0x{d[16]:02x} last_error=0x{d[17]:02x}")


def cmd_stats(dev, args):
    d = dev.ctrl_in(VREQ_DIAG_STATS, length=24)
    if len(d) not in (22, 24):
        raise SystemExit(f"short STATS: {d.hex()}")
    ticks, = struct.unpack_from("<I", d, 0)
    ev, vr, sr = struct.unpack_from("<HHH", d, 4)
    maxusb, = struct.unpack_from("<H", d, 20)
    errs = {0: "none", 1: "spi_timeout", 2: "eeprom_timeout", 3: "tuner_timeout",
            4: "batch", 5: "unknown_req", 6: "spi_ready_timeout", 7: "locked"}
    print(f"ticks={ticks} (x65536 machine cycles)")
    print(f"ep0_setup={ev} vendor_req={vr} std_req={sr} reset={d[10]} suspend={d[11]} resume={d[12]}")
    print(f"spi_timeout={d[13]} ep0_stall={d[14]} unknown={d[15]} eeprom_err={d[16]} "
          f"last_error={errs.get(d[17], d[17])}")
    print(f"selftest=0x{d[18]:02x} flags=0x{d[19]:02x} max_usb_isr={maxusb} ticks")
    if len(d) >= 24:
        print(f"ep1_txcsr=0x{d[22]:02x} ep1_underrun={d[23]}")


def cmd_log(dev, args):
    info = get_info(dev)
    if not info["features"] & 0x0008:
        raise SystemExit("GET_LOG is not supported by this firmware build")
    if args.clear:
        dev.ctrl_out(VREQ_DIAG_LOG, wvalue=1)
        print("log cleared")
        return
    entries = info["log_entries"]
    d = dev.ctrl_in(VREQ_DIAG_LOG, length=info["log_total"])
    head, count = d[0], d[1]
    ev = {1: "RESET", 2: "SUSPEND", 3: "RESUME", 4: "VENDOR", 5: "ERROR",
          6: "SELFTEST", 7: "BATCH", 8: "REBOOT", 9: "STD", 10: "UNLOCK", 11: "LOCK"}
    start = head if count >= entries else 0
    print(f"head={head} count={count}")
    for n in range(count):
        i = (start + n) % entries
        off = 2 + i * 6
        t, c, arg, tk = struct.unpack_from("<BBHH", d, off)
        print(f"  [{n}] {ev.get(t, t):8s} code=0x{c:02x} arg=0x{arg:04x} ticks=0x{tk:04x}")


def cmd_selftest(dev, args):
    info = get_info(dev)
    if not info["features"] & 0x0010:
        raise SystemExit("SELFTEST is not supported by this firmware build")
    mask = args.mask & 0x1F
    r = dev.ctrl_in(VREQ_DIAG_SELFTEST, wvalue=mask, length=2)
    if len(r) < 2:
        raise SystemExit(f"short SELFTEST: {r.hex()}")
    names = ["xdata", "eeprom", "bridge", "descriptors", "timer0"]
    print(f"run=0x{r[1]:02x} pass=0x{r[0]:02x}")
    for i, n in enumerate(names):
        if r[1] & (1 << i):
            print(f"  {n:12s} {'OK' if r[0] & (1 << i) else 'FAIL'}")


def parse_word(tok):
    return int(tok.replace("0x", ""), 16) & 0xFFFFFFFF


def cmd_batch(dev, args):
    words = [parse_word(t) for t in args.words]
    info = get_info(dev)
    if not info["features"] & 0x0020:
        raise SystemExit("BATCH is not supported by this firmware build")
    if not 1 <= len(words) <= info["batch_max"]:
        raise SystemExit(f"batch accepts 1..{info['batch_max']} 32-bit WREG words (regbyte,data24)")
    data = b"".join(struct.pack("<I", w) for w in words)
    dev.ctrl_out(VREQ_UNLOCK, wvalue=FW_UNLOCK_COOKIE & 0xFFFF,
                 windex=(FW_UNLOCK_COOKIE >> 16) & 0xFFFF)
    try:
        dev.ctrl_out(VREQ_XDATA_WRITE, wvalue=info["batch_addr"], data=data)
        dev.ctrl_out(VREQ_DIAG_BATCH, wvalue=len(words))
    finally:
        dev.ctrl_out(VREQ_LOCK)
    print(f"batch of {len(words)} entries executed")


def cmd_eeprom_read(dev, args):
    d = dev.ctrl_in(VREQ_EEPROM_READ, wvalue=args.addr & 0xFFFF, length=args.length)
    print(d.hex(" "))


def send_unlock(dev):
    dev.ctrl_out(VREQ_UNLOCK, wvalue=FW_UNLOCK_COOKIE & 0xFFFF,
                 windex=(FW_UNLOCK_COOKIE >> 16) & 0xFFFF)
    print("unlocked")


def send_lock(dev):
    dev.ctrl_out(VREQ_LOCK)
    print("locked")


def cmd_unlock(dev, args):
    send_unlock(dev)


def cmd_lock(dev, args):
    send_lock(dev)


def cmd_eeprom_write_boot(dev, args):
    serial = args.serial.encode("ascii")
    if len(serial) != 10:
        raise SystemExit("serial must be exactly 10 ASCII chars")
    info = get_info(dev)
    bcd = args.bcd if args.bcd is not None else info["bcd"]
    rec = bytearray(17)
    rec[0] = 0xB4
    struct.pack_into("<HHH", rec, 1, args.vid, args.pid, bcd)
    rec[7:17] = serial
    send_unlock(dev)
    try:
        dev.ctrl_out(VREQ_EEPROM_WRITE, wvalue=0, data=b"\xFF")
        dev.ctrl_out(VREQ_EEPROM_WRITE, wvalue=1, data=bytes(rec[1:7]))
        dev.ctrl_out(VREQ_EEPROM_WRITE, wvalue=7, data=bytes(rec[7:17]))
        dev.ctrl_out(VREQ_EEPROM_WRITE, wvalue=0, data=bytes(rec[0:1]))
        check = dev.ctrl_in(VREQ_EEPROM_READ, wvalue=0, length=17)
        if check != bytes(rec):
            raise SystemExit(f"verify failed: {check.hex()} != {rec.hex()}")
        print("boot record written and verified")
    finally:
        send_lock(dev)


def main():
    p = argparse.ArgumentParser(description=__doc__, formatter_class=argparse.RawDescriptionHelpFormatter)
    sub = p.add_subparsers(dest="cmd", required=True)
    sub.add_parser("info").set_defaults(fn=cmd_info)
    sub.add_parser("status").set_defaults(fn=cmd_status)
    sub.add_parser("stats").set_defaults(fn=cmd_stats)
    lg = sub.add_parser("log"); lg.add_argument("--clear", action="store_true"); lg.set_defaults(fn=cmd_log)
    st = sub.add_parser("selftest"); st.add_argument("--mask", type=lambda s: int(s, 0), default=0); st.set_defaults(fn=cmd_selftest)
    b = sub.add_parser("batch"); b.add_argument("words", nargs="+"); b.set_defaults(fn=cmd_batch)
    sub.add_parser("unlock").set_defaults(fn=cmd_unlock)
    sub.add_parser("lock").set_defaults(fn=cmd_lock)
    er = sub.add_parser("eeprom-read"); er.add_argument("--addr", type=lambda s: int(s, 0), default=0); er.add_argument("--length", type=lambda s: int(s, 0), default=16); er.set_defaults(fn=cmd_eeprom_read)
    eb = sub.add_parser("eeprom-write-boot")
    eb.add_argument("--vid", type=lambda s: int(s, 0), default=0x1DF7)
    eb.add_argument("--pid", type=lambda s: int(s, 0), default=0x2500)
    eb.add_argument("--bcd", type=lambda s: int(s, 0), default=None)
    eb.add_argument("--serial", default="0000000001")
    eb.set_defaults(fn=cmd_eeprom_write_boot)
    args = p.parse_args()
    dev = LibUsb()
    try:
        args.fn(dev, args)
    finally:
        dev.close()


if __name__ == "__main__":
    main()
