//! HV-282 (1.2, controller roadmap phase 1): curated official driver links.
//!
//! Harvesta never ships a maker's software. For the common controllers it knows the maker's own official
//! download page (`LINKS`); the user opens it, or, when an entry also names one exact file with its size and
//! SHA-256 (`Direct`), Harvesta downloads that file, but only after the user has confirmed it with the size
//! shown first. A download is refused unless it was confirmed, comes from the maker's own host over https,
//! is a plain installer or archive, and matches its size and hash. It lands in `<data>\drivers`; Harvesta
//! never runs it. Nothing here is in the installer and no maker file is in git.

use std::path::{Path, PathBuf};

/// One curated controller: its model, the maker, the maker's official page for it, the hosts a download may
/// come from (the maker's own), and optionally one exact file.
pub struct DriverLink {
    pub model: &'static str,
    pub maker: &'static str,
    /// the maker's own download or support page (https)
    pub page: &'static str,
    /// hosts a direct download may come from (the maker's own domains, and their subdomains)
    pub hosts: &'static [&'static str],
    pub direct: Option<Direct>,
}

/// One exact file: its url, size and SHA-256, checked by Harvesta's curators.
pub struct Direct {
    pub url: &'static str,
    pub size: u64,
    pub sha256: &'static str,
}

const fn link(model: &'static str, maker: &'static str, page: &'static str, hosts: &'static [&'static str]) -> DriverLink {
    DriverLink { model, maker, page, hosts, direct: None }
}

const NI: &[&str] = &["native-instruments.com"];
const PIONEER: &[&str] = &["pioneerdj.com", "alphatheta.com"];
const NUMARK: &[&str] = &["numark.com", "inmusicbrands.com"];
const DENON: &[&str] = &["denondj.com", "inmusicbrands.com"];
const RELOOP: &[&str] = &["reloop.com"];
const HERCULES: &[&str] = &["hercules.com", "guillemot.com"];
const ROLAND: &[&str] = &["roland.com"];
const AKAI: &[&str] = &["akaipro.com", "inmusicbrands.com"];
const NOVATION: &[&str] = &["novationmusic.com"];
const RANE: &[&str] = &["rane.com", "inmusicbrands.com"];
const ALLEN: &[&str] = &["allen-heath.com"];
const BEHRINGER: &[&str] = &["behringer.com", "musictribe.com"];

/// The curated list: the makers' own pages, none of them a mirror. A page is data; an entry gains a `direct`
/// file only when its size and hash were checked. The page addresses need a curator's check before release.
pub static LINKS: &[DriverLink] = &[
    link("Pioneer DJ DDJ-FLX4", "Pioneer DJ", "https://support.alphatheta.com/en-US/sections/4", PIONEER),
    link("Pioneer DJ DDJ-400", "Pioneer DJ", "https://support.alphatheta.com/en-US/sections/4", PIONEER),
    link("Pioneer DJ DDJ-SB3", "Pioneer DJ", "https://support.alphatheta.com/en-US/sections/4", PIONEER),
    link("Pioneer DJ DDJ-REV1", "Pioneer DJ", "https://support.alphatheta.com/en-US/sections/4", PIONEER),
    link("Numark Mixtrack Pro FX", "Numark", "https://www.numark.com/support", NUMARK),
    link("Numark Mixtrack Platinum FX", "Numark", "https://www.numark.com/support", NUMARK),
    link("Denon DJ MC7000", "Denon DJ", "https://www.denondj.com/downloads", DENON),
    link("Denon DJ Prime GO", "Denon DJ", "https://www.denondj.com/downloads", DENON),
    link("Reloop Mixon 4", "Reloop", "https://www.reloop.com/faqs/", RELOOP),
    link("Reloop Beatmix 4 MK2", "Reloop", "https://www.reloop.com/faqs/", RELOOP),
    link("Hercules DJControl Inpulse 300", "Hercules", "https://support.hercules.com/en/", HERCULES),
    link("Hercules DJControl Inpulse 500", "Hercules", "https://support.hercules.com/en/", HERCULES),
    link("Roland DJ-505", "Roland", "https://www.roland.com/global/support/", ROLAND),
    link("Native Instruments Traktor S2 MK3", "Native Instruments", "https://www.native-instruments.com/en/support/downloads/", NI),
    link("Native Instruments Traktor S4 MK3", "Native Instruments", "https://www.native-instruments.com/en/support/downloads/", NI),
    link("Akai Professional AMX", "Akai Professional", "https://www.akaipro.com/downloads", AKAI),
    link("Novation Launchpad Pro MK3", "Novation", "https://support.novationmusic.com/", NOVATION),
    link("Rane Performer", "Rane", "https://rane.com/downloads", RANE),
    link("Behringer CMD Studio 4a", "Behringer", "https://www.behringer.com/en/support", BEHRINGER),
    // the mixer is in the scan's scope (rig.rs KNOWN); the X1 MK1 has no entry (DRV-003: the curated board shows no link for it, Strategy 3 Dec)
    link("Allen & Heath Xone:DB2", "Allen & Heath", "https://www.allen-heath.com/resources/", ALLEN),
];

/// The curated entry for a controller the app found: every word of the entry's model (after the maker's name,
/// which a device name may leave out, and not counting a revision like "MK1", which a port name may leave out)
/// appears in the device name, case aside, with "." and "_" read as spaces; the longest model wins.
pub fn find(device_name: &str) -> Option<&'static DriverLink> {
    let name = device_name.to_ascii_lowercase().replace(['.', '_'], " ");
    LINKS
        .iter()
        .filter(|l| {
            let skip = l.maker.split_whitespace().count();
            l.model.to_ascii_lowercase().split_whitespace().skip(skip).filter(|w| !(w.starts_with("mk") && w[2..].chars().all(|c| c.is_ascii_digit()))).all(|w| name.contains(w))
        })
        .max_by_key(|l| l.model.len())
}

