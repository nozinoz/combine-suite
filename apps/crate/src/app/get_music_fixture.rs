//! Test-render fixture for the Get music board (CRATE_SHOT_FIXTURE=1): the board's sample search results, download rows, their right-click menus and the
//! active-download cards. Crate has no Soulseek engine, so none of this is a real search or transfer; it is drawn only when the fixture is asked for, and the
//! menus do nothing but close. GET-010/011/012/014..024/032..036/038/039.
use crate::theme;
use eframe::egui::{self, Color32, RichText};

pub(super) fn on() -> bool {
    std::env::var_os("CRATE_SHOT_FIXTURE").is_some()
}

/// The result rows of the board: file, format, quality, size, length, from, speed, checked.
const RESULTS: [(&str, &str, &str, &str, &str, &str, &str, bool); 5] = [
    ("Artist 12 - Sample track 12 (Extended).flac", "FLAC", "1411 kbps", "41.2 MB", "7:02", "user_one", "4.1 MB/s", true),
    ("Artist 12 - Sample track 12.mp3", "MP3", "320 kbps", "16.8 MB", "7:01", "user_two", "1.8 MB/s", true),
    ("Artist 12 - Sample track 12 (Radio edit).mp3", "MP3", "256 kbps", "9.4 MB", "3:58", "user_three", "0.9 MB/s", false),
    ("Artist 12 - Sample track 12 (Remix).flac", "FLAC", "1411 kbps", "38.9 MB", "6:41", "user_four", "2.2 MB/s", true),
    ("Artist 12 - Sample track 12.aiff", "AIFF", "1411 kbps", "78.0 MB", "7:02", "user_five", "3.4 MB/s", true),
];

type Item = Option<(&'static str, &'static str)>;

/// GET-021..023: the menu of a result.
pub(super) const RESULT_MENU: [Item; 14] = [
    Some(("\u{21E9}", "Download file(s)")),
    Some(("\u{21E9}", "Download folder(s)")),
    Some(("\u{25A4}", "Browse folder")),
    None,
    Some(("\u{2709}", "Message user")),
    Some(("+", "Add user to list")),
    Some(("\u{25A4}", "Browse user's files")),
    Some(("\u{24D8}", "Get user info")),
    Some(("\u{270E}", "Add user note")),
    Some(("\u{25D4}", "Alert when user goes online")),
    None,
    Some(("\u{2298}", "Unshare files from user")),
    Some(("\u{2715}", "Ignore user")),
    None,
];

/// GET-033..036: the menu of a download row, by the row's state (0 downloading, 1 queued, 2 done, 3 failed).
pub(super) fn download_menu(state: u8) -> Vec<Item> {
    let browse = [None, Some(("\u{25A4}", "Browse user's files")), Some(("\u{2709}", "Message user")), Some(("\u{24D8}", "Get user info"))];
    match state {
        0 => [vec![Some(("\u{2016}", "Pause")), Some(("\u{2715}", "Cancel download"))], browse.to_vec()].concat(),
        1 => [vec![Some(("\u{2191}", "Move to top of queue")), Some(("\u{2016}", "Pause")), Some(("\u{2715}", "Cancel download"))], browse.to_vec()].concat(),
        2 => vec![Some(("\u{25A4}", "Show in Inbox")), Some(("\u{25A4}", "Open folder")), None, Some(("\u{2715}", "Clear from list"))],
        _ => vec![Some(("\u{21BB}", "Retry now")), Some(("\u{25D4}", "Retry when the user is online")), None, Some(("\u{2715}", "Clear from list")), None, Some(("\u{25A4}", "Browse user's files")), Some(("\u{2709}", "Message user"))],
    }
}

