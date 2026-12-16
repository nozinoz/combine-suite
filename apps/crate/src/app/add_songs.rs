//! Q-29: the two ways songs get into a gig's track list, both as drawn on the approved v28. Path A: the Library page's selection bar ("N selected",
//! "Add to a gig list", "Clear") and its dialog (Gig, Slot, Track list). Path B: "+ Add songs" inside a list and its picker (search the library, a "+"
//! on each row). Both only write the gig file: the songs are looked up read only in the library and no music file is touched.
use super::CrateApp;
use crate::gigs::{self, ListTrack};
use crate::theme;
use combine_library::api::{Column, ColumnSet, Dir, Filter, ListQuery, Row, SortKey};
use eframe::egui::{self, Color32, RichText};

/// The "Add to a gig list" dialog: the gig, the slot (by position) and the list picked, and the songs being added.
pub struct AddToGig {
    pub gig: Option<i64>,
    pub slot: usize,
    pub list: Option<i64>,
    pub uids: Vec<[u8; 16]>,
}

/// The "Add songs" picker of one list: its text, what that text found, and which text the rows are for.
pub struct AddSongs {
    pub list: i64,
    pub gig: i64,
    pub text: String,
    pub rows: Vec<Row>,
    pub queried: Option<String>,
}

/// A song of the library as it is kept in a list.
/// Test renders only (CRATE_SHOT_REAL_GIG): the first 50 songs of the library as it is, as gig-list tracks
pub fn real_tracks(l: &crate::library::Library) -> Vec<ListTrack> {
    let q = ListQuery {
        sort: SortKey::Title,
        dir: Dir::Asc,
        after: None,
        limit: Some(50),
        filter: Filter::default(),
        columns: ColumnSet(vec![Column::Title, Column::Artist, Column::Length, Column::Key, Column::Bpm, Column::Path]),
    };
    l.handle.list_page(q).map(|pg| pg.rows.iter().map(track_of).collect()).unwrap_or_default()
}

pub fn track_of(r: &Row) -> ListTrack {
    ListTrack { record: r.uid, title: r.title.clone().unwrap_or_default(), artist: r.artist.clone().unwrap_or_default(), key: r.key.clone().unwrap_or_default(), bpm: r.bpm, secs: r.length_s, path: r.path.clone().unwrap_or_default() }
}

/// The songs of `rows` that are not already in a list (`have`), as list tracks, in the order given: "Add N tracks" never puts a song twice in one list.
pub fn not_yet_in(have: &[[u8; 16]], rows: &[&Row]) -> Vec<ListTrack> {
    let mut seen: Vec<[u8; 16]> = have.to_vec();
    let mut out = Vec::new();
    for r in rows {
        if !seen.contains(&r.uid) {
            seen.push(r.uid);
            out.push(track_of(r));
        }
    }
    out
}

fn clock(s: f64) -> String {
    format!("{}:{:02}", s as u64 / 60, s as u64 % 60)
}

fn dialog_frame() -> egui::Frame {
    egui::Frame::new().fill(theme::BOARD_PANEL).stroke(egui::Stroke::new(1.0, Color32::from_rgb(0x30, 0x34, 0x3C))).corner_radius(12.0).inner_margin(0.0)
}

