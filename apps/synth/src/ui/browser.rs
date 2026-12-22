//! Left Browser Panel (`BRW-001..BRW-009`): `324 px` fixed column on `#181818`
//! with Maschine 3 (`3.4.1`) `Library | Files` tabs + compact `CrateCube` toggle,
//! `48 px` category icon row, `47 px` Product Banner + visual Bank Cards drawer,
//! borderless `TYPES` tags, `#141414` search frame, `24 px` rows (`#383838` select),
//! smooth multi-band `BRWS_SHADOW_ResultListBottom` fade, and mode-aware footer.

use crate::ui::widgets::{paint_icon, IconKind};
use combine_synth::model::{
    BrowserCategory, BrowserItem, BrowserState, BrowserTab, CrateTrackEntry, SAMPLE_TYPE_TAGS,
};
use combine_synth::sample_bank::is_supported_audio_path;
use combine_synth::theme::*;
use eframe::egui::{self, Color32, FontId, Pos2, Rect, Sense, Stroke, StrokeKind, Vec2};
use std::path::PathBuf;

const LIST_ROW_H: f32 = 24.0;
const ROW_SELECTED_BG: Color32 = Color32::from_rgb(0x38, 0x38, 0x38);
const ROW_HOVER_BG: Color32 = Color32::from_rgb(0x22, 0x22, 0x22);
const TEXT_UNSELECTED: Color32 = Color32::from_rgb(0x9B, 0x9B, 0x9B);
const TEXT_SELECTED: Color32 = Color32::from_rgb(0xF5, 0xF5, 0xF5);
const SEARCH_BG: Color32 = Color32::from_rgb(0x14, 0x14, 0x14);

pub enum BrowserAction {
    None,
    LoadItem(BrowserItem),
    AssignSampleToSound { path: PathBuf, name: String },
    LoadFolderToKit(PathBuf),
    PrehearItem,
    PrehearFile(PathBuf),
    StopPrehear,
    AddLibraryFolder,
    RescanLibrary,
    AssignCrateTrack(CrateTrackEntry),
}

fn draw_bottom_shadow_fade(painter: &egui::Painter, list_rect: Rect, shadow_h: f32) {
    const BANDS: usize = 16;
    let h = shadow_h.min(list_rect.height());
    if h <= 1.0 {
        return;
    }
    let band_h = h / BANDS as f32;
    let start_y = list_rect.bottom() - h;
    for i in 0..BANDS {
        let t = (i + 1) as f32 / BANDS as f32;
        let alpha = (t * t * 195.0).round().clamp(0.0, 255.0) as u8;
        let y0 = start_y + i as f32 * band_h;
        let y1 = if i + 1 == BANDS { list_rect.bottom() } else { y0 + band_h + 0.5 };
        painter.rect_filled(
            Rect::from_min_max(Pos2::new(list_rect.left(), y0), Pos2::new(list_rect.right(), y1)),
            0.0,
            Color32::from_rgba_unmultiplied(18, 18, 18, alpha),
        );
    }
}

pub fn render_browser_panel(
    ui: &mut egui::Ui,
    browser: &mut BrowserState,
    rect: Rect,
) -> BrowserAction {
    let painter = ui.painter_at(rect);
    painter.rect_filled(rect, 0.0, SURFACE_00);

    // 1. Top Tabs (`Library | Files` + compact `CrateCube` toggle, 32 px) - BRW-002
    let tab_rect = Rect::from_min_size(rect.min, Vec2::new(rect.width(), BROWSER_TAB_HEIGHT));
    painter.rect_filled(tab_rect, 0.0, SURFACE_00);

    let lib_r = Rect::from_min_size(
        Pos2::new(tab_rect.left() + 12.0, tab_rect.top() + 4.0),
        Vec2::new(56.0, 24.0),
    );
    let files_r = Rect::from_min_size(
        Pos2::new(lib_r.right() + 8.0, tab_rect.top() + 4.0),
        Vec2::new(42.0, 24.0),
    );
    let crate_r = Rect::from_center_size(
        Pos2::new(tab_rect.right() - 20.0, tab_rect.center().y),
        Vec2::new(26.0, 24.0),
    );

    let lib_resp = ui.interact(lib_r, ui.make_persistent_id("brw_tab_lib"), Sense::click());
    let files_resp = ui.interact(files_r, ui.make_persistent_id("brw_tab_files"), Sense::click());
    let crate_resp = ui
        .interact(crate_r, ui.make_persistent_id("brw_tab_crate"), Sense::click())
        .on_hover_text("Combine Crate (Read-Only)");
    if lib_resp.clicked() {
        browser.tab = BrowserTab::Library;
    }
    if files_resp.clicked() {
        browser.tab = BrowserTab::Files;
        browser.refresh_files_list();
    }
    if crate_resp.clicked() {
        browser.tab = BrowserTab::Crate;
        if !browser.crate_loaded_once {
            browser.refresh_crate_readonly();
        }
    }

    for (tab_kind, r, lbl) in [
        (BrowserTab::Library, lib_r, "Library"),
        (BrowserTab::Files, files_r, "Files"),
    ] {
        let active = browser.tab == tab_kind;
        painter.text(
            r.center(),
            egui::Align2::CENTER_CENTER,
            lbl,
            FontId::proportional(14.0),
            if active { TEXT_SELECTED } else { CONTENT_LOW },
        );
        if active {
            painter.rect_filled(
                Rect::from_min_max(
                    Pos2::new(r.left() + 4.0, tab_rect.bottom() - 2.0),
                    Pos2::new(r.right() - 4.0, tab_rect.bottom()),
                ),
                0.0,
                TEXT_SELECTED,
            );
        }
    }

    let crate_active = browser.tab == BrowserTab::Crate;
    paint_icon(
        &painter,
        crate_r.center(),
        14.0,
        IconKind::CrateCube,
        if crate_active {
            TEXT_SELECTED
        } else if crate_resp.hovered() {
            CONTENT_MED
        } else {
            CONTENT_LOW
        },
    );
    if crate_active {
        painter.rect_filled(
            Rect::from_min_max(
                Pos2::new(crate_r.left() + 3.0, tab_rect.bottom() - 2.0),
                Pos2::new(crate_r.right() - 3.0, tab_rect.bottom()),
            ),
            0.0,
            TEXT_SELECTED,
        );
    }

    painter.hline(
        rect.x_range(),
        tab_rect.bottom(),
        Stroke::new(1.0, BLACK),
    );

    let body_rect = Rect::from_min_max(
        Pos2::new(rect.left(), tab_rect.bottom() + 1.0),
        rect.max,
    );

    match browser.tab {
        BrowserTab::Library => render_library_tab(ui, browser, body_rect),
        BrowserTab::Files => render_files_tab(ui, browser, body_rect),
        BrowserTab::Crate => render_crate_tab(ui, browser, body_rect),
    }
}

