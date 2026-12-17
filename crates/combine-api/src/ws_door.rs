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

impl GuestScope {
    /// Returns the canonical lowercase wire label for this scope.
    #[inline]
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Guest => "guest",
            Self::Request => "request",
            Self::Curate => "curate",
        }
    }

    /// Parses a scope string case-insensitively (`"guest"`, `"request"`, `"curate"`).
    pub fn parse(raw: &str) -> Option<Self> {
        match raw.trim().to_ascii_lowercase().as_str() {
            "guest" | "read" | "readonly" => Some(Self::Guest),
            "request" | "req" => Some(Self::Request),
            "curate" | "admin" | "moderator" => Some(Self::Curate),
            _ => None,
        }
    }

    /// Whether this scope can read now-playing and play history.
    #[inline]
    pub const fn can_view_now_playing(self) -> bool {
        true
    }

    /// Whether this scope can enqueue new guest track requests.
    #[inline]
    pub const fn can_request(self) -> bool {
        matches!(self, Self::Request | Self::Curate)
    }

    /// Whether this scope can reorder or moderate the shared request queue.
    #[inline]
    pub const fn can_curate(self) -> bool {
        matches!(self, Self::Curate)
    }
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

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn guest_scope_permissions_and_parsing() {
        assert_eq!(GuestScope::parse("Guest"), Some(GuestScope::Guest));
        assert_eq!(GuestScope::parse("REQUEST"), Some(GuestScope::Request));
        assert_eq!(GuestScope::parse("curate"), Some(GuestScope::Curate));
        assert_eq!(GuestScope::parse("unknown"), None);

        assert!(GuestScope::Guest.can_view_now_playing());
        assert!(!GuestScope::Guest.can_request());
        assert!(!GuestScope::Guest.can_curate());

        assert!(GuestScope::Request.can_view_now_playing());
        assert!(GuestScope::Request.can_request());
        assert!(!GuestScope::Request.can_curate());

        assert!(GuestScope::Curate.can_view_now_playing());
        assert!(GuestScope::Curate.can_request());
        assert!(GuestScope::Curate.can_curate());
    }
}
