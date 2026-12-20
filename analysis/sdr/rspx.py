"""RSP1 client with RSP extended protocol (-E) support: real manual AGC/LNA/IF-GR and 16-bit IQ.

Protocol:
  header: 12-byte RTL0 + u32 tuner + u32 gain_count
  if server started with -E: additionally 45-byte RSP capabilities block ('RSP0' magic)
  commands: 5 bytes >BI
  standard: 0x01 freq, 0x02 rate, 0x03 gain mode, 0x04 gain, 0x05 ppm, 0x0d gain index, 0x0e biasT
  extended (-E only): 0x1f antenna, 0x20 LNA state, 0x21 IF gain reduction, 0x22 AGC on/off,
                      0x23 AGC setpoint, 0x24 notch, 0x25 biasT, 0x26 refout
  with -b 16 samples are int16 LE interleaved I,Q (else uint8 offset-binary).
"""
from __future__ import annotations

import os
import signal
import socket
import struct
import subprocess
import time
from dataclasses import dataclass
from pathlib import Path

import numpy as np

_SDR_DIR = Path(__file__).resolve().parent
RSP = Path(os.environ.get("RSP_TCP_EXE", str(_SDR_DIR / "bin" / "rsp_tcp.exe")))
CWD = Path(os.environ.get("RSP_TCP_CWD", str(_SDR_DIR / "bin")))
CMD_NAMES = {
    0x01: "freq", 0x02: "rate", 0x03: "gain_mode", 0x04: "gain_db10", 0x05: "ppm",
    0x08: "agc_standard_noop", 0x0D: "gain_index", 0x0E: "bias_std",
    0x1F: "antenna", 0x20: "lna_state", 0x21: "if_gr", 0x22: "agc_ext", 0x23: "agc_setpoint",
    0x24: "notch", 0x25: "bias_ext", 0x26: "refout",
}

# RSP1 gain table: index -> (LNAstate, IF GR dB) for VHF/band3/bandx, band45
RSP1_INDEX_LNA = [3, 3, 3, 3, 3, 3, 3, 1, 1, 1, 1, 1, 1, 2, 2, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0]
RSP1_INDEX_IFGR = [59, 56, 53, 50, 47, 44, 41, 58, 55, 52, 49, 46, 43, 45, 42, 58, 55, 52, 49, 46, 43, 41, 38, 35, 32, 29, 26, 23, 20]
RSP1_BAND45_LNA = [3, 3, 3, 3, 3, 3, 3, 3, 3, 3, 3, 3, 3, 3, 3, 3, 3, 2, 2, 2, 1, 1, 1, 1, 1, 0, 0, 0, 0]
RSP1_BAND45_IFGR = [59, 57, 54, 52, 50, 47, 45, 43, 40, 38, 36, 33, 31, 29, 27, 24, 22, 27, 24, 22, 32, 29, 27, 25, 22, 27, 25, 22, 20]


def band_of(freq_hz: float) -> str:
    if freq_hz < 60e6:
        return "am"
    if freq_hz < 120e6:
        return "vhf"
    if freq_hz < 250e6:
        return "band3"
    if freq_hz < 420e6:
        return "bandx"
    if freq_hz < 1000e6:
        return "band45"
    return "lband"


@dataclass
class RSPCaps:
    magic: bytes
    version: int
    capabilities: int
    reserved: int
    hardware_version: int
    sample_format: int
    antenna_input_count: int
    third_antenna_name: str
    third_antenna_freq_limit: int
    tuner_count: int
    ifgr_min: int
    ifgr_max: int


