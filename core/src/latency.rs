use std::collections::VecDeque;
use std::time::{Duration, Instant};

/// Rolling window capacity for real-time calibrated warm 1-RTT samples.
pub const RTT_WINDOW_SIZE: usize = 16;
/// Sparkline history capacity surfaced to the Radar telemetry area card.
pub const SPARKLINE_WINDOW_SIZE: usize = 24;
/// Prune samples older than this when newer samples arrive so the rolling median
/// tracks gradual network drift without stale inertia.
pub const RTT_SAMPLE_MAX_AGE: Duration = Duration::from_secs(120);
/// Expire idle cached API samples completely after this age so UI never displays hours-old RTT.
pub const API_STALE_EXPIRE_AGE: Duration = Duration::from_secs(180);
/// Floor threshold above which an unconfirmed jump is treated as a suspect
/// idle-reconnect / single-packet retransmit spike.
pub const RECONNECT_SUSPECT_FLOOR_MS: u64 = 550;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct LatencySummary {
    pub warm_rtt_ms: u64,
    pub p95_rtt_ms: u64,
    pub jitter_ms: u64,
    pub grade: &'static str,
}

fn exact_median_sorted(sorted: &[u64]) -> u64 {
    let n = sorted.len();
    if n == 0 {
        return 0;
    }
    if n % 2 == 1 {
        sorted[n / 2]
    } else {
        (sorted[n / 2 - 1] + sorted[n / 2]) / 2
    }
}

/// Hyndman-Fan type-7 linear-interpolated quantile (numpy/R default). With a 16-sample window the
/// old nearest-rank `ceil` always returned the window MAX, so one stray retransmit pinned "P95";
/// interpolation keeps the tail honest (still dominated by the slowest samples) without that bias.
fn percentile_sorted(sorted: &[u64], pct: f64) -> u64 {
    match sorted.len() {
        0 => 0,
        1 => sorted[0],
        n => {
            let h = ((n - 1) as f64) * pct.clamp(0.0, 1.0);
            let lo = h.floor() as usize;
            let hi = (lo + 1).min(n - 1);
            let frac = h - lo as f64;
            let v = sorted[lo] as f64 + (sorted[hi] as f64 - sorted[lo] as f64) * frac;
            v.round() as u64
        }
    }
}

pub fn compute_latency_grade(warm_ms: u64, p95_ms: u64, jitter_ms: u64) -> &'static str {
    if warm_ms <= 200 && p95_ms <= 280 && jitter_ms <= 20 {
        "S"
    } else if warm_ms <= 320 && p95_ms <= 480 && jitter_ms <= 45 {
        "A"
    } else if warm_ms <= 520 && p95_ms <= 800 {
        "B"
    } else {
        "C"
    }
}

/// Hampel-MAD outlier-resistant estimator returning `(warm_rtt_ms, p95_rtt_ms, jitter_ms)`:
/// - Computes exact even/odd median `M` (zero downward bias on clean `N=4` lines) and scaled
///   `sigma = 1.4826 * MAD`.
/// - Marks a point as an outlier only when `|x - M| > max(3 * sigma, 0.35 * M, 80ms)` (`N >= 4`),
///   filtering isolated proxy/Wi-Fi stutters without hiding real tail instability.
/// - `p95_rtt_ms` is always computed over the FULL raw sample window so tail stalls stay honest.
pub fn compute_robust_latency_stats(raw_samples: &[u64]) -> Option<LatencySummary> {
    if raw_samples.is_empty() {
        return None;
    }
    let mut sorted = raw_samples.to_vec();
    sorted.sort_unstable();
    let p95_rtt_ms = percentile_sorted(&sorted, 0.95);

    if sorted.len() <= 3 {
        let warm_rtt_ms = exact_median_sorted(&sorted);
        let jitter_ms = (sorted[sorted.len() - 1] - sorted[0]) / 2;
        return Some(LatencySummary {
            warm_rtt_ms,
            p95_rtt_ms,
            jitter_ms,
            grade: compute_latency_grade(warm_rtt_ms, p95_rtt_ms, jitter_ms),
        });
    }

    let med = exact_median_sorted(&sorted);
    let mut abs_devs: Vec<u64> = sorted.iter().map(|&x| x.abs_diff(med)).collect();
    abs_devs.sort_unstable();
    let mad = exact_median_sorted(&abs_devs);
    let sigma = (mad as f64) * 1.4826;
    let hampel_limit = (3.0 * sigma)
        .max((med as f64) * 0.35)
        .max(80.0) as u64;

    let mut inliers: Vec<u64> = sorted
        .iter()
        .copied()
        .filter(|&x| x.abs_diff(med) <= hampel_limit)
        .collect();
    if inliers.is_empty() {
        inliers = sorted;
    }
    let warm_rtt_ms = exact_median_sorted(&inliers);
    let jitter_ms = if inliers.len() >= 2 {
        (inliers[inliers.len() - 1] - inliers[0]) / 2
    } else {
        0
    };
    Some(LatencySummary {
        warm_rtt_ms,
        p95_rtt_ms,
        jitter_ms,
        grade: compute_latency_grade(warm_rtt_ms, p95_rtt_ms, jitter_ms),
    })
}