fn render_bank_cards_drawer(
    ui: &mut egui::Ui,
    painter: &egui::Painter,
    browser: &mut BrowserState,
    rect: Rect,
    action: &mut BrowserAction,
) {
    painter.rect_filled(rect, 0.0, SURFACE_00_ALT);
    painter.hline(rect.x_range(), rect.bottom(), Stroke::new(1.0, BORDER_SUB));

    let cards_rect = Rect::from_min_size(
        Pos2::new(rect.left() + 8.0, rect.top() + 6.0),
        Vec2::new(rect.width() - 16.0, 56.0),
    );
    let banks = [
        ("Maschine\nLibrary", PALETTE_1[1], "ALL"),
        ("Drum\nSynths", PALETTE_1[3], "DRUMS"),
        ("808 / 909\nKits", PALETTE_1[9], "808"),
        ("Forage\nCrate", PALETTE_1[6], "CRATE"),
    ];
    let card_w = ((cards_rect.width() - 18.0) / 4.0).max(58.0);
    for (i, (title, accent, key)) in banks.into_iter().enumerate() {
        let cr = Rect::from_min_size(
            Pos2::new(cards_rect.left() + i as f32 * (card_w + 6.0), cards_rect.top()),
            Vec2::new(card_w, 54.0),
        );
        let resp = ui.interact(cr, ui.make_persistent_id(("brw_bank_card", i)), Sense::click());
        let active = match key {
            "808" => browser.search_query == "808",
            "DRUMS" => browser.category == BrowserCategory::Sounds,
            "CRATE" => browser.tab == BrowserTab::Crate,
            _ => browser.search_query.is_empty() && browser.active_type_tag.is_none(),
        };
        painter.rect_filled(
            cr,
            2.0,
            if active {
                SURFACE_02
            } else if resp.hovered() {
                SURFACE_01
            } else {
                SURFACE_05
            },
        );
        painter.rect_stroke(
            cr,
            2.0,
            Stroke::new(1.0, if active { accent } else { BORDER_SUB }),
            StrokeKind::Inside,
        );
        painter.rect_filled(
            Rect::from_min_size(cr.min, Vec2::new(cr.width(), 3.0)),
            0.0,
            accent,
        );
        painter.text(
            Pos2::new(cr.center().x, cr.center().y + 2.0),
            egui::Align2::CENTER_CENTER,
            title,
            FontId::proportional(10.0),
            if active { TEXT_SELECTED } else { CONTENT_MED },
        );
        if resp.clicked() {
            match key {
                "ALL" => {
                    browser.category = BrowserCategory::Groups;
                    browser.search_query.clear();
                    browser.active_type_tag = None;
                }
                "DRUMS" => {
                    browser.category = BrowserCategory::Sounds;
                    browser.search_query.clear();
                }
                "808" => {
                    browser.category = BrowserCategory::Groups;
                    browser.search_query = if browser.search_query == "808" {
                        String::new()
                    } else {
                        "808".into()
                    };
                }
                "CRATE" => {
                    browser.tab = BrowserTab::Crate;
                    if !browser.crate_loaded_once {
                        browser.refresh_crate_readonly();
                    }
                }
                _ => {}
            }
        }
    }

    // Compact library folder management row at bottom of drawer
    let ctrl_y = rect.bottom() - 26.0;
    let add_r = Rect::from_min_size(Pos2::new(rect.left() + 10.0, ctrl_y), Vec2::new(66.0, 20.0));
    let add_resp = ui.interact(add_r, ui.make_persistent_id("brw_add_folder"), Sense::click());
    painter.rect_filled(add_r, 2.0, if add_resp.hovered() { SURFACE_03 } else { SURFACE_02 });
    painter.text(add_r.center(), egui::Align2::CENTER_CENTER, "+ Folder", FontId::proportional(10.5), TEXT_SELECTED);
    if add_resp.clicked() {
        *action = BrowserAction::AddLibraryFolder;
    }

    let rescan_r = Rect::from_min_size(Pos2::new(add_r.right() + 6.0, ctrl_y), Vec2::new(58.0, 20.0));
    let rescan_resp = ui.interact(rescan_r, ui.make_persistent_id("brw_rescan"), Sense::click());
    painter.rect_filled(rescan_r, 2.0, if rescan_resp.hovered() { SURFACE_03 } else { SURFACE_02 });
    painter.text(rescan_r.center(), egui::Align2::CENTER_CENTER, "Rescan", FontId::proportional(10.5), TEXT_SELECTED);
    if rescan_resp.clicked() {
        *action = BrowserAction::RescanLibrary;
    }

    let cnt_txt = if browser.library_scanning {
        "Scanning...".to_string()
    } else {
        format!("{} files", browser.indexed_sample_count)
    };
    painter.text(
        Pos2::new(rect.right() - 12.0, ctrl_y + 10.0),
        egui::Align2::RIGHT_CENTER,
        cnt_txt,
        FontId::proportional(10.0),
        CONTENT_LOW,
    );
}

