//! Q-52: the Organise page (Organise board, canvas v51). Built from the board's strings and what Crate has real data for: the Smart playlist card (name,
//! live "N tracks match", rules, "Match all/any of these", "+ Rule", "+ Group (any of)", "Same as search: ..." and "Save smart playlist") and the MyTag card
//! (the user's tags, tap to tag the selected songs, Alt-click to filter), the Related card (the best matches by key and tempo, see related.rs) and, in the right panel,
//! the To play list (a text file in Crate's folder) and the Palettes (colour the selected songs). "Update live" works the match count out again at once.
use super::{CrateApp, Page};
use crate::theme;
use eframe::egui::{self, RichText};

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Field {
    Bpm,
    Rating,
    Genre,
}

impl Field {
    const ALL: [Field; 3] = [Field::Bpm, Field::Rating, Field::Genre];
    fn name(self) -> &'static str {
        match self {
            Field::Bpm => "BPM",
            Field::Rating => "Rating",
            Field::Genre => "Genre",
        }
    }
    fn operator(self) -> &'static str {
        match self {
            Field::Bpm => "between",
            Field::Rating => "at least",
            Field::Genre => "is",
        }
    }
}

/// One rule row: a field and its value as typed in the one value box ("124 and 128", "4 stars", "deep house"); a rule in `group` belongs to the "any of" group.
#[derive(Clone, Debug)]
pub struct Rule {
    pub field: Field,
    pub value: String,
    pub group: bool,
}

fn number(t: &str) -> Option<&str> {
    let t = t.trim();
    (!t.is_empty() && t.chars().all(|c| c.is_ascii_digit() || c == '.') && t.parse::<f64>().is_ok()).then_some(t)
}

impl Rule {
    /// The rule in the search grammar; None while its value is not filled in (the rule is left out until it is).
    pub fn text(&self) -> Option<String> {
        let v = self.value.to_lowercase();
        match self.field {
            Field::Bpm => {
                let norm = v.replace("and", " ").replace('-', " ");
                let n: Vec<&str> = norm.split_whitespace().collect();
                (n.len() == 2).then(|| Some(format!("bpm:{}-{}", number(n[0])?, number(n[1])?)))?
            }
            Field::Rating => {
                let first = v.split_whitespace().next()?;
                Some(format!("rating:>={}", number(first)?))
            }
            Field::Genre => {
                let g = self.value.trim();
                (!g.is_empty() && !g.contains('"')).then(|| format!("genre:\"{g}\""))
            }
        }
    }
}

/// The rules as search text: the plain rules joined by "all" (a space) or "any" (OR), and the rules of the group in one `( ... OR ... )`.
pub fn rule_text(rules: &[Rule], any: bool) -> String {
    let mut parts: Vec<String> = rules.iter().filter(|r| !r.group).filter_map(Rule::text).collect();
    let grp: Vec<String> = rules.iter().filter(|r| r.group).filter_map(Rule::text).collect();
    if !grp.is_empty() {
        parts.push(format!("({})", grp.join(" OR ")));
    }
    parts.join(if any { " OR " } else { " " })
}

/// The Smart playlist card's state.
#[derive(Default)]
pub struct SmartEd {
    pub name: String,
    pub rules: Vec<Rule>,
    pub any: bool,
    /// the rule text the count below was worked out for, and the count (None while the rule cannot be used)
    last: String,
    matches: Option<u64>,
    note: Option<String>,
}

/// A card with its title (15 px, mixed case) at the left of the title row and `right` at the right of it.
fn titled_card(ui: &mut egui::Ui, width: f32, title: &str, right: impl FnOnce(&mut egui::Ui), body: impl FnOnce(&mut egui::Ui)) {
    ui.vertical(|ui| {
        ui.set_min_width(width);
        ui.set_max_width(width);
        egui::Frame::new().fill(theme::BOARD_PANEL).stroke(egui::Stroke::new(1.0, theme::BOARD_LINE)).corner_radius(10.0).inner_margin(16.0).show(ui, |ui| {
            ui.set_min_width(width - 34.0);
            ui.set_max_width(width - 34.0);
            ui.horizontal(|ui| {
                ui.label(RichText::new(title).size(15.0).color(theme::TEXT));
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), right);
            });
            ui.add_space(8.0);
            body(ui);
        });
    });
}

