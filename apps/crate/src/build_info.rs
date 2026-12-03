//! `crate --build-info`: one line, `crate version=0.0.1 commit=abc1234 dirty=no`, like Harvesta's (the commit and the dirty flag come
//! from build.rs; `unknown` outside git).

/// The git commit this build was made from (short sha, "unknown" outside git).
pub fn commit() -> &'static str {
    option_env!("CRATE_COMMIT").unwrap_or("unknown")
}

/// Was the tracked source changed since that commit when this was built?
pub fn dirty() -> bool {
    option_env!("CRATE_DIRTY") == Some("yes")
}

/// The line, from its parts (so it can be tested).
pub fn format_line(version: &str, commit: &str, dirty: bool) -> String {
    format!("crate version={version} commit={commit} dirty={}", if dirty { "yes" } else { "no" })
}

/// The line for this build.
pub fn line() -> String {
    let l = format_line(env!("CARGO_PKG_VERSION"), commit(), dirty());
    // a test build says so: the headless entry is in it
    if cfg!(feature = "headless-test") { format!("{l} headless-test=yes") } else { l }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_build_info_line_is_one_line_with_the_version_the_commit_and_the_dirty_flag() {
        assert_eq!(format_line("0.0.1", "99f467b", false), "crate version=0.0.1 commit=99f467b dirty=no");
        assert_eq!(format_line("0.0.1", "unknown", true), "crate version=0.0.1 commit=unknown dirty=yes");
        let l = line();
        assert!(l.starts_with("crate version="), "{l}");
        assert!(l.contains(&format!("version={}", env!("CARGO_PKG_VERSION"))) && l.contains(" commit="), "{l}");
        // a test build (feature headless-test) adds " headless-test=yes" after the dirty flag; a normal build never has it
        let base = l.strip_suffix(" headless-test=yes").unwrap_or(&l);
        assert_eq!(base.len() != l.len(), cfg!(feature = "headless-test"), "{l}");
        assert!(base.ends_with("dirty=no") || base.ends_with("dirty=yes"), "{l}");
        assert!(!l.contains('\n'));
        assert!(!commit().is_empty());
    }
}