fn render_library_tab(
    ui: &mut egui::Ui,
    browser: &mut BrowserState,
    rect: Rect,
) -> BrowserAction {
    let mut action = BrowserAction::None;
    let painter = ui.painter_at(rect);

    // 2. Category Icon Row (48 px) - BRW-003
    let cat_rect = Rect::from_min_size(rect.min, Vec2::new(rect.width(), 48.0));
    let cats = [
        (BrowserCategory::Projects, IconKind::CatProjects),
        (BrowserCategory::Groups, IconKind::CatGroups),
        (BrowserCategory::Sounds, IconKind::CatSounds),
        (BrowserCategory::Instruments, IconKind::CatInstruments),
        (BrowserCategory::Fx, IconKind::CatFx),
        (BrowserCategory::Loops, IconKind::CatLoops),
        (BrowserCategory::Samples, IconKind::CatSamples),
    ];
    for (i, (cat, kind)) in cats.into_iter().enumerate() {
        let r = Rect::from_center_size(
            Pos2::new(cat_rect.left() + 23.0 + i as f32 * 33.0, cat_rect.center().y),
            Vec2::splat(28.0),
        );
        let resp = ui.interact(r, ui.make_persistent_id(("brw_cat", i)), Sense::click());
        let active = browser.category == cat;
        let col = if active {
            TEXT_SELECTED
        } else if resp.hovered() {
            CONTENT_MED
        } else {
            CONTENT_SUB
        };
        paint_icon(&painter, r.center(), 15.0, kind, col);
        if resp.clicked() {
            browser.category = cat;
            browser.selected_item_idx = None;
        }
    }
    // Right-aligned UserIcon with 24px separation / divider
    let usr_sep_x = cat_rect.right() - 44.0;
    painter.vline(
        usr_sep_x,
        (cat_rect.top() + 13.0)..=(cat_rect.bottom() - 13.0),
        Stroke::new(1.0, BORDER_SUB),
    );
    let usr_r = Rect::from_center_size(
        Pos2::new(cat_rect.right() - 22.0, cat_rect.center().y),
        Vec2::splat(28.0),
    );
    let usr_resp = ui.interact(usr_r, ui.make_persistent_id("brw_user_mode"), Sense::click());
    paint_icon(
        &painter,
        usr_r.center(),
        15.0,
        IconKind::UserIcon,
        if browser.user_mode {
            TEXT_SELECTED
        } else if usr_resp.hovered() {
            CONTENT_MED
        } else {
            CONTENT_SUB
        },
    );
    if usr_resp.clicked() {
        browser.user_mode = !browser.user_mode;
    }

    // 3. Product Banner (`All Groups v` + Eye button, 47 px) - BRW-004
    let prod_rect = Rect::from_min_size(
        Pos2::new(rect.left(), cat_rect.bottom()),
        Vec2::new(rect.width(), 47.0),
    );
    painter.hline(rect.x_range(), prod_rect.top(), Stroke::new(1.0, BORDER_SUB));
    let prod_resp = ui.interact(
        Rect::from_min_max(prod_rect.min, Pos2::new(prod_rect.right() - 36.0, prod_rect.bottom())),
        ui.make_persistent_id("brw_prod_hdr"),
        Sense::click(),
    );
    let eye_r = Rect::from_center_size(
        Pos2::new(prod_rect.right() - 20.0, prod_rect.center().y),
        Vec2::splat(26.0),
    );
    let eye_resp = ui
        .interact(eye_r, ui.make_persistent_id("brw_prod_eye"), Sense::click())
        .on_hover_text("Toggle Bank Cards Drawer");

    let label = browser.category.all_label();
    let label_galley = painter.layout_no_wrap(
        label.to_string(),
        FontId::proportional(18.0),
        TEXT_SELECTED,
    );
    let label_pos = Pos2::new(prod_rect.left() + 14.0, prod_rect.center().y - label_galley.size().y * 0.5);
    let chev_x = label_pos.x + label_galley.size().x + 10.0;
    painter.galley(label_pos, label_galley, TEXT_SELECTED);
    paint_icon(
        &painter,
        Pos2::new(chev_x, prod_rect.center().y + 1.0),
        9.0,
        if browser.product_drawer_open { IconKind::ChevronUp } else { IconKind::ChevronDown },
        if prod_resp.hovered() { TEXT_SELECTED } else { CONTENT_LOW },
    );

    paint_icon(
        &painter,
        eye_r.center(),
        15.0,
        IconKind::Eye,
        if browser.product_drawer_open {
            TEXT_SELECTED
        } else if eye_resp.hovered() {
            CONTENT_MED
        } else {
            CONTENT_LOW
        },
    );
    if prod_resp.clicked() || eye_resp.clicked() {
        browser.product_drawer_open = !browser.product_drawer_open;
    }

    let mut cur_y = prod_rect.bottom();

    if browser.product_drawer_open {
        let drawer = Rect::from_min_size(Pos2::new(rect.left(), cur_y), Vec2::new(rect.width(), 96.0));
        render_bank_cards_drawer(ui, &painter, browser, drawer, &mut action);
        cur_y = drawer.bottom() + 2.0;
    } else if matches!(
        browser.category,
        BrowserCategory::Samples | BrowserCategory::Loops | BrowserCategory::Sounds
    ) {
        let drawer = Rect::from_min_size(Pos2::new(rect.left(), cur_y), Vec2::new(rect.width(), 28.0));
        painter.rect_filled(drawer, 0.0, SURFACE_00_ALT);
        let add_r = Rect::from_min_size(Pos2::new(drawer.left() + 12.0, drawer.top() + 4.0), Vec2::new(66.0, 20.0));
        let add_resp = ui.interact(add_r, ui.make_persistent_id("brw_add_folder"), Sense::click());
        painter.rect_filled(add_r, 2.0, if add_resp.hovered() { SURFACE_03 } else { SURFACE_02 });
        painter.text(add_r.center(), egui::Align2::CENTER_CENTER, "+ Folder", FontId::proportional(10.5), TEXT_SELECTED);
        if add_resp.clicked() {
            action = BrowserAction::AddLibraryFolder;
        }

        let rescan_r = Rect::from_min_size(Pos2::new(add_r.right() + 6.0, drawer.top() + 4.0), Vec2::new(58.0, 20.0));
        let rescan_resp = ui.interact(rescan_r, ui.make_persistent_id("brw_rescan"), Sense::click());
        painter.rect_filled(rescan_r, 2.0, if rescan_resp.hovered() { SURFACE_03 } else { SURFACE_02 });
        painter.text(rescan_r.center(), egui::Align2::CENTER_CENTER, "Rescan", FontId::proportional(10.5), TEXT_SELECTED);
        if rescan_resp.clicked() {
            action = BrowserAction::RescanLibrary;
        }

        let cnt_txt = if browser.library_scanning {
            "Scanning...".to_string()
        } else {
            format!("{} files", browser.indexed_sample_count)
        };
        painter.text(
            Pos2::new(drawer.right() - 12.0, drawer.center().y),
            egui::Align2::RIGHT_CENTER,
            cnt_txt,
            FontId::proportional(10.0),
            CONTENT_LOW,
        );
        cur_y = drawer.bottom() + 1.0;
    }

    // 4. TYPES collapsible filter tag block (clean borderless words) - BRW-005
    let types_hdr = Rect::from_min_size(Pos2::new(rect.left(), cur_y), Vec2::new(rect.width(), 24.0));
    let t_resp = ui.interact(types_hdr, ui.make_persistent_id("brw_types_hdr"), Sense::click());
    paint_icon(
        &painter,
        Pos2::new(types_hdr.left() + 18.0, types_hdr.center().y),
        8.0,
        if browser.types_expanded { IconKind::ChevronDown } else { IconKind::ChevronRight },
        CONTENT_LOW,
    );
    painter.text(
        Pos2::new(types_hdr.left() + 28.0, types_hdr.center().y),
        egui::Align2::LEFT_CENTER,
        "TYPES",
        FontId::proportional(10.0),
        CONTENT_LOW,
    );
    if t_resp.clicked() {
        browser.types_expanded = !browser.types_expanded;
    }
    cur_y = types_hdr.bottom();

    if browser.types_expanded {
        let is_sample_cat = matches!(
            browser.category,
            BrowserCategory::Samples | BrowserCategory::Loops | BrowserCategory::Sounds
        );
        let tags: &[&'static str] = if is_sample_cat {
            &SAMPLE_TYPE_TAGS
        } else {
            &["Kits", "Loops", "MIDI Ext.", "Multi FX"]
        };
        let block_h = if is_sample_cat { 50.0 } else { 28.0 };
        let chips_rect = Rect::from_min_size(Pos2::new(rect.left(), cur_y), Vec2::new(rect.width(), block_h));
        let mut cx = chips_rect.left() + 14.0;
        let mut cy = chips_rect.top() + 3.0;
        for tag in tags {
            let tw = tag.len() as f32 * 6.4 + 10.0;
            if cx + tw > chips_rect.right() - 12.0 {
                cx = chips_rect.left() + 14.0;
                cy += 22.0;
            }
            let cr = Rect::from_min_size(Pos2::new(cx, cy), Vec2::new(tw, 20.0));
            let resp = ui.interact(cr, ui.make_persistent_id(("brw_tag", *tag)), Sense::click());
            let active = browser.active_type_tag == Some(*tag);
            let txt_col = if active {
                TEXT_SELECTED
            } else if resp.hovered() {
                Color32::from_rgb(0xDC, 0xDC, 0xDC)
            } else {
                TEXT_UNSELECTED
            };
            painter.text(
                cr.center(),
                egui::Align2::CENTER_CENTER,
                *tag,
                FontId::proportional(11.0),
                txt_col,
            );
            if active {
                painter.hline(
                    (cr.left() + 4.0)..=(cr.right() - 4.0),
                    cr.bottom() - 1.5,
                    Stroke::new(1.5, KNOB_ORANGE),
                );
            }
            if resp.clicked() {
                browser.active_type_tag = if active { None } else { Some(*tag) };
            }
            cx += tw + 8.0;
        }
        cur_y = chips_rect.bottom() + 4.0;
    }

    // 5. Recessed #141414 Search input frame (24 px) + x + ★ favorites filter - BRW-006
    let search_row = Rect::from_min_size(Pos2::new(rect.left(), cur_y), Vec2::new(rect.width(), 30.0));
    let input_rect = Rect::from_min_size(
        Pos2::new(search_row.left() + 12.0, search_row.top() + 3.0),
        Vec2::new(search_row.width() - 56.0, 24.0),
    );
    painter.rect_filled(input_rect, 2.0, SEARCH_BG);
    painter.rect_stroke(input_rect, 2.0, Stroke::new(1.0, BORDER_SUB), StrokeKind::Inside);
    painter.hline(
        input_rect.left()..=input_rect.right(),
        input_rect.bottom(),
        Stroke::new(1.0, BORDER_LOW),
    );

    paint_icon(
        &painter,
        Pos2::new(input_rect.left() + 10.0, input_rect.center().y),
        11.0,
        IconKind::Search,
        CONTENT_LOW,
    );
    let edit_rect = Rect::from_min_max(
        Pos2::new(input_rect.left() + 22.0, input_rect.top() + 2.0),
        Pos2::new(input_rect.right() - 18.0, input_rect.bottom() - 2.0),
    );
    let mut edit_ui = ui.new_child(egui::UiBuilder::new().max_rect(edit_rect));
    edit_ui.add(
        egui::TextEdit::singleline(&mut browser.search_query)
            .frame(egui::Frame::NONE)
            .text_color(TEXT_SELECTED)
            .hint_text(egui::RichText::new("Search...").color(CONTENT_SUB))
            .desired_width(edit_rect.width()),
    );
    // Clear 'x' button
    let clr_r = Rect::from_center_size(
        Pos2::new(input_rect.right() - 9.0, input_rect.center().y),
        Vec2::splat(16.0),
    );
    let clr_resp = ui.interact(clr_r, ui.make_persistent_id("brw_clear"), Sense::click());
    painter.text(
        clr_r.center(),
        egui::Align2::CENTER_CENTER,
        "x",
        FontId::proportional(11.0),
        if browser.search_query.is_empty() { CONTENT_SUB } else { CONTENT_MED },
    );
    if clr_resp.clicked() {
        browser.search_query.clear();
    }

    // Favorite star outside search input
    let star_r = Rect::from_center_size(
        Pos2::new(search_row.right() - 20.0, search_row.center().y),
        Vec2::splat(22.0),
    );
    let star_resp = ui.interact(star_r, ui.make_persistent_id("brw_fav"), Sense::click());
    paint_icon(
        &painter,
        star_r.center(),
        13.0,
        IconKind::Star(browser.favorites_only),
        if browser.favorites_only { TEXT_SELECTED } else { CONTENT_LOW },
    );
    if star_resp.clicked() {
        browser.favorites_only = !browser.favorites_only;
    }

    cur_y = search_row.bottom() + 4.0;

    // 6. Browser Footer (28 px) - BRW-009
    let footer_rect = Rect::from_min_size(
        Pos2::new(rect.left(), rect.bottom() - BROWSER_FOOTER_HEIGHT),
        Vec2::new(rect.width(), BROWSER_FOOTER_HEIGHT),
    );
    painter.rect_filled(footer_rect, 0.0, SURFACE_00);
    painter.hline(rect.x_range(), footer_rect.top(), Stroke::new(1.0, BORDER_SUB));

    let mut fx = footer_rect.left() + 10.0;
    let fcy = footer_rect.center().y;
    // Loop / Preload toggle
    let loop_r = Rect::from_center_size(Pos2::new(fx + 6.0, fcy), Vec2::splat(18.0));
    let loop_resp = ui
        .interact(loop_r, ui.make_persistent_id("brw_preload"), Sense::click())
        .on_hover_text("Prehear on Selection");
    if loop_resp.clicked() {
        browser.prehear_enabled = !browser.prehear_enabled;
        if !browser.prehear_enabled {
            action = BrowserAction::StopPrehear;
        }
    }
    paint_icon(
        &painter,
        loop_r.center(),
        12.0,
        IconKind::Loop,
        if browser.prehear_enabled { CONTENT_MED } else { CONTENT_SUB },
    );
    fx += 22.0;

    // Speaker
    let spk_r = Rect::from_center_size(Pos2::new(fx + 6.0, fcy), Vec2::splat(18.0));
    if ui.interact(spk_r, ui.make_persistent_id("brw_prehear"), Sense::click()).clicked() {
        browser.prehear_enabled = !browser.prehear_enabled;
        if !browser.prehear_enabled {
            action = BrowserAction::StopPrehear;
        }
    }
    paint_icon(
        &painter,
        spk_r.center(),
        12.0,
        IconKind::Speaker(!browser.prehear_enabled),
        if browser.prehear_enabled { TEXT_SELECTED } else { CONTENT_SUB },
    );
    fx += 20.0;

    // Rectangular NI prehear grip slider (SLIDER_BRWS_Grip)
    let vol_r = Rect::from_center_size(Pos2::new(fx + 22.0, fcy), Vec2::new(42.0, 14.0));
    let vol_resp = ui
        .interact(vol_r, ui.make_persistent_id("brw_vol"), Sense::click_and_drag())
        .on_hover_text(format!("Prehear Volume: {:.0}%", browser.prehear_volume * 100.0));
    if vol_resp.dragged() {
        let n = ((ui.input(|i| i.pointer.hover_pos()).map(|p| p.x).unwrap_or(vol_r.right())
            - vol_r.left())
            / vol_r.width())
        .clamp(0.0, 1.0);
        browser.prehear_volume = n;
    }
    if vol_resp.double_clicked() {
        browser.prehear_volume = 0.78;
    }
    painter.hline(vol_r.x_range(), fcy, Stroke::new(2.0, SURFACE_03));
    painter.hline(
        vol_r.left()..=(vol_r.left() + vol_r.width() * browser.prehear_volume),
        fcy,
        Stroke::new(2.0, CONTENT_MED),
    );
    let grip_x = (vol_r.left() + vol_r.width() * browser.prehear_volume).clamp(vol_r.left() + 2.0, vol_r.right() - 2.0);
    let grip_r = Rect::from_center_size(Pos2::new(grip_x, fcy), Vec2::new(4.0, 10.0));
    painter.rect_filled(grip_r, 0.5, FADER_THUMB_BODY);
    painter.rect_stroke(grip_r, 0.5, Stroke::new(0.8, BLACK), StrokeKind::Outside);
    fx += 50.0;

    // + Routing / + Patterns
    let rt_r = Rect::from_min_size(Pos2::new(fx, footer_rect.top() + 4.0), Vec2::new(56.0, 20.0));
    if ui.interact(rt_r, ui.make_persistent_id("brw_routing"), Sense::click()).clicked() {
        browser.routing_on_load = !browser.routing_on_load;
    }
    painter.text(
        rt_r.center(),
        egui::Align2::CENTER_CENTER,
        "+ Routing",
        FontId::proportional(10.5),
        if browser.routing_on_load { TEXT_SELECTED } else { CONTENT_LOW },
    );
    fx += 58.0;

    let pt_r = Rect::from_min_size(Pos2::new(fx, footer_rect.top() + 4.0), Vec2::new(60.0, 20.0));
    if ui.interact(pt_r, ui.make_persistent_id("brw_patterns"), Sense::click()).clicked() {
        browser.load_patterns = !browser.load_patterns;
    }
    painter.text(
        pt_r.center(),
        egui::Align2::CENTER_CENTER,
        "+ Patterns",
        FontId::proportional(10.5),
        if browser.load_patterns { TEXT_SELECTED } else { CONTENT_LOW },
    );

    // Info (i) & Edit on right
    let info_r = Rect::from_center_size(Pos2::new(footer_rect.right() - 44.0, fcy), Vec2::splat(20.0));
    if ui.interact(info_r, ui.make_persistent_id("brw_info"), Sense::click()).clicked() {
        browser.show_info = !browser.show_info;
    }
    paint_icon(
        &painter,
        info_r.center(),
        12.0,
        IconKind::InfoI,
        if browser.show_info { TEXT_SELECTED } else { CONTENT_MED },
    );
    let edit_r = Rect::from_min_size(Pos2::new(footer_rect.right() - 32.0, footer_rect.top() + 4.0), Vec2::new(26.0, 20.0));
    let edit_resp = ui.interact(edit_r, ui.make_persistent_id("brw_edit_lbl"), Sense::click());
    painter.text(
        edit_r.center(),
        egui::Align2::CENTER_CENTER,
        "Edit",
        FontId::proportional(10.5),
        if edit_resp.hovered() { TEXT_SELECTED } else { CONTENT_MED },
    );
    if edit_resp.clicked() {
        browser.show_info = !browser.show_info;
    }

    // 7. Optional quick actions / info bar + Result List - BRW-007
    let sel_item = browser.selected_item_idx.and_then(|i| browser.items.get(i)).cloned();
    let sel_sample = sel_item
        .as_ref()
        .and_then(|it| it.sample_path.clone().map(|p| (it.name.clone(), p)));

    let mut list_bottom = footer_rect.top();
    if let Some((ref s_name, ref s_path)) = sel_sample {
        let act_bar = Rect::from_min_size(
            Pos2::new(rect.left(), list_bottom - 26.0),
            Vec2::new(rect.width(), 26.0),
        );
        painter.rect_filled(act_bar, 0.0, SURFACE_01);
        painter.hline(rect.x_range(), act_bar.top(), Stroke::new(1.0, BORDER_SUB));

        let assign_r = Rect::from_min_size(Pos2::new(act_bar.left() + 10.0, act_bar.top() + 3.0), Vec2::new(112.0, 20.0));
        let a_resp = ui.interact(assign_r, ui.make_persistent_id("brw_lib_assign"), Sense::click());
        painter.rect_filled(assign_r, 2.0, if a_resp.hovered() { SURFACE_03 } else { SURFACE_02 });
        painter.text(assign_r.center(), egui::Align2::CENTER_CENTER, "Assign to Sound", FontId::proportional(10.5), TEXT_SELECTED);
        if a_resp.clicked() {
            action = BrowserAction::AssignSampleToSound {
                path: s_path.clone(),
                name: s_name.clone(),
            };
        }

        if let Some(parent_dir) = s_path.parent() {
            let kit_r = Rect::from_min_size(Pos2::new(assign_r.right() + 6.0, act_bar.top() + 3.0), Vec2::new(132.0, 20.0));
            let k_resp = ui.interact(kit_r, ui.make_persistent_id("brw_lib_kit"), Sense::click());
            painter.rect_filled(kit_r, 2.0, if k_resp.hovered() { SURFACE_03 } else { SURFACE_02 });
            painter.text(kit_r.center(), egui::Align2::CENTER_CENTER, "Load Folder to Kit", FontId::proportional(10.5), TEXT_SELECTED);
            if k_resp.clicked() {
                action = BrowserAction::LoadFolderToKit(parent_dir.to_path_buf());
            }
        }
        list_bottom = act_bar.top();
    } else if browser.show_info {
        if let Some(ref it) = sel_item {
            let info_bar = Rect::from_min_size(
                Pos2::new(rect.left(), list_bottom - 26.0),
                Vec2::new(rect.width(), 26.0),
            );
            painter.rect_filled(info_bar, 0.0, SURFACE_05);
            painter.hline(rect.x_range(), info_bar.top(), Stroke::new(1.0, BORDER_SUB));
            painter.text(
                Pos2::new(info_bar.left() + 12.0, info_bar.center().y),
                egui::Align2::LEFT_CENTER,
                format!("{}  •  {}  •  {:.0} BPM", it.name, it.type_tag, it.kit_bpm),
                FontId::proportional(10.5),
                CONTENT_MED,
            );
            list_bottom = info_bar.top();
        }
    }

    let list_rect = Rect::from_min_max(
        Pos2::new(rect.left(), cur_y),
        Pos2::new(rect.right(), list_bottom),
    );
    let filtered = browser.filtered_indices();
    let mut toggle_fav_idx: Option<usize> = None;

    let mut list_ui = ui.new_child(egui::UiBuilder::new().max_rect(list_rect));
    egui::ScrollArea::vertical()
        .id_salt("brw_result_scroll")
        .auto_shrink([false, false])
        .show(&mut list_ui, |ui| {
            ui.spacing_mut().item_spacing.y = 0.0;
            for idx in filtered {
                let item = browser.items[idx].clone();
                let is_sel = browser.selected_item_idx == Some(idx);
                let (row_rect, resp) = ui.allocate_exact_size(
                    Vec2::new(list_rect.width() - 8.0, LIST_ROW_H),
                    Sense::click(),
                );
                if is_sel {
                    ui.painter().rect_filled(row_rect, 0.0, ROW_SELECTED_BG);
                } else if resp.hovered() {
                    ui.painter().rect_filled(row_rect, 0.0, ROW_HOVER_BG);
                }

                let star_r = Rect::from_center_size(
                    Pos2::new(row_rect.right() - 14.0, row_rect.center().y),
                    Vec2::splat(16.0),
                );
                let star_resp = ui.interact(star_r, ui.make_persistent_id(("brw_row_fav", idx)), Sense::click());
                if star_resp.clicked() {
                    toggle_fav_idx = Some(idx);
                }

                let text_clip = Rect::from_min_max(
                    row_rect.min,
                    Pos2::new(star_r.left() - 4.0, row_rect.bottom()),
                );
                ui.painter_at(text_clip).text(
                    Pos2::new(row_rect.left() + 14.0, row_rect.center().y),
                    egui::Align2::LEFT_CENTER,
                    &item.name,
                    FontId::proportional(11.5),
                    if is_sel { TEXT_SELECTED } else { TEXT_UNSELECTED },
                );

                if item.favorite || resp.hovered() || star_resp.hovered() {
                    paint_icon(
                        ui.painter(),
                        star_r.center(),
                        10.0,
                        IconKind::Star(item.favorite),
                        if item.favorite { KNOB_ORANGE } else { CONTENT_SUB },
                    );
                }

                if resp.clicked() {
                    browser.selected_item_idx = Some(idx);
                    if browser.prehear_enabled {
                        if let Some(p) = &item.sample_path {
                            action = BrowserAction::PrehearFile(p.clone());
                        } else {
                            action = BrowserAction::PrehearItem;
                        }
                    }
                }
                if resp.double_clicked() {
                    browser.selected_item_idx = Some(idx);
                    if let Some(p) = &item.sample_path {
                        action = BrowserAction::AssignSampleToSound {
                            path: p.clone(),
                            name: item.name.clone(),
                        };
                    } else {
                        action = BrowserAction::LoadItem(item.clone());
                    }
                }
                resp.context_menu(|ui| {
                    if let Some(p) = &item.sample_path {
                        if ui.button("Assign to Active Sound").clicked() {
                            action = BrowserAction::AssignSampleToSound {
                                path: p.clone(),
                                name: item.name.clone(),
                            };
                            ui.close();
                        }
                        if let Some(parent) = p.parent() {
                            if ui.button("Load Folder to Kit (1..16)").clicked() {
                                action = BrowserAction::LoadFolderToKit(parent.to_path_buf());
                                ui.close();
                            }
                        }
                    } else if ui.button("Load Preset").clicked() {
                        action = BrowserAction::LoadItem(item.clone());
                        ui.close();
                    }
                    if ui.button(if item.favorite { "Remove Favorite" } else { "Add Favorite (★)" }).clicked() {
                        toggle_fav_idx = Some(idx);
                        ui.close();
                    }
                });
            }
        });
    if let Some(fav_idx) = toggle_fav_idx {
        browser.toggle_item_favorite(fav_idx);
    }

    draw_bottom_shadow_fade(&painter, list_rect, 22.0);
    action
}

