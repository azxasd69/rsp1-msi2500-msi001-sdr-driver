//! Shareable, allowlisted diagnostic report. Raw JSON/CSV are intentionally separate.

use std::collections::VecDeque;
use std::fmt::Write;

use crate::capabilities::ConnectionSnapshot;
use crate::diag::{section, DeviceView};

const WINDOW_NS: u64 = 30_000_000_000;
const MAX_SAMPLE_GAP_NS: u64 = 5_000_000_000;
const MAX_SAMPLES: usize = 120;
const COUNTERS: [&str; 8] = [
    "received_blocks",
    "delivered_blocks",
    "dropped_blocks",
    "missing_samples",
    "read_errors",
    "usb_bytes_queued",
    "usb_bytes_dropped",
    "iso_errors",
];

#[derive(Clone, Debug, PartialEq)]
struct ServiceIdentity {
    version: String,
    build: String,
    pid: Option<u32>,
}

impl From<&ConnectionSnapshot> for ServiceIdentity {
    fn from(diag: &ConnectionSnapshot) -> Self {
        Self {
            version: diag.service_version.clone(),
            build: diag.build_tag.clone(),
            pid: diag.service_pid,
        }
    }
}

#[derive(Debug)]
struct Sample {
    service: ServiceIdentity,
    slot: u16,
    generation: u32,
    lease: u32,
    serial: String,
    streaming: bool,
    suspended: bool,
    hw_ver: u8,
    mode: u8,
    alt: u8,
    rate: Option<f64>,
    decimation: Option<u16>,
    ts: u64,
    counts: [Option<u64>; COUNTERS.len()],
}

impl Sample {
    fn new(snapshot: &DeviceView, diag: &ConnectionSnapshot) -> Self {
        let has = |mask| snapshot.sections_mask & mask != 0;
        let params_ok = has(section::PARAMS) && snapshot.params.valid;
        let ds = has(section::DEVICE_STATS);
        let ts = has(section::TRANSPORT_STATS);
        Self {
            service: diag.into(),
            slot: snapshot.slot_id,
            generation: snapshot.generation,
            lease: snapshot.lease_id,
            serial: snapshot.serial.clone(),
            streaming: snapshot.streaming,
            suspended: snapshot.suspended,
            hw_ver: snapshot.hw_ver,
            mode: snapshot.stream_mode,
            alt: snapshot.alt,
            rate: (params_ok && snapshot.params.fs_hz.is_finite() && snapshot.params.fs_hz > 0.0)
                .then_some(snapshot.params.fs_hz),
            decimation: params_ok.then_some(snapshot.params.decimation),
            ts: snapshot.ts_mono_ns,
            counts: [
                ds.then_some(snapshot.dstats.blocks),
                ds.then_some(snapshot.dstats.published),
                ds.then_some(snapshot.dstats.dropped),
                ds.then_some(snapshot.dstats.gap_samples),
                ds.then_some(snapshot.dstats.read_errors),
                ts.then_some(snapshot.tstats.bytes_queued),
                ts.then_some(snapshot.tstats.bytes_dropped),
                (ts && snapshot.stream_mode == 0).then_some(snapshot.tstats.iso_errors),
            ],
        }
    }

    fn continuous_with(&self, prev: &Self) -> bool {
        self.streaming
            && prev.streaming
            && !self.suspended
            && !prev.suspended
            && self.service == prev.service
            && self.slot == prev.slot
            && self.generation == prev.generation
            && self.lease == prev.lease
            && self.serial == prev.serial
            && self.hw_ver == prev.hw_ver
            && self.mode == prev.mode
            && self.alt == prev.alt
            && self.rate == prev.rate
            && self.decimation == prev.decimation
            && self.rate.is_some()
            && self
                .ts
                .checked_sub(prev.ts)
                .is_some_and(|dt| dt <= MAX_SAMPLE_GAP_NS)
            && self
                .counts
                .iter()
                .zip(prev.counts.iter())
                .all(|(now, old)| match (now, old) {
                    (Some(now), Some(old)) => now >= old,
                    (None, None) => true,
                    _ => false,
                })
    }
}

/// The latest uninterrupted, comparable run of passive monitoring snapshots.
#[derive(Default)]
pub struct TesterReportHistory {
    samples: VecDeque<Sample>,
}

impl TesterReportHistory {
    pub fn clear(&mut self) {
        self.samples.clear();
    }

    pub fn record(&mut self, snapshot: &DeviceView, diag: &ConnectionSnapshot) {
        let sample = Sample::new(snapshot, diag);
        if let Some(prev) = self.samples.back() {
            if !sample.continuous_with(prev) {
                self.clear();
            } else if sample.ts == prev.ts {
                // A cached snapshot isn't another observation or a longer window.
                return;
            }
        }
        self.samples.push_back(sample);
        while self.samples.len() > MAX_SAMPLES {
            self.samples.pop_front();
        }
    }

