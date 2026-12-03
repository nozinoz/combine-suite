//! HV-175: Preferences > File Management: an older Harvesta left in Program Files (the user said No to its removal in Setup, or Setup was
//! not allowed to). Harvesta's own question comes first, No is where it starts, and only a Yes asks Windows for permission; nothing
//! here ever removes anything by itself. In a test sandbox it works against the fake Program Files only (install.rs).

use std::path::PathBuf;
use std::sync::mpsc::Receiver;

use eframe::egui::{self, Color32, RichText};

use crate::install::consent;

#[derive(Default)]
struct OldUi {
    /// The older copies found (None: not looked yet), and the look in progress.
    found: Option<Vec<PathBuf>>,
    look_rx: Option<Receiver<Vec<PathBuf>>>,
    /// Harvesta's own question is open.
    confirm: bool,
    run_rx: Option<Receiver<Result<usize, String>>>,
    said: Option<Result<usize, String>>,
}

thread_local! {
    static OLD_UI: std::cell::RefCell<OldUi> = std::cell::RefCell::new(OldUi::default());
}

/// What the removal does, started on its own thread: the older copies removed (a count).
fn remove_old() -> Result<usize, String> {
    let here = std::env::current_exe().ok().and_then(|p| p.parent().map(std::path::Path::to_path_buf)).ok_or("could not find this copy")?;
    let registered = crate::install::installed().map(|(d, _)| d);
    crate::install::remove_old_as_admin(&here, registered.as_deref()).map(|r| r.removed.len())
}

/// The row, in Preferences > File Management.
pub fn row(ui: &mut egui::Ui) {
    OLD_UI.with(|s| row_with(ui, &mut s.borrow_mut(), crate::install::old_copies_here, remove_old));
}

