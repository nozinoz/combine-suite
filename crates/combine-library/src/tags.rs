//! 0.0.2 item 1, step C: tags. Groups and tags are small writes; tagging many songs goes through the
//! hook in batches of `BATCH` songs (one rev per batch), like every bulk call. An exclusive group
//! keeps one tag per song: tagging drops the song's other tag of that group in the same batch.
//! Filtering by tag is the C6 `tag:` term. The reads count visible songs only.

use super::api::*;
use super::*;
use rusqlite::Connection;
use std::sync::atomic::AtomicUsize;

impl LibraryHandle {
    /// A tag group (idempotent by name: the existing group comes back).
    pub fn create_tag_group(&self, role: Role, name: &str, exclusive: bool) -> Result<i64, Refused> {
        let name = name.trim().to_string();
        if name.is_empty() {
            return Err(refused(ErrorCode::Storage("empty name".into()), "A tag group needs a name."));
        }
        self.run_value(role, move |b| {
            let tx = b.tx();
            if let Some(id) = tx.query_row("SELECT id FROM tag_group WHERE name = ?1 COLLATE NOCASE", [&name], |r| r.get::<_, i64>(0)).optional().map_err(storage)? {
                return Ok(id);
            }
            let rev = b.next_rev()?;
            let order: i64 = tx.query_row("SELECT coalesce(max(sort_order), 0) + 10 FROM tag_group", [], |r| r.get(0)).map_err(storage)?;
            tx.execute("INSERT INTO tag_group(name, exclusive, sort_order, modified_at, rev) VALUES (?1, ?2, ?3, ?4, ?5)", params![name, exclusive as i64, order, cs::now_ms(), rev]).map_err(storage)?;
            Ok(tx.last_insert_rowid())
        })
    }

    /// A tag in a group (idempotent by name within the group).
    pub fn create_tag(&self, role: Role, group: i64, name: &str, colour_rgb: Option<i64>) -> Result<i64, Refused> {
        let name = name.trim().to_string();
        if name.is_empty() {
            return Err(refused(ErrorCode::Storage("empty name".into()), "A tag needs a name."));
        }
        self.run_value(role, move |b| {
            let tx = b.tx();
            let g: Option<i64> = tx.query_row("SELECT id FROM tag_group WHERE id = ?1", [group], |r| r.get(0)).optional().map_err(storage)?;
            if g.is_none() {
                return Err(refused(ErrorCode::NotFound, "That tag group is not in the library."));
            }
            if let Some(id) = tx.query_row("SELECT id FROM tag WHERE tag_group = ?1 AND name = ?2", params![group, name], |r| r.get::<_, i64>(0)).optional().map_err(storage)? {
                return Ok(id);
            }
            let rev = b.next_rev()?;
            let order: i64 = tx.query_row("SELECT coalesce(max(sort_order), 0) + 10 FROM tag WHERE tag_group = ?1", [group], |r| r.get(0)).map_err(storage)?;
            tx.execute("INSERT INTO tag(tag_group, name, colour_rgb, sort_order, modified_at, rev) VALUES (?1, ?2, ?3, ?4, ?5, ?6)", params![group, name, colour_rgb, order, cs::now_ms(), rev]).map_err(storage)?;
            Ok(tx.last_insert_rowid())
        })
    }

    /// Give a tag to songs. Returns how many songs got it newly.
    pub fn tag_records(&self, role: Role, tag: i64, uids: Vec<Uid>) -> Result<usize, Refused> {
        self.tag_batches(role, tag, uids, true)
    }

    /// Take a tag off songs. Returns how many songs had it.
    pub fn untag_records(&self, role: Role, tag: i64, uids: Vec<Uid>) -> Result<usize, Refused> {
        self.tag_batches(role, tag, uids, false)
    }

