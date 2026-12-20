"""Build a digital-suppression spur catalog from native baseline and compare with rsp_tcp."""
from __future__ import annotations

import argparse
import datetime as dt
import glob
import json
from pathlib import Path

RESULTS = Path(__file__).resolve().parent / "results"
REFERENCE = Path(__file__).resolve().parent / "baseline" / "spur-grid-20261219-194611.json"


def latest_native():
    paths = sorted(glob.glob(str(RESULTS / "native-baseline-*.json")))
    if not paths:
        raise SystemExit("no native-baseline-*.json found")
    return Path(paths[-1])


def classify(freq_hz: float, center_hz: float, grid_ref_hz: float, m_grid, lines_hz):
    n12 = round(freq_hz / 12_000_000.0)
    if abs(freq_hz - n12 * 12_000_000.0) <= 150.0:
        return "harmonic_12_24mhz"
    if m_grid is not None:
        return "grid_38.4k"
    q = (freq_hz - grid_ref_hz) / 38_400.0
    if abs(q - round(q)) <= 0.03:
        return "grid_38.4k"
    mirror = 2.0 * center_hz - freq_hz
    if any(abs(mirror - f) <= 250.0 for f in lines_hz):
        return "lo_mirror_pair"
    return "non_grid_peak"


def build(native_path: Path, ref_path: Path):
    native = json.loads(native_path.read_text(encoding="utf-8"))
    ref = json.loads(ref_path.read_text(encoding="utf-8")) if ref_path.exists() else None
    ref_by_center = {}
    if ref:
        for t in ref.get("targets", []):
            ref_by_center[round(float(t.get("center", 0.0)))] = t

    out = {
        "created": dt.datetime.now().isoformat(timespec="seconds"),
        "native_baseline": str(native_path),
        "rsp_tcp_reference": str(ref_path) if ref else None,
        "rate_hz": native.get("rate_hz"),
        "targets": [],
        "comparison": [],
    }

    for t in native["targets"]:
        center = float(t["center"])
        grid = [dict(r, source="grid") for r in t.get("grid_peaks", [])]
        tops = [dict(r, source="top") for r in t.get("top_peaks", [])]
        merged = []
        for r in sorted(grid + tops, key=lambda x: -x["snr_db"]):
            if r["snr_db"] < 8.0:
                continue
            if any(abs(r["freq_hz"] - x["freq_hz"]) <= 1000.0 for x in merged):
                continue
            merged.append(r)
        lines_hz = [r["freq_hz"] for r in merged if r["snr_db"] >= 15.0]
        grid_ref = float(t.get("grid_ref", 0.0))
        lines = []
        for r in merged:
            kind = classify(r["freq_hz"], center, grid_ref, r.get("m"), lines_hz)
            lines.append({
                "freq_hz": round(float(r["freq_hz"]), 3),
                "offset_hz": round(float(r["freq_hz"] - center), 3),
                "snr_db": round(float(r["snr_db"]), 2),
                "level_db": round(float(r["level_db"]), 2),
                "width_hz": round(float(r.get("width_hz", 0.0)), 2),
                "kind": kind,
                "m_grid": r.get("m"),
                "source": r.get("source"),
            })
        lines.sort(key=lambda x: -x["snr_db"])
        target_out = {
            "label": t.get("label"),
            "center_hz": center,
            "floor_db": round(float(t.get("floor_db", 0.0)), 2),
            "lines": lines,
        }
        out["targets"].append(target_out)

        rt = ref_by_center.get(round(center))
        if rt:
            def main_line(tt):
                gp = tt.get("grid_peaks") or []
                if not gp:
                    return None
                return max(gp, key=lambda x: x.get("snr_db", -999.0))
            ng = main_line(t)
            nr = main_line(rt)
            if ng and nr:
                out["comparison"].append({
                    "label": t.get("label"),
                    "center_hz": center,
                    "native_freq_hz": round(float(ng["freq_hz"]), 3),
                    "rsp_tcp_freq_hz": round(float(nr["freq_hz"]), 3),
                    "freq_diff_hz": round(float(ng["freq_hz"]) - float(nr["freq_hz"]), 3),
                    "native_snr_db": round(float(ng["snr_db"]), 2),
                    "rsp_tcp_snr_db": round(float(nr["snr_db"]), 2),
                    "snr_diff_db": round(float(ng["snr_db"]) - float(nr["snr_db"]), 2),
                    "native_level_db": round(float(ng["level_db"]), 2),
                    "rsp_tcp_level_db": round(float(nr["level_db"]), 2),
                    "level_diff_db": round(float(ng["level_db"]) - float(nr["level_db"]), 2),
                })
    return out


def main():
    ap = argparse.ArgumentParser()
    ap.add_argument("--native", type=Path, default=None)
    ap.add_argument("--reference", type=Path, default=REFERENCE)
    ap.add_argument("--out", type=Path, default=None)
    args = ap.parse_args()
    native_path = args.native or latest_native()
    out = build(native_path, args.reference)
    out_path = args.out or (RESULTS / f"spur-catalog-{dt.datetime.now().strftime('%Y%m%d-%H%M%S')}.json")
    out_path.write_text(json.dumps(out, ensure_ascii=False, indent=1), encoding="utf-8")
    print("catalog:", out_path)
    for t in out["targets"]:
        strong = [l for l in t["lines"] if l["snr_db"] >= 15.0]
        print(f"\n{t['label']} center={t['center_hz']/1e6:.6f} MHz lines>=15dB: {len(strong)}")
        for l in strong[:12]:
            print(f"  {l['freq_hz']/1e6:12.6f} MHz off={l['offset_hz']/1e3:+9.3f} kHz "
                  f"SNR={l['snr_db']:5.1f} lvl={l['level_db']:7.1f} w={l['width_hz']:.1f}Hz {l['kind']}")
    print("\ncomparison with rsp_tcp reference:")
    for c in out["comparison"]:
        print(f"  {c['label']}: dF={c['freq_diff_hz']:+.3f} Hz dSNR={c['snr_diff_db']:+.2f} dB "
              f"dLevel={c['level_diff_db']:+.2f} dB")


if __name__ == "__main__":
    main()
