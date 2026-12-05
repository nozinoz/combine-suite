//! Stage 2 Local Door contract (`\\.\pipe\combine-engine`, JSON-RPC 2.0).
//!
//! Pure contract types and scope policy only — zero OS pipe or serde dependencies.

use crate::console::Scope;

/// Default Windows named-pipe endpoint for the local Combine Engine door.
pub const DEFAULT_PIPE_NAME: &str = r"\\.\pipe\combine-engine";

/// Environment override for the named-pipe endpoint (used in tests/multi-instance).
pub const ENV_PIPE_NAME: &str = "COMBINE_PIPE_NAME";

/// JSON-RPC 2.0 methods exposed by the Stage 2 local door.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum DoorMethod {
    Hello,
    Manifest,
    Ask,
    Watch,
    Unwatch,
    Do,
}

impl DoorMethod {
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Hello => "Hello",
            Self::Manifest => "Manifest",
            Self::Ask => "Ask",
            Self::Watch => "Watch",
            Self::Unwatch => "Unwatch",
            Self::Do => "Do",
        }
    }

    pub fn parse(s: &str) -> Option<Self> {
        match s.trim() {
            "Hello" => Some(Self::Hello),
            "Manifest" => Some(Self::Manifest),
            "Ask" => Some(Self::Ask),
            "Watch" => Some(Self::Watch),
            "Unwatch" => Some(Self::Unwatch),
            "Do" => Some(Self::Do),
            _ => None,
        }
    }
}

/// Standard JSON-RPC 2.0 + Combine Door error codes.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
#[repr(i32)]
pub enum DoorErrorCode {
    NotPermitted = -32001,
    GigModeBlocked = -32002,
    InvalidRequest = -32600,
    MethodNotFound = -32601,
}

impl DoorErrorCode {
    pub const fn code(self) -> i32 {
        self as i32
    }

    pub const fn message(self) -> &'static str {
        match self {
            Self::NotPermitted => "NotPermitted: scope does not allow this method",
            Self::GigModeBlocked => "GigModeBlocked: action blocked while Gig mode is active",
            Self::InvalidRequest => "InvalidRequest",
            Self::MethodNotFound => "MethodNotFound",
        }
    }
}

/// Master bus conditioning control command (`Scope::Control`, blocked in `GigMode`).
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct MasterControlCmd {
    pub eq_hi: f32,
    pub eq_mid: f32,
    pub eq_lo: f32,
    pub comp_thresh_db: f32,
    pub limiter_ceiling_db: f32,
}

/// Enforce Stage 2 scope & Gig-mode policy on an incoming door method.
pub const fn is_method_allowed(
    scope: Scope,
    method: DoorMethod,
    gig_mode: bool,
) -> Result<(), DoorErrorCode> {
    match method {
        DoorMethod::Hello
        | DoorMethod::Manifest
        | DoorMethod::Ask
        | DoorMethod::Watch
        | DoorMethod::Unwatch => Ok(()),
        DoorMethod::Do => match scope {
            Scope::Observe => Err(DoorErrorCode::NotPermitted),
            Scope::Control | Scope::Admin => {
                if gig_mode {
                    Err(DoorErrorCode::GigModeBlocked)
                } else {
                    Ok(())
                }
            }
        },
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn observe_scope_allows_read_methods_and_refuses_do() {
        for m in [
            DoorMethod::Hello,
            DoorMethod::Manifest,
            DoorMethod::Ask,
            DoorMethod::Watch,
            DoorMethod::Unwatch,
        ] {
            assert_eq!(is_method_allowed(Scope::Observe, m, false), Ok(()));
            assert_eq!(is_method_allowed(Scope::Observe, m, true), Ok(()));
        }
        assert_eq!(
            is_method_allowed(Scope::Observe, DoorMethod::Do, false),
            Err(DoorErrorCode::NotPermitted)
        );
        assert_eq!(
            is_method_allowed(Scope::Observe, DoorMethod::Do, true),
            Err(DoorErrorCode::NotPermitted)
        );
    }

    #[test]
    fn control_scope_is_blocked_in_gig_mode() {
        assert_eq!(is_method_allowed(Scope::Control, DoorMethod::Do, false), Ok(()));
        assert_eq!(
            is_method_allowed(Scope::Control, DoorMethod::Do, true),
            Err(DoorErrorCode::GigModeBlocked)
        );
    }
}
