use tray_icon::menu::{Menu, MenuEvent, MenuId, MenuItem, PredefinedMenuItem};
use tray_icon::{Icon, TrayIcon, TrayIconBuilder, TrayIconEvent};

pub enum TrayAction {
    OpenWindow,
    OpenIncomingFolder,
    Quit,
}

pub struct TrayController {
    _tray: TrayIcon,
    open_id: MenuId,
    folder_id: MenuId,
    quit_id: MenuId,
}

impl TrayController {
    pub fn create() -> Result<Self, String> {
        let menu = Menu::new();
        let open_item = MenuItem::new("Open Combine Link", true, None);
        let folder_item = MenuItem::new("Open Incoming Folder", true, None);
        let quit_item = MenuItem::new("Quit Combine Link", true, None);

        let open_id = open_item.id().clone();
        let folder_id = folder_item.id().clone();
        let quit_id = quit_item.id().clone();

        menu.append(&open_item).map_err(|e| e.to_string())?;
        menu.append(&folder_item).map_err(|e| e.to_string())?;
        menu.append(&PredefinedMenuItem::separator())
            .map_err(|e| e.to_string())?;
        menu.append(&quit_item).map_err(|e| e.to_string())?;

        let icon = build_link_icon()?;
        let tray = TrayIconBuilder::new()
            .with_menu(Box::new(menu))
            .with_tooltip("Combine Link — LAN Library & Live Sync")
            .with_icon(icon)
            .build()
            .map_err(|e| e.to_string())?;

        Ok(Self {
            _tray: tray,
            open_id,
            folder_id,
            quit_id,
        })
    }

    pub fn poll_actions(&self) -> Vec<TrayAction> {
        let mut actions = Vec::new();
        while let Ok(ev) = TrayIconEvent::receiver().try_recv() {
            if matches!(
                ev,
                TrayIconEvent::Click { .. } | TrayIconEvent::DoubleClick { .. }
            ) {
                actions.push(TrayAction::OpenWindow);
            }
        }
        while let Ok(ev) = MenuEvent::receiver().try_recv() {
            if ev.id == self.open_id {
                actions.push(TrayAction::OpenWindow);
            } else if ev.id == self.folder_id {
                actions.push(TrayAction::OpenIncomingFolder);
            } else if ev.id == self.quit_id {
                actions.push(TrayAction::Quit);
            }
        }
        actions
    }
}

/// Generates a crisp 32x32 RGBA Combine Link badge icon in memory.
fn build_link_icon() -> Result<Icon, String> {
    let size = 32usize;
    let mut rgba = vec![0u8; size * size * 4];
    for y in 0..size {
        for x in 0..size {
            let idx = (y * size + x) * 4;
            let dx = x as f32 - 15.5;
            let dy = y as f32 - 15.5;
            let dist = (dx * dx + dy * dy).sqrt();
            if dist <= 14.5 {
                // Dark studio slate circle with cyan link ring
                let (r, g, b, a) = if dist >= 10.5 && dist <= 13.0 {
                    (46, 196, 182, 255)
                } else if (dx + 3.5).hypot(dy) <= 4.0 || (dx - 3.5).hypot(dy) <= 4.0 {
                    if (dx + 3.5).hypot(dy) >= 2.0 && (dx - 3.5).hypot(dy) >= 2.0 {
                        (56, 189, 248, 255)
                    } else {
                        (18, 21, 27, 255)
                    }
                } else {
                    (18, 21, 27, 255)
                };
                rgba[idx] = r;
                rgba[idx + 1] = g;
                rgba[idx + 2] = b;
                rgba[idx + 3] = a;
            }
        }
    }
    Icon::from_rgba(rgba, size as u32, size as u32).map_err(|e| e.to_string())
}