impl SmartEd {
    /// A fresh card; with CRATE_SHOT_ORGANISE_SAMPLE set (test renders) it starts filled in with the board's sample rules.
    pub fn start() -> SmartEd {
        let mut e = SmartEd::default();
        if std::env::var_os("CRATE_SHOT_ORGANISE_SAMPLE").is_some() {
            e.name = "Deep, 124-128, 4+ stars".into();
            e.rules = vec![
                Rule { field: Field::Bpm, value: "124 and 128".into(), group: false },
                Rule { field: Field::Rating, value: "4 stars".into(), group: false },
                Rule { field: Field::Genre, value: "deep house".into(), group: false },
            ];
        }
        e
    }
}

impl CrateApp {
    pub(super) fn organise_ui(&mut self, ui: &mut egui::Ui) {
        let (head, _) = ui.allocate_exact_size(egui::vec2(ui.available_width(), 64.0), egui::Sense::hover());
        ui.painter().rect_filled(head, 0.0, theme::BOARD_BAR);
        ui.painter().hline(head.x_range(), head.bottom() - 0.5, egui::Stroke::new(1.0, theme::BOARD_LINE));
        ui.painter().text(egui::pos2(head.left() + 24.0, head.top() + 22.0), egui::Align2::LEFT_CENTER, "Organise", egui::FontId::proportional(20.0), theme::TEXT);
        ui.painter().text(egui::pos2(head.left() + 24.0, head.top() + 46.0), egui::Align2::LEFT_CENTER, "Smart playlists, MyTag, related tracks and the To play list", egui::FontId::proportional(11.5), theme::GREY);
        let text = rule_text(&self.smart_ed.rules, self.smart_ed.any);
        let can_save = !self.smart_ed.name.trim().is_empty() && !text.is_empty() && self.smart_ed.matches.is_some();
        let save_b = egui::Rect::from_min_size(egui::pos2(head.right() - 24.0 - 150.0, head.top() + 16.0), egui::vec2(150.0, 32.0));
        let live_b = egui::Rect::from_min_size(egui::pos2(save_b.left() - 8.0 - 100.0, head.top() + 16.0), egui::vec2(100.0, 32.0));
        // "Update live" works the count out again now (the count also follows every change of a rule by itself)
        if super::gigs_page::btn(ui, live_b, "Update live", false, !text.is_empty()) {
            self.smart_ed.last.clear();
        }
        let handle = self.library.as_ref().ok().map(|l| l.handle.clone());
        if super::gigs_page::btn(ui, save_b, "Save smart playlist", true, can_save) {
            if let Some(h) = &handle {
                let name = self.smart_ed.name.clone();
                match crate::smart::create(h, None, &name, &text) {
                    Ok(_) => {
                        self.smart_ed.name.clear();
                        self.smart_ed.rules.clear();
                        self.smart_ed.note = None;
                        self.load_tree();
                    }
                    Err(e) => self.smart_ed.note = Some(e),
                }
            }
        }
        // the live count: worked out again only when the rule text changes
        if self.smart_ed.last != text {
            self.smart_ed.last = text.clone();
            self.smart_ed.matches = None;
            self.smart_ed.note = None;
            if let (false, Some(h)) = (text.is_empty(), &handle) {
                let p = crate::smart::preview(h, &text);
                self.smart_ed.matches = p.matches;
                self.smart_ed.note = p.view.error;
            }
        }
        // the board's grid is 3fr / 2fr with a 16 px gap: the editor and MyTag on the left, Related on the right (ORG-019)
        let total = ui.available_width() - 48.0;
        let w = (total - 16.0) * 0.6;
        let w_right = (total - 16.0) * 0.4;
        egui::ScrollArea::vertical().auto_shrink([false, false]).show(ui, |ui| {
            ui.add_space(20.0);
            ui.horizontal_top(|ui| {
                ui.add_space(24.0);
                ui.vertical(|ui| {
                    let matches = self.smart_ed.matches;
                    let picked = self.picked.len();
                    titled_card(ui, w, "Smart playlist", |ui| {
                        // the live count, a green pill at the right of the title row
                        if let Some(n) = matches {
                            egui::Frame::new().fill(egui::Color32::from_rgb(0x14, 0x2B, 0x20)).corner_radius(11.0).inner_margin(egui::Margin::symmetric(10, 3)).show(ui, |ui| {
                                ui.label(RichText::new(format!("{} tracks match", super::thousands(n))).size(11.5).color(theme::OK_TEXT));
                            });
                        }
                    }, |ui| {
                        self.smart_card(ui, &text);
                        if !text.trim().is_empty() {
                            if let Ok(l) = &self.library {
                                let q = combine_library::api::ListQuery {
                                    sort: combine_library::api::SortKey::Title,
                                    dir: combine_library::api::Dir::Asc,
                                    after: None,
                                    limit: Some(25),
                                    filter: combine_library::api::Filter { canonical: Some(text.clone()), ..Default::default() },
                                    columns: combine_library::api::ColumnSet(vec![combine_library::api::Column::Title, combine_library::api::Column::Artist]),
                                };
                                if let Ok(page) = l.handle.list_page(q) {
                                    if !page.rows.is_empty() {
                                        ui.add_space(8.0);
                                        ui.horizontal(|ui| {
                                            ui.label(RichText::new("Matching tracks").size(11.5).color(theme::GREY));
                                            if ui.small_button("Open in Library").clicked() {
                                                self.table.search = text.clone();
                                                self.table.reload(&l.handle);
                                                self.page = Page::Library;
                                            }
                                        });
                                        egui::ScrollArea::vertical().id_salt("smart-preview").max_height(140.0).show(ui, |ui| {
                                            for r in &page.rows {
                                                ui.horizontal(|ui| {
                                                    ui.label(RichText::new(format!("{} — {}", r.title.as_deref().unwrap_or(""), r.artist.as_deref().unwrap_or(""))).size(11.5).color(theme::TEXT_2));
                                                });
                                            }
                                        });
                                    }
                                }
                            }
                        }
                    });
                    ui.add_space(16.0);
                    titled_card(ui, w, "MyTag", |ui| {
                        ui.label(RichText::new(format!("{picked} tracks selected \u{00B7} tap to tag, Alt-click to filter")).size(11.0).color(theme::GREY));
                    }, |ui| {
                        self.mytag_ui(ui);
                    });
                });
                ui.add_space(16.0);
                ui.vertical(|ui| {
                    self.related_card(ui, w_right);
                });
            });
        });
        let _ = Page::Organise;
    }

