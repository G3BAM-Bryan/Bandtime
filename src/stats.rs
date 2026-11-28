//! Average DT, with a per-station cap and a median/MAD outlier trim.
//!
//! WSJT-X `DT` is how late the signal started versus the local clock, in
//! seconds. Positive DT means the clock is ahead of the station (the signal
//! looks late). The correction that pulls DT toward zero is `-average`.

#[derive(Clone, Debug)]
pub struct Sample {
    pub dt: f64,
    pub station: String,
    pub at_ms: u64,
}

#[derive(Clone, Debug)]
pub struct StatsOpts {
    pub now_ms: u64,
    pub max_age_ms: u64,
    pub per_station: usize,
    pub trim: bool,
    /// How many robust standard deviations (1.4826·MAD) to keep.
    pub sigma: f64,
}

#[derive(Clone, Debug)]
pub struct Estimate {
    pub mean: f64,
    pub trimmed_mean: f64,
    pub median: f64,
    pub stdev: f64,
    pub count: usize,
    pub trimmed_count: usize,
    pub dropped: usize,
}

impl Estimate {
    pub fn empty() -> Self {
        Self {
            mean: 0.0,
            trimmed_mean: 0.0,
            median: 0.0,
            stdev: 0.0,
            count: 0,
            trimmed_count: 0,
            dropped: 0,
        }
    }

    pub fn shown(&self, trim: bool) -> f64 {
        if trim { self.trimmed_mean } else { self.mean }
    }
}

pub fn estimate(samples: &[Sample], opts: &StatsOpts) -> Estimate {
    let mut kept: Vec<(u64, String, f64)> = samples
        .iter()
        .filter(|s| s.dt.is_finite())
        .filter(|s| opts.max_age_ms == 0 || s.at_ms + opts.max_age_ms >= opts.now_ms)
        .map(|s| (s.at_ms, s.station.clone(), s.dt))
        .collect();
    kept.sort_by_key(|s| s.0);

    if opts.per_station > 0 {
        let mut counts = std::collections::HashMap::<String, usize>::new();
        let mut capped = Vec::with_capacity(kept.len());
        for item in kept.into_iter().rev() {
            let n = counts.entry(item.1.clone()).or_insert(0);
            if *n < opts.per_station {
                *n += 1;
                capped.push(item);
            }
        }
        capped.reverse();
        kept = capped;
    }

    if kept.is_empty() {
        return Estimate::empty();
    }

    let values: Vec<f64> = kept.iter().map(|s| s.2).collect();
    let mean = values.iter().sum::<f64>() / values.len() as f64;
    let median = median_of(&values);
    let stdev = stdev_of(&values, mean);

    let (trimmed, dropped) = if opts.trim && values.len() >= 4 {
        let mut absdev: Vec<f64> = values.iter().map(|v| (v - median).abs()).collect();
        let mad = median_of(&absdev);
        let _ = &mut absdev;
        let scale = 1.4826 * mad;
        let limit = if scale < 1e-6 {
            0.25
        } else {
            (opts.sigma.max(0.5) * scale).max(0.05)
        };
        let trimmed: Vec<f64> = values
            .iter()
            .copied()
            .filter(|v| (v - median).abs() <= limit)
            .collect();
        let dropped = values.len().saturating_sub(trimmed.len());
        if trimmed.is_empty() {
            (values.clone(), 0)
        } else {
            (trimmed, dropped)
        }
    } else {
        (values.clone(), 0)
    };

    let trimmed_mean = trimmed.iter().sum::<f64>() / trimmed.len() as f64;
    Estimate {
        mean,
        trimmed_mean,
        median,
        stdev,
        count: values.len(),
        trimmed_count: trimmed.len(),
        dropped,
    }
}

fn median_of(values: &[f64]) -> f64 {
    if values.is_empty() {
        return 0.0;
    }
    let mut xs = values.to_vec();
    xs.sort_by(|a, b| a.partial_cmp(b).unwrap_or(std::cmp::Ordering::Equal));
    let n = xs.len();
    if n % 2 == 1 {
        xs[n / 2]
    } else {
        0.5 * (xs[n / 2 - 1] + xs[n / 2])
    }
}

fn stdev_of(values: &[f64], mean: f64) -> f64 {
    if values.len() < 2 {
        return 0.0;
    }
    let var = values.iter().map(|v| (v - mean).powi(2)).sum::<f64>() / (values.len() - 1) as f64;
    var.sqrt()
}