fn quick_locations() -> Vec<(String, PathBuf)> {
    let mut locs = vec![("C:".to_string(), PathBuf::from("C:\\"))];
    let home = std::env::var_os("USERPROFILE")
        .or_else(|| std::env::var_os("HOME"))
        .map(PathBuf::from);
    if let Some(ref h) = home {
        let desktop = h.join("Desktop");
        if desktop.is_dir() {
            locs.push(("Desktop".to_string(), desktop));
        }
        let user_lbl = std::env::var("USERNAME")
            .ok()
            .filter(|s| !s.is_empty())
            .or_else(|| h.file_name().map(|n| n.to_string_lossy().to_string()))
            .unwrap_or_else(|| "User".to_string());
        locs.push((user_lbl, h.clone()));

        let ni_lib = h
            .join("Documents")
            .join("Native Instruments")
            .join("Maschine 2")
            .join("Library");
        if ni_lib.is_dir() {
            locs.push(("Maschine 2 Library".to_string(), ni_lib));
        }
    }
    if locs.len() < 4 {
        let ws = std::env::current_dir().unwrap_or_else(|_| PathBuf::from("C:\\"));
        locs.push(("Workspace".to_string(), ws));
    }
    locs
}

fn render_files_tab(ui: &mut egui::Ui, browser: &mut BrowserState, rect: Rect) -> BrowserAction {
    let mut action = BrowserAction::None;
    let painter = ui.painter_at(rect);

    // Quick-locations strip (`C:  Desktop  <user>  Maschine 2 Library`)
    let bar1 = Rect::from_min_size(rect.min, Vec2::new(rect.width(), 26.0));
    let mut sx = bar1.left() + 10.0;
    for (label, path) in quick_locations() {
        let w = (label.len() as f32 * 6.2 + 10.0).min(bar1.right() - sx - 6.0);
        if w < 18.0 {
            break;
        }
        let r = Rect::from_min_size(Pos2::new(sx, bar1.top() + 3.0), Vec2::new(w, 20.0));
        let resp = ui.interact(r, ui.make_persistent_id(("files_sc", &label)), Sense::click());
        if resp.clicked() {
            browser.navigate_to(path);
        }
        painter.text(
            r.center(),
            egui::Align2::CENTER_CENTER,
            label,
            FontId::proportional(11.0),
            if resp.hovered() { TEXT_SELECTED } else { TEXT_UNSELECTED },
        );
        sx += w + 4.0;
    }

    // Breadcrumb bar on #212121 (SURFACE_05): `^  Workspace > C: > ...` - BRW-008
    let crumb_bar = Rect::from_min_size(Pos2::new(rect.left(), bar1.bottom() + 2.0), Vec2::new(rect.width(), 26.0));
    painter.rect_filled(crumb_bar, 0.0, SURFACE_05);
    painter.hline(crumb_bar.x_range(), crumb_bar.top(), Stroke::new(1.0, BLACK));
    painter.hline(crumb_bar.x_range(), crumb_bar.bottom(), Stroke::new(1.0, BORDER_SUB));

    let up_r = Rect::from_center_size(Pos2::new(crumb_bar.left() + 16.0, crumb_bar.center().y), Vec2::splat(20.0));
    let up_resp = ui.interact(up_r, ui.make_persistent_id("files_up"), Sense::click());
    if up_resp.clicked() {
        if let Some(parent) = browser.files_dir.parent() {
            browser.navigate_to(parent.to_path_buf());
        }
    }
    paint_icon(
        &painter,
        up_r.center(),
        10.0,
        IconKind::ChevronUp,
        if up_resp.hovered() { TEXT_SELECTED } else { CONTENT_MED },
    );

    let path_str = browser.files_dir.to_string_lossy().to_string();
    let short_crumbs: Vec<&str> = path_str.split(['\\', '/']).filter(|s| !s.is_empty()).collect();
    let tail_text = if short_crumbs.len() > 3 {
        format!(
            "Workspace  ›  {}  ›  ...  ›  {}",
            short_crumbs[0],
            short_crumbs[short_crumbs.len() - 1]
        )
    } else if short_crumbs.is_empty() {
        "Workspace".to_string()
    } else {
        format!("Workspace  ›  {}", short_crumbs.join("  ›  "))
    };
    let crumb_clip = Rect::from_min_max(
        Pos2::new(crumb_bar.left() + 30.0, crumb_bar.top()),
        Pos2::new(crumb_bar.right() - 8.0, crumb_bar.bottom()),
    );
    ui.painter_at(crumb_clip).text(
        Pos2::new(crumb_bar.left() + 30.0, crumb_bar.center().y),
        egui::Align2::LEFT_CENTER,
        tail_text,
        FontId::proportional(11.0),
        TEXT_SELECTED,
    );

    // Files tab footer: collapsed cleanly to `(i)` info on bottom-left (matches Screenshot 2)
    let footer_rect = Rect::from_min_size(
        Pos2::new(rect.left(), rect.bottom() - BROWSER_FOOTER_HEIGHT),
        Vec2::new(rect.width(), BROWSER_FOOTER_HEIGHT),
    );
    painter.rect_filled(footer_rect, 0.0, SURFACE_00);
    painter.hline(rect.x_range(), footer_rect.top(), Stroke::new(1.0, BORDER_SUB));

    let info_r = Rect::from_center_size(Pos2::new(footer_rect.left() + 14.0, footer_rect.center().y), Vec2::splat(20.0));
    let info_resp = ui
        .interact(info_r, ui.make_persistent_id("files_info"), Sense::click())
        .on_hover_text("Toggle File Actions / Info");
    if info_resp.clicked() {
        browser.show_info = !browser.show_info;
    }
    paint_icon(
        &painter,
        info_r.center(),
        12.0,
        IconKind::InfoI,
        if browser.show_info { TEXT_SELECTED } else { CONTENT_MED },
    );

    // Optional action bar only when user clicks (i) info toggle
    let list_bottom = if browser.show_info {
        let act_bar = Rect::from_min_size(
            Pos2::new(rect.left(), footer_rect.top() - 26.0),
            Vec2::new(rect.width(), 26.0),
        );
        painter.rect_filled(act_bar, 0.0, SURFACE_01);
        painter.hline(rect.x_range(), act_bar.top(), Stroke::new(1.0, BORDER_SUB));

        let kit_btn_r = Rect::from_min_size(Pos2::new(act_bar.left() + 8.0, act_bar.top() + 3.0), Vec2::new(104.0, 20.0));
        let kit_resp = ui.interact(kit_btn_r, ui.make_persistent_id("files_load_kit"), Sense::click());
        painter.rect_filled(kit_btn_r, 2.0, if kit_resp.hovered() { SURFACE_03 } else { SURFACE_02 });
        painter.text(kit_btn_r.center(), egui::Align2::CENTER_CENTER, "Folder -> Kit 1..16", FontId::proportional(10.0), TEXT_SELECTED);
        if kit_resp.clicked() {
            action = BrowserAction::LoadFolderToKit(browser.files_dir.clone());
        }

        let add_lib_r = Rect::from_min_size(Pos2::new(act_bar.right() - 82.0, act_bar.top() + 3.0), Vec2::new(74.0, 20.0));
        let add_lib_resp = ui.interact(add_lib_r, ui.make_persistent_id("files_add_lib"), Sense::click());
        painter.rect_filled(add_lib_r, 2.0, if add_lib_resp.hovered() { SURFACE_03 } else { SURFACE_02 });
        painter.text(add_lib_r.center(), egui::Align2::CENTER_CENTER, "+ To Library", FontId::proportional(10.0), TEXT_SELECTED);
        if add_lib_resp.clicked() {
            browser.add_user_folder(browser.files_dir.clone());
        }

        if let Some(sel_entry) = browser.selected_file_idx.and_then(|i| browser.files_entries.get(i)).cloned() {
            if !sel_entry.is_dir && is_supported_audio_path(&sel_entry.path) {
                let as_r = Rect::from_min_size(Pos2::new(kit_btn_r.right() + 6.0, act_bar.top() + 3.0), Vec2::new(104.0, 20.0));
                let as_resp = ui.interact(as_r, ui.make_persistent_id("files_assign_snd"), Sense::click());
                painter.rect_filled(as_r, 2.0, if as_resp.hovered() { SURFACE_03 } else { SURFACE_02 });
                painter.text(as_r.center(), egui::Align2::CENTER_CENTER, "Assign to Sound", FontId::proportional(10.0), TEXT_SELECTED);
                if as_resp.clicked() {
                    action = BrowserAction::AssignSampleToSound {
                        path: sel_entry.path,
                        name: sel_entry.name,
                    };
                }
            }
        }
        act_bar.top()
    } else {
        footer_rect.top()
    };

    // Directory tree list (24 px rows)
    let list_rect = Rect::from_min_max(
        Pos2::new(rect.left(), crumb_bar.bottom() + 2.0),
        Pos2::new(rect.right(), list_bottom),
    );
    let mut list_ui = ui.new_child(egui::UiBuilder::new().max_rect(list_rect));
    let entries = browser.files_entries.clone();
    egui::ScrollArea::vertical()
        .id_salt("brw_files_scroll")
        .auto_shrink([false, false])
        .show(&mut list_ui, |ui| {
            ui.spacing_mut().item_spacing.y = 0.0;
            for (i, entry) in entries.into_iter().enumerate() {
                let is_sel = browser.selected_file_idx == Some(i);
                let (row_rect, resp) = ui.allocate_exact_size(
                    Vec2::new(list_rect.width() - 8.0, LIST_ROW_H),
                    Sense::click(),
                );
                if is_sel {
                    ui.painter().rect_filled(row_rect, 0.0, ROW_SELECTED_BG);
                } else if resp.hovered() {
                    ui.painter().rect_filled(row_rect, 0.0, ROW_HOVER_BG);
                }
                let is_audio = !entry.is_dir && is_supported_audio_path(&entry.path);
                paint_icon(
                    ui.painter(),
                    Pos2::new(row_rect.left() + 18.0, row_rect.center().y),
                    11.0,
                    if entry.is_dir { IconKind::Folder } else { IconKind::AudioFile },
                    if entry.is_dir || is_audio {
                        if is_sel { TEXT_SELECTED } else { CONTENT_MED }
                    } else {
                        CONTENT_SUB
                    },
                );
                ui.painter().text(
                    Pos2::new(row_rect.left() + 32.0, row_rect.center().y),
                    egui::Align2::LEFT_CENTER,
                    &entry.name,
                    FontId::proportional(11.5),
                    if is_sel { TEXT_SELECTED } else { TEXT_UNSELECTED },
                );
                if resp.clicked() {
                    browser.selected_file_idx = Some(i);
                    if is_audio && browser.prehear_enabled {
                        action = BrowserAction::PrehearFile(entry.path.clone());
                    }
                }
                if resp.double_clicked() {
                    if entry.is_dir {
                        browser.navigate_to(entry.path);
                        break;
                    } else if is_audio {
                        action = BrowserAction::AssignSampleToSound {
                            path: entry.path.clone(),
                            name: entry.name.clone(),
                        };
                    }
                }
                resp.context_menu(|ui| {
                    if entry.is_dir {
                        if ui.button("Load Folder to Kit (1..16)").clicked() {
                            action = BrowserAction::LoadFolderToKit(entry.path.clone());
                            ui.close();
                        }
                        if ui.button("Add Folder to Library").clicked() {
                            browser.add_user_folder(entry.path.clone());
                            ui.close();
                        }
                    } else if is_audio {
                        if ui.button("Assign to Active Sound").clicked() {
                            action = BrowserAction::AssignSampleToSound {
                                path: entry.path.clone(),
                                name: entry.name.clone(),
                            };
                            ui.close();
                        }
                    }
                });
            }
        });

    draw_bottom_shadow_fade(&painter, list_rect, 20.0);
    action
}