    /// English keys make reports easy to compare across UI languages. The report
    /// prints an explicit allowlist, never Debug/JSON for the full input objects.
    pub fn report(&self, diag: &ConnectionSnapshot, slot: Option<u16>) -> Option<String> {
        let end = self.samples.back()?;
        if end.service != ServiceIdentity::from(diag) || slot.is_some_and(|s| s != end.slot) {
            return None;
        }
        let start = end
            .ts
            .checked_sub(WINDOW_NS)
            .and_then(|cutoff| self.samples.iter().rev().find(|sample| sample.ts <= cutoff));
        let mut out = String::from("RSP1 tester report v1\n");
        let _ = writeln!(out, "service_version: {}", safe_tag(&end.service.version));
        let _ = writeln!(out, "service_build: {}", safe_tag(&end.service.build));
        let _ = writeln!(out, "hardware_revision: {}", end.hw_ver);
        let _ = writeln!(out, "streaming: {}", end.streaming && !end.suspended);
        let _ = writeln!(out, "sample_rate_hz: {}", value(end.rate));
        let _ = writeln!(out, "decimation: {}", value(end.decimation));
        let _ = writeln!(
            out,
            "usb_mode: {}",
            match end.mode {
                0 => "ISO",
                1 => "Bulk",
                _ => "unknown",
            }
        );
        let _ = writeln!(out, "usb_alt: {}", end.alt);
        match start {
            Some(start) => {
                let _ = writeln!(
                    out,
                    "interval_seconds: {:.3}",
                    (end.ts - start.ts) as f64 / 1e9
                );
                for ((name, now), old) in COUNTERS.iter().zip(end.counts).zip(start.counts) {
                    let delta = now.zip(old).and_then(|(n, o)| n.checked_sub(o));
                    let _ = writeln!(out, "delta_{name}: {}", value(delta));
                }
            }
            None => {
                out.push_str("interval_seconds: unknown (need 30 s of continuous monitoring)\n");
                for name in COUNTERS {
                    let _ = writeln!(out, "delta_{name}: unknown");
                }
            }
        }
        Some(out)
    }
}

fn value<T: std::fmt::Display>(v: Option<T>) -> String {
    v.map(|v| v.to_string()).unwrap_or_else(|| "unknown".into())
}

