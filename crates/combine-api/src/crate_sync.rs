//! Two-way Crate sync protocol and merge types over AudioLink (v3).

/// Conflict resolution policy when two peers edit the same Crate record.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Default)]
pub enum SyncConflictPolicy {
    #[default]
    LastWriteWins,
    MasterWins,
    KeepBoth,
}

/// Operations replicated across AudioLink peers.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum CrateSyncOp {
    UpsertTrack { fingerprint_hi: u64, fingerprint_lo: u64 },
    UpdateTrellis { fingerprint_hi: u64, fingerprint_lo: u64, revision: u32 },
    UpdateGrid { fingerprint_hi: u64, fingerprint_lo: u64, revision: u32 },
}

/// A versioned delta packet sent over AudioLink.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct CrateSyncDelta {
    pub peer_id: u32,
    pub seq: u64,
    pub policy: SyncConflictPolicy,
    pub op: CrateSyncOp,
}

/// Acknowledgement for a received `CrateSyncDelta`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct CrateSyncAck {
    pub peer_id: u32,
    pub acked_seq: u64,
    pub accepted: bool,
}
