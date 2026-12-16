use tray_icon::menu::{CheckMenuItem, Menu, MenuEvent, MenuId, MenuItem, PredefinedMenuItem};
use tray_icon::{Icon, MouseButton, MouseButtonState, TrayIcon, TrayIconBuilder, TrayIconEvent};

pub enum TrayAction {
    ToggleWindow,
    ToggleAutoAcceptTrusted,
    OpenIncomingFolder,
    Quit,
}

pub struct TrayController {
    tray: TrayIcon,
    toggle_id: MenuId,
    auto_accept_item: CheckMenuItem,
    auto_accept_id: MenuId,
    folder_id: MenuId,
    quit_id: MenuId,
    last_tooltip: String,
    last_auto_accept: bool,
}

impl TrayController {
    pub fn create(initial_auto_accept: bool) -> Result<Self, String> {
        let menu = Menu::new();
        let toggle_item = MenuItem::new("Open / Hide Combine Link", true, None);
        let auto_accept_item = CheckMenuItem::new(
            "Auto-Accept Trusted Devices",
            true,
            initial_auto_accept,
            None,
        );
        let folder_item = MenuItem::new("Open Incoming Folder", true, None);
        let quit_item = MenuItem::new("Quit Combine Link", true, None);

        let toggle_id = toggle_item.id().clone();
        let auto_accept_id = auto_accept_item.id().clone();
        let folder_id = folder_item.id().clone();
        let quit_id = quit_item.id().clone();

        menu.append(&toggle_item).map_err(|e| e.to_string())?;
        menu.append(&auto_accept_item).map_err(|e| e.to_string())?;
        menu.append(&folder_item).map_err(|e| e.to_string())?;
        menu.append(&PredefinedMenuItem::separator())
            .map_err(|e| e.to_string())?;
        menu.append(&quit_item).map_err(|e| e.to_string())?;

        let initial_tooltip = format_rich_tray_tooltip(0, 0, None, "Bridge: Standby");
        let icon = build_link_icon()?;
        let tray = TrayIconBuilder::new()
            .with_menu(Box::new(menu))
            .with_tooltip(&initial_tooltip)
            .with_icon(icon)
            .build()
            .map_err(|e| e.to_string())?;

        Ok(Self {
            tray,
            toggle_id,
            auto_accept_item,
            auto_accept_id,
            folder_id,
            quit_id,
            last_tooltip: initial_tooltip,
            last_auto_accept: initial_auto_accept,
        })
    }

    pub fn sync_state(
        &mut self,
        online_peers: usize,
        pending_prompts: usize,
        active_transfer: Option<&str>,
        auto_accept_trusted: bool,
    ) {
        self.sync_state_with_bridge(
            online_peers,
            pending_prompts,
            active_transfer,
            auto_accept_trusted,
            "Bridge: Standby",
        );
    }

    pub fn sync_state_with_bridge(
        &mut self,
        online_peers: usize,
        pending_prompts: usize,
        active_transfer: Option<&str>,
        auto_accept_trusted: bool,
        bridge_state: &str,
    ) {
        if auto_accept_trusted != self.last_auto_accept {
            self.auto_accept_item.set_checked(auto_accept_trusted);
            self.last_auto_accept = auto_accept_trusted;
        }

        let tooltip =
            format_rich_tray_tooltip(online_peers, pending_prompts, active_transfer, bridge_state);

        if tooltip != self.last_tooltip {
            let _ = self.tray.set_tooltip(Some(&tooltip));
            self.last_tooltip = tooltip;
        }
    }

    pub fn poll_actions(&self) -> Vec<TrayAction> {
        let mut actions = Vec::new();
        while let Ok(ev) = TrayIconEvent::receiver().try_recv() {
            if let TrayIconEvent::Click {
                button: MouseButton::Left,
                button_state: MouseButtonState::Up,
                ..
            } = ev
            {
                actions.push(TrayAction::ToggleWindow);
            }
        }
        while let Ok(ev) = MenuEvent::receiver().try_recv() {
            if ev.id == self.toggle_id {
                actions.push(TrayAction::ToggleWindow);
            } else if ev.id == self.auto_accept_id {
                actions.push(TrayAction::ToggleAutoAcceptTrusted);
            } else if ev.id == self.folder_id {
                actions.push(TrayAction::OpenIncomingFolder);
            } else if ev.id == self.quit_id {
                actions.push(TrayAction::Quit);
            }
        }
        actions
    }
}

