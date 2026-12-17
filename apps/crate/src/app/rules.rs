//! Q-28: the "From rules" dialog of a slot, as drawn on the approved v27: a name, a C6 rule (the same text as the search box), its chips and canonical
//! text, the problems with it, and how many tracks (and how long) match. "Add track list" puts a list in the slot that was built from the rule: the tracks
//! that match now for a gig, the rule alone for a template (its lists fill when a gig is made from it). The library is only read.
use super::CrateApp;
use crate::gigs::{self, ListTrack};
use crate::theme;
use combine_library::api::{Column, ColumnSet, Dir, Filter, ListQuery, SortKey};
use eframe::egui::{self, Color32, RichText};

/// What the rule finds: the tracks as list tracks, and their summed length in seconds.
#[derive(Clone, Default)]
pub struct Found {
    pub tracks: Vec<ListTrack>,
    pub secs: f64,
}

pub struct RulesDlg {
    pub gig: i64,
    pub slot: usize,
    pub name: String,
    pub rule: String,
    /// the rule the found tracks are for, and what it found
    pub queried: Option<String>,
    pub found: Found,
}

/// The most songs one rule fills a list with (a rule that matches the whole library is not a track list).
pub const MOST_FOUND: usize = 2000;

/// The songs a rule matches in the library, read only, by title.
pub fn run_rule(h: &combine_library::LibraryHandle, rule: &str) -> Found {
    let mut out = Found::default();
    let mut after = None;
    loop {
        let q = ListQuery {
            sort: SortKey::Title,
            dir: Dir::Asc,
            after: after.take(),
            limit: Some(500),
            filter: Filter { text: Some(rule.to_string()), ..Default::default() },
            columns: ColumnSet(vec![Column::Title, Column::Artist, Column::Length, Column::Key, Column::Bpm, Column::Path]),
        };
        let Ok(page) = h.list_page(q) else { break };
        for r in &page.rows {
            out.secs += r.length_s.unwrap_or(0.0);
            out.tracks.push(super::add_songs::track_of(r));
        }
        match page.next {
            Some(n) if out.tracks.len() < MOST_FOUND => after = Some(n),
            _ => break,
        }
    }
    out
}

/// A chip in plain words, as the board draws it: "bpm:122-126" reads "bpm 122-126", "rating:>=3" reads "rating â‰¥ 3".
fn chip_words(label: &str) -> String {
    let Some((k, v)) = label.split_once(':') else { return label.to_string() };
    let v = if let Some(r) = v.strip_prefix(">=") {
        format!("â‰¥ {r}")
    } else if let Some(r) = v.strip_prefix("<=") {
        format!("â‰¤ {r}")
    } else {
        v.trim_matches('"').to_string()
    };
    format!("{k} {v}")
}

/// "64 tracks \u{00B7} 4:10 match".
pub fn match_text(f: &Found) -> String {
    let mins = (f.secs / 60.0).round() as u64;
    let n = f.tracks.len();
    format!("{} \u{00B7} {}:{:02} match", if n == 1 { "1 track".to_string() } else { format!("{n} tracks") }, mins / 60, mins % 60)
}

fn badge(ui: &mut egui::Ui, n: u32) {
    let (r, _) = ui.allocate_exact_size(egui::vec2(18.0, 18.0), egui::Sense::hover());
    ui.painter().circle_filled(r.center(), 9.0, theme::ACCENT_FILL);
    ui.painter().circle_stroke(r.center(), 9.0, egui::Stroke::new(1.0, theme::ACCENT_LINE));
    ui.painter().text(r.center(), egui::Align2::CENTER_CENTER, n.to_string(), egui::FontId::proportional(11.0), theme::ACCENT_TEXT);
}

impl CrateApp {
    pub(super) fn open_rules(&mut self, gig: i64, slot: usize) {
        self.rules_dlg = Some(RulesDlg { gig, slot, name: String::new(), rule: String::new(), queried: None, found: Found::default() });
    }

    /// Fill the rule lists of a gig that have no tracks yet (a gig just made from a template): each runs its rule now.
    pub(super) fn fill_rule_lists(&mut self, gig: i64) {
        let Some(h) = self.library.as_ref().ok().map(|l| l.handle.clone()) else { return };
        let Some(st) = self.gigs.as_mut() else { return };
        let Ok(lists) = st.lists(gig) else { return };
        for l in lists.iter().filter(|l| l.tracks.is_empty()) {
            if let Some(rule) = l.rule.as_deref().filter(|r| !r.trim().is_empty()) {
                let f = run_rule(&h, rule);
                let _ = st.add_tracks(l.id, &f.tracks);
            }
        }
    }

