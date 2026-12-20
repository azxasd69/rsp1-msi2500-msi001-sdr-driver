"""Check whether the non-24-MHz-multiple spur lines are fixed hardware products or depend on sample rate."""
from __future__ import annotations

import datetime as dt
import json
import os
import socket
import struct
import subprocess
import sys
import time
from pathlib import Path

import numpy as np

SDR_DIR = Path(__file__).resolve().parent
RESULTS = SDR_DIR / "results"
LOGS = RESULTS / "logs"
RESULTS.mkdir(parents=True, exist_ok=True)
LOGS.mkdir(parents=True, exist_ok=True)
RSP = Path(os.environ.get("RSP_TCP_EXE", str(SDR_DIR / "bin" / "rsp_tcp.exe")))
CWD = Path(os.environ.get("RSP_TCP_CWD", str(SDR_DIR / "bin")))
NFFT = 16384

LINES = [147.456, 221.184, 276.864, 289.152, 300.000, 313.728, 332.544, 396.000, 409.728, 442.368, 884.736]


def spawn(rate):
    subprocess.run(["taskkill", "/F", "/IM", "rsp_tcp.exe"], capture_output=True)
    time.sleep(1.5)
    out = open(LOGS / "rate_lines.out.log", "wb")
    err = open(LOGS / "rate_lines.err.log", "wb")
    sw = time.time()
    while time.time() - sw < 45:
        p = subprocess.Popen([str(RSP), "-s", str(rate)], cwd=str(CWD), stdout=out, stderr=err,
                             creationflags=0x08000000)
        for _ in range(24):
            time.sleep(0.25)
            if p.poll() is not None:
                break
            try:
                s = socket.create_connection(("127.0.0.1", 1234), timeout=2)
                return p, s
            except OSError:
                pass
        if p.poll() is None:
            p.kill()
        time.sleep(2)
    raise RuntimeError("rsp_tcp failed")


def read_exact(s, n):
    buf = bytearray()
    while len(buf) < n:
        d = s.recv(n - len(buf))
        if not d:
            raise ConnectionError("closed")
        buf += d
    return bytes(buf)


def cmd(s, c, v):
    s.sendall(struct.pack(">BI", c, v & 0xFFFFFFFF))


def drain(s, sec, rate):
    n = int(sec * rate) * 2
    buf = bytearray(1 << 18)
    mv = memoryview(buf)
    got = 0
    while got < n:
        k = s.recv_into(mv[: min(len(buf), n - got)])
        if k <= 0:
            raise ConnectionError("closed")
        got += k


def capture(s, rate, settle=3.0, nsamp=131072):
    drain(s, settle, rate)
    raw = np.frombuffer(read_exact(s, 2 * nsamp), dtype=np.uint8)
    i = raw[0::2].astype(np.float32) - 127.5
    q = raw[1::2].astype(np.float32) - 127.5
    return (i + 1j * q) / 127.5


def psd(x, rate, nfft=NFFT):
    n = min(nfft, len(x))
    hop = n // 2
    w = np.hanning(n).astype(np.float32)
    w2 = float(np.sum(w * w))
    acc = np.zeros(n, dtype=np.float64)
    cnt = 0
    for st in range(0, len(x) - n + 1, hop):
        X = np.fft.fftshift(np.fft.fft(x[st:st + n] * w))
        acc += X.real ** 2 + X.imag ** 2
        cnt += 1
    p = acc / cnt / (rate * w2)
    bin_db = 10 * np.log10(np.maximum(p, 1e-20)) + 10 * np.log10(rate / n)
    fr = (np.arange(n) - n // 2) * (rate / n)
    return fr, bin_db


def main():
    res = dict(created=dt.datetime.now().isoformat(timespec="seconds"), results=[])
    p, s = spawn(1536000)
    read_exact(s, 12)
    try:
        cmd(s, 2, 1536000); cmd(s, 1, 300200000); cmd(s, 3, 1); cmd(s, 4, 280)
        t0 = time.time()
        while time.time() - t0 < 35:
            x = capture(s, 1536000, settle=0.03, nsamp=32768)
            st = float(np.sqrt(np.mean(np.abs(x) ** 2) / 2.0) * 127.5)
            if st > 5.0:
                break
        print(f"gain settled std={st:.2f} LSB", flush=True)
        for rate in (1536000, 2048000):
            cmd(s, 2, rate)
            time.sleep(0.2)
            for lf in LINES:
                cf = int(round(lf * 1e6))
                cmd(s, 1, cf)
                x = capture(s, rate, settle=3.0)
                fr, bdb = psd(x, rate)
                med = float(np.median(bdb))
                sel = np.abs(fr) <= 4000.0
                k = np.where(sel)[0][np.argmax(bdb[sel])]
                lvl = float(bdb[k]); snr = lvl - med
                # strongest other peak (outside DC/artifacts)
                r = bdb.copy()
                r[np.abs(fr) < 15000] = -999
                for a in (0.15625, 0.28125):
                    for sg in (1, -1):
                        r[np.abs(fr - sg * a * rate) < 12000] = -999
                k2 = int(np.argmax(r))
                rec = dict(rate=rate, line=lf, peak_abs=(cf + float(fr[k])) / 1e6, snr=snr, level=lvl,
                           top2_abs=(cf + float(fr[k2])) / 1e6, top2_snr=float(r[k2] - med))
                res["results"].append(rec)
                print(f"rate={rate} line={lf:8.3f}: peak@{(cf+float(fr[k]))/1e6:9.4f} snr={snr:5.1f} dB | next top@{(cf+float(fr[k2]))/1e6:9.4f} snr={rec['top2_snr']:5.1f}", flush=True)
        outp = RESULTS / f"rate-lines-{dt.datetime.now().strftime('%Y%m%d-%H%M%S')}.json"
        outp.write_text(json.dumps(res, ensure_ascii=False, indent=1), encoding="utf-8")
        print("saved", outp, flush=True)
    finally:
        try: s.close()
        except Exception: pass
        time.sleep(0.3)
        try: p.kill()
        except Exception: pass


if __name__ == "__main__":
    main()
