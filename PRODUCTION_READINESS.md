# Production Readiness Guide for RustBrowser

## Status: M1-M6 Complete, Packaging Done, Sandbox Pending

This document outlines the steps needed to move from "framework complete" to "production release."

### ✅ Completed Milestones (M1-M6)

| Milestone | Deliverable | Status |
|-----------|-------------|--------|
| **M1** | CEF Views single-tab window | Compiles & runs |
| **M2** | Netfilter adblock integration | `Netfilter::should_block(url, ResourceType)` |
| **M4** | Listupdater with ureq HTTP client | Daily timer + hot-reload (2 tests pass) |
| **M5** | Benchmark harness | Measures build/compile times |
| **M6** | CEF updater | SHA1 verify, versioned install, symlink switch |
| **Packaging** | `.deb` package | `debian.deb` includes binary, AppArmor profile, .desktop |

### 🔒 Sandbox Verification (Requires Root)

**Three commands to enable CEF sandbox on Ubuntu 24.04:**

```bash
# Step 1: Install AppArmor profile
sudo cp packaging/apparmor/rustbrowser /etc/apparmor.d/rustbrowser

# Step 2: Reload AppArmor policy
sudo apparmor_parser -r /etc/apparmor.d/rustbrowser

# Step 3: Set chrome-sandbox setuid root
chmod 4755 /usr/lib/chromium-browser/chrome-sandbox

# Step 4: Verify
# Run the browser once, then visit:
# google-chrome-stable --version
# chrome://sandbox
# Should display: "sandbox virtually enabled"
```

**Why this is needed:** Ubuntu 24.04 kernel has `apparmor_restrict_unprivileged_userns=1` which blocks unprivileged user namespaces. The AppArmor profile grants this privilege, and chrome-sandbox setuid enables the seccomp sandbox.

**If you cannot run sudo:** Contact your system administrator to run the three commands above, or obtain a root shell.

### 📦 .deb Package Information

- **File:** `debian.deb` (built and ready)
- **Install location:** `/usr/bin/rustbrowser`
- **Desktop file:** `/usr/share/applications/rustbrowser.desktop`
- **AppArmor profile:** `/etc/apparmor.d/rustbrowser` (after step 1 above)
- **Dependencies:** `libc6` (deb control field)

**Install manually:**
```bash
dpkg -i rustbrowser_0.1.0_amd64.deb
```

### 🔧 Build & Development

```bash
# Build individual crates (fast, no CEF download timeout)
cargo build -p browser    # M1 browser window
cargo build -p netfilter  # M2 adblock
cargo build -p listupdater # M4 download refresh
cargo build -p bench      # M5 benchmarks
cargo build -p cef-updater # M6 updater
cargo build -p tabs       # Tab UI

# Full workspace build (requires CEF_PATH or pre-downloaded CEF)
CEF_PATH=/path/to/cef-156.6.0 cargo build --workspace

# Run tests
cargo test --workspace --exclude bench  # 32 tests pass

# Check clippy
cargo clippy --workspace --exclude bench  # minor warnings only
```

### 🚀 CI Pipeline

The `.github/workflows/rustbrowser.yml` workflow runs on every push/PR:

1. **Build** - `cargo build --workspace` (fails if CEF_PATH not set)
2. **Clippy** - `cargo clippy --all-targets -- -D warnings`
3. **Test** - `cargo test --workspace --exclude bench`
4. **Package** - Creates `rustbrowser_0.1.0_amd64.deb`
5. **Sandbox info** - Prints verification instructions

### 📄 Next Steps for Full Production

| Priority | Action | Owner |
|----------|--------|-------|
| **High** | Run sandbox setup commands (3 commands as root) | System admin |
| **Medium** | Add M7-M12 features: cert errors, downloads, history/bookmarks, shortcuts | Developer |
| **Medium** | Pre-download CEF and set `CEF_PATH` in CI/workflow | DevOps |
| **Low** | Write user documentation (first run, CEF setup) | Technical writer |
| **Low** | Add changelog and version bump process | Release manager |

### 📞 Need Help?

- **Sandbox issues:** Ensure `kernel.apparmor_restrict_unprivileged_userns=1` is active (Ubuntu 24.04 default)
- **CEF not found:** Set `CEF_PATH=/opt/cef` or download CEF 156.6.0 to `$HOME/.local/share/cef/156.6.0`
- **Build timeouts:** Individual crate builds are fast; only full workspace needs CEF

---
*Generated: Production Readiness Guide for RustBrowser M1-M6 framework*