class RSPClient:
    """Direct rsp_tcp client. With extended=True the caller must have started rsp_tcp -E."""

    def __init__(self, host="127.0.0.1", port=1234, timeout=10.0, extended=False, bit16=False):
        self.sock = socket.create_connection((host, port), timeout=timeout)
        self.sock.settimeout(timeout)
        self.extended = extended
        self.bit16 = bit16
        hdr = self._recv(12)
        if hdr[:4] != b"RTL0":
            raise RuntimeError(f"bad RTL0 header: {hdr[:4]!r}")
        self.tuner, self.gain_count = struct.unpack(">II", hdr[4:12])
        self.caps: RSPCaps | None = None
        if extended:
            raw = self._recv(45)
            if raw[:4] != b"RSP0":
                raise RuntimeError(f"bad RSP0 capabilities magic: {raw[:8]!r}")
            (version, caps, reserved, hwver, sfmt) = struct.unpack(">IIIII", raw[4:24])
            antenna_count = raw[24]
            name = raw[25:38].split(b"\0", 1)[0].decode("ascii", "replace")
            (third_limit,) = struct.unpack(">i", raw[38:42])
            tuner_count, ifgr_min, ifgr_max = raw[42], raw[43], raw[44]
            self.caps = RSPCaps(raw[:4], version, caps, reserved, hwver, sfmt, antenna_count, name, third_limit, tuner_count, ifgr_min, ifgr_max)
            if sfmt == 2:
                self.bit16 = True

    # ---- low-level ----
    def _recv(self, n: int) -> bytes:
        buf = bytearray(n)
        mv = memoryview(buf)
        got = 0
        while got < n:
            k = self.sock.recv_into(mv[got:], n - got)
            if k <= 0:
                raise ConnectionError("rsp_tcp closed connection")
            got += k
        return bytes(buf)

    def cmd(self, c: int, v: int) -> None:
        self.sock.sendall(struct.pack(">BI", c, int(v) & 0xFFFFFFFF))

    # ---- standard commands ----
    def set_freq(self, hz: float) -> None:
        self.cmd(0x01, int(round(hz)))

    def set_rate(self, rate: int) -> None:
        self.cmd(0x02, int(rate))

    def set_gain_mode(self, manual: bool = True) -> None:
        self.cmd(0x03, 1 if manual else 0)

    def set_gain_db10(self, db10: int) -> None:
        self.cmd(0x04, int(db10))

    def set_gain_index(self, idx: int) -> None:
        self.cmd(0x0D, int(idx))

    # ---- extended commands ----
    def set_agc(self, on: bool) -> None:
        if not self.extended:
            raise RuntimeError("extended mode required (start rsp_tcp with -E)")
        self.cmd(0x22, 1 if on else 0)

    def set_lna(self, state: int) -> None:
        if not self.extended:
            raise RuntimeError("extended mode required")
        self.cmd(0x20, int(state))

    def set_if_gr(self, gr: int) -> None:
        if not self.extended:
            raise RuntimeError("extended mode required")
        self.cmd(0x21, int(gr))

    def set_antenna(self, port: int) -> None:
        if not self.extended:
            raise RuntimeError("extended mode required")
        self.cmd(0x1F, int(port))

    def set_bias(self, on: bool) -> None:
        self.cmd(0x25 if self.extended else 0x0E, 1 if on else 0)

    def set_agc_setpoint(self, db: int) -> None:
        if not self.extended:
            raise RuntimeError("extended mode required")
        self.cmd(0x23, int(db))

    # ---- data ----
    @property
    def bytes_per_sample_pair(self) -> int:
        return 4 if self.bit16 else 2

    def read_raw(self, nsamples: int) -> bytes:
        return self._recv(nsamples * self.bytes_per_sample_pair)

    def read_iq(self, nsamples: int) -> np.ndarray:
        raw = self.read_raw(nsamples)
        if self.bit16:
            a = np.frombuffer(raw, dtype="<i2").astype(np.float32)
            return (a[0::2] + 1j * a[1::2]) / 32768.0
        a = np.frombuffer(raw, dtype=np.uint8).astype(np.float32)
        return ((a[0::2] - 127.5) + 1j * (a[1::2] - 127.5)) / 127.5

    def read_stats(self, nsamples: int) -> dict:
        raw = self.read_raw(nsamples)
        if self.bit16:
            a = np.frombuffer(raw, dtype="<i2").astype(np.float32)
            i, q = a[0::2], a[1::2]
            clip = float(np.mean((a <= -32760) | (a >= 32760))) * 100
            full = 32768.0
        else:
            a = np.frombuffer(raw, dtype=np.uint8).astype(np.float32)
            i, q = a[0::2] - 127.5, a[1::2] - 127.5
            clip = float(np.mean((a <= 1) | (a >= 254))) * 100
            full = 127.5
        std = float(np.sqrt((i * i + q * q).mean() / 2))
        return {
            "std": std, "std_fs": std / full, "clip": clip,
            "min": float(a.min()), "max": float(a.max()),
            "peak_fs": float(max(abs(a.min()), abs(a.max())) / full),
        }

    def skip(self, seconds: float, rate: int) -> None:
        """Discard seconds worth of samples to push any queued buffers out of the pipeline."""
        self.read_raw(max(1, int(seconds * rate)))

    def flush(self, seconds: float, rate: int) -> None:
        self.read_raw(max(1, int(seconds * rate)))

    def drain(self, quiet_s: float = 0.06, max_s: float = 3.0) -> int:
        """Read and discard until the stream goes quiet for quiet_s (caught up with producer).

        rsp_tcp queues up to 500 callback buffers (hundreds of ms at 2 MS/s) when nobody
        reads, so commands are followed by stale samples. Always drain after configuring
        before measuring. Returns number of bytes discarded.
        """
        old = self.sock.gettimeout()
        self.sock.settimeout(quiet_s)
        total = 0
        t0 = time.time()
        try:
            while time.time() - t0 < max_s:
                try:
                    chunk = self.sock.recv(1 << 18)
                except socket.timeout:
                    break
                if not chunk:
                    raise ConnectionError("rsp_tcp closed connection")
                total += len(chunk)
        finally:
            self.sock.settimeout(old)
        return total

    def close(self) -> None:
        try:
            self.sock.close()
        except Exception:
            pass


