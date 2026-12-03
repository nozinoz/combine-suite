//! The stat watcher (2.4): at start, one stat call per known path. Unchanged (the common case),
//! changed (size or time differ: level 1, then 2, decide whether it is the same song), or missing
//! (the record keeps everything and the relink steps start).

use crate::stat_key;
use std::path::PathBuf;

#[derive(Clone, Debug, PartialEq)]
pub enum Seen {
    Unchanged,
    Changed { size: u64, mtime_ns: i128 },
    Missing,
}

/// `known`: (path, size, mtime_ns) as last seen. Returns one verdict per path, in order.
pub fn check(known: &[(PathBuf, u64, i128)]) -> Vec<Seen> {
    known
        .iter()
        .map(|(p, s, t)| match stat_key(p) {
            Ok((s2, t2)) if s2 == *s && t2 == *t => Seen::Unchanged,
            Ok((s2, t2)) => Seen::Changed { size: s2, mtime_ns: t2 },
            Err(_) => Seen::Missing,
        })
        .collect()
}