/// Formats the Windows tray tooltip, bounded safely under Windows' 128-char `NOTIFYICONDATAW` limit.
pub fn format_tray_tooltip(
    online_peers: usize,
    pending_prompts: usize,
    active_transfer: Option<&str>,
) -> String {
    let raw = if pending_prompts > 0 {
        format!("Combine Link — {pending_prompts} incoming transfer waiting")
    } else if let Some(active) = active_transfer {
        format!("Combine Link — {active}")
    } else if online_peers == 1 {
        "Combine Link — Online (1 LAN peer)".to_string()
    } else {
        format!("Combine Link — Online ({online_peers} LAN peers)")
    };
    const MAX_LEN: usize = 120;
    if raw.chars().count() <= MAX_LEN {
        raw
    } else {
        let mut out: String = raw.chars().take(MAX_LEN - 3).collect();
        out.push_str("...");
        out
    }
}

/// Formats a rich multi-field Windows tray tooltip (`Online peers | Pending prompts | Bridge state`),
/// bounded safely under Windows' 128-char `NOTIFYICONDATAW` limit.
pub fn format_rich_tray_tooltip(
    online_peers: usize,
    pending_prompts: usize,
    active_transfer: Option<&str>,
    bridge_state: &str,
) -> String {
    let peers_part = if online_peers == 1 {
        "1 peer".to_string()
    } else {
        format!("{online_peers} peers")
    };
    let pending_part = if let Some(active) = active_transfer {
        active.to_string()
    } else if pending_prompts == 1 {
        "1 pending".to_string()
    } else {
        format!("{pending_prompts} pending")
    };
    let bridge_part = if bridge_state.trim().is_empty() {
        "Bridge: Standby"
    } else {
        bridge_state.trim()
    };
    let raw = format!("Combine Link | {peers_part} | {pending_part} | {bridge_part}");
    const MAX_LEN: usize = 120;
    if raw.chars().count() <= MAX_LEN {
        raw
    } else {
        let mut out: String = raw.chars().take(MAX_LEN - 3).collect();
        out.push_str("...");
        out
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
                let (r, g, b, a) = if (10.5..=13.0).contains(&dist) {
                    (46, 196, 182, 255)
                } else if ((dx + 3.5).hypot(dy) <= 4.0 || (dx - 3.5).hypot(dy) <= 4.0)
                    && (dx + 3.5).hypot(dy) >= 2.0
                    && (dx - 3.5).hypot(dy) >= 2.0
                {
                    (56, 189, 248, 255)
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

#[cfg(test)]
mod tests {
    use super::{format_rich_tray_tooltip, format_tray_tooltip};

    #[test]
    fn tooltip_formats_peer_count_pending_and_active_transfer_with_truncation() {
        assert_eq!(
            format_tray_tooltip(0, 0, None),
            "Combine Link — Online (0 LAN peers)"
        );
        assert_eq!(
            format_tray_tooltip(1, 0, None),
            "Combine Link — Online (1 LAN peer)"
        );
        assert_eq!(
            format_tray_tooltip(3, 0, None),
            "Combine Link — Online (3 LAN peers)"
        );
        assert_eq!(
            format_tray_tooltip(2, 1, Some("Receiving 1 / 4")),
            "Combine Link — 1 incoming transfer waiting"
        );
        let long_name = "x".repeat(200);
        let tip = format_tray_tooltip(1, 0, Some(&long_name));
        assert!(tip.chars().count() <= 120);
        assert!(tip.ends_with("..."));
    }

    #[test]
    fn rich_tooltip_includes_peers_pending_and_bridge_state() {
        assert_eq!(
            format_rich_tray_tooltip(2, 1, None, "Bridge: Assist+Engine"),
            "Combine Link | 2 peers | 1 pending | Bridge: Assist+Engine"
        );
        assert_eq!(
            format_rich_tray_tooltip(1, 0, Some("Receiving 2 / 5"), "Bridge: Ready"),
            "Combine Link | 1 peer | Receiving 2 / 5 | Bridge: Ready"
        );
        let long_bridge = "B".repeat(200);
        let tip = format_rich_tray_tooltip(0, 0, None, &long_bridge);
        assert!(tip.chars().count() <= 120);
        assert!(tip.ends_with("..."));
    }
}
