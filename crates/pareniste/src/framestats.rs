//! Mereni casovani snimku (krok E2 v `docs/architektura.md`): plynulost se meri, neodhaduje.
//!
//! Zapina se promennou `PARENISTE_FRAMESTATS=1`. Kazdych 5 s vypise na stderr:
//! - interval mezi snimky (prumer, 99. percentil, nejdelsi),
//! - kolik snimku prislo pozde (interval > 1,5x median = monitor ukazal predchozi snimek dvakrat),
//! - cas prace CPU na snimek (slozeni a predani obrazu).

use std::time::{Duration, Instant};

const REPORT_EVERY: Duration = Duration::from_secs(5);

pub struct FrameStats {
    enabled: bool,
    /// Vsech predanych snimku od startu (pro `--bench-*`).
    pub total: u64,
    last_present: Option<Instant>,
    intervals: Vec<f64>,
    work: Vec<f64>,
    since: Instant,
}

/// Souhrn jednoho obdobi (ms).
#[derive(Debug, Clone, PartialEq)]
pub struct Summary {
    pub frames: usize,
    pub mean: f64,
    pub p99: f64,
    pub max: f64,
    pub late: usize,
    pub work_mean: f64,
    pub work_p99: f64,
}

fn percentile(sorted: &[f64], p: f64) -> f64 {
    if sorted.is_empty() {
        return 0.0;
    }
    #[allow(clippy::cast_possible_truncation, clippy::cast_sign_loss, clippy::cast_precision_loss)]
    let i = ((sorted.len() - 1) as f64 * p).round() as usize;
    sorted[i.min(sorted.len() - 1)]
}

/// Souhrn intervalu a prace (ms).
#[must_use]
pub fn summarize(intervals: &[f64], work: &[f64]) -> Summary {
    let mut iv = intervals.to_vec();
    iv.sort_by(f64::total_cmp);
    let mut wk = work.to_vec();
    wk.sort_by(f64::total_cmp);
    let median = percentile(&iv, 0.5);
    #[allow(clippy::cast_precision_loss)]
    let mean = |v: &[f64]| if v.is_empty() { 0.0 } else { v.iter().sum::<f64>() / v.len() as f64 };
    Summary {
        frames: iv.len(),
        mean: mean(&iv),
        p99: percentile(&iv, 0.99),
        max: iv.last().copied().unwrap_or(0.0),
        late: iv.iter().filter(|&&x| x > median * 1.5).count(),
        work_mean: mean(&wk),
        work_p99: percentile(&wk, 0.99),
    }
}

impl FrameStats {
    pub fn new() -> Self {
        Self {
            enabled: std::env::var_os("PARENISTE_FRAMESTATS").is_some(),
            total: 0,
            last_present: None,
            intervals: Vec::new(),
            work: Vec::new(),
            since: Instant::now(),
        }
    }

    pub fn enable(&mut self) {
        self.enabled = true;
    }

    /// Po predani snimku: `started` = kdy zacala prace na snimku.
    pub fn presented(&mut self, started: Instant) {
        self.total += 1;
        if !self.enabled {
            return;
        }
        let now = Instant::now();
        self.work.push((now - started).as_secs_f64() * 1000.0);
        if let Some(prev) = self.last_present {
            self.intervals.push((now - prev).as_secs_f64() * 1000.0);
        }
        self.last_present = Some(now);
        if now - self.since >= REPORT_EVERY {
            let s = summarize(&self.intervals, &self.work);
            eprintln!(
                "snimky: {} za {:.0} s, interval prumer {:.2} ms, p99 {:.2} ms, max {:.2} ms, pozde {}; prace CPU prumer {:.2} ms, p99 {:.2} ms",
                s.frames,
                REPORT_EVERY.as_secs_f64(),
                s.mean,
                s.p99,
                s.max,
                s.late,
                s.work_mean,
                s.work_p99
            );
            self.intervals.clear();
            self.work.clear();
            self.since = now;
        }
    }
}

/// Cas procesoru celeho procesu (vsechna vlakna) v ms z `/proc/self/stat` (utime + stime).
#[must_use]
pub fn process_cpu_ms() -> Option<f64> {
    let stat = std::fs::read_to_string("/proc/self/stat").ok()?;
    // za jmenem procesu v zavorkach: pole 3.. ; utime a stime jsou 14. a 15. pole
    let rest = &stat[stat.rfind(')')? + 2..];
    let f: Vec<&str> = rest.split_whitespace().collect();
    let ticks: f64 = f.get(11)?.parse::<f64>().ok()? + f.get(12)?.parse::<f64>().ok()?;
    // jiffies: na Linuxu 100 za sekundu (CLK_TCK)
    Some(ticks * 10.0)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn souhrn() {
        let iv = [16.6, 16.7, 16.6, 33.3, 16.7];
        let s = summarize(&iv, &[2.0, 3.0]);
        assert_eq!(s.frames, 5);
        assert_eq!(s.late, 1, "zdvojeny snimek");
        assert!((s.max - 33.3).abs() < 1e-9);
        assert!((s.work_mean - 2.5).abs() < 1e-9);
    }
}