/// A right-click menu of the board (250 px): a small title, the items with their glyphs, separators between the groups. Returns true when an item was clicked.
pub(super) fn menu(ctx: &egui::Context, id: &str, at: egui::Pos2, title: &str, items: &[Item]) -> bool {
    let mut clicked = false;
    egui::Area::new(egui::Id::unique(id)).fixed_pos(at).order(egui::Order::Foreground).show(ctx, |ui| {
        egui::Frame::new().fill(theme::BOARD_BAR).stroke(egui::Stroke::new(1.0, theme::LINE2)).corner_radius(10.0).inner_margin(egui::Margin::symmetric(6, 4)).show(ui, |ui| {
            ui.set_width(238.0);
            ui.spacing_mut().item_spacing.y = 0.0;
            if !title.is_empty() {
                ui.label(RichText::new(title).size(10.5).color(theme::GREY));
                ui.add_space(4.0);
            }
            let mut last_sep = true;
            for (i, it) in items.iter().enumerate() {
                match it {
                    None => {
                        if !last_sep && i + 1 < items.len() {
                            // the board: the rows stay 30 px apart; the separator is a hairline on the join
                            let y = ui.cursor().top();
                            ui.painter().hline(ui.max_rect().x_range(), y, egui::Stroke::new(1.0, theme::BOARD_LINE));
                        }
                        last_sep = true;
                    }
                    Some((glyph, label)) => {
                        last_sep = false;
                        let b = egui::Button::new(RichText::new(format!("{glyph}   {label}")).size(13.0).color(theme::TEXT)).fill(Color32::TRANSPARENT).stroke(egui::Stroke::NONE).corner_radius(6.0).min_size(egui::vec2(ui.available_width(), 30.0));
                        if ui.add(b).clicked() {
                            clicked = true;
                        }
                    }
                }
            }
        });
    });
    clicked
}

/// The selected row of a list and whether its menu is open, kept between frames (the first row, open: as the board shows it when the tab opens).
pub(super) fn state(ctx: &egui::Context, key: &str) -> (usize, bool) {
    ctx.data(|d| d.get_temp::<(usize, bool)>(egui::Id::unique(key))).unwrap_or_else(|| (std::env::var("CRATE_SHOT_GM_ROW").ok().and_then(|v| v.parse().ok()).unwrap_or(0), std::env::var("CRATE_SHOT_GM_MENU").map_or(true, |v| v != "0")))
}

/// GET-020/024: what a click does. A click on a row selects it and opens its menu next to it; a click on a menu item closes the menu.
pub(super) fn step(now: (usize, bool), row_clicked: Option<usize>, item_clicked: bool) -> (usize, bool) {
    match (row_clicked, item_clicked) {
        (Some(n), _) => (n, true),
        (None, true) => (now.0, false),
        (None, false) => now,
    }
}

#[cfg(test)]
mod tests {
    /// GET-020/024: clicking a row moves the selection and opens its menu; clicking any menu item closes it.
    #[test]
    fn get_020_024_a_row_click_opens_its_menu_and_an_item_click_closes_it() {
        use super::step;
        assert_eq!(step((0, true), Some(3), false), (3, true));
        assert_eq!(step((3, true), None, true), (3, false));
        assert_eq!(step((3, false), None, false), (3, false));
        assert_eq!(step((3, false), Some(1), false), (1, true));
    }
}

pub(super) fn set_state(ctx: &egui::Context, key: &str, v: (usize, bool)) {
    ctx.data_mut(|d| d.insert_temp(egui::Id::unique(key), v));
}