def shutdown_rsp(port: int = 1234, timeout: float = 8.0) -> bool:
    """Ask a running patched rsp_tcp to exit gracefully (releases RSP1 immediately).

    Waits for the RTL0 header (server does a ~0.5 s device init before the
    command worker starts), sends command 0x40 and drains until the server
    closes the socket.
    """
    try:
        sk = socket.create_connection(("127.0.0.1", port), timeout=2.0)
    except OSError:
        return False
    try:
        sk.settimeout(timeout)
        hdr = b""
        while len(hdr) < 12:
            chunk = sk.recv(12 - len(hdr))
            if not chunk:
                return False
            hdr += chunk
        if hdr[:4] != b"RTL0":
            return False
        sk.sendall(struct.pack(">BI", 0x40, 1))
        try:
            while sk.recv(1 << 16):
                pass
        except OSError:
            pass
        return True
    except OSError:
        return False
    finally:
        try:
            sk.close()
        except Exception:
            pass


def _kill_all() -> None:
    for img in ("rsp_tcp.exe", "rsp_tcp_build.exe"):
        subprocess.run(["taskkill", "/F", "/IM", img], capture_output=True)


def stop_rsp(proc=None, timeout: float = 5.0) -> None:
    """Stop the rsp_tcp server, preferring a clean CTRL_BREAK shutdown so the device is released."""
    if proc is not None and proc.poll() is None:
        try:
            proc.send_signal(signal.CTRL_BREAK_EVENT)
        except Exception:
            pass
        deadline = time.time() + timeout
        while time.time() < deadline:
            if proc.poll() is not None:
                break
            time.sleep(0.1)
        if proc.poll() is None:
            proc.kill()
        time.sleep(0.3)
    _kill_all()


def spawn_rsp(extended=False, bit16=False, rate=2048000, extra=(), wait_port=0.25, tries=20):
    """Kill existing rsp_tcp, start a new one, connect and return (client, proc)."""
    _kill_all()
    time.sleep(1.0)
    args = [RSP, "-s", str(rate)]
    if extended:
        args.append("-E")
    if bit16:
        args += ["-b", "16"]
    args += list(extra)
    last = None
    for attempt in range(tries):
        proc = subprocess.Popen(
            args, cwd=CWD, stdout=subprocess.DEVNULL, stderr=subprocess.DEVNULL,
            creationflags=getattr(subprocess, "CREATE_NEW_PROCESS_GROUP", 0),
        )
        client = None
        for _ in range(16):
            time.sleep(wait_port)
            if proc.poll() is not None:
                break
            try:
                client = RSPClient(extended=extended, bit16=bit16)
                break
            except OSError as e:
                last = e
                client = None
        if client is not None:
            return client, proc
        if proc.poll() is None:
            proc.kill()
        time.sleep(1.5)
    raise RuntimeError(f"rsp_tcp failed to start: {last}")