    fn smart_card(&mut self, ui: &mut egui::Ui, text: &str) {
        ui.horizontal(|ui| {
            ui.add(egui::TextEdit::singleline(&mut self.smart_ed.name).desired_width(280.0));
        });
        ui.add_space(8.0);
        ui.horizontal(|ui| {
            ui.label(RichText::new("Match").size(12.5).color(theme::TEXT_2));
            egui::ComboBox::from_id_salt("smart-any").selected_text(if self.smart_ed.any { "any" } else { "all" }).width(60.0).show_ui(ui, |ui| {
                ui.selectable_value(&mut self.smart_ed.any, false, "all");
                ui.selectable_value(&mut self.smart_ed.any, true, "any");
            });
            ui.label(RichText::new("of these").size(12.5).color(theme::TEXT_2));
        });
        ui.add_space(6.0);
        if self.smart_ed.rules.is_empty() {
            super::empty_state::empty_box(ui, "No rules yet. Add a rule to see matching tracks.");
            ui.add_space(6.0);
        }
        let mut remove: Option<usize> = None;
        for (i, r) in self.smart_ed.rules.iter_mut().enumerate() {
            ui.horizontal(|ui| {
                ui.spacing_mut().item_spacing.x = 8.0;
                if r.group {
                    ui.colored_label(theme::ACCENT_TEXT, "\u{2502}");
                }
                // three boxes: the field (160), the operator (140) and the value (200)
                egui::ComboBox::from_id_salt(("rule-field", i)).selected_text(r.field.name()).width(160.0).show_ui(ui, |ui| {
                    for f in Field::ALL {
                        ui.selectable_value(&mut r.field, f, f.name());
                    }
                });
                let (ob, _) = ui.allocate_exact_size(egui::vec2(140.0, 24.0), egui::Sense::hover());
                ui.painter().rect_stroke(ob, 5.0, egui::Stroke::new(1.0, theme::LINE2), egui::StrokeKind::Inside);
                ui.painter().text(egui::pos2(ob.left() + 8.0, ob.center().y), egui::Align2::LEFT_CENTER, r.field.operator(), egui::FontId::proportional(12.0), theme::TEXT_2);
                ui.add(egui::TextEdit::singleline(&mut r.value).desired_width(200.0));
                if ui.add(egui::Button::new("\u{00D7}").frame(false)).clicked() {
                    remove = Some(i);
                }
            });
        }
        if let Some(i) = remove {
            self.smart_ed.rules.remove(i);
        }
        ui.add_space(6.0);
        ui.horizontal(|ui| {
            if ui.button("+ Rule").clicked() {
                self.smart_ed.rules.push(Rule { field: Field::Bpm, value: String::new(), group: false });
            }
            if ui.button("+ Group (any of)").clicked() {
                self.smart_ed.rules.push(Rule { field: Field::Genre, value: String::new(), group: true });
            }
        });
        if !text.is_empty() && self.smart_ed.matches.is_some() {
            ui.add_space(8.0);
            ui.label(RichText::new(format!("Same as search: {text}")).size(11.5).color(theme::GREY));
        }
        // the library's reason when a rule cannot be saved: not on the board, so only with CRATE_TEST_STRINGS
        if let Some(n) = &self.smart_ed.note {
            if super::setup_page::test_strings() {
                ui.label(RichText::new(n).size(11.0).color(egui::Color32::from_rgb(0xE3, 0xA2, 0x4A)));
            }
        }
    }
}

