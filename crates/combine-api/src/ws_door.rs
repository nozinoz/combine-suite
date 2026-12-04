//! Local WebSocket control surface boundary types (v3).

/// Scopes for local WebSocket clients (guest/request/curate).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum GuestScope {
    /// Read-only now-playing / queue view.
    Guest,
    /// Can submit track requests.
    Request,
    /// Can reorder or curate the shared request queue.
    Curate,
}

/// A track request submitted over the local WebSocket door.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct GuestRequest {
    pub request_id: u64,
    pub scope: GuestScope,
    pub fingerprint_hi: u64,
    pub fingerprint_lo: u64,
}

/// Status of the local WebSocket door.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct WebSocketDoorState {
    pub listening: bool,
    pub port: u16,
    pub connected_clients: u16,
}