fn row_with(ui: &mut egui::Ui, st: &mut OldUi, look: fn() -> Vec<PathBuf>, remove: fn() -> Result<usize, String>) {
    if st.found.is_none() && st.look_rx.is_none() {
        let (tx, rx) = std::sync::mpsc::channel();
        std::thread::spawn(move || {
            let _ = tx.send(look());
        });
        st.look_rx = Some(rx);
    }
    if let Some(rx) = &st.look_rx {
        if let Ok(v) = rx.try_recv() {
            st.found = Some(v);
            st.look_rx = None;
        }
    }
    if let Some(rx) = &st.run_rx {
        if let Ok(r) = rx.try_recv() {
            if matches!(r, Ok(n) if n > 0) {
                st.found = None;
            }
            st.said = Some(r);
            st.run_rx = None;
        }
    }
    if st.look_rx.is_some() || st.run_rx.is_some() {
        ui.ctx().request_repaint_after(std::time::Duration::from_millis(250));
    }
    let old = st.found.clone().unwrap_or_default();
    if old.is_empty() && st.said.is_none() {
        return;
    }
    ui.add_space(8.0);
    ui.group(|ui| {
        ui.label(RichText::new("Older Harvesta").strong());
        if !old.is_empty() {
            ui.label(RichText::new(consent::TWO_COPIES_CHECK).color(Color32::from_rgb(240, 160, 48)));
            let busy = st.run_rx.is_some();
            if st.confirm && !busy {
                ui.label(RichText::new(consent::OLD_COPY_TITLE).strong().color(Color32::WHITE));
                ui.label(RichText::new(consent::old_copy_body(&old)).color(Color32::from_gray(150)));
                ui.horizontal(|ui| {
                    if ui.button(consent::OLD_COPY_YES).clicked() {
                        st.confirm = false;
                        let (tx, rx) = std::sync::mpsc::channel();
                        std::thread::spawn(move || {
                            let _ = tx.send(remove());
                        });
                        st.run_rx = Some(rx);
                        st.said = None;
                    }
                    if ui.button(consent::NO).clicked() {
                        st.confirm = false;
                    }
                });
            } else if ui.add_enabled(!busy, egui::Button::new("Remove the older copy\u{2026}")).clicked() {
                st.confirm = true;
            }
            if busy {
                ui.horizontal(|ui| {
                    ui.spinner();
                    ui.label("Answer Yes in Windows' permission window (it may be behind this one).");
                });
            }
        }
        match &st.said {
            Some(Ok(n)) if *n > 0 => {
                ui.label(RichText::new("The older copy is removed.").color(Color32::from_rgb(120, 200, 80)));
            }
            Some(Ok(_)) => {
                ui.label(RichText::new("Nothing was removed (it may be open: close it and try again).").color(Color32::from_rgb(240, 160, 48)));
            }
            Some(Err(e)) => {
                ui.label(RichText::new(format!("It stays: {e}")).color(Color32::from_rgb(240, 160, 48)));
            }
            None => {}
        }
    });
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::atomic::{AtomicU32, Ordering};

    static CALLS: AtomicU32 = AtomicU32::new(0);

    fn fake_look() -> Vec<PathBuf> {
        vec![PathBuf::from(r"C:\fake-pf\Harvesta\harvesta.exe")]
    }

    fn fake_none() -> Vec<PathBuf> {
        Vec::new()
    }

    /// What Yes starts: it counts the call and removes nothing.
    fn fake_remove() -> Result<usize, String> {
        CALLS.fetch_add(1, Ordering::SeqCst);
        Ok(1)
    }

    fn frame(ctx: &egui::Context, st: &mut OldUi, n: u32, events: Vec<egui::Event>, look: fn() -> Vec<PathBuf>) -> Vec<(String, egui::Pos2)> {
        fn walk(s: &egui::epaint::Shape, out: &mut Vec<(String, egui::Pos2)>) {
            match s {
                egui::epaint::Shape::Vec(v) => v.iter().for_each(|s| walk(s, out)),
                egui::epaint::Shape::Text(t) => out.push((t.galley.text().to_string(), t.pos + t.galley.rect.center().to_vec2())),
                _ => {}
            }
        }
        let raw = egui::RawInput { screen_rect: Some(egui::Rect::from_min_size(egui::pos2(0.0, 0.0), egui::vec2(800.0, 600.0))), time: Some(n as f64 * 0.05), events, ..Default::default() };
        let out = ctx.run_ui(raw, |ui| row_with(ui, st, look, fake_remove));
        let mut texts = Vec::new();
        out.shapes.iter().for_each(|c| walk(&c.shape, &mut texts));
        texts
    }

    fn at(texts: &[(String, egui::Pos2)], what: &str) -> Option<egui::Pos2> {
        texts.iter().find(|(t, _)| t == what).map(|(_, p)| *p)
    }

    /// Frames until the look has finished (it runs on its own thread).
    fn settle(ctx: &egui::Context, st: &mut OldUi, look: fn() -> Vec<PathBuf>) -> u32 {
        for n in 0..100 {
            frame(ctx, st, n, vec![], look);
            if st.found.is_some() {
                return n + 1;
            }
            std::thread::sleep(std::time::Duration::from_millis(10));
        }
        panic!("the look never finished");
    }

    fn click(ctx: &egui::Context, st: &mut OldUi, n: u32, what: &str) -> u32 {
        let pos = at(&frame(ctx, st, n, vec![], fake_look), what).unwrap_or_else(|| panic!("no button \"{what}\""));
        let button = |pressed| egui::Event::PointerButton { pos, button: egui::PointerButton::Primary, pressed, modifiers: Default::default() };
        frame(ctx, st, n + 1, vec![egui::Event::PointerMoved(pos)], fake_look);
        frame(ctx, st, n + 2, vec![button(true)], fake_look);
        frame(ctx, st, n + 3, vec![button(false)], fake_look);
        n + 4
    }

    #[test]
    fn nothing_is_shown_when_there_is_no_older_copy() {
        let ctx = egui::Context::default();
        let mut st = OldUi::default();
        let n = settle(&ctx, &mut st, fake_none);
        let t = frame(&ctx, &mut st, n, vec![], fake_none);
        assert!(t.is_empty(), "{t:?}");
    }

    #[test]
    fn the_row_shows_the_note_asks_first_and_only_a_yes_removes() {
        let ctx = egui::Context::default();
        let mut st = OldUi::default();
        let before = CALLS.load(Ordering::SeqCst);
        let mut n = settle(&ctx, &mut st, fake_look);
        let texts = frame(&ctx, &mut st, n, vec![], fake_look);
        n += 1;
        assert!(at(&texts, consent::TWO_COPIES_CHECK).is_some() && at(&texts, "Remove the older copy\u{2026}").is_some(), "{texts:?}");
        // the button opens Harvesta's own question: nothing is removed, no Windows prompt
        n = click(&ctx, &mut st, n, "Remove the older copy\u{2026}");
        assert!(st.confirm);
        let texts = frame(&ctx, &mut st, n, vec![], fake_look);
        n += 1;
        for t in [consent::OLD_COPY_TITLE, consent::OLD_COPY_YES, "No"] {
            assert!(at(&texts, t).is_some(), "{t}: {texts:?}");
        }
        std::thread::sleep(std::time::Duration::from_millis(100));
        assert_eq!(CALLS.load(Ordering::SeqCst), before, "asking removes nothing");
        // No: the question closes, still nothing removed
        n = click(&ctx, &mut st, n, "No");
        assert!(!st.confirm && st.run_rx.is_none());
        assert_eq!(CALLS.load(Ordering::SeqCst), before);
        // Yes: the removal runs once
        n = click(&ctx, &mut st, n, "Remove the older copy\u{2026}");
        n = click(&ctx, &mut st, n, consent::OLD_COPY_YES);
        let t0 = std::time::Instant::now();
        while CALLS.load(Ordering::SeqCst) == before && t0.elapsed() < std::time::Duration::from_secs(5) {
            std::thread::sleep(std::time::Duration::from_millis(20));
        }
        assert_eq!(CALLS.load(Ordering::SeqCst), before + 1);
        let mut texts = Vec::new();
        for k in 0..60 {
            texts = frame(&ctx, &mut st, n + k, vec![], fake_look);
            if st.said.is_some() {
                break;
            }
            std::thread::sleep(std::time::Duration::from_millis(20));
        }
        assert!(matches!(st.said, Some(Ok(1))), "{:?}", st.said);
        assert!(at(&texts, "The older copy is removed.").is_some(), "{texts:?}");
    }

    #[test]
    fn leaving_the_question_open_removes_nothing() {
        let ctx = egui::Context::default();
        let mut st = OldUi::default();
        let n = settle(&ctx, &mut st, fake_look);
        click(&ctx, &mut st, n, "Remove the older copy\u{2026}");
        assert!(st.confirm);
        // the window closes with the question open: no removal was started (the other test's counter is shared, so look at this row's own state)
        assert!(st.run_rx.is_none() && st.said.is_none(), "nothing was started by asking");
    }
}