/// What a dragged song carries between the Related card and the To play panel: a library song, or a place in the To play list (to reorder it).
#[derive(Clone, Copy)]
enum Carry {
    Song([u8; 16]),
    At(usize),
}

/// Palettes (ORG-033): the board's five colours, as the library's colour numbers (blue, green, amber, purple, red).
const PALETTE: [(i64, (u8, u8, u8)); 5] = [(5, (0x4C, 0x9A, 0xFF)), (4, (0x4C, 0xC3, 0x7A)), (2, (0xF5, 0xA5, 0x24)), (6, (0xA7, 0x8B, 0xFA)), (1, (0xE5, 0x48, 0x4D))];

impl CrateApp {
    /// The Related card (ORG-019..025): the library's best matches for the selected song by key and tempo (see related.rs), each with a pre-listen button.
    fn related_card(&mut self, ui: &mut egui::Ui, w: f32) {
        let Some(h) = self.library.as_ref().ok().map(|l| l.handle.clone()) else { return };
        let rows = crate::related::cached_rows(&h);
        let sel = self.sel_row.and_then(|u| rows.iter().find(|r| r.uid == u)).cloned();
        let title = match &sel {
            Some(r) => format!("Related to {}", r.title.as_deref().unwrap_or("")),
            None => "Related".to_string(),
        };
        let mut start: Option<combine_library::api::Row> = None;
        let mut listen: Option<([u8; 16], String, String)> = None;
        let sub = sel.as_ref().map(|r| [r.bpm.filter(|b| *b > 0.0).map(|b| format!("{b:.0} BPM")), r.key.as_deref().filter(|k| !k.trim().is_empty()).map(crate::keys::show)].into_iter().flatten().collect::<Vec<_>>().join(" \u{00B7} "));
        titled_card(
            ui,
            w,
            &title,
            |ui| {
                if sel.is_some() && ui.add(egui::Button::new(RichText::new("Start a mashup").size(11.5)).corner_radius(6.0)).clicked() {
                    start = sel.clone();
                }
            },
            |ui| {
                let Some(r) = &sel else {
                    super::empty_state::empty_box(ui, "Select a track to see related tracks");
                    return;
                };
                if let Some(s) = &sub {
                    ui.label(RichText::new(s).size(11.0).color(theme::GREY));
                    ui.add_space(6.0);
                }
                let mut found = crate::related::suggest(&rows, &r.uid, r.bpm.unwrap_or(0.0), r.key.as_deref().unwrap_or(""), 5);
                // CRATE_SHOT_BOARD: the board's five Related rows (ORG-021..025); the 16-song fixture has no Sample tracks 19, 27 and 31 to compute them from
                if crate::board_sample::on() {
                    found = [(94, "12", "8A", 124.0), (91, "27", "9A", 123.0), (88, "08", "7A", 125.0), (85, "31", "8B", 124.0), (80, "19", "8A", 126.0)]
                        .iter()
                        .map(|(p, n, k, b)| crate::related::Match { uid: [0; 16], title: format!("Sample track {n}"), artist: format!("Artist {n}"), key: k.to_string(), bpm: *b, percent: *p })
                        .collect();
                }
                if found.is_empty() {
                    super::empty_state::empty_box(ui, "No related songs yet: songs need a tempo and a key");
                    return;
                }
                for m in &found {
                    ui.horizontal(|ui| {
                        let id = egui::Id::new(("related-row", m.uid));
                        ui.dnd_drag_source(id, Carry::Song(m.uid), |ui| {
                            ui.horizontal(|ui| {
                                ui.add_sized([44.0, 22.0], egui::Label::new(RichText::new(format!("{}%", m.percent)).size(12.5).color(theme::ACCENT)));
                                ui.allocate_ui_with_layout(egui::vec2((w - 32.0 - 44.0 - 80.0 - 34.0 - 40.0).max(80.0), 22.0), egui::Layout::left_to_right(egui::Align::Center), |ui| ui.add(egui::Label::new(RichText::new(&m.title).size(13.0).color(theme::TEXT)).truncate()));
                                ui.add_sized([40.0, 22.0], egui::Label::new(RichText::new(crate::keys::show(&m.key)).size(12.5).color(theme::OK_TEXT)));
                                ui.add_sized([40.0, 22.0], egui::Label::new(RichText::new(format!("{:.0}", m.bpm)).size(12.5).color(theme::GREY)));
                            });
                        });
                        let resp = ui.small_button("\u{25B6}").on_hover_text("Pre-listen");
                        if resp.clicked() {
                            if let Some(p) = rows.iter().find(|r| r.uid == m.uid).and_then(|r| r.path.clone()).filter(|p| !p.is_empty()) {
                                listen = Some((m.uid, p, m.title.clone()));
                            }
                        }
                    });
                }
            },
        );
        if let Some(r) = start {
            self.open_mashup(Some(r));
        }
        if listen.is_some() {
            self.play = listen;
        }
    }