/// Convenience `(warm_rtt_ms, jitter_ms)` wrapper over `compute_robust_latency_stats`.
pub fn compute_robust_latency(raw_samples: &[u64]) -> Option<(u64, u64)> {
    compute_robust_latency_stats(raw_samples).map(|s| (s.warm_rtt_ms, s.jitter_ms))
}

/// Per-channel real-time RTT estimator combining:
/// - 16-sample Hampel-MAD sliding window (immune to isolated retransmits/GC spikes)
/// - Dual-rate EWMA (`alpha = 0.25`) + 2-sample CUSUM step detector (instant route-shift snap)
/// - RFC 3550 smoothed inter-arrival jitter `J <- J + (|d_i| - J) / 8`
/// - Honest raw P95 tail + 24-point sparkline ring buffer + sample-age expiry
#[derive(Debug, Default, Clone)]
pub struct ChannelRttTracker {
    identity: Option<String>,
    samples: VecDeque<(Instant, u64)>,
    sparkline: VecDeque<u64>,
    ewma_rtt: Option<f64>,
    rfc3550_jitter: f64,
    prev_sample: Option<u64>,
    last_sample_at: Option<Instant>,
}

impl ChannelRttTracker {
    pub fn new() -> Self {
        Self::default()
    }

    pub fn clear(&mut self) {
        self.identity = None;
        self.samples.clear();
        self.sparkline.clear();
        self.ewma_rtt = None;
        self.rfc3550_jitter = 0.0;
        self.prev_sample = None;
        self.last_sample_at = None;
    }

    pub fn is_empty(&self) -> bool {
        self.samples.is_empty()
    }

    pub fn sync_identity(&mut self, identity: &str) {
        if self.identity.as_deref() != Some(identity) {
            self.clear();
            self.identity = Some(identity.to_string());
        }
    }

    fn prune(&mut self, now: Instant) {
        while self.samples.len() > 1 {
            let Some((ts, _)) = self.samples.front() else {
                break;
            };
            if now.saturating_duration_since(*ts) > RTT_SAMPLE_MAX_AGE {
                self.samples.pop_front();
            } else {
                break;
            }
        }
    }

    /// Expire cached samples completely when no live sample arrived within `max_age`.
    pub fn expire_if_stale(&mut self, now: Instant, max_age: Duration) {
        if let Some(last) = self.last_sample_at {
            if now.saturating_duration_since(last) > max_age {
                let id = self.identity.clone();
                self.clear();
                self.identity = id;
            }
        }
    }

    pub fn sample_age_secs(&self, now: Instant) -> Option<u64> {
        self.last_sample_at
            .map(|t| now.saturating_duration_since(t).as_secs())
    }

    pub fn recent_rtts(&self) -> Vec<u64> {
        self.sparkline.iter().copied().collect()
    }

