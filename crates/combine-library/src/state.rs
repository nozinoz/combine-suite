//! 0.0.2 item 1, step B: hide, remove, restore. Only `record.state` changes: a song keeps all its
//! rows (cues, grid, path, tags, playlist items, history) and its file is never touched (no path
//! is opened here). The calls are bulk and go through the same hook path as the import: at most
//! `BATCH` songs per transaction, one rev per batch, the checkpoint scheme and the slow-batch
//! counter apply, refused in performance mode. Restoring returns a song to `ok` (spec 2.4a): the
//! state it had before (say `missing`) is not remembered, the missing-file scan finds it again.

use super::api::*;
use super::*;
use std::sync::atomic::AtomicUsize;

impl LibraryHandle {
    /// Hide (or un-hide) songs: `ok`/`changed` -> `hidden`, `hidden` -> `ok`. A removed song is
    /// left alone. Returns how many songs changed.
    pub fn set_hidden(&self, role: Role, uids: Vec<Uid>, hidden: bool) -> Result<usize, Refused> {
        if hidden {
            self.set_state(role, uids, "state IN ('ok', 'changed')", "hidden")
        } else {
            self.set_state(role, uids, "state = 'hidden'", "ok")
        }
    }

    /// Soft-remove songs: any state but `removed` -> `removed`. Reversible with `restore_records`;
    /// nothing is deleted. Returns how many songs changed.
    pub fn remove_records(&self, role: Role, uids: Vec<Uid>) -> Result<usize, Refused> {
        self.set_state(role, uids, "state <> 'removed'", "removed")
    }

    /// Bring removed songs back: `removed` -> `ok`. Returns how many songs changed.
    pub fn restore_records(&self, role: Role, uids: Vec<Uid>) -> Result<usize, Refused> {
        self.set_state(role, uids, "state = 'removed'", "ok")
    }

    fn set_state(&self, role: Role, uids: Vec<Uid>, from: &'static str, to: &'static str) -> Result<usize, Refused> {
        let changed = Arc::new(AtomicUsize::new(0));
        let c2 = changed.clone();
        let mut at = 0usize;
        self.run_write(role, move |b| {
            let end = (at + BATCH).min(uids.len());
            if at < end {
                let rev = b.next_rev()?;
                let t = cs::now_ms();
                let mut n = 0;
                {
                    let mut st = b
                        .tx()
                        .prepare_cached(&format!("UPDATE record SET state = ?1, modified_at = ?2, rev = ?3 WHERE uid = ?4 AND {from}"))
                        .map_err(storage)?;
                    for u in &uids[at..end] {
                        n += st.execute(params![to, t, rev, &u[..]]).map_err(storage)?;
                    }
                }
                c2.fetch_add(n, Ordering::SeqCst);
            }
            at = end;
            Ok(if at >= uids.len() { Progress::Done } else { Progress::More })
        })?;
        Ok(changed.load(Ordering::SeqCst))
    }
}
