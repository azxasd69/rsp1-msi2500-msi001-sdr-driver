"""Measure mirror products with IQ correction on/off through native OpenRSP capture."""
from __future__ import annotations

import datetime as dt
import json
import os
import subprocess
import sys
from pathlib import Path

import numpy as np

SDR_DIR = Path(__file__).resolve().parent
RESULTS = SDR_DIR / "results"
CAPTURE = SDR_DIR / "bin" / "native_capture.exe"
DLL = Path(os.environ.get("SDRPLAY_API_DLL", r"C:\Program Files\SDRplay\API\x64\sdrplay_api.dll"))
sys.path.insert(0, str(SDR_DIR))
from native_baseline import TARGETS, NFFT, psd_welch, parabolic, peak_width_hz  # noqa: E402


def capture(freq, rate, samples, warmup, gr, lna, iq_enable, out_path):
    out_path.parent.mkdir(parents=True, exist_ok=True)
    cmd = [
        str(CAPTURE), "--freq", str(int(round(freq))), "--rate", str(int(round(rate))),
        "--samples", str(samples), "--warmup", str(warmup), "--gr", str(gr), "--lna", str(lna),
        "--dc-enable", "1", "--iq-enable", str(iq_enable),
        "--out", str(out_path), "--dll", str(DLL),
    ]
    p = subprocess.run(cmd, capture_output=True, text=True, timeout=90)
    if p.returncode != 0:
        raise RuntimeError(f"native_capture failed rc={p.returncode}: {p.stderr.strip()} {p.stdout.strip()}")
    meta = json.loads([ln for ln in p.stdout.splitlines() if ln.strip()][-1])
    raw = np.fromfile(out_path, dtype="<i2")
    if raw.size != samples * 2:
        raise RuntimeError(f"unexpected IQ size {raw.size} != {samples * 2}")
    iq = (raw[0::2].astype(np.float32) + 1j * raw[1::2].astype(np.float32)) / 32768.0
    return meta, iq


def peak_in_window(fr, db, off, tol=300.0):
    sel = np.abs(fr - off) <= tol
    if not np.any(sel):
        return None
    i = int(np.where(sel)[0][np.argmax(db[sel])])
    return dict(off_hz=float(fr[i]), level_db=float(db[i]))


def local_floor(fr, db, off, excl=500.0, span=20000.0):
    sel = (np.abs(fr - off) <= span) & (np.abs(fr - off) > excl)
    return float(np.median(db[sel])) if np.any(sel) else float(np.median(db))


def find_peaks(fr, db, floor, min_snr=8.0):
    cand = np.where((db[1:-1] > db[:-2]) & (db[1:-1] >= db[2:]) & (db[1:-1] > floor + min_snr))[0] + 1
    peaks = []
    for k in cand[np.argsort(-db[cand])]:
        fpk, lvl = parabolic(fr, db, int(k))
        if abs(fpk) < 2500.0:
            continue
        if any(abs(fpk - sg * a) < 6000.0 for a in (0.15625, 0.28125) for sg in (1, -1)):
            continue
        if any(abs(fpk - p["off_hz"]) < 500.0 for p in peaks):
            continue
        peaks.append(dict(off_hz=float(fpk), level_db=float(lvl), snr_db=float(lvl - floor),
                          width_hz=peak_width_hz(fr, db, int(k))))
        if len(peaks) >= 80:
            break
    peaks.sort(key=lambda p: -p["level_db"])
    return peaks


