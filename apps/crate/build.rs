// The commit this build was made from and whether the tracked source was changed since it, for `crate --build-info` (the same approach as
// Harvesta's build.rs, HV-151: "unknown" outside git).
fn main() {
    let git = |args: &[&str]| {
        std::process::Command::new("git").args(args).output().ok().filter(|o| o.status.success()).map(|o| String::from_utf8_lossy(&o.stdout).trim().to_string())
    };
    println!("cargo:rustc-env=CRATE_COMMIT={}", git(&["rev-parse", "--short", "HEAD"]).unwrap_or_else(|| "unknown".into()));
    if let Some(head) = git(&["rev-parse", "--git-path", "HEAD"]) {
        println!("cargo:rerun-if-changed={head}");
    }
    if let Some(r) = git(&["symbolic-ref", "-q", "HEAD"]).and_then(|r| git(&["rev-parse", "--git-path", &r])) {
        println!("cargo:rerun-if-changed={r}");
    }
    // is any tracked file changed since that commit? (Cargo.lock counts: a lockfile change can change the binary)
    let dirty = git(&["status", "--porcelain", "--untracked-files=no"]).map(|s| s.lines().any(|l| !l.trim().is_empty())).unwrap_or(false);
    println!("cargo:rustc-env=CRATE_DIRTY={}", if dirty { "yes" } else { "no" });
    if std::env::var("PROFILE").as_deref() == Ok("release") {
        println!("cargo:rerun-if-changed=src");
        println!("cargo:rerun-if-changed=Cargo.toml");
    }
    println!("cargo:rerun-if-changed=build.rs");
}
