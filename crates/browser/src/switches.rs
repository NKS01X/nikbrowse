//! Command-line switches applied in OnBeforeCommandLineProcessing.
//!
//! Policy: every switch is added separately and kept only if measured to help
//! (M5). M1 ships only the security/privacy switches that are required, not
//! performance ones. Sandbox-disabling switches are forbidden.

/// Switches that must never be passed, in any process.
pub const FORBIDDEN: &[&str] = &[
    "no-sandbox",
    "disable-setuid-sandbox",
    "disable-seccomp-filter-sandbox",
    "disable-gpu-sandbox",
    "disable-site-isolation-trials",
    "disable-web-security",
    "disable-component-update",
    "single-process",
    "no-zygote",
    "disable-namespace-sandbox",
];

/// Required switches (no value). Performance switches are added in M5 only.
pub const BASE: &[&str] = &["disable-breakpad", "no-pings", "no-first-run"];

pub fn is_forbidden(name: &str) -> bool {
    let n = name.trim_start_matches('-');
    let n = n.split('=').next().unwrap_or(n);
    FORBIDDEN.contains(&n)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn base_has_no_forbidden() {
        assert!(BASE.iter().all(|s| !is_forbidden(s)));
    }

    #[test]
    fn detects_forbidden_forms() {
        assert!(is_forbidden("--no-sandbox"));
        assert!(is_forbidden("disable-web-security=1"));
        assert!(!is_forbidden("--no-pings"));
    }
}
