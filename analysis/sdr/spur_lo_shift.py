"""Check whether side products around the 288 MHz spur are fixed in RF or move with LO/center."""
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
import rspx
from spur_grid_check import psd_welch, parabolic

FS = 1536000
NSAMP = 2097152


def main():
    c, proc = rspx.spawn_rsp(extended=True, bit16=True, rate=FS)
    try:
        c.set_gain_mode(True)
        c.set_gain_db10(280)
        c.set_freq(288150000.0)
        t0 = time.time()
        while time.time() - t0 < 25:
            c.skip(0.25, FS)
            st = c.read_stats(32768)
            if st["std_fs"] > 0.02:
                break
        print(f"settled {time.time()-t0:.1f}s {st}", flush=True)
        out = dict(created=dt.datetime.now().isoformat(timespec="seconds"), fs=FS, centers=[])
        for cf in (288150000.0, 288450000.0, 287850000.0):
            c.set_freq(cf)
            c.skip(2.0, FS)
            x = c.read_iq(NSAMP)
            fr, db = psd_welch(x, FS)
            floor = float(np.median(db))
            cand = np.where((db[1:-1] > db[:-2]) & (db[1:-1] >= db[2:]) & (db[1:-1] > floor + 8.0))[0] + 1
            tops = []
            for k in cand[np.argsort(-db[cand])]:
                fpk, lvl = parabolic(fr, db, int(k))
                if abs(fpk) < 2500.0:
                    continue
                if any(abs(fpk - sg * a * FS) < 6000.0 for a in (0.15625, 0.28125) for sg in (1, -1)):
                    continue
                if any(abs(fpk - t["off_hz"]) < 5000.0 for t in tops):
                    continue
                tops.append(dict(off_hz=float(fpk), abs_hz=float(cf + fpk), level_db=float(lvl), snr_db=float(lvl - floor)))
                if len(tops) >= 18:
                    break
            out["centers"].append(dict(center=cf, floor_db=floor, top_peaks=tops))
            print(f"\ncenter={cf/1e6:.3f} MHz floor={floor:.1f}", flush=True)
            for t in tops[:12]:
                print(f"  abs={t['abs_hz']/1e6:12.6f} MHz off={t['off_hz']/1e3:9.3f} kHz lvl={t['level_db']:7.1f} snr={t['snr_db']:5.1f}", flush=True)
        stamp = dt.datetime.now().strftime("%Y%m%d-%H%M%S")
        p = RESULTS / f"spur-lo-shift-{stamp}.json"
        p.write_text(json.dumps(out, ensure_ascii=False, indent=1), encoding="utf-8")
        print("saved", p, flush=True)
    finally:
        rspx.stop_rsp(proc)


if __name__ == "__main__":
    main()
