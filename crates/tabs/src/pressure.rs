//! Memory-pressure detection: `/proc/pressure/memory` (PSI) if available,
//! else `MemAvailable` from `/proc/meminfo`. Parsing is separated from I/O so
//! it is testable. Reading is cheap and must be called off the UI thread.

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Level {
    Normal,
    High,
}

#[derive(Clone, Copy, Debug)]
pub struct Thresholds {
    /// PSI `some avg10` percentage at or above which pressure is High.
    pub psi_some_avg10: f64,
    /// `MemAvailable` (kB) below which pressure is High (fallback path).
    pub mem_available_kb: u64,
}

impl Default for Thresholds {
    fn default() -> Self {
        Thresholds {
            psi_some_avg10: 10.0,
            mem_available_kb: 512 * 1024,
        }
    }
}

/// Parse `some avg10=0.12 avg60=...` from `/proc/pressure/memory`.
pub fn parse_psi_some_avg10(text: &str) -> Option<f64> {
    let line = text.lines().find(|l| l.starts_with("some "))?;
    line.split_whitespace()
        .find_map(|f| f.strip_prefix("avg10="))?
        .parse()
        .ok()
}

/// Parse `MemAvailable:  1234 kB` from `/proc/meminfo`.
pub fn parse_mem_available_kb(text: &str) -> Option<u64> {
    let line = text.lines().find(|l| l.starts_with("MemAvailable:"))?;
    line.split_whitespace().nth(1)?.parse().ok()
}

pub fn classify(psi: Option<&str>, meminfo: Option<&str>, t: &Thresholds) -> Option<Level> {
    if let Some(v) = psi.and_then(parse_psi_some_avg10) {
        return Some(if v >= t.psi_some_avg10 {
            Level::High
        } else {
            Level::Normal
        });
    }
    let kb = meminfo.and_then(parse_mem_available_kb)?;
    Some(if kb < t.mem_available_kb {
        Level::High
    } else {
        Level::Normal
    })
}

/// Read the live system state. `None` if neither source is readable.
pub fn read(t: &Thresholds) -> Option<Level> {
    let psi = std::fs::read_to_string("/proc/pressure/memory").ok();
    let mem = std::fs::read_to_string("/proc/meminfo").ok();
    classify(psi.as_deref(), mem.as_deref(), t)
}

#[cfg(test)]
mod tests {
    use super::*;

    const PSI: &str = "some avg10=12.50 avg60=3.00 avg300=1.00 total=123\nfull avg10=0.00 avg60=0.00 avg300=0.00 total=0\n";
    const MEM: &str =
        "MemTotal:       16000000 kB\nMemFree:          100000 kB\nMemAvailable:     300000 kB\n";

    #[test]
    fn parses_psi() {
        assert_eq!(parse_psi_some_avg10(PSI), Some(12.5));
        assert_eq!(parse_psi_some_avg10("garbage"), None);
    }

    #[test]
    fn parses_meminfo() {
        assert_eq!(parse_mem_available_kb(MEM), Some(300000));
        assert_eq!(parse_mem_available_kb("MemTotal: 1 kB\n"), None);
    }

    #[test]
    fn psi_preferred_over_meminfo() {
        let t = Thresholds::default();
        // PSI says normal even though MemAvailable is low.
        let calm = "some avg10=0.10 avg60=0 avg300=0 total=0\n";
        assert_eq!(classify(Some(calm), Some(MEM), &t), Some(Level::Normal));
        assert_eq!(classify(Some(PSI), None, &t), Some(Level::High));
    }

    #[test]
    fn falls_back_to_meminfo_without_psi() {
        let t = Thresholds::default();
        assert_eq!(classify(None, Some(MEM), &t), Some(Level::High));
        let plenty = "MemAvailable: 4000000 kB\n";
        assert_eq!(classify(None, Some(plenty), &t), Some(Level::Normal));
    }

    #[test]
    fn unreadable_sources_give_none() {
        assert_eq!(classify(None, None, &Thresholds::default()), None);
        assert_eq!(
            classify(Some("junk"), Some("junk"), &Thresholds::default()),
            None
        );
    }
}
