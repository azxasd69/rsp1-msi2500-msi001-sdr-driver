"""Fine-resolution check of RSP1 internal spurs on the n*12 MHz + m*38.4 kHz grid.

Uses the bundled rsp_tcp (16-bit IQ, default 1.536 MS/s) and analyses Welch PSD
around selected 12/24 MHz harmonics. Saves JSON summary and NPZ spectra to
analysis/sdr/results/.

Usage: python analysis/sdr/spur_grid_check.py [fs_hz]
"""
from __future__ import annotations

import datetime as dt
import json
import sys
import time
from pathlib import Path

import numpy as np

SDR_DIR = Path(__file__).resolve().parent
RESULTS = SDR_DIR / "results"
RESULTS.mkdir(parents=True, exist_ok=True)
sys.path.insert(0, str(SDR_DIR))

import rspx  # noqa: E402

FS = int(sys.argv[1]) if len(sys.argv) > 1 else 1536000
GRID = 38400.0
NFFT = 131072
NSAMP = 2097152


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


def analyze(fr, db, center, grid_ref, fs):
    df = float(fr[1] - fr[0])
    floor = float(np.median(db))
    # local noise floor near each grid point (median in +/- 20 kHz, excluding +/- 1 kHz)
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
        snr = lvl - nf
        grid_rows.append(dict(m=int(m), off_hz=float(off), freq_hz=float(center + fpk),
                              level_db=float(lvl), local_floor_db=nf, snr_db=float(snr)))
    grid_rows.sort(key=lambda r: -r["snr_db"])

    # top local maxima outside DC / known rsp_tcp artifacts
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
        tops.append(dict(off_hz=float(fpk), freq_hz=float(center + fpk), level_db=float(lvl), snr_db=float(lvl - floor)))
        if len(tops) >= 25:
            break
    return dict(center=center, grid_ref=grid_ref, df_hz=df, floor_db=floor,
                grid_peaks=grid_rows, top_peaks=tops)


def main():
    t_start = dt.datetime.now()
    c, proc = rspx.spawn_rsp(extended=True, bit16=True, rate=FS)
    rate = FS
    try:
        print(f"spawned rsp_tcp pid={proc.pid} bit16={c.bit16} caps={c.caps}", flush=True)
        c.set_rate(rate)
        c.set_gain_mode(True)
        c.set_gain_db10(280)

        # settle gain on the first target until stream is alive
        c.set_freq(288150000.0)
        t0 = time.time()
        st = None
        while time.time() - t0 < 20.0:
            c.skip(0.25, rate)
            st = c.read_stats(32768)
            if st["std_fs"] > 0.02:
                break
        print(f"gain settled after {time.time()-t0:.1f}s stats={st}", flush=True)

        targets = [
            # (center_hz, grid_ref_hz, label)
            (288150000.0, 288000000.0, "288.15MHz (24 MHz x12)"),
            (300150000.0, 300000000.0, "300.15MHz (12 MHz x25)"),
            (409200000.0, 408000000.0, "409.20MHz (12 MHz x34 +45*38.4k)"),
            (147000000.0, 144000000.0, "147.00MHz (12 MHz x12 +90*38.4k)"),
            (240150000.0, 240000000.0, "240.15MHz (24 MHz x10)"),
        ]
        out = dict(created=t_start.isoformat(timespec="seconds"), fs=rate, grid_hz=GRID,
                   bit16=bool(c.bit16), nfft=NFFT, nsamp=NSAMP, targets=[])
        arrays = {}
        for idx, (cf, gref, label) in enumerate(targets):
            c.set_freq(cf)
            c.skip(2.0, rate)
            x = c.read_iq(NSAMP)
            st = c.read_stats(1)
            fr, db = psd_welch(x, rate)
            res = analyze(fr, db, cf, gref, rate)
            res["label"] = label
            res["stats"] = st
            res["std"] = float(np.sqrt(np.mean(np.abs(x) ** 2)))
            out["targets"].append(res)
            arrays[f"freq_{idx}"] = fr.astype(np.float32)
            arrays[f"psd_{idx}"] = db.astype(np.float32)
            gp = res["grid_peaks"][:8]
            print(f"\n=== {label} center={cf/1e6:.6f} MHz std={res['std']:.4f} floor={res['floor_db']:.1f} dB ===", flush=True)
            print("top grid peaks (m, abs MHz, SNR dB, level dB):", flush=True)
            for r in gp:
                print(f"  m={r['m']:5d} f={r['freq_hz']/1e6:12.6f} snr={r['snr_db']:6.1f} lvl={r['level_db']:7.1f}", flush=True)
            print("top non-grid peaks:", flush=True)
            for r in res["top_peaks"][:8]:
                print(f"  off={r['off_hz']/1e3:9.3f} kHz f={r['freq_hz']/1e6:12.6f} lvl={r['level_db']:7.1f} snr={r['snr_db']:5.1f}", flush=True)

        stamp = dt.datetime.now().strftime("%Y%m%d-%H%M%S")
        jp = RESULTS / f"spur-grid-{stamp}.json"
        np.savez_compressed(RESULTS / f"spur-grid-{stamp}.npz", **arrays)
        jp.write_text(json.dumps(out, ensure_ascii=False, indent=1), encoding="utf-8")
        print("\nsaved", jp, flush=True)
    finally:
        try:
            rspx.stop_rsp(proc)
        except Exception as e:  # noqa: BLE001
            print("stop error:", e, flush=True)


if __name__ == "__main__":
    main()
