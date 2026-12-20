"""Native 14-bit IQ baseline and spur catalog through the OpenRSP SDRplay API.

Runs analysis/sdr/bin/native_capture.exe for the control frequencies, saves raw IQ
and Welch PSD snapshots, and writes a JSON catalog for digital suppression work.
"""
from __future__ import annotations

import argparse
import datetime as dt
import json
import os
import subprocess
import sys
from pathlib import Path

import numpy as np

SDR_DIR = Path(__file__).resolve().parent
RESULTS = SDR_DIR / "results"
RESULTS.mkdir(parents=True, exist_ok=True)
CAPTURE = SDR_DIR / "bin" / "native_capture.exe"
DLL = Path(os.environ.get("SDRPLAY_API_DLL", r"C:\Program Files\SDRplay\API\x64\sdrplay_api.dll"))

GRID = 38400.0
NFFT = 131072

TARGETS = [
    (288150000.0, 288000000.0, "288.15MHz (24 MHz x12)"),
    (300150000.0, 300000000.0, "300.15MHz (12 MHz x25)"),
    (409200000.0, 408000000.0, "409.20MHz (12 MHz x34 +45*38.4k)"),
    (147000000.0, 144000000.0, "147.00MHz (12 MHz x12 +90*38.4k)"),
    (240150000.0, 240000000.0, "240.15MHz (24 MHz x10)"),
]


