//! What this build was compiled with (cargo features), so a build that lacks one cannot go out
//! unnoticed: rc.53 to rc.55 had no `stems` feature and nothing said so (HV-094 overnight, 16 Nov).
//! Logged once at start-up ("build_features: asio=on stems=off") and shown in the About box.

/// One compiled feature: its name and whether this build has it.
pub struct Feature {
    pub name: &'static str,
    pub on: bool,
}

/// The features that change what the program can do, in a fixed order.
pub fn features() -> [Feature; 2] {
    [Feature { name: "asio", on: cfg!(feature = "asio") }, Feature { name: "stems", on: cfg!(feature = "stems") }]
}

/// `asio=on stems=off`, for the log and the About box.
pub fn summary() -> String {
    features().iter().map(|f| format!("{}={}", f.name, if f.on { "on" } else { "off" })).collect::<Vec<_>>().join(" ")
}

/// HV-116: is this version a test build (a release candidate `0.5.0-rc.58`, or any 0.x)? A test build has
/// the update checker fully off, so a machine under test never updates itself. The real 1.0 is neither.
pub fn is_test_version(v: &str) -> bool {
    v.contains('-') || v.starts_with("0.")
}

/// HV-156 shipping rule (V1+ REQ): the Loop Deck flavour was offered in test builds only until the 1.1 closing run accepted it. It was
/// accepted 26 Nov by the user, so it is offered in every build, release builds included (the deck menu, Preferences > Decks, a saved
/// flavour, the test script). The version argument is kept so the call sites and the switch stay as they were.
pub fn loop_deck_offered_for(_version: &str) -> bool {
    true
}

pub fn loop_deck_offered() -> bool {
    loop_deck_offered_for(env!("CARGO_PKG_VERSION"))
}

/// HV-116: this build is a test build (see `is_test_version`). The About box says "test build: updates off".
pub fn test_build() -> bool {
    is_test_version(env!("CARGO_PKG_VERSION"))
}

/// What an environment override gives: its value in a test build; nothing in a final build (and `ignored` says
/// that one was set and not used). Pure, for the test.
pub fn override_value(value: Option<String>, test: bool) -> (Option<String>, bool) {
    match (value, test) {
        (Some(v), true) => (Some(v), false),
        (Some(_), false) => (None, true),
        (None, _) => (None, false),
    }
}

/// v1.0.2: the test overrides (`HARVESTA_MODEL_URL`, `HARVESTA_UPDATE_URL`) point the download and the update at
/// another server, whose own manifest then names the files and their hashes. Only a test build honours them: a
/// final build ignores the variable and says so once in the health log.
pub fn env_override(name: &'static str) -> Option<String> {
    static SAID: std::sync::Mutex<Vec<&'static str>> = std::sync::Mutex::new(Vec::new());
    let (v, ignored) = override_value(std::env::var(name).ok(), test_build());
    if ignored {
        if let Ok(mut said) = SAID.lock() {
            if !said.contains(&name) {
                said.push(name);
                crate::health::event("env_override_ignored", &format!("{name} is set and ignored: only a test build honours it"));
            }
        }
    }
    v
}

/// HV-151: the git commit this build was made from (short sha, "unknown" outside git).
pub fn commit() -> &'static str {
    option_env!("HARVESTA_COMMIT").unwrap_or("unknown")
}

/// HV-151: was the tracked source changed since that commit when this was built?
pub fn dirty() -> bool {
    option_env!("HARVESTA_DIRTY") == Some("yes")
}

/// `abc1234` or `abc1234 (changed since)` for the log and About.
pub fn commit_words() -> String {
    format!("{}{}", commit(), if dirty() { " (source changed since this commit)" } else { "" })
}

/// `harvesta --build-info`: one line, `version=… asio=on stems=on test_build=yes`, for tools\release.ps1
/// (HV-117: a release is refused unless asio and stems are on).
pub fn line() -> String {
    format!("version={} {} test_build={} commit={} dirty={}", env!("CARGO_PKG_VERSION"), summary(), if test_build() { "yes" } else { "no" }, commit(), if dirty() { "yes" } else { "no" })
}

#[cfg(test)]
mod tests {
    /// v1.0.2: a final build ignores the model and update URL overrides; a test build keeps them.
    #[test]
    fn a_final_build_ignores_the_env_overrides_and_a_test_build_keeps_them() {
        let url = Some("http://127.0.0.1:9/m.txt".to_string());
        assert_eq!(override_value(url.clone(), true), (url.clone(), false), "a test build uses it");
        assert_eq!(override_value(url.clone(), false), (None, true), "a final build ignores it and says so");
        assert_eq!(override_value(None, false), (None, false));
        assert_eq!(override_value(None, true), (None, false));
        assert!(is_test_version("1.0.2-rc.1") && !is_test_version("1.0.2"), "the version rule the gate uses");
    }

    #[test]
    fn the_loop_deck_is_offered_in_every_build_accepted_26_nov() {
        use super::loop_deck_offered_for as o;
        assert!(o("1.1.0-int.2") && o("1.1.0-rc.1") && o("1.1.0-hv156-test.1") && o("0.9.0"), "test builds offer it");
        assert!(o("1.1.0") && o("1.1.1") && o("1.0.2") && o("2.0.0") && o("2.0.9") && o("2.1.0") && o("2.1.1"), "a release build offers it too (accepted 26 Nov)");
        // the build under test offers it whatever its version
        assert!(super::loop_deck_offered());
    }

    #[test]
    fn rc_and_zero_versions_are_test_builds_and_1_0_is_not() {
        use super::is_test_version as t;
        assert!(t("0.5.0-rc.58") && t("0.5.0") && t("0.4.7") && t("1.0.0-rc.1"));
        assert!(!t("1.0.0") && !t("1.0.1") && !t("2.0.0") && !t("2.0.9") && !t("2.1.0") && !t("2.1.1"));
        assert!(super::line().contains("asio=") && super::line().contains("stems=") && super::line().starts_with("version="));
    }

    use super::*;

    #[test]
    fn the_summary_names_every_feature_and_follows_the_build() {
        let s = summary();
        assert_eq!(s.split(' ').count(), features().len());
        for f in features() {
            assert!(s.contains(&format!("{}={}", f.name, if f.on { "on" } else { "off" })), "{s}");
        }
        // what stems.rs decides from the same feature
        assert_eq!(features()[1].on, cfg!(feature = "stems"));
        if !cfg!(feature = "stems") {
            assert!(s.contains("stems=off"));
            assert!(crate::stems::separate_blocker().is_some());
        }
    }
}

#[cfg(test)]
mod commit_tests {
    /// HV-151: `--build-info` names the commit and whether the source was changed; the About line says the same.
    #[test]
    fn the_build_says_its_commit_and_whether_the_source_was_changed() {
        let l = super::line();
        assert!(l.contains(&format!(" commit={} dirty=", super::commit())), "{l}");
        assert!(l.ends_with("dirty=yes") || l.ends_with("dirty=no"), "{l}");
        let c = super::commit();
        assert!(c == "unknown" || (c.len() >= 7 && c.chars().all(|ch| ch.is_ascii_hexdigit())), "{c}");
        assert!(crate::ui_master::build_commit_line().starts_with("Commit: "));
        assert_eq!(super::commit_words().contains("changed since"), super::dirty());
    }
}
