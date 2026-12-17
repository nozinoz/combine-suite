//! Headless `combine_engine::service::EngineServiceState` + `TcpDoorServer` bridge for DECKS v2.1.0.

use std::sync::{Arc, Mutex};

use combine_api::console::{ConsoleDeckState, Scope};
use combine_engine::service::{DoorAction, EngineServiceState, TcpDoorServer};

/// Bridges `combine_engine::service` state and cross-platform TCP JSON-RPC door commands
/// into the live DECKS UI/audio command loop without blocking the audio thread.
pub struct EngineServiceBridge {
    local_state: Arc<Mutex<EngineServiceState>>,
    tcp_server: Option<TcpDoorServer>,
    last_bpm: f32,
}

impl EngineServiceBridge {
    pub fn new(master_bpm: f32) -> Self {
        let local_state = Arc::new(Mutex::new(EngineServiceState::new(master_bpm)));
        let tcp_server = std::env::var("COMBINE_DOOR_TCP_ADDR")
            .ok()
            .filter(|v| !v.trim().is_empty())
            .and_then(|addr| TcpDoorServer::spawn(&addr, EngineServiceState::new(master_bpm), Scope::Control).ok());
        Self {
            local_state,
            tcp_server,
            last_bpm: master_bpm,
        }
    }

    /// Explicitly start a loopback/local `TcpDoorServer` (used by headless/integration setups & tests).
    pub fn start_tcp(&mut self, bind_addr: &str, max_scope: Scope) -> std::io::Result<std::net::SocketAddr> {
        let seed = self
            .local_state
            .lock()
            .map(|s| EngineServiceState::new(s.master_bpm))
            .unwrap_or_else(|_| EngineServiceState::new(self.last_bpm));
        let srv = TcpDoorServer::spawn(bind_addr, seed, max_scope)?;
        let addr = srv.local_addr();
        self.tcp_server = Some(srv);
        Ok(addr)
    }

    pub fn tcp_addr(&self) -> Option<std::net::SocketAddr> {
        self.tcp_server.as_ref().map(|s| s.local_addr())
    }

    fn shared_state(&self) -> &Arc<Mutex<EngineServiceState>> {
        self.tcp_server
            .as_ref()
            .map(|s| s.state())
            .unwrap_or(&self.local_state)
    }

    /// Non-blocking snapshot sync from DECKS `Engine` state into `EngineServiceState`.
    pub fn sync_from_decks(
        &mut self,
        master_bpm: f32,
        active_decks: u8,
        gig_mode: bool,
        overloaded: bool,
        deck_playing: [bool; 8],
        deck_faders: [f32; 8],
    ) {
        self.last_bpm = master_bpm;
        if let Ok(mut st) = self.shared_state().try_lock() {
            st.master_bpm = master_bpm;
            st.active_decks = active_decks.clamp(4, 8);
            st.gig_mode = gig_mode;
            st.overloaded = overloaded;
            for i in 0..8 {
                let mut ds: ConsoleDeckState = st.decks[i];
                ds.playing = deck_playing[i];
                st.decks[i] = ds;
                st.deck_faders[i] = deck_faders[i];
            }
            st.epoch = st.epoch.wrapping_add(1).max(1);
        }
    }

    /// Drain queued `DoorAction` commands from connected TCP clients without blocking UI.
    pub fn poll_actions(&mut self) -> Vec<DoorAction> {
        if let Ok(mut st) = self.shared_state().try_lock() {
            if st.applied_actions.is_empty() {
                Vec::new()
            } else {
                std::mem::take(&mut st.applied_actions)
            }
        } else {
            Vec::new()
        }
    }
}