def psd_welch(x: np.ndarray, fs: int, nfft: int = NFFT):
    n = min(nfft, len(x))
    hop = n // 2
    w = np.hanning(n).astype(np.float64)
    w2 = float(np.sum(w * w))
    acc = np.zeros(n, dtype=np.float64)
    cnt = 0
    for st in range(0, len(x) - n + 1, hop):
        seg = x[st:st + n] * w
        X = np.fft.fftshift(np.fft.fft(seg))
        acc += X.real ** 2 + X.imag ** 2
        cnt += 1
    p = acc / max(cnt, 1) / (fs * w2)
    db = 10.0 * np.log10(np.maximum(p, 1e-30))
    fr = (np.arange(n) - n // 2) * (fs / n)
    return fr, db


def parabolic(fr, db, k):
    if 0 < k < len(db) - 1:
        a, b, c = db[k - 1], db[k], db[k + 1]
        den = a - 2 * b + c
        d = 0.5 * (a - c) / den if den != 0 else 0.0
    else:
        d = 0.0
    return float(fr[k] + d * (fr[1] - fr[0])), float(db[k])


def peak_width_hz(fr, db, k, drop_db=3.0):
    if k <= 0 or k >= len(db) - 1:
        return 0.0
    thr = db[k] - drop_db
    l = k
    while l > 0 and db[l - 1] >= thr:
        l -= 1
    r = k
    while r < len(db) - 1 and db[r + 1] >= thr:
        r += 1
    return float(r - l + 1) * float(fr[1] - fr[0])


def analyze(fr, db, center, grid_ref, fs):
    df = float(fr[1] - fr[0])
    floor = float(np.median(db))
    grid_rows = []
    mmin = int(np.ceil((center - fs / 2 + 5000 - grid_ref) / GRID))
    mmax = int(np.floor((center + fs / 2 - 5000 - grid_ref) / GRID))
    for m in range(mmin, mmax + 1):
        off = grid_ref + m * GRID - center
        tol = max(500.0, 4 * df)
        sel = np.abs(fr - off) <= tol
        if not np.any(sel):
            continue
        k = int(np.where(sel)[0][np.argmax(db[sel])])
        fpk, lvl = parabolic(fr, db, k)
        near = (np.abs(fr - off) <= 20000.0) & (np.abs(fr - off) > 1000.0)
        nf = float(np.median(db[near])) if np.any(near) else floor
        grid_rows.append(dict(
            m=int(m), off_hz=float(off), freq_hz=float(center + fpk),
            level_db=float(lvl), local_floor_db=nf, snr_db=float(lvl - nf),
            width_hz=peak_width_hz(fr, db, k),
        ))
    grid_rows.sort(key=lambda r: -r["snr_db"])

    cand = np.where((db[1:-1] > db[:-2]) & (db[1:-1] >= db[2:]) & (db[1:-1] > floor + 6.0))[0] + 1
    tops = []
    for k in cand[np.argsort(-db[cand])]:
        fpk, lvl = parabolic(fr, db, int(k))
        if abs(fpk) < 2500.0:
            continue
        if any(abs(fpk - sg * a * fs) < 6000.0 for a in (0.15625, 0.28125) for sg in (1, -1)):
            continue
        if any(abs(fpk - t["off_hz"]) < 2000.0 for t in tops):
            continue
        tops.append(dict(
            off_hz=float(fpk), freq_hz=float(center + fpk), level_db=float(lvl),
            snr_db=float(lvl - floor), width_hz=peak_width_hz(fr, db, int(k)),
        ))
        if len(tops) >= 25:
            break
    return dict(center=center, grid_ref=grid_ref, df_hz=df, floor_db=floor,
                grid_peaks=grid_rows, top_peaks=tops)


def capture_one(freq, rate, samples, warmup, gr, lna, out_path):
    out_path.parent.mkdir(parents=True, exist_ok=True)
    cmd = [
        str(CAPTURE), "--freq", str(int(round(freq))), "--rate", str(int(round(rate))),
        "--samples", str(samples), "--warmup", str(warmup), "--gr", str(gr), "--lna", str(lna),
        "--out", str(out_path), "--dll", str(DLL),
    ]
    p = subprocess.run(cmd, capture_output=True, text=True, timeout=90)
    if p.returncode != 0:
        raise RuntimeError(f"native_capture failed rc={p.returncode}: {p.stderr.strip()} {p.stdout.strip()}")
    lines = [ln for ln in p.stdout.splitlines() if ln.strip()]
    meta = json.loads(lines[-1])
    raw = np.fromfile(out_path, dtype="<i2")
    if raw.size != samples * 2:
        raise RuntimeError(f"unexpected IQ size {raw.size} != {samples * 2}")
    iq = (raw[0::2].astype(np.float32) + 1j * raw[1::2].astype(np.float32)) / 32768.0
    return meta, iq


def main():
    ap = argparse.ArgumentParser()
    ap.add_argument("--rate", type=int, default=1536000)
    ap.add_argument("--samples", type=int, default=2097152)
    ap.add_argument("--warmup", type=float, default=2.0)
    ap.add_argument("--gr", type=int, default=55)
    ap.add_argument("--lna", type=int, default=0)
    args = ap.parse_args()

    if not CAPTURE.exists():
        raise SystemExit(f"missing {CAPTURE}")
    stamp = dt.datetime.now().strftime("%Y%m%d-%H%M%S")
    iq_dir = RESULTS / f"native-iq-{stamp}"
    out = {
        "created": dt.datetime.now().isoformat(timespec="seconds"),
        "source": "native OpenRSP API 14-bit/16-bit IQ",
        "rate_hz": args.rate,
        "samples": args.samples,
        "nfft": NFFT,
        "grid_hz": GRID,
        "gr_db": args.gr,
        "lna": args.lna,
        "targets": [],
    }
    arrays = {}
    for idx, (cf, gref, label) in enumerate(TARGETS):
        out_path = iq_dir / f"native-{idx}-{int(round(cf))}.iq16"
        print(f"capturing {label} -> {out_path}", flush=True)
        meta, iq = capture_one(cf, args.rate, args.samples, args.warmup, args.gr, args.lna, out_path)
        fr, db = psd_welch(iq, args.rate)
        res = analyze(fr, db, cf, gref, args.rate)
        res["label"] = label
        res["capture"] = meta
        res["std"] = float(np.sqrt(np.mean(np.abs(iq) ** 2)))
        out["targets"].append(res)
        arrays[f"freq_{idx}"] = fr.astype(np.float32)
        arrays[f"psd_{idx}"] = db.astype(np.float32)
        print(f"  floor={res['floor_db']:.1f} dB std={res['std']:.4f} max_abs={meta.get('max_abs')} resets={meta.get('resets')}", flush=True)
        print("  top grid peaks (m, abs MHz, SNR dB, level dB):", flush=True)
        for r in res["grid_peaks"][:8]:
            print(f"    m={r['m']:5d} f={r['freq_hz']/1e6:12.6f} snr={r['snr_db']:6.1f} lvl={r['level_db']:7.1f} w={r['width_hz']:.1f}Hz", flush=True)
        print("  top non-grid peaks:", flush=True)
        for r in res["top_peaks"][:8]:
            print(f"    off={r['off_hz']/1e3:9.3f} kHz f={r['freq_hz']/1e6:12.6f} lvl={r['level_db']:7.1f} snr={r['snr_db']:5.1f} w={r['width_hz']:.1f}Hz", flush=True)

    json_path = RESULTS / f"native-baseline-{stamp}.json"
    npz_path = RESULTS / f"native-baseline-{stamp}.npz"
    json_path.write_text(json.dumps(out, ensure_ascii=False, indent=1), encoding="utf-8")
    np.savez_compressed(npz_path, **arrays)
    print(f"saved {json_path} and {npz_path}; raw IQ in {iq_dir}", flush=True)


if __name__ == "__main__":
    main()