/// `url` is plain https, and its host is one of `hosts` or a subdomain of one.
pub fn host_allowed(url: &str, hosts: &[&str]) -> bool {
    let Some(rest) = url.strip_prefix("https://") else { return false };
    let host = rest.split(['/', '?', '#']).next().unwrap_or("");
    !host.is_empty() && !host.contains(['@', ':']) && hosts.iter().any(|h| host == *h || host.ends_with(&format!(".{h}")))
}

/// A plain installer or archive, no path in the name.
fn safe_file_name(n: &str) -> bool {
    let l = n.to_ascii_lowercase();
    !n.is_empty() && !n.contains(['/', '\\', ':']) && n != ".." && (l.ends_with(".exe") || l.ends_with(".msi") || l.ends_with(".zip"))
}

/// Where downloads land: `<data>\drivers`.
pub fn drivers_dir() -> PathBuf {
    crate::library::data_dir().join("drivers")
}

/// What the user is shown before anything is fetched.
pub struct Ask {
    pub file: String,
    pub size: u64,
    pub from: String,
}

/// What would be downloaded for this entry, for the confirm line ("Download <file> (<size>) from <host>?").
pub fn ask(l: &DriverLink) -> Option<Ask> {
    let d = l.direct.as_ref()?;
    let file = d.url.rsplit('/').next()?.to_string();
    let host = d.url.strip_prefix("https://")?.split('/').next()?.to_string();
    (host_allowed(d.url, l.hosts) && safe_file_name(&file)).then_some(Ask { file, size: d.size, from: host })
}

/// Downloads the entry's one file into `dir` (`<data>\drivers`) and returns where it is. `confirmed` is the
/// user's OK to the `ask` line; without it nothing is fetched. A file that does not match is thrown away.
pub fn fetch(l: &DriverLink, dir: &Path, confirmed: bool, progress: &mut dyn FnMut(u64)) -> Result<PathBuf, String> {
    let d = l.direct.as_ref().ok_or("this controller has only a page: open it and download from the maker")?;
    fetch_file(d.url, d.size, d.sha256, l.hosts, dir, confirmed, progress)
}