    pub fn current_summary(&self) -> Option<LatencySummary> {
        if self.samples.is_empty() {
            return None;
        }
        let values: Vec<u64> = self.samples.iter().map(|(_, ms)| *ms).collect();
        let mut stats = compute_robust_latency_stats(&values)?;
        // Blend Hampel-MAD median (75%) with steady-state EWMA (25%) for jitter-free display
        // without masking genuine step transitions.
        if let Some(ewma) = self.ewma_rtt {
            if self.samples.len() >= 4 {
                let blended = (stats.warm_rtt_ms as f64) * 0.75 + ewma * 0.25;
                stats.warm_rtt_ms = blended.round().max(1.0) as u64;
            }
        }
        if self.samples.len() >= 4 && self.rfc3550_jitter > 0.0 {
            let rfc_j = self.rfc3550_jitter.round() as u64;
            stats.jitter_ms = stats.jitter_ms.min(rfc_j.max(stats.jitter_ms / 2));
        }
        stats.grade = compute_latency_grade(stats.warm_rtt_ms, stats.p95_rtt_ms, stats.jitter_ms);
        Some(stats)
    }

    pub fn current_metrics(&self) -> Option<(u64, u64)> {
        self.current_summary().map(|s| (s.warm_rtt_ms, s.jitter_ms))
    }

    pub fn baseline_rtt(&self) -> Option<u64> {
        self.current_summary().map(|s| s.warm_rtt_ms)
    }

    pub fn is_suspect_spike(&self, sample_ms: u64) -> bool {
        match self.baseline_rtt() {
            Some(base) => Self::spike_vs(base, sample_ms),
            None => sample_ms >= RECONNECT_SUSPECT_FLOOR_MS,
        }
    }

    pub fn is_step_drop(&self, sample_ms: u64) -> bool {
        self.baseline_rtt().is_some_and(|base| Self::drop_vs(base, sample_ms))
    }

    /// Single-pass anomaly check (one robust summary instead of two on the hot path).
    pub fn needs_confirmation(&self, sample_ms: u64) -> bool {
        match self.baseline_rtt() {
            Some(base) => Self::spike_vs(base, sample_ms) || Self::drop_vs(base, sample_ms),
            None => sample_ms >= RECONNECT_SUSPECT_FLOOR_MS,
        }
    }

    #[inline]
    fn spike_vs(base: u64, sample_ms: u64) -> bool {
        let ratio_limit = base.saturating_mul(14) / 10;
        let abs_floor = base.saturating_add(120);
        (sample_ms >= RECONNECT_SUSPECT_FLOOR_MS && sample_ms >= abs_floor)
            || (sample_ms >= ratio_limit && sample_ms >= base.saturating_add(85))
    }

    #[inline]
    fn drop_vs(base: u64, sample_ms: u64) -> bool {
        sample_ms.saturating_add(80) <= base && sample_ms.saturating_mul(10) <= base.saturating_mul(7)
    }

    fn push_sample(&mut self, now: Instant, ms: u64) {
        let val = ms.max(1);
        self.samples.push_back((now, val));
        while self.samples.len() > RTT_WINDOW_SIZE {
            self.samples.pop_front();
        }
        self.sparkline.push_back(val);
        while self.sparkline.len() > SPARKLINE_WINDOW_SIZE {
            self.sparkline.pop_front();
        }
        if let Some(prev) = self.prev_sample {
            let delta = val.abs_diff(prev) as f64;
            self.rfc3550_jitter += (delta - self.rfc3550_jitter) / 8.0;
        }
        self.prev_sample = Some(val);
        self.ewma_rtt = Some(match self.ewma_rtt {
            Some(cur) if self.samples.len() >= 4 => {
                // Winsorize isolated stutters before updating EWMA so one Hampel-rejected spike
                // never drags the blended baseline upward; confirmed step shifts still snap via
                // `reset_window_for_step()`.
                let max_dev = (cur * 0.25).max(50.0).max(self.rfc3550_jitter * 2.5);
                let clamped = (val as f64).clamp(cur - max_dev, cur + max_dev);
                cur * 0.75 + clamped * 0.25
            }
            Some(cur) => cur * 0.75 + (val as f64) * 0.25,
            None => val as f64,
        });
        self.last_sample_at = Some(now);
        self.prune(now);
    }