const CQ_MODIFIERS: &[&str] = &[
    "DX", "NA", "SA", "EU", "AS", "AF", "OC", "JA", "POTA", "SOTA", "QRP", "FD", "TEST", "FOX",
    "HOUND", "WW", "RTTY", "FIELD", "UP", "DOWN",
];

fn looks_like_call(token: &str) -> bool {
    let core: String = token.chars().filter(|c| *c != '/').collect();
    if core.len() < 3 || core.len() > 10 {
        return false;
    }
    let has_letter = core.chars().any(|c| c.is_ascii_alphabetic());
    let has_digit = core.chars().any(|c| c.is_ascii_digit());
    has_letter && has_digit && core.chars().all(|c| c.is_ascii_alphanumeric())
}

/// Transmitting station in a standard FT8 exchange.
pub fn sender_of(message: &str) -> String {
    let toks: Vec<String> = message
        .split_whitespace()
        .map(|t| t.trim_matches(|c: char| !c.is_ascii_alphanumeric() && c != '/').to_ascii_uppercase())
        .filter(|t| !t.is_empty())
        .collect();
    if toks.is_empty() {
        return "—".to_string();
    }
    if toks[0] == "CQ" || toks[0] == "QRZ" {
        for tok in toks.iter().skip(1) {
            if CQ_MODIFIERS.contains(&tok.as_str()) {
                continue;
            }
            if looks_like_call(tok) {
                return tok.clone();
            }
        }
        return "—".to_string();
    }
    let calls: Vec<&String> = toks.iter().filter(|t| looks_like_call(t)).collect();
    if calls.len() >= 2 {
        calls[1].clone()
    } else if let Some(c) = calls.first() {
        (*c).clone()
    } else {
        "—".to_string()
    }
}

pub fn is_cq(message: &str) -> bool {
    message
        .split_whitespace()
        .next()
        .map(|t| t.eq_ignore_ascii_case("CQ") || t.eq_ignore_ascii_case("QRZ"))
        .unwrap_or(false)
}

/// Clock step, in seconds, that drives this DT toward zero.
pub fn correction_secs(average_dt: f64, smoothing: f64) -> f64 {
    if !average_dt.is_finite() {
        return 0.0;
    }
    -average_dt * smoothing.clamp(0.05, 1.0)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn sample(station: &str, dt: f64, at: u64) -> Sample {
        Sample { dt, station: station.into(), at_ms: at }
    }

    #[test]
    fn callsigns_from_typical_ft8() {
        assert_eq!(sender_of("CQ HI AC3BS FN10"), "AC3BS");
        assert_eq!(sender_of("CQ DX K1ABC FN42"), "K1ABC");
        assert_eq!(sender_of("CQ POTA W1AW FN32"), "W1AW");
        assert_eq!(sender_of("W1AW K1ABC -10"), "K1ABC");
        assert_eq!(sender_of("K1ABC W1AW RR73"), "W1AW");
        assert!(is_cq("CQ K1ABC FN20"));
        assert!(!is_cq("K1ABC W1AW 73"));
    }

    #[test]
    fn caps_stations_and_trims_outlier() {
        // Newest-three of A are 0.11, 0.09, 1.20; B is 0.20. 1.20 is junk.
        let samples = vec![
            sample("A", 0.10, 1),
            sample("A", 0.12, 2),
            sample("A", 0.11, 3),
            sample("A", 0.09, 4),
            sample("A", 1.20, 5),
            sample("B", 0.20, 6),
        ];
        let est = estimate(
            &samples,
            &StatsOpts {
                now_ms: 10,
                max_age_ms: 100,
                per_station: 3,
                trim: true,
                sigma: 3.0,
            },
        );
        assert_eq!(est.count, 4);
        assert_eq!(est.dropped, 1);
        assert_eq!(est.trimmed_count, 3);
        let expect = (0.11 + 0.09 + 0.20) / 3.0;
        assert!((est.trimmed_mean - expect).abs() < 1e-9, "{}", est.trimmed_mean);
        let corr = correction_secs(est.shown(true), 1.0);
        assert!((corr + expect).abs() < 1e-9);
    }

    #[test]
    fn drops_stale_samples() {
        let samples = vec![sample("A", 0.5, 1), sample("B", 0.1, 9_000)];
        let est = estimate(
            &samples,
            &StatsOpts {
                now_ms: 10_000,
                max_age_ms: 2_000,
                per_station: 4,
                trim: false,
                sigma: 3.0,
            },
        );
        assert_eq!(est.count, 1);
        assert!((est.mean - 0.1).abs() < 1e-12);
    }
}