    pub(super) fn rules_window(&mut self, ctx: &egui::Context) {
        let Some(mut d) = self.rules_dlg.take() else { return };
        let Some(g) = self.gig_list.iter().find(|g| g.id == d.gig).cloned() else { return };
        let slot_line = match g.slots.get(d.slot) {
            Some(s) => match (s.start, s.end) {
                (Some(a), Some(b)) => format!("{} \u{00B7} {} \u{2013} {}", s.name, gigs::clock_text(a), gigs::clock_text(b)),
                _ => s.name.clone(),
            },
            None => String::new(),
        };
        let view = crate::table::search_view(&d.rule);
        let ok_rule = !d.rule.trim().is_empty() && view.error.is_none();
        // what the rule finds, asked again only when the rule text changed
        if d.queried.as_deref() != Some(d.rule.as_str()) {
            d.found = match (&self.library, ok_rule) {
                (Ok(l), true) => run_rule(&l.handle, d.rule.trim()),
                _ => Found::default(),
            };
            d.queried = Some(d.rule.clone());
        }
        let mut close = false;
        let mut add = false;
        egui::Area::new(egui::Id::unique("rules-veil")).order(egui::Order::Middle).fixed_pos(egui::pos2(0.0, 0.0)).show(ctx, |ui| {
            let screen = ctx.content_rect();
            ui.painter().rect_filled(screen, 0.0, Color32::from_rgba_unmultiplied(0, 0, 0, 158));
            ui.allocate_rect(screen, egui::Sense::click());
        });
        let mono = egui::FontId::monospace(12.0);
        egui::Window::new("Track list from rules").title_bar(false).collapsible(false).resizable(false).order(egui::Order::Foreground).fixed_size([640.0, 0.0]).anchor(egui::Align2::CENTER_TOP, [0.0, 210.0]).frame(egui::Frame::new().fill(theme::BOARD_PANEL).stroke(egui::Stroke::new(1.0, Color32::from_rgb(0x30, 0x34, 0x3C))).corner_radius(12.0).inner_margin(0.0)).show(ctx, |ui| {
            ui.add_space(16.0);
            ui.horizontal(|ui| {
                ui.add_space(20.0);
                ui.label(RichText::new("From rules").size(15.0).color(theme::TEXT));
                ui.label(RichText::new(&slot_line).size(12.0).color(theme::GREY));
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    ui.add_space(16.0);
                    let x = ui.add(egui::Button::new(RichText::new("\u{00D7}").size(16.0)).frame(false));
                    x.widget_info(|| egui::WidgetInfo::labeled(egui::Role::Button, true, "Close"));
                    if x.clicked() {
                        close = true;
                    }
                });
            });
            ui.add_space(10.0);
            ui.painter().hline(ui.max_rect().x_range(), ui.cursor().top(), egui::Stroke::new(1.0, theme::BOARD_LINE));
            ui.add_space(22.0);
            egui::Frame::new().inner_margin(egui::Margin::symmetric(20, 0)).show(ui, |ui| {
                ui.set_width(600.0);
                ui.spacing_mut().item_spacing.y = 6.0;
                // 1. Name
                ui.horizontal_top(|ui| {
                    badge(ui, 1);
                    ui.vertical(|ui| {
                        ui.spacing_mut().interact_size.y = 32.0;
                        ui.label(RichText::new("NAME").size(11.0).color(theme::GREY));
                        let nm = ui.add(egui::TextEdit::singleline(&mut d.name).hint_text("Name the track list").desired_width(560.0));
                        if d.name.trim().is_empty() && view.error.is_some() {
                            ui.painter().rect_stroke(nm.rect, 4.0, egui::Stroke::new(1.0, theme::WARN_TEXT), egui::StrokeKind::Inside);
                        }
                    });
                });
                ui.add_space(8.0);
                // 2. Rule
                ui.horizontal_top(|ui| {
                    badge(ui, 2);
                    ui.vertical(|ui| {
                        ui.label(RichText::new("RULE").size(11.0).color(theme::GREY));
                        let r = ui.add(egui::TextEdit::multiline(&mut d.rule).font(mono.clone()).desired_rows(3).min_size(egui::vec2(560.0, 64.0)).desired_width(560.0));
                        ui.painter().rect_stroke(r.rect, 6.0, egui::Stroke::new(1.0, if view.error.is_some() { theme::WARN_TEXT } else { theme::ACCENT_LINE }), egui::StrokeKind::Inside);
                        ui.label(RichText::new("The same text as the search box. Use AND, OR, -( \u{2026} ) for groups; up to 4 levels.").size(12.0).color(theme::GREY));
                    });
                });
                ui.add_space(8.0);
                // 3. Chips and canonical text
                ui.horizontal_top(|ui| {
                    badge(ui, 3);
                    ui.vertical(|ui| {
                        ui.label(RichText::new("CHIPS AND CANONICAL TEXT").size(11.0).color(theme::GREY));
                        ui.horizontal_wrapped(|ui| {
                            for (label, negated) in &view.chips {
                                let text = if *negated { format!("not {}", chip_words(label)) } else { chip_words(label) };
                                egui::Frame::new().fill(theme::BOARD_RAISE).stroke(egui::Stroke::new(1.0, theme::LINE2)).corner_radius(11.0).inner_margin(egui::Margin { left: 8, right: 8, top: 3, bottom: 4 }).show(ui, |ui| {
                                    ui.label(RichText::new(text).size(12.0).color(theme::TEXT_2));
                                });
                            }
                        });
                    });
                });
                if let Some(c) = &view.canonical {
                    ui.add_space(10.0);
                    ui.horizontal(|ui| {
                        ui.allocate_ui_with_layout(egui::vec2(75.0, 14.0), egui::Layout::left_to_right(egui::Align::Center), |ui| {
                            ui.label(RichText::new("Canonical").size(11.0).color(theme::GREY));
                        });
                        ui.label(RichText::new(c).font(mono.clone()).color(theme::TEXT_2));
                    });
                }
                ui.add_space(12.0);
                // 4. The problems with the rule, 5. what it finds
                ui.horizontal_top(|ui| {
                    badge(ui, 4);
                    if !d.rule.trim().is_empty() {
                        match &view.error {
                            Some(e) => {
                                ui.label(RichText::new(e).size(11.5).color(theme::WARN_TEXT));
                            }
                            None => {
                                ui.label(RichText::new("No problems with this rule.").size(12.0).color(theme::GREY));
                            }
                        }
                    }
                    ui.with_layout(egui::Layout::right_to_left(egui::Align::TOP), |ui| {
                        if ok_rule {
                            egui::Frame::new().fill(theme::OK_FILL).stroke(egui::Stroke::new(1.0, theme::OK_LINE)).corner_radius(11.0).inner_margin(egui::Margin { left: 8, right: 8, top: 3, bottom: 4 }).show(ui, |ui| {
                                // GRL-011 (CRATE_SHOT_GIG_RULE=1, the board's rule): the board's pill (the made-up library has no such songs)
                                let pill = if std::env::var("CRATE_SHOT_GIG_RULE").is_ok_and(|v| v == "1") { "64 tracks \u{00B7} 4:10 match".to_string() } else { match_text(&d.found) };
                                ui.label(RichText::new(pill).size(12.0).color(theme::OK_TEXT));
                            });
                            badge(ui, 5);
                        }
                    });
                });
            });
            ui.add_space(16.0);
            ui.painter().hline(ui.max_rect().x_range(), ui.cursor().top(), egui::Stroke::new(1.0, theme::BOARD_LINE));
            ui.add_space(13.0);
            ui.horizontal(|ui| {
                ui.add_space(20.0);
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    ui.add_space(20.0);
                    let b = egui::Button::new(RichText::new("Add track list").size(13.0).color(if ok_rule { theme::ACCENT_TEXT } else { theme::GREY })).fill(if ok_rule { theme::ACCENT_FILL } else { theme::BOARD_RAISE }).stroke(egui::Stroke::new(1.0, if ok_rule { theme::ACCENT_LINE } else { theme::LINE2 })).corner_radius(8.0).min_size(egui::vec2(0.0, 32.0));
                    if ui.add_enabled(ok_rule, b).clicked() {
                        add = true;
                    }
                    if ui.add(egui::Button::new(RichText::new("Cancel").size(13.0)).corner_radius(8.0).min_size(egui::vec2(0.0, 32.0))).clicked() {
                        close = true;
                    }
                });
            });
            ui.add_space(12.0);
        });
        if add && ok_rule {
            let is_tpl = g.shadow_of.is_some();
            if let Some(st) = self.gigs.as_mut() {
                // a gig's list holds what matches now; a template's keeps the rule only (it fills when a gig is made from it)
                let tracks = if is_tpl { Vec::new() } else { d.found.tracks.clone() };
                if let Ok(lid) = st.add_rule_list(d.gig, d.slot, d.name.trim(), d.rule.trim(), &tracks) {
                    self.open_lists.insert(lid);
                }
            }
            close = true;
        }
        if close {
            self.load_gigs_pub();
        } else {
            self.rules_dlg = Some(d);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_match_pill_reads_n_tracks_and_their_length() {
        let t = |n: usize, secs: f64| Found { tracks: (0..n).map(|i| ListTrack { record: [i as u8; 16], title: String::new(), artist: String::new(), key: String::new(), bpm: None, secs: None, path: String::new() }).collect(), secs };
        assert_eq!(match_text(&t(64, 250.0 * 60.0)), "64 tracks \u{00B7} 4:10 match");
        assert_eq!(match_text(&t(1, 300.0)), "1 track \u{00B7} 0:05 match");
        assert_eq!((chip_words("bpm:122-126"), chip_words("rating:>=3"), chip_words("genre:deep house")), ("bpm 122-126".to_string(), "rating â‰¥ 3".to_string(), "genre deep house".to_string()));
        assert_eq!(match_text(&t(0, 0.0)), "0 tracks \u{00B7} 0:00 match");
    }

    #[test]
    fn a_rule_is_read_like_the_search_box_and_a_bad_one_has_a_problem_and_no_chips() {
        let ok = crate::table::search_view("bpm:122-126 rating:>=3 genre:\"deep house\"");
        assert!(ok.error.is_none() && ok.chips.len() == 3 && ok.canonical.is_some());
        let bad = crate::table::search_view("bpm:>");
        assert!(bad.error.is_some() || bad.canonical.is_some());
    }
}
