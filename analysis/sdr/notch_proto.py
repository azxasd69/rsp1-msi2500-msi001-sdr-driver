"""Offline prototype of a narrow biquad notch bank on saved native IQ recordings."""
from __future__ import annotations

import argparse
import datetime as dt
import json
import sys
from pathlib import Path

import numpy as np

SDR_DIR = Path(__file__).resolve().parent
RESULTS = SDR_DIR / "results"
sys.path.insert(0, str(SDR_DIR))
from native_baseline import psd_welch, NFFT  # noqa: E402

BANDWIDTHS = [50.0, 100.0, 500.0]


def peak_db(fr, db, off, tol=250.0):
    sel = np.abs(fr - off) <= tol
    if not np.any(sel):
        return float(db[int(np.argmin(np.abs(fr - off)))])
    return float(np.max(db[sel]))


def biquad_notch_H(freqs_hz, f0, bw, fs):
    f0 = abs(float(f0))
    q = max(f0 / max(bw, 1.0), 0.5)
    w0 = 2.0 * np.pi * f0 / fs
    alpha = np.sin(w0) / (2.0 * q)
    b0 = 1.0 / (1.0 + alpha)
    b1 = -2.0 * np.cos(w0) / (1.0 + alpha)
    b2 = b0
    a1 = b1
    a2 = (1.0 - alpha) / (1.0 + alpha)
    z = np.exp(-1j * 2.0 * np.pi * np.asarray(freqs_hz) / fs)
    z2 = z * z
    return (b0 + b1 * z + b2 * z2) / (1.0 + a1 * z + a2 * z2)


def eval_composite_H(freqs_hz, lines_abs, bw, fs):
    h = np.ones(np.asarray(freqs_hz).shape, dtype=np.complex128)
    for f0 in lines_abs:
        h *= biquad_notch_H(freqs_hz, f0, bw, fs)
    return h


def apply_notch_bank_to_fft(X, Z, fft_freqs, lines_abs, bw, fs, span_hz=10000.0):
    n = len(X)
    df = fs / n
    m = max(64, int(np.ceil(span_hz / df)))
    for f0 in lines_abs:
        k0 = int(round(f0 * n / fs)) % n
        for center in (k0, (-k0) % n):
            idx = (np.arange(center - m, center + m + 1) % n)
            f = fft_freqs[idx]
            # real-coefficient biquad response at these bins
            w0 = 2.0 * np.pi * f0 / fs
            q = max(f0 / max(bw, 1.0), 0.5)
            alpha = np.sin(w0) / (2.0 * q)
            b0 = 1.0 / (1.0 + alpha)
            b1 = -2.0 * np.cos(w0) / (1.0 + alpha)
            b2 = b0
            a1 = b1
            a2 = (1.0 - alpha) / (1.0 + alpha)
            z = Z[idx]
            z2 = z * z
            X[idx] *= (b0 + b1 * z + b2 * z2) / (1.0 + a1 * z + a2 * z2)


def choose_test_side(offset, all_offsets, fs):
    best = None
    for side in (1.0, -1.0):
        probes = [offset + side * d for d in (100.0, 1000.0, 10000.0, 50000.0)]
        if any(abs(p) > fs / 2.0 - 5000.0 for p in probes):
            continue
        dist = min([abs(p - o) for p in probes for o in all_offsets if abs(p - o) > 1.0] or [1e12])
        if best is None or dist > best[0]:
            best = (dist, side)
    return best[1] if best else 1.0