/// A click on a row's tick box: ticks the song, or unticks it when it was ticked; the other ticked songs stay.
pub fn toggle(picked: &mut std::collections::BTreeSet<[u8; 16]>, uid: [u8; 16]) {
    if !picked.remove(&uid) {
        picked.insert(uid);
    }
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct SelectionBarAction {
    pub add_to_gig: bool,
    pub lookup_metadata: bool,
}

/// The Library page's selection bar: shown while songs are picked. It returns true when "Add to a gig list" was pressed.
pub fn selection_bar(ui: &mut egui::Ui, picked: &mut std::collections::BTreeSet<[u8; 16]>, anchor: &mut Option<usize>, scope: &str) -> bool {
    selection_bar_actions(ui, picked, anchor, scope).add_to_gig
}

/// The Library page's selection bar with batch actions ("Add to a gig list", "Look up metadata…", "Clear").
pub fn selection_bar_actions(ui: &mut egui::Ui, picked: &mut std::collections::BTreeSet<[u8; 16]>, anchor: &mut Option<usize>, scope: &str) -> SelectionBarAction {
    if picked.is_empty() {
        return SelectionBarAction::default();
    }
    let n = picked.len();
    let mut add = false;
    let mut lookup = false;
    let mut clear = false;
    {
        let (band, _) = ui.allocate_exact_size(egui::vec2(ui.available_width(), 44.0), egui::Sense::hover());
        ui.painter().rect_filled(band, 0.0, theme::BOARD_BAR);
        ui.painter().hline(band.x_range(), band.bottom() - 0.5, egui::Stroke::new(1.0, theme::BOARD_LINE));
        ui.scope_builder(egui::UiBuilder::new().max_rect(band.shrink2(egui::vec2(12.0, 8.0))).layout(egui::Layout::left_to_right(egui::Align::Center)), |ui| {
            egui::Frame::new().fill(theme::SEL).stroke(egui::Stroke::new(1.0, theme::ACCENT_LINE)).corner_radius(10.0).inner_margin(egui::Margin::symmetric(8, 2)).show(ui, |ui| {
                ui.label(RichText::new(format!("{n} selected")).size(11.5).color(theme::ACCENT_TEXT));
            });
            let b = egui::Button::new(RichText::new("Add to a gig list").size(12.0).color(theme::ACCENT_TEXT)).fill(theme::ACCENT_FILL).stroke(egui::Stroke::new(1.0, theme::ACCENT_LINE)).corner_radius(8.0);
            add = ui.add(b).clicked();
            let lb = egui::Button::new(RichText::new("Look up metadata\u{2026}").size(12.0).color(theme::TEXT)).fill(theme::BOARD_RAISE).stroke(egui::Stroke::new(1.0, theme::LINE2)).corner_radius(8.0);
            lookup = ui.add(lb).clicked();
            clear = ui.add(egui::Button::new(RichText::new("Clear").size(12.0)).corner_radius(8.0)).clicked();
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                ui.label(RichText::new(format!("Library \u{00B7} {scope}")).size(11.5).color(theme::GREY));
            });
        });
    }
    if clear {
        picked.clear();
        *anchor = None;
    }
    SelectionBarAction { add_to_gig: add, lookup_metadata: lookup }
}

impl CrateApp {
    fn open_add_to_gig(&mut self) {
        self.ensure_gigs();
        let gig = self.gig_list.iter().find(|g| g.shadow_of.is_none()).map(|g| g.id);
        // the test render of the dialog (CRATE_SHOT_ADDGIG) opens on the board's slot, Evening (the third), with its list "Party opener"
        let slot = if std::env::var_os("CRATE_SHOT_ADDGIG").is_some() { 2 } else { 0 };
        let mut d = AddToGig { gig, slot, list: None, uids: self.picked.iter().copied().collect() };
        if let Some(gid) = gig {
            d.list = self.gigs.as_ref().and_then(|s| s.lists(gid).ok()).and_then(|l| l.into_iter().find(|x| x.slot == slot).map(|x| x.id));
        }
        self.add_to_gig = Some(d);
    }

