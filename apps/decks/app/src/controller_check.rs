//! HV-283 (1.2, controller roadmap phase 2): recognise a connected controller and say how well Harvesta
//! supports it, for the "Your controllers" table.
//!
//! The scan itself is `rig::scan` (USB ids and MIDI port names; one look on demand and at a device change,
//! no polling) and `midi::detected_ports`; this module is the pure step after it: a port name in, a
//! recognition out, from the two lists Harvesta already has:
//! - `rig::KNOWN`: devices with a ready-made mapping or their own USB protocol (`Compat::Ready`);
//! - `driver_links::LINKS` (HV-282): the curated controllers with the maker's official page
//!   (`Compat::Supported`: recognised, no ready-made mapping yet, so it is set up by learning, and HV-284
//!   will give it a first mapping);
//! - anything else is `Compat::Unrecognised`, shown as such and never guessed at.
//!
//! Names only: nothing is opened or sent to the controller.

use crate::rig::Kind;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Compat {
    /// Recognised, and Harvesta has its mapping (or drives it directly).
    Ready,
    /// Recognised and on the curated list, but no ready-made mapping yet.
    Supported,
    /// Not on either list.
    Unrecognised,
}

impl Compat {
    /// The plain words for the table's status or tooltip.
    pub fn label(self) -> &'static str {
        match self {
            Compat::Ready => "recognised · ready-made mapping",
            Compat::Supported => "recognised · set up by learning",
            Compat::Unrecognised => "not recognised",
        }
    }
}

/// What is known about one connected port.
#[derive(Clone, Debug, PartialEq)]
pub struct Check {
    pub compat: Compat,
    /// The controller's model as Harvesta lists it (None when not recognised).
    pub model: Option<&'static str>,
    pub maker: Option<&'static str>,
    /// The maker's official page for its driver (HV-282), when it is on the curated list.
    pub page: Option<&'static str>,
    /// The maker's driver is needed (a Windows class driver is not enough).
    pub driver_needed: bool,
}

/// The controller in `rig::KNOWN` a MIDI input port name belongs to.
pub fn known(port: &str) -> Option<&'static crate::rig::Known> {
    let l = port.to_ascii_lowercase();
    crate::rig::KNOWN.iter().find(|k| k.kind == Kind::Controller && k.midi_name.is_some_and(|n| l.contains(n)))
}

/// Recognises a MIDI input port name.
pub fn check(port: &str) -> Check {
    let known = known(port);
    let curated = crate::driver_links::find(port);
    match (known, curated) {
        (Some(k), c) => Check {
            compat: if k.mapping.is_some() { Compat::Ready } else { Compat::Supported },
            model: Some(k.name),
            maker: Some(k.maker),
            page: c.map(|c| c.page),
            driver_needed: k.driver.is_some(),
        },
        (None, Some(c)) => Check { compat: Compat::Supported, model: Some(c.model), maker: Some(c.maker), page: Some(c.page), driver_needed: true },
        (None, None) => Check { compat: Compat::Unrecognised, model: None, maker: None, page: None, driver_needed: false },
    }
}

/// Every controller input among `ports` (the built-in synth left out), each with its check, in the order
/// the ports came.
pub fn check_all(ports: &[String]) -> Vec<(String, Check)> {
    ports.iter().filter(|p| !crate::midi::is_synth(p)).map(|p| (p.clone(), check(p))).collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_known_mapped_controller_is_ready_a_curated_one_is_supported_and_any_other_is_not_recognised() {
        let a = check("Mixtrack Pro FX");
        assert_eq!((a.compat, a.model, a.driver_needed), (Compat::Ready, Some("Mixtrack Pro FX"), false));
        assert!(a.page.is_some(), "the curated page comes with it");
        let b = check("DDJ-400");
        assert_eq!((b.compat, b.maker, b.driver_needed), (Compat::Ready, Some("Pioneer DJ"), true));
        let c = check("MIDIIN2 (Reloop Mixon 4)");
        assert_eq!((c.compat, c.model), (Compat::Supported, Some("Reloop Mixon 4")));
        assert!(c.page.unwrap().starts_with("https://") && c.driver_needed);
        let d = check("Some Unknown Box");
        assert_eq!((d.compat, d.model, d.page), (Compat::Unrecognised, None, None));
    }

    #[test]
    fn the_scan_skips_the_windows_synth_and_labels_each_port() {
        let ports = ["Microsoft GS Wavetable Synth".to_string(), "Mixtrack Pro FX".to_string(), "Mystery Pad".to_string()];
        let all = check_all(&ports);
        let got: Vec<(&str, &str)> = all.iter().map(|(p, c)| (p.as_str(), c.compat.label())).collect();
        assert_eq!(got, vec![("Mixtrack Pro FX", "recognised · ready-made mapping"), ("Mystery Pad", "not recognised")]);
    }
}
