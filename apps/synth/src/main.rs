//! Combine:Forage (`synth.exe`) — clean-room Maschine 3 style beat-making & FX workstation.

#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

mod ui;

fn main() -> eframe::Result<()> {
    ui::run_cli_app()
}