/// GET-014..020: the result rows, 32 px each, in the columns of the header; the first column takes what the fixed ones leave. Returns the row rects, and the row
/// clicked this frame.
pub(super) fn results(ui: &mut egui::Ui, cols: &[(&str, f32)], selected: usize) -> (Vec<egui::Rect>, Option<usize>) {
    let dim = 1.0_f32; // the board draws the sample rows at full strength
    let fixed: f32 = cols.iter().skip(1).map(|c| c.1).sum();
    let mut rects = Vec::new();
    let mut clicked = None;
    for (n, row) in RESULTS.iter().enumerate() {
        let (r, resp) = ui.allocate_exact_size(egui::vec2(ui.available_width(), 37.0), egui::Sense::click());
        if n == selected {
            ui.painter().rect_filled(r, 0.0, theme::SEL.gamma_multiply(dim));
        }
        ui.painter().hline(r.x_range(), r.bottom(), egui::Stroke::new(1.0, theme::BOARD_LINE));
        let mid = r.center().y;
        let mut x = r.left();
        let texts = [row.0, row.1, row.2, row.3, row.4, row.5, row.6, ""];
        for (i, (_, w)) in cols.iter().enumerate() {
            let w = if i == 0 { (r.width() - fixed).max(60.0) } else { *w };
            let clip = egui::Rect::from_min_size(egui::pos2(x, r.top()), egui::vec2(w - 6.0, 37.0));
            if i == 7 {
                // the Check pill: green "checked", amber "not checked"
                let (txt, fill, line, ink) = if row.7 { ("checked", theme::OK_FILL, theme::OK_LINE, theme::OK_TEXT) } else { ("not checked", theme::WARN_FILL, theme::WARN_LINE, theme::WARN_TEXT) };
                let g = ui.painter().layout_no_wrap(txt.to_string(), egui::FontId::proportional(11.5), ink.gamma_multiply(dim));
                let pill = egui::Rect::from_min_size(egui::pos2(x + 4.0, mid - 10.0), egui::vec2(g.size().x + 16.0, 20.0));
                ui.painter().rect(pill, 10.0, fill.gamma_multiply(dim), egui::Stroke::new(1.0, line.gamma_multiply(dim)), egui::StrokeKind::Inside);
                ui.painter().galley(pill.center() - g.size() / 2.0, g, ink);
            } else {
                // quality text is green for FLAC and grey otherwise
                let col = match i {
                    0 => theme::TEXT,
                    2 if row.1 == "FLAC" => theme::OK,
                    1 | 2 | 6 => theme::TEXT_2,
                    _ => theme::TEXT_2,
                };
                let font = egui::FontId::proportional(12.5);
                let shown = if i == 0 { super::setup_page::ellipsize(ui.painter(), texts[i], &font, w - 14.0).0 } else { texts[i].to_string() };
                ui.painter().with_clip_rect(clip).text(egui::pos2(x + 4.0, mid), egui::Align2::LEFT_CENTER, shown, font, col.gamma_multiply(dim));
            }
            x += w;
        }
        if resp.clicked() {
            clicked = Some(n);
        }
        rects.push(r);
    }
    (rects, clicked)
}

/// GET-038/039: the right panel's cards for the active downloads.
pub(super) fn side_cards(ui: &mut egui::Ui) {
    for (name, right, frac) in [("Sample track 11", "64%", 0.64_f32), ("Sample track 12", "queued (place 3)", 0.0)] {
        egui::Frame::new().fill(theme::BOARD_BAR).stroke(egui::Stroke::new(1.0, theme::BOARD_LINE)).corner_radius(10.0).inner_margin(12.0).show(ui, |ui| {
            ui.set_width(ui.available_width());
            ui.spacing_mut().item_spacing.y = 8.0;
            ui.horizontal(|ui| {
                ui.label(RichText::new(name).size(12.5).color(theme::TEXT));
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    ui.label(RichText::new(right).size(11.5).color(theme::GREY));
                });
            });
            // a queued download has no bar on the board
            if frac > 0.0 {
                let (bar, _) = ui.allocate_exact_size(egui::vec2(ui.available_width(), 6.0), egui::Sense::hover());
                ui.painter().rect_filled(bar, 3.0, theme::BOARD_LINE);
                ui.painter().rect_filled(egui::Rect::from_min_size(bar.min, egui::vec2(bar.width() * frac, 6.0)), 3.0, theme::ACCENT);
            }
        });
        ui.add_space(6.0);
    }
}
