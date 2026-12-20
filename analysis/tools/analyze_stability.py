#!/usr/bin/env python3
# SPDX-License-Identifier: GPL-3.0-or-later
"""Analyze bench_stream stability runs: events, intervals and summary.

Example:
  python analysis/tools/analyze_stability.py \
    --events analysis/bench/results/events-stability-10mhz-*.jsonl \
    --series analysis/bench/results/series-stability-10mhz-*.jsonl \
    --summary analysis/bench/results/baseline-stability-10mhz-*.jsonl

Classifies loss by ISO-transfer duration (8 ms at 10 MHz = 80,000 samples:
64 microframes x 125 us), examines gap clusters, resets and API events,
and correlates loss with the service CPU in one-second intervals.
"""
import argparse
import collections
import glob
import json
import statistics


def load_jsonl(path):
    out = []
    for pat in glob.glob(path):
        with open(pat, encoding="utf-8") as f:
            for line in f:
                line = line.strip()
                if line:
                    out.append(json.loads(line))
    return out


def main():
    ap = argparse.ArgumentParser()
    ap.add_argument("--events", required=True)
    ap.add_argument("--series", required=True)
    ap.add_argument("--summary", default="")
    args = ap.parse_args()

    ev = load_jsonl(args.events)
    ss = load_jsonl(args.series)
    runs = [e for e in ev if e.get("type") in ("run_start", "run_end")]
    fs = next((e.get("fs_hz") for e in runs if e.get("fs_hz")), 10e6)
    ms_full = 8.0  # 64 microframes x 125 us = 8 ms (one ISO alt1 transfer)
    smp_ms = fs / 1e3

    print("== Summary ==")
    for s in load_jsonl(args.summary):
        if s.get("error"):
            print("ERROR:", s["error"])
            continue
        wall = s.get("wall_s", 0)
        print("fs=%.0f Hz, wall=%.2f s, effective=%.0f Hz (%.3f MHz), samples=%d, lost=%d (%.3f%%), "
              "gaps=%d, max_gap=%d (%.2f ms), resets=%d, overlap=%d, below95=%d, "
              "cpu mean=%.2f%% max=%.2f%%, client=%.2f%%, early_stop=%d" % (
                  s["fs_hz"], wall, s["effective_rate_hz"], s["effective_rate_hz"] / 1e6,
                  s["samples"], s["lost_samples"],
                  100.0 * s["lost_samples"] / max(1.0, s["effective_rate_hz"] * wall),
                  s["gap_events"], s["max_gap"], s["max_gap"] / smp_ms, s["resets"],
                  s["overlap_events"], s["seconds_below_95pct"], s["service_cpu_pct"],
                  s["service_cpu_pct_sec_max"], s["client_cpu_pct"], s.get("early_stop", 0)))

    types = collections.Counter(e.get("type") for e in ev)
    print("\n== Events ==", dict(types))
    gaps = [e for e in ev if e.get("type") == "gap"]
    resets = [e for e in ev if e.get("type") == "reset"]
    apiev = [e for e in ev if e.get("type") == "api_event"]
    apierr = [e for e in ev if e.get("type") == "api_error"]
    for e in resets:
        print("  reset t=%.2f fs=%d jump=%d (%.2f ms)" % (e["t"], e["fs"], e["jump"], e["jump"] / smp_ms))
    for e in apiev:
        print("  api_event t=%.2f %s" % (e["t"], {k: v for k, v in e.items() if k not in ("t", "type")}))
    for e in apierr:
        print("  api_error t=%.2f %s" % (e["t"], {k: v for k, v in e.items() if k not in ("t", "type")}))

    cls = collections.Counter()
    cls_sum = collections.Counter()
    for g in gaps:
        ms = g["d"] / smp_ms
        if ms > 1.5 * ms_full:
            k = ">12 ms (2+ transfers)"
        elif ms > 0.75 * ms_full:
            k = "~8 ms (1 transfer)"
        else:
            k = "<6 ms (partial)"
        cls[k] += 1
        cls_sum[k] += g["d"]
    print("\n== Loss by class ==")
    for k in cls:
        print("  %-28s n=%-3d sum=%d samples (%.1f ms)" % (k, cls[k], cls_sum[k], cls_sum[k] / smp_ms))

    clusters = []
    for g in gaps:
        if clusters and g["t"] - clusters[-1][-1]["t"] < 0.6:
            clusters[-1].append(g)
        else:
            clusters.append([g])
    print("\n== Loss clusters == (%d)" % len(clusters))
    for c in clusters:
        print("  t=%7.2f n=%d lost=%d maxd=%.2f ms" % (
            c[0]["t"], len(c), sum(x["d"] for x in c), max(x["d"] for x in c) / smp_ms))
    starts = [c[0]["t"] for c in clusters]
    deltas = [round(starts[i + 1] - starts[i], 2) for i in range(len(starts) - 1)]
    print("  cluster intervals, s:", deltas)

    if ss:
        print("\n== One-second intervals ==")
        print("buckets=%d sum_lost=%d sum_gaps=%d sum_resets=%d" % (
            len(ss), sum(s["lost"] for s in ss), sum(s["gaps"] for s in ss), sum(s["resets"] for s in ss)))
        bad = [s for s in ss if s["lost"] or s["resets"]]
        good = [s for s in ss if not (s["lost"] or s["resets"])]
        if bad and good:
            print("bad seconds=%d (cpu mean %.2f%%, max %.2f%%); good=%d (cpu mean %.2f%%, max %.2f%%)" % (
                len(bad), statistics.mean(s["svc_cpu_pct"] for s in bad), max(s["svc_cpu_pct"] for s in bad),
                len(good), statistics.mean(s["svc_cpu_pct"] for s in good), max(s["svc_cpu_pct"] for s in good)))
        spikes = [s for s in ss if s["svc_cpu_pct"] > 15.0]
        print("cpu spikes >15%%: %d, in seconds with losses: %d" % (
            len(spikes), sum(1 for s in spikes if s["lost"] or s["resets"])))
        print("worst rates (MHz):", [(round(s["rate_hz"] / 1e6, 3), round(s["t"], 1))
                                      for s in sorted(ss, key=lambda x: x["rate_hz"])[:5]])
        print("top cpu (%%):", [(round(s["svc_cpu_pct"], 1), round(s["t"], 1))
                               for s in sorted(ss, key=lambda x: -x["svc_cpu_pct"])[:8]])
        print("bad seconds:")
        for s in bad:
            print("  t=%7.2f rate=%9.0f lost=%8d gaps=%2d resets=%2d svc_cpu=%5.2f cli_cpu=%4.2f" % (
                s["t"], s["rate_hz"], s["lost"], s["gaps"], s["resets"], s["svc_cpu_pct"], s["cli_cpu_pct"]))


if __name__ == "__main__":
    main()
