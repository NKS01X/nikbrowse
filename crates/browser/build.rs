fn main() {
    if std::env::var("CARGO_CFG_TARGET_OS").as_deref() == Ok("linux") {
        // Chromium's libc interposers look up the next symbol after libcef.
        // Keep libcef as an early direct dependency of the executable.
        println!("cargo::rustc-link-lib=dylib=cef");
    }
}
