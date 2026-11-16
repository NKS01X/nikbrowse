# Personal Rust browser (CEF)

A personal-use native desktop browser for Ubuntu 24.04, written entirely in Rust on top of prebuilt CEF (via cef-rs). Chromium is not forked or compiled.

Status: **M0 skeleton**. Nothing runs yet.

## Layout

| Crate | Purpose | Milestone |
|---|---|---|
| `crates/browser` | UI shell, CEF integration | M1 |
| `crates/netfilter` | adblock-based request filtering | M2 |
| `crates/tabs` | TabManager state machine | M3 |
| `crates/listupdater` | daily filter-list refresh | M4 |
| `crates/bench` | benchmark harness | M5 |
| `crates/cef-updater` | CEF updater binary | M6 |

## Build and run

Exact Ubuntu 24.04 steps will be added as the milestones land.