    fn reset_window_for_step(&mut self) {
        self.samples.clear();
        self.ewma_rtt = None;
        self.rfc3550_jitter = 0.0;
        self.prev_sample = None;
    }

    pub fn record_sample(&mut self, now: Instant, sample_ms: u64) {
        self.push_sample(now, sample_ms);
    }

    /// Resolve an anomalous first sample paired with an immediate warm confirmation sample.
    /// Returns `true` if `first_ms` was classified as a transient spike/reconnect and discarded.
    pub fn record_confirmed_pair(&mut self, now: Instant, first_ms: u64, confirm_ms: u64) -> bool {
        let first_ms = first_ms.max(1);
        let confirm_ms = confirm_ms.max(1);

        if self.is_suspect_spike(first_ms) {
            let confirm_is_spike = self.is_suspect_spike(confirm_ms);
            let confirm_much_faster = confirm_ms.saturating_mul(2) < first_ms;
            if !confirm_is_spike {
                self.push_sample(now, confirm_ms);
                return true;
            }
            if confirm_much_faster {
                // `first_ms` was a cold-reconnect spike, while `confirm_ms` itself is a real step
                // degradation (still suspect vs old baseline): drop `first_ms` and snap to `confirm_ms`.
                self.reset_window_for_step();
                self.push_sample(now, confirm_ms);
                return true;
            }
            // Genuine degradation confirmed by 2 consecutive warm probes: snap immediately.
            self.reset_window_for_step();
            self.push_sample(now, first_ms);
            self.push_sample(now, confirm_ms);
            return false;
        }

        if self.is_step_drop(first_ms) && self.is_step_drop(confirm_ms) {
            self.reset_window_for_step();
            self.push_sample(now, first_ms);
            self.push_sample(now, confirm_ms);
            return false;
        }

        self.push_sample(now, first_ms);
        self.push_sample(now, confirm_ms);
        false
    }

