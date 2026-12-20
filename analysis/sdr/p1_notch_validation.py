"""P1 check: useful signal near a suppressed spur on a real RSP1 IQ recording."""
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

FS = 1536000.0
BW = 100.0


def notch_alpha(w0, f0, bw, fs):
    sw = np.sin(w0)
    half = min(bw * 0.5, f0 * 0.99)
    if half > 0 and sw > 1e-9:
        bw_oct = np.log2((f0 + half) / (f0 - half))
        return sw * np.sinh((np.log(2.0) * 0.5) * bw_oct * w0 / sw)
    return sw / (2.0 * max(f0 / bw, 0.5))


def build_h(n, lines_abs, bw, fs):
    freqs = np.fft.fftfreq(n, d=1.0 / fs)
    H = np.ones(n, dtype=np.complex128)
    df = fs / n
    m = max(64, int(np.ceil(20000.0 / df)))
    for f0 in lines_abs:
        k0 = int(round(f0 * n / fs)) % n
        for center in (k0, (-k0) % n):
            idx = (np.arange(center - m, center + m + 1) % n)
            f = freqs[idx]
            w0 = 2.0 * np.pi * f0 / fs
            alpha = notch_alpha(w0, f0, bw, fs)
            b0 = 1.0 / (1.0 + alpha)
            b1 = -2.0 * np.cos(w0) / (1.0 + alpha)
            b2 = b0
            a1 = b1
            a2 = (1.0 - alpha) / (1.0 + alpha)
            z = np.exp(-1j * 2.0 * np.pi * f / fs)
            z2 = z * z
            H[idx] *= (b0 + b1 * z + b2 * z2) / (1.0 + a1 * z + a2 * z2)
    return H


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument('--catalog', required=True, type=Path)
    parser.add_argument('--iq', required=True, type=Path)
    args = parser.parse_args()
    RESULTS.mkdir(parents=True, exist_ok=True)
    cat = json.loads(args.catalog.read_text(encoding="utf-8"))
    target = next(t for t in cat["targets"] if "288.15" in t["label"])
    center = float(target["center_hz"])
    lines = [l for l in target["lines"] if float(l["snr_db"]) >= 15.0]
    lines_abs = sorted({round(abs(float(l["offset_hz"])), 1) for l in lines})
    raw = np.fromfile(args.iq, dtype="<i2")
    x0 = (raw[0::2].astype(np.float64) + 1j * raw[1::2].astype(np.float64)) / 32768.0
    n = len(x0)
    print(f"building H: n={n} lines={len(lines_abs)}", flush=True)
    H = build_h(n, lines_abs, BW, FS)
    apply_filter = lambda x: np.fft.ifft(np.fft.fft(x) * H)

    # CW tones next to the strong suppressed 288.600 MHz line (+450 kHz)
    line_off = 450000.0
    deltas = [25.0, 50.0, 100.0, 250.0, 1000.0, 5000.0, 20000.0]
    amp = 0.003
    t = np.arange(n, dtype=np.float64)
    x = x0.copy()
    for d in deltas:
        x += amp * np.exp(1j * 2.0 * np.pi * (line_off + d) * t / FS)
    y = apply_filter(x)
    fr, db_before = psd_welch(x, int(FS))
    _, db_after = psd_welch(y, int(FS))
    cw_rows = []
    for d in deltas:
        f = line_off + d
        e = np.exp(-1j * 2.0 * np.pi * f * t / FS)
        ab = abs(np.mean(x * e))
        aa = abs(np.mean(y * e))
        gain_db = 20.0 * np.log10(max(aa, 1e-15) / max(ab, 1e-15))
        sel = np.abs(fr - f) <= 1500.0
        pk_b = float(np.max(db_before[sel]))
        pk_a = float(np.max(db_after[sel]))
        seln = (np.abs(fr - f) <= 5000.0) & (np.abs(fr - f) > 200.0)
        fl_b = float(np.median(db_before[seln]))
        fl_a = float(np.median(db_after[seln]))
        cw_rows.append({
            "delta_hz": d, "freq_hz": round(center + f, 3),
            "gain_db": round(float(gain_db), 3),
            "snr_before_db": round(pk_b - fl_b, 2),
            "snr_after_db": round(pk_a - fl_a, 2),
            "snr_change_db": round((pk_a - fl_a) - (pk_b - fl_b), 2),
        })
        print(f"  CW +{d:7.1f} Hz: gain={gain_db:+6.2f} dB  SNR {pk_b-fl_b:5.1f} -> {pk_a-fl_a:5.1f} dB", flush=True)

    # BPSK useful signal 2 kHz beside the suppressed line, 2 kSym/s
    rng = np.random.default_rng(20261219)
    sym_rate = 2000.0
    spb = int(round(FS / sym_rate))
    nsym = n // spb
    nuse = nsym * spb
    bits = rng.integers(0, 2, size=nsym)
    syms = (2.0 * bits - 1.0).astype(np.float64)
    wave_syms = np.repeat(syms, spb)
    carrier = line_off + 2000.0
    tt = np.arange(n, dtype=np.float64)
    wave = np.zeros(n, dtype=np.complex128)
    wave[:nuse] = wave_syms * np.exp(1j * 2.0 * np.pi * carrier * tt[:nuse] / FS)
    amp_b = 0.003
    xb = x0 + amp_b * wave
    yb = apply_filter(xb)

    def demod(sig):
        mix = sig[:nuse] * np.exp(-1j * 2.0 * np.pi * carrier * tt[:nuse] / FS)
        z = mix.reshape(nsym, spb).mean(axis=1)
        dec = (np.real(z) >= 0).astype(np.int64)
        err = int(np.sum(dec != bits))
        ideal = (2.0 * bits - 1.0)
        scale = float(np.mean(np.real(z) * ideal))
        err_vec = np.real(z) - scale * ideal
        evm = float(np.sqrt(np.mean(err_vec ** 2)) / max(abs(scale), 1e-15))
        snr = -20.0 * np.log10(max(evm, 1e-15))
        return err, err / nsym, snr

    eb, pb, sb = demod(xb)
    ea, pa, sa = demod(yb)
    bpsk = {
        "delta_hz": 2000.0, "freq_hz": round(center + carrier, 3),
        "sym_rate": sym_rate, "symbols": nsym,
        "ber_before": round(float(pb), 6), "ber_after": round(float(pa), 6),
        "errors_before": eb, "errors_after": ea,
        "snr_before_db": round(float(sb), 2), "snr_after_db": round(float(sa), 2),
        "snr_change_db": round(float(sa - sb), 2),
    }
    print(f"  BPSK +2000 Hz: BER {pb:.6f}->{pa:.6f} ({eb}->{ea} / {nsym}), "
          f"SNR {sb:.2f}->{sa:.2f} dB", flush=True)

    out = {
        "created": dt.datetime.now().isoformat(timespec="seconds"),
        "iq_file": str(args.iq),
        "center_hz": center, "rate_hz": FS, "bandwidth_hz": BW,
        "lines_abs_hz": lines_abs,
        "cw_next_to_288_6": cw_rows,
        "bpsk_next_to_288_6": bpsk,
    }
    path = RESULTS / f"p1-useful-signal-{dt.datetime.now().strftime('%Y%m%d-%H%M%S')}.json"
    path.write_text(json.dumps(out, ensure_ascii=False, indent=1), encoding="utf-8")
    print("saved", path, flush=True)


if __name__ == "__main__":
    main()