fn render_crate_tab(ui: &mut egui::Ui, browser: &mut BrowserState, rect: Rect) -> BrowserAction {
    let mut action = BrowserAction::None;
    let painter = ui.painter_at(rect);

    // Header + Refresh
    let hdr = Rect::from_min_size(rect.min, Vec2::new(rect.width(), 30.0));
    painter.rect_filled(hdr, 0.0, SURFACE_05);
    let status_txt = if browser.crate_tracks.is_empty() && browser.crate_loaded_once {
        "Crate DB unavailable".to_string()
    } else {
        browser
            .crate_status
            .clone()
            .unwrap_or_else(|| "Read-only Crate Library".into())
    };
    let ref_r = Rect::from_min_size(Pos2::new(hdr.right() - 62.0, hdr.top() + 5.0), Vec2::new(52.0, 20.0));
    let hdr_text_clip = Rect::from_min_max(hdr.min, Pos2::new(ref_r.left() - 6.0, hdr.bottom()));
    ui.painter_at(hdr_text_clip).text(
        Pos2::new(hdr.left() + 12.0, hdr.center().y),
        egui::Align2::LEFT_CENTER,
        status_txt,
        FontId::proportional(11.0),
        CONTENT_MED,
    );
    let ref_resp = ui.interact(ref_r, ui.make_persistent_id("brw_crate_refresh"), Sense::click());
    painter.rect_filled(ref_r, 2.0, if ref_resp.hovered() { SURFACE_03 } else { SURFACE_02 });
    painter.text(
        ref_r.center(),
        egui::Align2::CENTER_CENTER,
        "Refresh",
        FontId::proportional(10.5),
        TEXT_SELECTED,
    );
    if ref_resp.clicked() {
        browser.refresh_crate_readonly();
    }

    // Recessed #141414 Search bar
    let search_row = Rect::from_min_size(Pos2::new(rect.left(), hdr.bottom() + 4.0), Vec2::new(rect.width(), 28.0));
    let input_r = Rect::from_min_size(
        Pos2::new(search_row.left() + 12.0, search_row.top() + 2.0),
        Vec2::new(search_row.width() - 24.0, 24.0),
    );
    painter.rect_filled(input_r, 2.0, SEARCH_BG);
    painter.rect_stroke(input_r, 2.0, Stroke::new(1.0, BORDER_SUB), StrokeKind::Inside);
    paint_icon(&painter, Pos2::new(input_r.left() + 10.0, input_r.center().y), 11.0, IconKind::Search, CONTENT_LOW);
    let edit_r = Rect::from_min_max(Pos2::new(input_r.left() + 22.0, input_r.top() + 2.0), Pos2::new(input_r.right() - 6.0, input_r.bottom() - 2.0));
    let mut edit_ui = ui.new_child(egui::UiBuilder::new().max_rect(edit_r));
    let edit_resp = edit_ui.add(
        egui::TextEdit::singleline(&mut browser.crate_query)
            .frame(egui::Frame::NONE)
            .text_color(TEXT_SELECTED)
            .hint_text(egui::RichText::new("Search Crate (read-only)...").color(CONTENT_SUB))
            .desired_width(edit_r.width()),
    );
    if edit_resp.changed() {
        browser.refresh_crate_readonly();
    }

    // Footer (`Assign to Sound`)
    let footer_rect = Rect::from_min_size(
        Pos2::new(rect.left(), rect.bottom() - BROWSER_FOOTER_HEIGHT),
        Vec2::new(rect.width(), BROWSER_FOOTER_HEIGHT),
    );
    painter.rect_filled(footer_rect, 0.0, SURFACE_00);
    painter.hline(rect.x_range(), footer_rect.top(), Stroke::new(1.0, BORDER_SUB));
    if let Some(sel) = browser.selected_crate_idx.and_then(|i| browser.crate_tracks.get(i).cloned()) {
        let assign_r = Rect::from_min_size(Pos2::new(footer_rect.left() + 12.0, footer_rect.top() + 4.0), Vec2::new(124.0, 20.0));
        let a_resp = ui.interact(assign_r, ui.make_persistent_id("brw_crate_assign"), Sense::click());
        painter.rect_filled(assign_r, 2.0, if a_resp.hovered() { SURFACE_03 } else { SURFACE_02 });
        painter.text(
            assign_r.center(),
            egui::Align2::CENTER_CENTER,
            "Assign to Sound",
            FontId::proportional(10.5),
            TEXT_SELECTED,
        );
        if a_resp.clicked() {
            action = BrowserAction::AssignCrateTrack(sel);
        }
    }

    // Track List
    let list_rect = Rect::from_min_max(
        Pos2::new(rect.left(), search_row.bottom() + 4.0),
        Pos2::new(rect.right(), footer_rect.top()),
    );
    let tracks = browser.crate_tracks.clone();
    let mut list_ui = ui.new_child(egui::UiBuilder::new().max_rect(list_rect));
    if tracks.is_empty() {
        let msg = browser
            .crate_status
            .as_deref()
            .unwrap_or("Click Refresh to browse Crate library read-only.");
        list_ui.allocate_ui_with_layout(
            list_rect.size(),
            egui::Layout::top_down(egui::Align::LEFT),
            |ui| {
                ui.add_space(12.0);
                ui.horizontal(|ui| {
                    ui.add_space(12.0);
                    ui.set_max_width(list_rect.width() - 24.0);
                    ui.add(
                        egui::Label::new(egui::RichText::new(msg).size(11.0).color(CONTENT_LOW))
                            .wrap(),
                    );
                });
            },
        );
    } else {
        egui::ScrollArea::vertical()
            .id_salt("brw_crate_scroll")
            .auto_shrink([false, false])
            .show(&mut list_ui, |ui| {
                ui.spacing_mut().item_spacing.y = 0.0;
                for (i, tr) in tracks.into_iter().enumerate() {
                    let is_sel = browser.selected_crate_idx == Some(i);
                    let (row_r, resp) = ui.allocate_exact_size(
                        Vec2::new(list_rect.width() - 8.0, LIST_ROW_H),
                        Sense::click(),
                    );
                    if is_sel {
                        ui.painter().rect_filled(row_r, 0.0, ROW_SELECTED_BG);
                    } else if resp.hovered() {
                        ui.painter().rect_filled(row_r, 0.0, ROW_HOVER_BG);
                    }
                    let title_lbl = if tr.artist.is_empty() {
                        if tr.title.is_empty() { tr.file_name.clone() } else { tr.title.clone() }
                    } else {
                        format!("{} — {}", tr.artist, tr.title)
                    };
                    ui.painter().text(
                        Pos2::new(row_r.left() + 12.0, row_r.center().y),
                        egui::Align2::LEFT_CENTER,
                        title_lbl,
                        FontId::proportional(11.0),
                        if is_sel { TEXT_SELECTED } else { TEXT_UNSELECTED },
                    );
                    if let Some(bpm) = tr.bpm {
                        ui.painter().text(
                            Pos2::new(row_r.right() - 8.0, row_r.center().y),
                            egui::Align2::RIGHT_CENTER,
                            format!("{bpm:.0}"),
                            FontId::proportional(10.0),
                            CONTENT_SUB,
                        );
                    }
                    if resp.clicked() {
                        browser.selected_crate_idx = Some(i);
                        if browser.prehear_enabled {
                            action = BrowserAction::PrehearItem;
                        }
                    }
                    if resp.double_clicked() {
                        browser.selected_crate_idx = Some(i);
                        action = BrowserAction::AssignCrateTrack(tr);
                    }
                }
            });
    }

    draw_bottom_shadow_fade(&painter, list_rect, 20.0);
    action
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn browser_tabs_and_bank_drawer_render_headless_without_panic() {
        let ctx = egui::Context::default();
        for tab in [BrowserTab::Library, BrowserTab::Files, BrowserTab::Crate] {
            for drawer in [false, true] {
                let mut browser = BrowserState::default();
                browser.crate_db_path = std::env::temp_dir().join("nonexistent-brw-test.db");
                browser.tab = tab;
                browser.product_drawer_open = drawer;
                let mut raw = egui::RawInput::default();
                raw.screen_rect = Some(Rect::from_min_size(Pos2::ZERO, Vec2::new(BROWSER_WIDTH, 700.0)));
                let mut out = ctx.run_ui(raw, |ui| {
                    let act = render_browser_panel(
                        ui,
                        &mut browser,
                        Rect::from_min_size(Pos2::ZERO, Vec2::new(BROWSER_WIDTH, 700.0)),
                    );
                    assert!(matches!(act, BrowserAction::None));
                });
                out.textures_delta.clear();
            }
        }
    }
}