    /// The To play panel (ORG-026..031) with the Palettes below it (ORG-032, 033).
    pub(super) fn organise_panel_ui(&mut self, ui: &mut egui::Ui) {
        let Some(h) = self.library.as_ref().ok().map(|l| l.handle.clone()) else { return };
        let dir = self.dir.clone();
        let rows = crate::related::cached_rows(&h);
        let key = egui::Id::new("to-play-list");
        let mut list: Vec<[u8; 16]> = ui.data(|d| d.get_temp(key)).unwrap_or_else(|| crate::to_play::load(&dir));
        // test render only: CRATE_SHOT_TOPLAY=1 fills the list with the first four songs
        if std::env::var_os("CRATE_SHOT_TOPLAY").is_some() && list.is_empty() && self.shot.is_some() {
            list = rows.iter().take(4).map(|r| r.uid).collect();
            // CRATE_SHOT_BOARD: the board's four are Sample tracks 07, 10, 13 and 16 (ORG-028..031)
            if crate::board_sample::on() {
                let by_title = |n: &str| rows.iter().find(|r| r.title.as_deref() == Some(n)).map(|r| r.uid);
                let picked: Vec<_> = ["07", "10", "13", "16"].iter().filter_map(|n| by_title(&format!("Sample track {n}"))).collect();
                if picked.len() == 4 {
                    list = picked;
                }
            }
        }
        let mut changed = false;
        ui.horizontal(|ui| {
            ui.label(RichText::new("TO PLAY").size(10.5).color(theme::GREY));
            ui.label(RichText::new(format!("{} tracks", list.len())).size(11.0).color(theme::GREY));
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                if ui.button("\u{203A}").on_hover_text("Collapse panel (Ctrl+B)").clicked() {
                    self.toggle_panel();
                }
            });
        });
        ui.label(RichText::new("What you mean to play next; shared with Harvesta.").size(11.0).color(theme::GREY));
        ui.add_space(8.0);
        let (_, dropped) = ui.dnd_drop_zone::<Carry, _>(egui::Frame::new(), |ui| {
            ui.set_min_height(60.0);
            ui.set_width(ui.available_width());
            let mut remove: Option<usize> = None;
            for (i, u) in list.iter().enumerate() {
                let r = rows.iter().find(|r| &r.uid == u);
                let (title, sub, colour) = match r {
                    Some(r) => (r.title.clone().unwrap_or_default(), [r.key.as_deref().filter(|k| !k.trim().is_empty()).map(crate::keys::show), r.bpm.filter(|b| *b > 0.0).map(|b| format!("{b:.0}"))].into_iter().flatten().collect::<Vec<_>>().join(" \u{00B7} "), super::colour_of(r.colour)),
                    None => ("(a song that is no longer in the library)".to_string(), String::new(), theme::LINE),
                };
                let resp = ui
                    .dnd_drag_source(egui::Id::new(("to-play-row", i)), Carry::At(i), |ui| {
                        ui.horizontal(|ui| {
                            ui.set_height(38.0);
                            ui.label(RichText::new("\u{22EE}\u{22EE}").size(12.0).color(theme::GREY));
                            let (b, _) = ui.allocate_exact_size(egui::vec2(3.0, 22.0), egui::Sense::hover());
                            ui.painter().rect_filled(b, 2.0, colour);
                            ui.vertical(|ui| {
                                ui.label(RichText::new(title).size(12.5).color(theme::TEXT));
                                ui.label(RichText::new(sub).size(11.0).color(theme::GREY));
                            });
                        });
                    })
                    .response;
                resp.context_menu(|ui| {
                    if ui.button("Remove from To play").clicked() {
                        remove = Some(i);
                        ui.close();
                    }
                });
            }
            if list.is_empty() {
                super::empty_state::empty_box(ui, "Nothing queued");
            }
            if let Some(i) = remove {
                list.remove(i);
                changed = true;
            }
        });
        if let Some(c) = dropped {
            match *c {
                Carry::Song(u) => changed |= crate::to_play::add(&mut list, u),
                Carry::At(from) => {
                    let to = list.len().saturating_sub(1);
                    crate::to_play::move_to(&mut list, from, to);
                    changed = true;
                }
            }
        }
        if changed {
            let _ = crate::to_play::save(&dir, &list);
        }
        ui.data_mut(|d| d.insert_temp(key, list));
        ui.add_space(16.0);
        ui.label(RichText::new("Palettes").size(10.5).color(theme::GREY));
        ui.label(RichText::new("Drop tracks into a colour while you dig; then build the night.").size(11.0).color(theme::GREY));
        ui.add_space(6.0);
        ui.horizontal(|ui| {
            for (n, (r, g, b)) in PALETTE {
                let (sq, resp) = ui.allocate_exact_size(egui::vec2(28.0, 28.0), egui::Sense::click());
                ui.painter().rect_filled(sq, 6.0, egui::Color32::from_rgb(r, g, b));
                if resp.on_hover_text("Colour the selected songs").clicked() {
                    let targets: Vec<[u8; 16]> = if self.picked.is_empty() { self.sel_row.into_iter().collect() } else { self.picked.iter().copied().collect() };
                    for u in targets {
                        let _ = h.edit_fields(combine_library::Role::Prep, u, None, vec![combine_library::api::FieldEdit { field: combine_library::api::Field::Colour, value: combine_library::api::FieldValue::Int(n) }]);
                    }
                    crate::related::forget();
                    if let Some(s) = self.source.as_ref() {
                        self.table.reset(s.as_ref());
                    }
                }
            }
        });
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn r(field: Field, v: &str, group: bool) -> Rule {
        Rule { field, value: v.into(), group }
    }

    #[test]
    fn rules_become_search_text_and_unfinished_rules_are_left_out() {
        let rules = vec![r(Field::Bpm, "124 and 128", false), r(Field::Rating, "4 stars", false), r(Field::Genre, "deep house", false)];
        assert_eq!(rule_text(&rules, false), "bpm:124-128 rating:>=4 genre:\"deep house\"");
        assert_eq!(rule_text(&rules, true), "bpm:124-128 OR rating:>=4 OR genre:\"deep house\"");
        let rules = vec![r(Field::Bpm, "124", false), r(Field::Genre, "dub", true), r(Field::Genre, "deep", true)];
        assert_eq!(rule_text(&rules, false), "(genre:\"dub\" OR genre:\"deep\")");
        // the text the grammar reads
        assert!(crate::table::search_view(&rule_text(&[r(Field::Bpm, "124-128", false), r(Field::Genre, "deep house", true)], false)).error.is_none());
        assert_eq!(rule_text(&[], false), "");
    }
}