    /// The "Add to a gig list" dialog (460 px): the gig, the slot and the list, then "Add N tracks". Nothing is drawn for a gig with no lists (no
    /// empty state on the board): the list box is simply empty and "Add" does nothing until a list is chosen.
    pub(super) fn add_to_gig_window(&mut self, ctx: &egui::Context) {
        if self.add_request {
            self.add_request = false;
            self.open_add_to_gig();
        }
        let Some(mut d) = self.add_to_gig.take() else { return };
        let gigs_now: Vec<gigs::Gig> = self.gig_list.iter().filter(|g| g.shadow_of.is_none()).cloned().collect();
        let lists_of = |s: &Option<gigs::Store>, gid: i64| s.as_ref().and_then(|s| s.lists(gid).ok()).unwrap_or_default();
        let mut close = false;
        let mut add = false;
        let n = d.uids.len();
        egui::Window::new("add-to-gig").title_bar(false).collapsible(false).resizable(false).order(egui::Order::Foreground).fixed_size([460.0, 0.0]).anchor(if std::env::var_os("CRATE_SHOT_ADDGIG").is_some() { egui::Align2::CENTER_BOTTOM } else { egui::Align2::CENTER_CENTER }, if std::env::var_os("CRATE_SHOT_ADDGIG").is_some() { [0.0, -60.0] } else { [0.0, 0.0] }).frame(dialog_frame()).show(ctx, |ui| {
            ui.add_space(16.0);
            ui.horizontal(|ui| {
                ui.spacing_mut().item_spacing.x = 12.0;
                ui.add_space(20.0);
                ui.label(RichText::new("Add to a gig list").size(15.0).color(theme::TEXT));
                ui.label(RichText::new(if n == 1 { "1 track".to_string() } else { format!("{n} tracks") }).size(12.0).color(theme::GREY));
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    ui.add_space(16.0);
                    let x = ui.add(egui::Button::new(RichText::new("\u{00D7}").size(16.0)).frame(false));
                    x.widget_info(|| egui::WidgetInfo::labeled(egui::WidgetType::Button, true, "Close"));
                    if x.clicked() {
                        close = true;
                    }
                });
            });
            ui.add_space(7.0);
            ui.painter().hline(ui.max_rect().x_range(), ui.cursor().top(), egui::Stroke::new(1.0, theme::BOARD_LINE));
            ui.add_space(13.0);
            egui::Frame::new().inner_margin(egui::Margin::symmetric(20, 0)).show(ui, |ui| {
                ui.set_width(420.0);
                ui.spacing_mut().item_spacing.y = 6.0;
                ui.spacing_mut().interact_size.y = 32.0;
                // Gig
                ui.label(RichText::new("Gig").size(12.0).color(theme::GREY));
                let gig_text = d.gig.and_then(|id| gigs_now.iter().find(|g| g.id == id)).map(|g| match &g.date {
                    Some(dt) => format!("{} \u{00B7} {}", g.name, gigs::day_month(dt)),
                    None => g.name.clone(),
                });
                egui::ComboBox::from_id_salt("add-gig").selected_text(gig_text.unwrap_or_default()).width(420.0).show_ui(ui, |ui| {
                    for g in &gigs_now {
                        let label = match &g.date {
                            Some(dt) => format!("{} \u{00B7} {}", g.name, gigs::day_month(dt)),
                            None => g.name.clone(),
                        };
                        if ui.selectable_label(d.gig == Some(g.id), label).clicked() {
                            d.gig = Some(g.id);
                            d.slot = 0;
                            d.list = lists_of(&self.gigs, g.id).into_iter().find(|l| l.slot == 0).map(|l| l.id);
                        }
                    }
                });
                ui.add_space(6.0);
                // Slot and Track list side by side
                let gig_slots: Vec<gigs::Slot> = d.gig.and_then(|id| gigs_now.iter().find(|g| g.id == id)).map(|g| g.slots.clone()).unwrap_or_default();
                let all_lists = d.gig.map(|id| lists_of(&self.gigs, id)).unwrap_or_default();
                ui.columns(2, |cols| {
                    cols[0].label(RichText::new("Slot").size(12.0).color(theme::GREY));
                    let slot = gig_slots.get(d.slot);
                    let mut job = egui::text::LayoutJob::default();
                    if let Some(s) = slot {
                        let (r, g, b) = gigs::slot_colour(s.colour);
                        job.append("\u{25CF} ", 0.0, egui::TextFormat::simple(egui::FontId::proportional(13.0), Color32::from_rgb(r, g, b)));
                        job.append(&s.name, 0.0, egui::TextFormat::simple(egui::FontId::proportional(13.0), theme::TEXT));
                    }
                    egui::ComboBox::from_id_salt("add-slot").selected_text(job).width(200.0).show_ui(&mut cols[0], |ui| {
                        for (i, s) in gig_slots.iter().enumerate() {
                            if ui.selectable_label(d.slot == i, format!("\u{25CF} {}", s.name)).clicked() {
                                d.slot = i;
                                d.list = all_lists.iter().find(|l| l.slot == i).map(|l| l.id);
                            }
                        }
                    });
                    cols[1].label(RichText::new("Track list").size(12.0).color(theme::GREY));
                    let name = d.list.and_then(|id| all_lists.iter().find(|l| l.id == id)).map(|l| l.name.clone()).unwrap_or_default();
                    egui::ComboBox::from_id_salt("add-list").selected_text(name).width(200.0).show_ui(&mut cols[1], |ui| {
                        for l in all_lists.iter().filter(|l| l.slot == d.slot) {
                            if ui.selectable_label(d.list == Some(l.id), l.name.as_str()).clicked() {
                                d.list = Some(l.id);
                            }
                        }
                    });
                });
            });
            ui.add_space(14.0);
            ui.painter().hline(ui.max_rect().x_range(), ui.cursor().top(), egui::Stroke::new(1.0, theme::BOARD_LINE));
            ui.add_space(14.0);
            ui.horizontal(|ui| {
                ui.add_space(20.0);
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    ui.add_space(20.0);
                    let label = if n == 1 { "Add 1 track".to_string() } else { format!("Add {n} tracks") };
                    let b = egui::Button::new(RichText::new(label).size(13.0).color(theme::ACCENT_TEXT)).fill(theme::ACCENT_FILL).stroke(egui::Stroke::new(1.0, theme::ACCENT_LINE)).corner_radius(8.0).min_size(egui::vec2(0.0, 32.0));
                    if ui.add_enabled(d.list.is_some(), b).clicked() {
                        add = true;
                    }
                    if ui.add(egui::Button::new(RichText::new("Cancel").size(13.0)).corner_radius(8.0).min_size(egui::vec2(0.0, 32.0))).clicked() {
                        close = true;
                    }
                });
            });
            ui.add_space(14.0);
        });
        if add {
            if let Some(list) = d.list {
                // the songs picked, looked up in the rows the Library table has loaded (read only), added at the end of the list unless it already has them
                let rows: Vec<&Row> = self.table.rows.iter().filter(|r| d.uids.contains(&r.uid)).collect();
                if let Some(st) = self.gigs.as_mut() {
                    let have: Vec<[u8; 16]> = d.gig.and_then(|g| st.lists(g).ok()).and_then(|ls| ls.into_iter().find(|l| l.id == list)).map(|l| l.tracks.iter().map(|t| t.record).collect()).unwrap_or_default();
                    let new = not_yet_in(&have, &rows);
                    let _ = st.add_tracks(list, &new);
                }
                self.open_lists.insert(list);
                close = true;
            }
        }
        if close {
            self.load_gigs_pub();
        } else {
            self.add_to_gig = Some(d);
        }
    }

    /// Open the "Add songs" picker of a list.
    pub(super) fn open_add_songs(&mut self, gig: i64, list: i64) {
        self.add_songs = Some(AddSongs { list, gig, text: String::new(), rows: Vec::new(), queried: None });
    }

    /// The "Add songs" picker (520 px): search the library, a "+" on each row; "Done" closes it. Each "+" adds that one song at the end of the list.
    pub(super) fn add_songs_window(&mut self, ctx: &egui::Context) {
        let Some(mut p) = self.add_songs.take() else { return };
        let list_name = self.gig_lists.iter().find(|l| l.id == p.list).map(|l| l.name.clone()).unwrap_or_default();
        let mut have: Vec<[u8; 16]> = self.gig_lists.iter().find(|l| l.id == p.list).map(|l| l.tracks.iter().map(|t| t.record).collect()).unwrap_or_default();
        // test renders only (CRATE_SHOT_GIG_DIALOG=add in a gig fixture): the board's four sample results, the first already in the list
        let sample = std::env::var("CRATE_SHOT_GIG_DIALOG").is_ok_and(|v| v == "add") && crate::gigs::fixture_variant().is_some();
        if sample {
            have.push([12; 16]);
            if p.queried.is_none() {
                let mk = |n: u8, key: &str, bpm: f64, secs: f64| Row { uid: [n; 16], title: Some(format!("Sample track {n}")), artist: Some(format!("Artist {n}")), key: Some(key.into()), bpm: Some(bpm), length_s: Some(secs), path: Some(format!("C:/Sample/{n}.mp3")), ..Default::default() };
                p.rows = vec![mk(12, "8A", 124.0, 393.0), mk(14, "8A", 122.0, 362.0), mk(15, "10A", 126.0, 439.0), mk(16, "9A", 127.0, 417.0)];
                p.queried = Some(p.text.clone());
            }
        }
        // what the search text finds (read only), asked again only when the text changed
        if p.queried.as_deref() != Some(p.text.as_str()) {
            if let Ok(l) = &self.library {
                let q = ListQuery {
                    sort: SortKey::Title,
                    dir: Dir::Asc,
                    after: None,
                    limit: Some(50),
                    filter: Filter { text: Some(p.text.clone()).filter(|t| !t.trim().is_empty()), ..Default::default() },
                    columns: ColumnSet(vec![Column::Title, Column::Artist, Column::Length, Column::Key, Column::Bpm, Column::Path]),
                };
                p.rows = l.handle.list_page(q).map(|pg| pg.rows).unwrap_or_default();
            }
            p.queried = Some(p.text.clone());
        }
        let mut close = false;
        let mut add: Option<Row> = None;
        egui::Window::new("add-songs").title_bar(false).collapsible(false).resizable(false).order(egui::Order::Foreground).fixed_size([520.0, 0.0]).anchor(if std::env::var("CRATE_SHOT_GIG_DIALOG").is_ok_and(|v| v == "add") { egui::Align2::RIGHT_CENTER } else { egui::Align2::CENTER_CENTER }, if std::env::var("CRATE_SHOT_GIG_DIALOG").is_ok_and(|v| v == "add") { [-360.0, 0.0] } else { [0.0, 0.0] }).frame(dialog_frame()).show(ctx, |ui| {
            ui.add_space(16.0);
            ui.horizontal(|ui| {
                ui.add_space(20.0);
                ui.label(RichText::new("Add songs").size(16.0).color(theme::TEXT));
                ui.label(RichText::new(&list_name).size(12.0).color(theme::GREY));
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    ui.add_space(16.0);
                    let x = ui.add(egui::Button::new(RichText::new("\u{00D7}").size(16.0)).frame(false));
                    x.widget_info(|| egui::WidgetInfo::labeled(egui::WidgetType::Button, true, format!("Add songs to {list_name}")));
                    if x.clicked() {
                        close = true;
                    }
                });
            });
            ui.add_space(10.0);
            egui::Frame::new().inner_margin(egui::Margin::symmetric(20, 0)).show(ui, |ui| {
                ui.set_width(480.0);
                ui.horizontal(|ui| {
                    ui.label(RichText::new("\u{2315}").size(14.0).color(theme::GREY));
                    ui.add(egui::TextEdit::singleline(&mut p.text).hint_text("Search the library").desired_width(ui.available_width()));
                });
                ui.add_space(8.0);
                egui::ScrollArea::vertical().min_scrolled_height(320.0).max_height(320.0).auto_shrink([false, false]).show(ui, |ui| {
                    for r in &p.rows {
                        let (rect, _) = ui.allocate_exact_size(egui::vec2(ui.available_width(), 32.0), egui::Sense::hover());
                        let pt = ui.painter();
                        let title = format!("{} \u{00B7} {}", r.title.clone().unwrap_or_default(), r.artist.clone().unwrap_or_default());
                        let mut job = egui::text::LayoutJob::simple_singleline(title, egui::FontId::proportional(12.5), theme::TEXT);
                        job.wrap.max_width = rect.width() - 250.0;
                        job.wrap.max_rows = 1;
                        job.wrap.break_anywhere = true;
                        job.wrap.overflow_character = Some('\u{2026}');
                        let g = pt.layout_job(job);
                        pt.galley(egui::pos2(rect.left(), rect.center().y - g.size().y / 2.0), g, theme::TEXT);
                        // length, key (green), BPM, then the action at the right edge
                        let col = |x: f32, text: String, colour: Color32| pt.text(egui::pos2(rect.right() - x, rect.center().y), egui::Align2::RIGHT_CENTER, text, egui::FontId::proportional(11.5), colour);
                        col(150.0, r.length_s.map(clock).unwrap_or_default(), theme::GREY);
                        // a song with no key or BPM yet shows a dash in the same place (GAD-026..028: the columns are always drawn)
                        let key = crate::keys::show(r.key.as_deref().unwrap_or(""));
                        if key.is_empty() { col(92.0, "\u{2013}".to_string(), theme::GREY); } else { col(112.0, key, theme::OK_TEXT); }
                        col(80.0, r.bpm.filter(|b| *b > 0.0).map(|b| format!("{b:.0}")).unwrap_or_else(|| "\u{2013}".to_string()), theme::GREY);
                        let action = egui::Rect::from_min_size(egui::pos2(rect.right() - 54.0, rect.center().y - 11.0), egui::vec2(54.0, 22.0));
                        if have.contains(&r.uid) {
                            let pill = egui::Rect::from_min_size(egui::pos2(rect.right() - 74.0, action.center().y - 10.0), egui::vec2(74.0, 20.0));
                            ui.painter().rect_filled(pill, 10.0, theme::OK_FILL);
                            ui.painter().rect_stroke(pill, 10.0, egui::Stroke::new(1.0, theme::OK_LINE), egui::StrokeKind::Inside);
                            ui.painter().text(pill.center(), egui::Align2::CENTER_CENTER, "in this list", egui::FontId::proportional(12.0), theme::OK_TEXT);
                        } else {
                            let plus = egui::Rect::from_center_size(egui::pos2(rect.right() - 12.0, rect.center().y), egui::vec2(24.0, 24.0));
                            let resp = ui.interact(plus, ui.id().with(("pick-add", r.uid)), egui::Sense::click());
                            ui.painter().rect_filled(plus, 6.0, theme::BOARD_RAISE);
                            ui.painter().rect_stroke(plus, 6.0, egui::Stroke::new(1.0, theme::LINE2), egui::StrokeKind::Inside);
                            ui.painter().text(plus.center(), egui::Align2::CENTER_CENTER, "+", egui::FontId::proportional(14.0), theme::TEXT);
                            if resp.clicked() {
                                add = Some(r.clone());
                            }
                        }
                        ui.painter().hline(rect.x_range(), rect.bottom(), egui::Stroke::new(1.0, Color32::from_rgb(0x1C, 0x1F, 0x24)));
                    }
                });
            });
            ui.add_space(10.0);
            ui.painter().hline(ui.max_rect().x_range(), ui.cursor().top(), egui::Stroke::new(1.0, theme::BOARD_LINE));
            ui.add_space(12.0);
            ui.horizontal(|ui| {
                ui.add_space(20.0);
                ui.label(RichText::new("Each + adds the song to the end of the list.").size(12.0).color(theme::GREY));
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    ui.add_space(20.0);
                    let b = egui::Button::new(RichText::new("Done").size(12.0).color(theme::ACCENT_TEXT)).fill(theme::ACCENT_FILL).stroke(egui::Stroke::new(1.0, theme::ACCENT_LINE)).corner_radius(8.0);
                    if ui.add(b).clicked() {
                        close = true;
                    }
                });
            });
            ui.add_space(12.0);
        });
        if let Some(r) = add {
            if let Some(st) = self.gigs.as_mut() {
                let _ = st.add_tracks(p.list, &[track_of(&r)]);
            }
            self.gig_lists = self.gigs.as_ref().and_then(|st| st.lists(p.gig).ok()).unwrap_or_default();
        }
        if close {
            self.load_gigs_pub();
        } else {
            self.add_songs = Some(p);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn row(n: u8, title: &str) -> Row {
        Row { uid: [n; 16], title: Some(title.into()), artist: Some("A".into()), key: Some("8A".into()), bpm: Some(124.0), length_s: Some(300.0), path: Some(format!("C:/m/{title}.mp3")), ..Default::default() }
    }

    #[test]
    fn a_tick_box_ticks_and_unticks_one_song_and_the_ticked_songs_feed_the_add() {
        let mut picked = std::collections::BTreeSet::new();
        toggle(&mut picked, [1; 16]);
        toggle(&mut picked, [2; 16]);
        assert_eq!(picked.len(), 2);
        // unticking one leaves the other
        toggle(&mut picked, [1; 16]);
        assert_eq!(picked.iter().copied().collect::<Vec<_>>(), [[2u8; 16]]);
        // the ticked songs are what "Add to a gig list" adds (a click selection sets the same set)
        let rows = [row(1, "one"), row(2, "two")];
        let refs: Vec<&Row> = rows.iter().filter(|r| picked.contains(&r.uid)).collect();
        assert_eq!(not_yet_in(&[], &refs).iter().map(|t| t.title.as_str()).collect::<Vec<_>>(), ["two"]);
    }

    #[test]
    fn a_library_song_becomes_a_list_track_and_only_what_is_not_in_the_list_is_added() {
        let (a, b, c) = (row(1, "one"), row(2, "two"), row(3, "three"));
        let t = track_of(&a);
        assert_eq!((t.record, t.title.as_str(), t.artist.as_str(), t.key.as_str(), t.bpm, t.secs, t.path.as_str()), ([1; 16], "one", "A", "8A", Some(124.0), Some(300.0), "C:/m/one.mp3"));
        // two is already in the list; one appears twice in the picked rows: it is added once
        let added = not_yet_in(&[[2; 16]], &[&a, &b, &c, &a]);
        assert_eq!(added.iter().map(|x| x.title.as_str()).collect::<Vec<_>>(), ["one", "three"]);
        assert!(not_yet_in(&[[1; 16], [2; 16], [3; 16]], &[&a, &b, &c]).is_empty());
    }

    #[test]
    fn songs_added_through_the_store_keep_their_order_and_leave_the_library_alone() {
        let d = std::env::temp_dir().join(format!("crate-addsongs-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&d);
        std::fs::create_dir_all(&d).unwrap();
        let mut st = gigs::Store::open(&d).unwrap();
        let sl = gigs::Slot { name: "A".into(), hours: None, colour: 1, start: None, end: None };
        let g = st.create("g", None, "", None, &[sl]).unwrap();
        let l = st.add_list(g, 0, "list").unwrap();
        let (a, b) = (row(1, "one"), row(2, "two"));
        st.add_tracks(l, &not_yet_in(&[], &[&a])).unwrap();
        st.add_tracks(l, &not_yet_in(&[[1; 16]], &[&a, &b])).unwrap();
        let got = st.lists(g).unwrap();
        assert_eq!(got[0].tracks.iter().map(|t| t.title.as_str()).collect::<Vec<_>>(), ["one", "two"], "each song once, at the end, in the order added");
        let _ = std::fs::remove_dir_all(&d);
    }
}