pub fn fetch_file(url: &str, size: u64, sha256: &str, hosts: &[&str], dir: &Path, confirmed: bool, progress: &mut dyn FnMut(u64)) -> Result<PathBuf, String> {
    if !confirmed {
        return Err("nothing is downloaded until you confirm it".into());
    }
    if !host_allowed(url, hosts) {
        return Err("the file is not from the maker's own site, so it is not downloaded".into());
    }
    let name = url.rsplit('/').next().unwrap_or("");
    if !safe_file_name(name) || size == 0 || sha256.len() != 64 || !sha256.chars().all(|c| c.is_ascii_hexdigit()) {
        return Err("the list entry is not complete (a plain file, its size and its checksum), so it is not downloaded".into());
    }
    std::fs::create_dir_all(dir).map_err(|e| format!("cannot make the drivers folder: {e}"))?;
    let dest = dir.join(name);
    let part = dir.join(format!("{name}.part"));
    let e = crate::model_dl::Entry { path: name.into(), sha256: sha256.to_ascii_lowercase(), size, asset: name.into() };
    if let Err(x) = crate::model_dl::download_one(&crate::model_dl::agent(), url, &part, &e, progress) {
        let _ = std::fs::remove_file(&part);
        return Err(x);
    }
    let _ = std::fs::remove_file(&dest);
    std::fs::rename(&part, &dest).map_err(|x| format!("cannot put the file in place ({x})"))?;
    Ok(dest)
}

#[cfg(test)]
mod tests {
    use super::*;
    use sha2::{Digest, Sha256};
    use std::io::{BufRead, BufReader, Write};
    use std::net::TcpListener;

    #[test]
    fn every_curated_page_is_https_on_the_makers_own_host_and_the_list_is_complete() {
        for l in LINKS {
            assert!(host_allowed(l.page, l.hosts), "{}: {}", l.model, l.page);
            assert!(l.model.starts_with(l.maker), "{} starts with its maker {}", l.model, l.maker);
            if l.direct.is_some() {
                assert!(ask(l).is_some(), "{} has an incomplete direct file", l.model);
            }
        }
        assert!(LINKS.len() >= 10, "at least 10 entries: {}", LINKS.len());
    }

    #[test]
    fn a_found_controller_gets_its_makers_page_and_an_unknown_one_gets_none() {
        assert_eq!(find("Numark Mixtrack Pro FX MIDI").map(|l| l.model), Some("Numark Mixtrack Pro FX"));
        assert_eq!(find("Mixtrack Platinum FX").map(|l| l.model), Some("Numark Mixtrack Platinum FX"));
        assert_eq!(find("DDJ-400").map(|l| l.maker), Some("Pioneer DJ"));
        assert!(find("Some Unknown Box").is_none());
    }

    #[test]
    fn the_mixer_is_on_the_list_and_the_x1_has_no_entry() {
        let d = find("Xone:DB2").expect("the mixer");
        assert_eq!((d.maker, host_allowed(d.page, d.hosts)), ("Allen & Heath", true));
        assert!(find("Traktor S2 MK3").is_some_and(|l| l.model.contains("S2")), "the other Traktor still finds its own");
        // DRV-003: the X1 MK1 row keeps the dash and shows no link
        for n in ["Traktor Kontrol X1 MK1", "Traktor.Kontrol X1", "Traktor Kontrol X1 - 1"] {
            assert!(find(n).is_none(), "{n}");
        }
    }

    #[test]
    fn only_the_makers_own_https_host_is_allowed() {
        let h = &["numark.com"];
        assert!(host_allowed("https://www.numark.com/x/a.exe", h) && host_allowed("https://numark.com/a.exe", h));
        for bad in ["http://numark.com/a.exe", "https://evilnumark.com/a.exe", "https://numark.com.evil.net/a.exe", "https://user@numark.com/a.exe", "https://numark.com:8443/a.exe", "ftp://numark.com/a.exe", "numark.com/a.exe"] {
            assert!(!host_allowed(bad, h), "{bad}");
        }
    }


    /// DRV-005: an entry with no direct file asks for nothing, so "Get driver" takes the page branch (opens the maker's https page in the browser, fetches nothing).
    #[test]
    fn a_page_only_entry_has_no_file_to_fetch_so_the_button_opens_its_page() {
        let page_only: Vec<_> = LINKS.iter().filter(|l| l.direct.is_none()).collect();
        assert!(!page_only.is_empty());
        for l in page_only {
            assert!(ask(l).is_none(), "{} is page-only", l.model);
            assert!(l.page.starts_with("https://"), "{}", l.page);
        }
    }