    pub fn record_bootstrap_samples(&mut self, now: Instant, raw_samples: &[u64]) {
        if raw_samples.is_empty() {
            return;
        }
        let cleaned: Vec<u64> = raw_samples.iter().map(|&ms| ms.max(1)).collect();
        let min_ms = cleaned.iter().copied().min().unwrap_or(1);
        let mut filtered: Vec<u64> = cleaned
            .iter()
            .copied()
            .filter(|&ms| {
                let severe_reconnect = ms >= RECONNECT_SUSPECT_FLOOR_MS && ms >= min_ms.saturating_mul(2);
                let slow_start_outlier =
                    ms.saturating_mul(100) >= min_ms.saturating_mul(155) && ms >= min_ms.saturating_add(110);
                !(severe_reconnect || slow_start_outlier)
            })
            .collect();
        if filtered.is_empty() {
            filtered = cleaned;
        }

        self.reset_window_for_step();
        for ms in filtered.into_iter().take(RTT_WINDOW_SIZE) {
            self.push_sample(now, ms);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn hampel_mad_suppresses_isolated_spike_and_fixes_n4_clean_bias() {
        // Isolated 464ms spike over ~319ms line is filtered by Hampel-MAD
        let stats = compute_robust_latency_stats(&[315, 464, 319, 324]).unwrap();
        assert_eq!(stats.warm_rtt_ms, 319);
        assert_eq!(stats.p95_rtt_ms, 443); // Interpolated raw-tail P95 stays honest (not the bare max)
        assert!(stats.jitter_ms <= 5);

        // Clean N=4 line uses true even median (239), not biased P25 (238)
        let clean = compute_robust_latency_stats(&[237, 238, 240, 241]).unwrap();
        assert_eq!(clean.warm_rtt_ms, 239);
        assert_eq!(clean.jitter_ms, 2);
    }

    #[test]
    fn hampel_mad_preserves_genuinely_unstable_jitter() {
        let stats = compute_robust_latency_stats(&[250, 310, 380, 460]).unwrap();
        assert!(stats.jitter_ms >= 60);
        assert_eq!(stats.p95_rtt_ms, 448);
    }

    #[test]
    fn p95_interpolates_instead_of_pinning_window_max() {
        let mut window: Vec<u64> = (0..15).map(|i| 240 + i).collect();
        window.push(900); // one stray retransmit in a full 16-sample window
        let stats = compute_robust_latency_stats(&window).unwrap();
        assert!(stats.p95_rtt_ms < 900 && stats.p95_rtt_ms > 254);
        assert_eq!(percentile_sorted(&[100], 0.95), 100);
        assert_eq!(percentile_sorted(&[], 0.95), 0);
    }

    #[test]
    fn robust_latency_handles_small_sample_counts() {
        assert_eq!(compute_robust_latency(&[]), None);
        assert_eq!(compute_robust_latency(&[210]), Some((210, 0)));
        assert_eq!(compute_robust_latency(&[200, 240]), Some((220, 20)));
        assert_eq!(compute_robust_latency(&[200, 210, 230]), Some((210, 15)));
    }

    #[test]
    fn tracker_discards_transient_reconnect_spike_and_records_sparkline() {
        let mut t = ChannelRttTracker::new();
        let t0 = Instant::now();
        t.sync_identity("198.51.100.42|LAX|7897");
        t.record_bootstrap_samples(t0, &[293, 291, 294]);
        assert_eq!(t.baseline_rtt(), Some(293));

        assert!(t.needs_confirmation(1276));
        let discarded = t.record_confirmed_pair(t0 + Duration::from_secs(5), 1276, 292);
        assert!(discarded);
        assert_eq!(t.baseline_rtt(), Some(292));
        assert_eq!(t.recent_rtts(), vec![293, 291, 294, 292]);
    }

    #[test]
    fn tracker_snaps_on_confirmed_degradation_and_expires_when_stale() {
        let mut t = ChannelRttTracker::new();
        let t0 = Instant::now();
        t.sync_identity("198.51.100.42|LAX|7897");
        t.record_bootstrap_samples(t0, &[150, 152, 148, 151]);

        // Even when confirm_ms is < first_ms/2 (290 < 300), 290 is still a step degradation vs 150!
        let discarded = t.record_confirmed_pair(t0 + Duration::from_secs(5), 600, 290);
        assert!(discarded);
        assert_eq!(t.baseline_rtt(), Some(290));

        // Genuine 2-sample degradation
        let discarded2 = t.record_confirmed_pair(t0 + Duration::from_secs(10), 640, 620);
        assert!(!discarded2);
        assert_eq!(t.baseline_rtt(), Some(630));

        // Stale expiry prevents hours-old numbers during idle skip_api
        t.expire_if_stale(t0 + Duration::from_secs(200), API_STALE_EXPIRE_AGE);
        assert!(t.is_empty());
        assert_eq!(t.baseline_rtt(), None);
    }

    #[test]
    fn tracker_bootstrap_drops_cold_slow_start_outlier_and_flushes_on_identity_change() {
        let mut t = ChannelRttTracker::new();
        let t0 = Instant::now();
        t.sync_identity("198.51.100.42|LAX|7897");
        t.record_bootstrap_samples(t0, &[1276, 238]);
        assert_eq!(t.baseline_rtt(), Some(238));
        t.record_bootstrap_samples(t0 + Duration::from_secs(1), &[460, 260]);
        assert_eq!(t.baseline_rtt(), Some(260));
        t.sync_identity("45.77.12.34|NRT|7897");
        assert!(t.is_empty());
    }

    #[test]
    fn winsorized_ewma_and_tighter_spike_guard_resist_moderate_stutter() {
        let mut t = ChannelRttTracker::new();
        let t0 = Instant::now();
        t.sync_identity("192.220.27.106|7897");
        t.record_bootstrap_samples(t0, &[280, 282, 279, 281]);
        assert_eq!(t.baseline_rtt(), Some(280));
        // +115ms stutter on a 280ms line now triggers instant 1-RTT confirmation
        assert!(t.needs_confirmation(395));
        // Even an unconfirmed +100ms stutter stays tightly damped by Winsorized EWMA + Hampel-MAD
        t.record_sample(t0 + Duration::from_secs(3), 380);
        let after = t.baseline_rtt().unwrap();
        assert!(after <= 286, "expected <= 286ms after single stutter, got {after}");
    }
}