// A version/build label is expected to be a bounded token, not a local path,
// arbitrary multiline text or a machine dump. Preserve ordinary semver/git tags.
fn safe_tag(s: &str) -> &str {
    if !s.is_empty()
        && s.len() <= 80
        && s.trim() == s
        && s.bytes()
            .all(|b| b.is_ascii_alphanumeric() || b" .-_+".contains(&b))
    {
        s
    } else {
        "unknown"
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::diag::{DeviceParamsView, DeviceStatsView, TransportStatsView};

    fn service() -> ConnectionSnapshot {
        ConnectionSnapshot {
            service_version: "OpenRSP 3.15.2-49".into(),
            build_tag: "abc123".into(),
            service_pid: Some(9999),
            ..Default::default()
        }
    }

    fn sample(second: u64) -> DeviceView {
        DeviceView {
            slot_id: 8,
            generation: 1,
            lease_id: 777,
            serial: "SECRET-SERIAL".into(),
            streaming: true,
            stream_mode: 1,
            hw_ver: 1,
            alt: 1,
            ts_mono_ns: second * 1_000_000_000,
            sections_mask: section::PARAMS | section::DEVICE_STATS | section::TRANSPORT_STATS,
            params: DeviceParamsView {
                valid: true,
                fs_hz: 2_000_000.0,
                decimation: 1,
                rf_hz: 99_999_999.0,
                ..Default::default()
            },
            dstats: DeviceStatsView {
                blocks: 100 + second * 10,
                published: 90 + second * 8,
                dropped: 10 + second * 2,
                gap_samples: second * 3,
                read_errors: 1,
                ..Default::default()
            },
            tstats: TransportStatsView {
                bytes_queued: second * 1000,
                bytes_dropped: 0,
                ..Default::default()
            },
            ..Default::default()
        }
    }

    #[test]
    fn reports_measured_deltas_and_no_identifiers() {
        let mut history = TesterReportHistory::default();
        let diag = service();
        for second in 1..=31 {
            history.record(&sample(second), &diag);
        }
        let report = history.report(&diag, Some(8)).unwrap();
        for expected in [
            "service_version: OpenRSP 3.15.2-49",
            "service_build: abc123",
            "sample_rate_hz: 2000000",
            "decimation: 1",
            "usb_mode: Bulk",
            "interval_seconds: 30.000",
            "delta_delivered_blocks: 240",
            "delta_dropped_blocks: 60",
            "delta_missing_samples: 90",
            "delta_read_errors: 0",
            "delta_usb_bytes_queued: 30000",
            "delta_iso_errors: unknown",
        ] {
            assert!(report.contains(expected), "missing {expected}: {report}");
        }
        for private in [
            "SECRET-SERIAL",
            "9999",
            "777",
            "99999999",
            "slot_id",
            "pid",
            "lease",
            "serial",
            "rf_hz",
        ] {
            assert!(!report.contains(private), "leaked {private}");
        }
        assert!(history.report(&diag, Some(9)).is_none());
    }

    #[test]
    fn discontinuities_and_missing_values_never_look_like_zero() {
        let diag = service();
        let mut history = TesterReportHistory::default();
        for second in 1..=31 {
            history.record(&sample(second), &diag);
        }
        let mut changed = sample(32);
        changed.dstats.read_errors = 0; // reset of even one counter
        history.record(&changed, &diag);
        assert!(history
            .report(&diag, Some(8))
            .unwrap()
            .contains("delta_delivered_blocks: unknown"));
        for second in 33..=63 {
            history.record(&sample(second), &diag);
        }
        assert!(history
            .report(&diag, Some(8))
            .unwrap()
            .contains("interval_seconds: 30.000"));
        let mut changed = sample(64);
        changed.sections_mask &= !section::TRANSPORT_STATS;
        history.record(&changed, &diag);
        assert!(history
            .report(&diag, Some(8))
            .unwrap()
            .contains("delta_usb_bytes_queued: unknown"));
        let changed = sample(70); // gap in observed monitoring
        history.record(&changed, &diag);
        assert!(history
            .report(&diag, Some(8))
            .unwrap()
            .contains("interval_seconds: unknown"));
        let mut changed_diag = diag.clone();
        changed_diag.service_pid = Some(42);
        assert!(history.report(&changed_diag, Some(8)).is_none());
    }

    #[test]
    fn state_receives_report_and_resets_it_on_error_or_slot_change() {
        use crate::diag::{DiagResponse, MonitorData};
        use crate::state::PanelState;
        let mut state = PanelState::new("dll".into());
        state.diag = service();
        for second in 1..=31 {
            state.apply_diag_response(Ok(DiagResponse::Monitor(MonitorData {
                slots: vec![],
                snapshot: Some(sample(second)),
                snapshot_error: None,
            })));
        }
        assert!(state
            .monitor
            .tester_report
            .report(&state.diag, state.monitor.selected_slot)
            .unwrap()
            .contains("interval_seconds: 30.000"));
        state.monitor.reset_history();
        assert!(state
            .monitor
            .tester_report
            .report(&state.diag, Some(8))
            .is_none());
        state.apply_diag_response(Ok(DiagResponse::Monitor(MonitorData {
            slots: vec![],
            snapshot: Some(sample(32)),
            snapshot_error: Some("failed".into()),
        })));
        assert!(state
            .monitor
            .tester_report
            .report(&state.diag, Some(8))
            .is_none());
    }

    #[test]
    fn rate_change_and_paused_stream_start_a_new_window() {
        let diag = service();
        let mut history = TesterReportHistory::default();
        for second in 1..=31 {
            history.record(&sample(second), &diag);
        }
        let mut changed = sample(32);
        changed.params.fs_hz = 3_000_000.0;
        history.record(&changed, &diag);
        let report = history.report(&diag, Some(8)).unwrap();
        assert!(report.contains("sample_rate_hz: 3000000"));
        assert!(report.contains("interval_seconds: unknown"));
        changed.streaming = false;
        history.record(&changed, &diag);
        let report = history.report(&diag, Some(8)).unwrap();
        assert!(report.contains("streaming: false"));
        assert!(report.contains("delta_received_blocks: unknown"));
    }

    #[test]
    fn no_snapshot_or_unavailable_metadata_is_not_fabricated() {
        let mut history = TesterReportHistory::default();
        let mut diag = service();
        diag.service_version.clear();
        diag.build_tag = r"C:\Users\Private\build".into();
        assert!(history.report(&diag, None).is_none());
        let mut snap = sample(1);
        snap.params.valid = false;
        history.record(&snap, &diag);
        let report = history.report(&diag, None).unwrap();
        assert!(report.contains("service_version: unknown"));
        assert!(report.contains("service_build: unknown"));
        assert!(report.contains("sample_rate_hz: unknown"));
        assert!(!report.contains("Private"));
        history.clear();
        assert!(history.report(&diag, None).is_none());
    }
}