def analyze_target(label, center, iq1, iq0, rate):
    fr, db1 = psd_welch(iq1, rate)
    _, db0 = psd_welch(iq0, rate)
    fl1 = float(np.median(db1))
    fl0 = float(np.median(db0))
    p1 = find_peaks(fr, db1, fl1)
    p0 = find_peaks(fr, db0, fl0)

    # candidate offsets: strong peaks in both states; mirror offset is -off (around LO)
    candidates = {}
    for p in p1 + p0:
        if max(p["snr_db"], 0.0) < 12.0 and p["level_db"] < max(fl1, fl0) + 12.0:
            continue
        off = p["off_hz"]
        if abs(off) > rate / 2.0 - 2000.0:
            continue
        key = round(abs(off) / 100.0)
        candidates.setdefault(key, []).append(off)

    pairs = []
    seen = set()
    for key, offs in candidates.items():
        off = max(offs, key=lambda o: peak_in_window(fr, db1, o)["level_db"] if peak_in_window(fr, db1, o) else -999.0)
        if abs(off) < 2500.0:
            continue
        mir = -off
        pair_key = (round(min(off, mir) / 100.0), round(max(off, mir) / 100.0))
        if pair_key in seen:
            continue
        seen.add(pair_key)
        g1 = peak_in_window(fr, db1, off)
        i1 = peak_in_window(fr, db1, mir)
        g0 = peak_in_window(fr, db0, off)
        i0 = peak_in_window(fr, db0, mir)
        if not all((g1, i1, g0, i0)):
            continue
        # main = the side stronger with IQ correction on (if equal, larger absolute frequency)
        if g1["level_db"] >= i1["level_db"]:
            main_off, img_off = off, mir
            main1, img1, main0, img0 = g1, i1, g0, i0
        else:
            main_off, img_off = mir, off
            main1, img1, main0, img0 = i1, g1, i0, g0
        if main1["level_db"] - fl1 < 12.0 and main0["level_db"] - fl0 < 12.0:
            continue
        rej1 = main1["level_db"] - img1["level_db"]
        rej0 = main0["level_db"] - img0["level_db"]
        pairs.append(dict(
            main_off_hz=round(float(main_off), 3),
            image_off_hz=round(float(img_off), 3),
            main_freq_hz=round(float(center + main1["off_hz"]), 3),
            image_freq_hz=round(float(center + img1["off_hz"]), 3),
            main_level_iq1_db=round(float(main1["level_db"]), 2),
            image_level_iq1_db=round(float(img1["level_db"]), 2),
            rejection_iq1_db=round(float(rej1), 2),
            main_level_iq0_db=round(float(main0["level_db"]), 2),
            image_level_iq0_db=round(float(img0["level_db"]), 2),
            rejection_iq0_db=round(float(rej0), 2),
            improvement_db=round(float(rej1 - rej0), 2),
            main_snr_iq1_db=round(float(main1["level_db"] - fl1), 2),
            main_snr_iq0_db=round(float(main0["level_db"] - fl0), 2),
        ))
    pairs.sort(key=lambda x: -x["main_level_iq1_db"])
    # dedupe strongly overlapping / same absolute offset pairs
    return dict(
        label=label, center_hz=center, floor_iq1_db=round(fl1, 2), floor_iq0_db=round(fl0, 2),
        mirror_pairs=pairs,
        top_peaks_iq1=[dict(off_hz=round(p["off_hz"], 3), freq_hz=round(center + p["off_hz"], 3),
                            level_db=round(p["level_db"], 2), snr_db=round(p["snr_db"], 2),
                            width_hz=round(p["width_hz"], 2)) for p in p1[:15]],
        top_peaks_iq0=[dict(off_hz=round(p["off_hz"], 3), freq_hz=round(center + p["off_hz"], 3),
                            level_db=round(p["level_db"], 2), snr_db=round(p["snr_db"], 2),
                            width_hz=round(p["width_hz"], 2)) for p in p0[:15]],
    ), fr, db1, db0


def main():
    rate = 1536000
    samples = 2097152
    warmup = 2.0
    gr, lna = 55, 0
    stamp = dt.datetime.now().strftime("%Y%m%d-%H%M%S")
    iq_dir = RESULTS / f"mirror-iq-{stamp}"
    out = dict(created=dt.datetime.now().isoformat(timespec="seconds"), rate_hz=rate,
               samples=samples, gr_db=gr, lna=lna, targets=[], summary=[])
    arrays = {}
    for idx, (cf, gref, label) in enumerate(TARGETS):
        res = {}
        p1 = iq_dir / f"mirror-{idx}-{int(round(cf))}-iq1.iq16"
        p0 = iq_dir / f"mirror-{idx}-{int(round(cf))}-iq0.iq16"
        print(f"capturing {label}: IQ=1 and IQ=0 ...", flush=True)
        meta1, iq1 = capture(cf, rate, samples, warmup, gr, lna, 1, p1)
        meta0, iq0 = capture(cf, rate, samples, warmup, gr, lna, 0, p0)
        res, fr, db1, db0 = analyze_target(label, cf, iq1, iq0, rate)
        res["capture_iq1"] = meta1
        res["capture_iq0"] = meta0
        out["targets"].append(res)
        arrays[f"freq_{idx}"] = fr.astype(np.float32)
        arrays[f"psd_iq1_{idx}"] = db1.astype(np.float32)
        arrays[f"psd_iq0_{idx}"] = db0.astype(np.float32)
        pairs = res["mirror_pairs"]
        strong = [p for p in pairs if p["main_snr_iq1_db"] >= 15.0]
        print(f"  pairs={len(pairs)} strong={len(strong)} floor iq1={res['floor_iq1_db']:.1f} iq0={res['floor_iq0_db']:.1f}", flush=True)
        for p in strong[:8]:
            print(f"    {p['main_freq_hz']/1e6:12.6f} vs {p['image_freq_hz']/1e6:12.6f} MHz "
                  f"rej iq1={p['rejection_iq1_db']:6.1f} dB iq0={p['rejection_iq0_db']:6.1f} dB "
                  f"impr={p['improvement_db']:+6.1f} dB", flush=True)
    json_path = RESULTS / f"mirror-iq-{stamp}.json"
    npz_path = RESULTS / f"mirror-iq-{stamp}.npz"
    json_path.write_text(json.dumps(out, ensure_ascii=False, indent=1), encoding="utf-8")
    np.savez_compressed(npz_path, **arrays)
    print(f"saved {json_path} and {npz_path}; raw IQ in {iq_dir}", flush=True)


if __name__ == "__main__":
    main()