def main():
    ap = argparse.ArgumentParser()
    ap.add_argument("--catalog", type=Path, required=True)
    ap.add_argument("--iq-dir", type=Path, required=True)
    ap.add_argument("--bandwidths", type=str, default="50,100,500")
    ap.add_argument("--min-snr", type=float, default=15.0)
    args = ap.parse_args()
    bws = [float(x) for x in args.bandwidths.split(",") if x.strip()]
    catalog = json.loads(args.catalog.read_text(encoding="utf-8"))
    rate = int(catalog.get("rate_hz") or 1536000)
    out = {
        "created": dt.datetime.now().isoformat(timespec="seconds"),
        "catalog": str(args.catalog),
        "iq_dir": str(args.iq_dir),
        "method": "offline frequency-domain application of real-coefficient biquad notch responses (zero-wrap); Q=f0/bandwidth",
        "rate_hz": rate,
        "nfft": NFFT,
        "bandwidths_hz": bws,
        "min_snr_db": args.min_snr,
        "targets": [],
    }
    stamp = dt.datetime.now().strftime("%Y%m%d-%H%M%S")
    for idx, target in enumerate(catalog["targets"]):
        center = float(target["center_hz"])
        label = target["label"]
        iq_path = args.iq_dir / f"native-{idx}-{int(round(center))}.iq16"
        if not iq_path.exists():
            print(f"missing {iq_path}, skip", flush=True)
            continue
        raw = np.fromfile(iq_path, dtype="<i2")
        x = (raw[0::2].astype(np.float64) + 1j * raw[1::2].astype(np.float64)) / 32768.0
        n = len(x)
        fr, db_before = psd_welch(x, rate)
        floor_before = float(np.median(db_before))
        strong = [ln for ln in target["lines"] if float(ln["snr_db"]) >= args.min_snr]
        # unique absolute offsets: a real-coefficient biquad notches both +f and -f
        lines_abs = sorted({round(abs(float(ln["offset_hz"])), 1) for ln in strong})
        all_offsets = [float(ln["offset_hz"]) for ln in target["lines"] if float(ln["snr_db"]) >= args.min_snr]
        strongest = max(strong, key=lambda ln: float(ln["snr_db"])) if strong else None
        test_off = float(strongest["offset_hz"]) if strongest else 0.0
        side = choose_test_side(test_off, all_offsets, rate)

        fft_freqs = np.fft.fftfreq(n, d=1.0 / rate)
        Z = np.exp(-1j * 2.0 * np.pi * np.fft.fftfreq(n))
        X0 = np.fft.fft(x)
        t_res = {
            "label": label,
            "center_hz": center,
            "iq_file": str(iq_path),
            "n_lines": len(lines_abs),
            "floor_before_db": round(floor_before, 2),
            "test_line_freq_hz": round(center + test_off, 3) if strongest else None,
            "test_line_offset_hz": round(test_off, 3) if strongest else None,
            "sweep": [],
        }
        for bw in bws:
            X = X0.copy()
            apply_notch_bank_to_fft(X, Z, fft_freqs, lines_abs, bw, rate)
            y = np.fft.ifft(X)
            _, db_after = psd_welch(y, rate)
            floor_after = float(np.median(db_after))
            suppress = []
            for ln in strong:
                off = float(ln["offset_hz"])
                b = peak_db(fr, db_before, off)
                a = peak_db(fr, db_after, off)
                suppress.append({
                    "freq_hz": round(float(ln["freq_hz"]), 3),
                    "offset_hz": round(off, 3),
                    "kind": ln.get("kind"),
                    "before_db": round(b, 2),
                    "after_db": round(a, 2),
                    "suppression_db": round(b - a, 2),
                })
            vals = [s["suppression_db"] for s in suppress]
            response = {}
            for d in (bw * 0.5, bw, 1000.0, 10000.0, 50000.0):
                f = test_off + side * d
                h = eval_composite_H([f], lines_abs, bw, rate)[0]
                response[f"offset_{d:.1f}hz"] = round(float(20.0 * np.log10(max(abs(h), 1e-12))), 2)
            # group delay at 10 kHz from the test line (away from notch core)
            f_gd = test_off + side * 10000.0
            h1 = eval_composite_H([f_gd - 1.0], lines_abs, bw, rate)[0]
            h2 = eval_composite_H([f_gd + 1.0], lines_abs, bw, rate)[0]
            dphi = float(np.angle(h2 * np.conj(h1)))
            gd_us = -dphi / (4.0 * np.pi) * 1e6
            sweep = {
                "bandwidth_hz": bw,
                "floor_after_db": round(floor_after, 2),
                "floor_change_db": round(floor_after - floor_before, 2),
                "suppression_median_db": round(float(np.median(vals)), 2) if vals else None,
                "suppression_mean_db": round(float(np.mean(vals)), 2) if vals else None,
                "suppression_min_db": round(float(np.min(vals)), 2) if vals else None,
                "suppression_max_db": round(float(np.max(vals)), 2) if vals else None,
                "lines_ge_20db": int(sum(1 for v in vals if v >= 20.0)),
                "lines_ge_40db": int(sum(1 for v in vals if v >= 40.0)),
                "response_db": response,
                "group_delay_us_at_10khz": round(float(gd_us), 3),
                "per_line": suppress,
            }
            t_res["sweep"].append(sweep)
            print(f"\n{label} bw={bw:.0f}Hz lines={len(lines_abs)} median={sweep['suppression_median_db']} dB "
                  f"min={sweep['suppression_min_db']} max={sweep['suppression_max_db']} "
                  f"floor_d={sweep['floor_change_db']:+.2f} dB", flush=True)
            print(f"  response from test line ({test_off/1e3:+.1f} kHz): "
                  + " ".join(f"{k}:{v:+.1f}dB" for k, v in response.items()), flush=True)
            top = sorted(suppress, key=lambda s: -s["suppression_db"])[:5]
            print("  best: " + ", ".join(f"{s['freq_hz']/1e6:.6f}MHz:{s['suppression_db']:.1f}dB" for s in top), flush=True)
        out["targets"].append(t_res)
    out_path = RESULTS / f"notch-proto-{stamp}.json"
    out_path.write_text(json.dumps(out, ensure_ascii=False, indent=1), encoding="utf-8")
    print(f"\nsaved {out_path}", flush=True)


if __name__ == "__main__":
    main()