    fn tag_batches(&self, role: Role, tag: i64, uids: Vec<Uid>, add: bool) -> Result<usize, Refused> {
        let done = Arc::new(AtomicUsize::new(0));
        let d2 = done.clone();
        let mut at = 0usize;
        let mut group: Option<(i64, bool)> = None; // (group id, exclusive)
        self.run_write(role, move |b| {
            let tx = b.tx();
            let (gid, exclusive) = match group {
                Some(g) => g,
                None => {
                    let g: Option<(i64, i64)> = tx
                        .query_row("SELECT t.tag_group, g.exclusive FROM tag t JOIN tag_group g ON g.id = t.tag_group WHERE t.id = ?1", [tag], |r| Ok((r.get(0)?, r.get(1)?)))
                        .optional()
                        .map_err(storage)?;
                    let Some((g, e)) = g else { return Err(refused(ErrorCode::NotFound, "That tag is not in the library.")) };
                    group = Some((g, e != 0));
                    (g, e != 0)
                }
            };
            let end = (at + BATCH).min(uids.len());
            if at < end {
                let (rev, t) = (b.next_rev()?, cs::now_ms());
                let mut n = 0;
                for u in &uids[at..end] {
                    let id: Option<i64> = tx.query_row("SELECT id FROM record WHERE uid = ?1", [&u[..]], |r| r.get(0)).optional().map_err(storage)?;
                    let Some(id) = id else { continue };
                    if add {
                        if exclusive {
                            tx.execute("DELETE FROM record_tag WHERE record = ?1 AND tag <> ?2 AND tag IN (SELECT id FROM tag WHERE tag_group = ?3)", params![id, tag, gid]).map_err(storage)?;
                        }
                        n += tx.execute("INSERT OR IGNORE INTO record_tag(record, tag, added_at, rev) VALUES (?1, ?2, ?3, ?4)", params![id, tag, t, rev]).map_err(storage)?;
                    } else {
                        n += tx.execute("DELETE FROM record_tag WHERE record = ?1 AND tag = ?2", params![id, tag]).map_err(storage)?;
                    }
                }
                d2.fetch_add(n, Ordering::SeqCst);
            }
            at = end;
            Ok(if at >= uids.len() { Progress::Done } else { Progress::More })
        })?;
        Ok(done.load(Ordering::SeqCst))
    }

    /// Every group with its tags and how many visible songs carry each tag.
    pub fn tag_tree(&self) -> Result<Vec<TagGroupView>, Refused> {
        self.read(Read::TagTree)
    }

    /// The tags of one song.
    pub fn get_tags(&self, uid: Uid) -> Result<Vec<TagRef>, Refused> {
        self.read(|r| Read::GetTags(uid, r))
    }
}

pub(crate) fn tag_tree(c: &Connection) -> Result<Vec<TagGroupView>, Refused> {
    let mut groups: Vec<TagGroupView> = Vec::new();
    {
        let mut st = c.prepare("SELECT id, name, exclusive FROM tag_group ORDER BY sort_order, id").map_err(storage)?;
        let rows = st.query_map([], |r| Ok(TagGroupView { id: r.get(0)?, name: r.get(1)?, exclusive: r.get::<_, i64>(2)? != 0, tags: Vec::new() })).map_err(storage)?;
        for g in rows {
            groups.push(g.map_err(storage)?);
        }
    }
    let mut st = c
        .prepare(
            "SELECT t.id, t.tag_group, t.name, t.colour_rgb, \
             (SELECT count(*) FROM record_tag rt JOIN record r ON r.id = rt.record WHERE rt.tag = t.id AND r.state NOT IN ('hidden', 'removed')) \
             FROM tag t ORDER BY t.sort_order, t.id",
        )
        .map_err(storage)?;
    let rows = st.query_map([], |r| Ok((r.get::<_, i64>(1)?, TagView { id: r.get(0)?, name: r.get(2)?, colour_rgb: r.get(3)?, count: r.get::<_, i64>(4)? as u64 }))).map_err(storage)?;
    for row in rows {
        let (g, t) = row.map_err(storage)?;
        if let Some(group) = groups.iter_mut().find(|x| x.id == g) {
            group.tags.push(t);
        }
    }
    Ok(groups)
}

pub(crate) fn get_tags(c: &Connection, uid: &Uid) -> Result<Vec<TagRef>, Refused> {
    let mut st = c
        .prepare(
            "SELECT g.id, g.name, t.id, t.name FROM record r JOIN record_tag rt ON rt.record = r.id JOIN tag t ON t.id = rt.tag JOIN tag_group g ON g.id = t.tag_group \
             WHERE r.uid = ?1 ORDER BY g.sort_order, t.sort_order, t.id",
        )
        .map_err(storage)?;
    let rows = st.query_map([&uid[..]], |r| Ok(TagRef { group: r.get(0)?, group_name: r.get(1)?, tag: r.get(2)?, name: r.get(3)? })).map_err(storage)?;
    rows.collect::<rusqlite::Result<Vec<_>>>().map_err(storage)
}