    /// DRV-013: Harvesta never runs a downloaded file. The download module has no process-spawn path, and the only process the Add-controller UI starts
    /// is Explorer opened on the file's folder.
    #[test]
    fn a_downloaded_file_is_only_stored_and_never_run() {
        let src = include_str!("driver_links.rs");
        let prod = src.split("#[cfg(test)]").next().unwrap();
        for bad in ["Command::", "spawn(", "ShellExecute", "open::that", "start_process"] {
            assert!(!prod.contains(bad), "driver_links.rs must not contain {bad}");
        }
        let ui = include_str!("ui_addctl.rs");
        let spawns: Vec<&str> = ui.lines().filter(|l| l.contains("Command::new")).collect();
        assert_eq!(spawns.len(), 1, "one process start in ui_addctl.rs: {spawns:?}");
        assert!(spawns[0].contains("\"explorer\"") && spawns[0].contains("parent()"), "Explorer on the folder only: {}", spawns[0]);
    }
    #[test]
    fn nothing_is_fetched_without_a_confirm_or_for_an_incomplete_entry_or_a_foreign_host() {
        let dir = std::env::temp_dir().join(format!("hv_drv_refuse_{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        let sha = "a".repeat(64);
        let h = &["numark.com"];
        let mut n = |_| {};
        assert!(fetch_file("https://numark.com/a.exe", 10, &sha, h, &dir, false, &mut n).unwrap_err().contains("confirm"));
        assert!(fetch_file("https://evil.net/a.exe", 10, &sha, h, &dir, true, &mut n).unwrap_err().contains("maker's own site"));
        assert!(fetch_file("https://numark.com/a.txt", 10, &sha, h, &dir, true, &mut n).unwrap_err().contains("not complete"));
        assert!(fetch_file("https://numark.com/a.exe", 10, "abc", h, &dir, true, &mut n).unwrap_err().contains("not complete"));
        assert!(fetch(&LINKS[0], &dir, true, &mut n).unwrap_err().contains("only a page"));
        assert!(!dir.exists(), "a refused download leaves nothing behind");
    }

    /// A one-file local server (test only): the https rule is covered by the refusals above; this covers the
    /// size and hash check of the shared download routine.
    fn serve(body: Vec<u8>) -> String {
        let l = TcpListener::bind("127.0.0.1:0").unwrap();
        let port = l.local_addr().unwrap().port();
        std::thread::spawn(move || {
            for s in l.incoming().flatten() {
                let mut r = BufReader::new(s.try_clone().unwrap());
                let mut line = String::new();
                let _ = r.read_line(&mut line);
                loop {
                    line.clear();
                    if r.read_line(&mut line).unwrap_or(0) <= 2 {
                        break;
                    }
                }
                let mut s = s;
                let _ = write!(s, "HTTP/1.1 200 OK\r\nContent-Length: {}\r\nConnection: close\r\n\r\n", body.len());
                let _ = s.write_all(&body);
            }
        });
        format!("http://127.0.0.1:{port}/driver.exe")
    }

    #[test]
    fn a_matching_file_arrives_and_a_corrupt_one_is_refused() {
        let body: Vec<u8> = (0..300_000u32).map(|i| (i % 251) as u8).collect();
        let good = crate::model_dl::hex(&Sha256::digest(&body));
        let url = serve(body.clone());
        let ag = crate::model_dl::agent();
        let dir = std::env::temp_dir().join(format!("hv_drv_dl_{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        let part = dir.join("driver.exe.part");
        let e = crate::model_dl::Entry { path: "driver.exe".into(), sha256: good, size: body.len() as u64, asset: "driver.exe".into() };
        crate::model_dl::download_one(&ag, &url, &part, &e, &mut |_| {}).expect("a matching file arrives");
        assert_eq!(std::fs::read(&part).unwrap(), body);
        let bad = crate::model_dl::Entry { sha256: "0".repeat(64), ..e };
        assert!(crate::model_dl::download_one(&ag, &url, &part, &bad, &mut |_| {}).unwrap_err().contains("checksum"));
        let _ = std::fs::remove_dir_all(&dir);
    }
}
