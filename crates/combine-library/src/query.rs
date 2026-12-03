//! Step D: paged list, count and search on the reader connections. Keyset paging on
//! (sort value, record id); the cursor is opaque. A search is C6 (`combine-query`): its WHERE
//! condition (alias `r`, numbered parameters) is joined with the playlist restriction.

use super::api::*;
use super::*;
use combine_query as c6;
use rusqlite::types::Value;
use rusqlite::{Connection, Row as SqlRow};

/// Parse search text with the C6 grammar: chips for the bar and the canonical text to store.
pub fn parse_query(text: &str) -> Result<ParsedQuery, ParseFailure> {
    match c6::parse(text) {
        Ok((e, chips)) => Ok(ParsedQuery {
            canonical: c6::to_text(&e),
            chips: chips.into_iter().map(|c| Chip { label: c.label, negated: c.negated, span: (c.start, c.end) }).collect(),
        }),
        Err(e) => Err(ParseFailure { message: e.why, span: (e.at, e.at) }),
    }
}

fn sort_expr(k: SortKey) -> &'static str {
    match k {
        SortKey::Title => "r.title COLLATE NOCASE",
        SortKey::Artist => "r.artist COLLATE NOCASE",
        SortKey::Album => "r.album COLLATE NOCASE",
        SortKey::Bpm => "r.bpm",
        SortKey::Key => "r.key_index",
        SortKey::Rating => "r.rating",
        SortKey::DateAdded => "r.first_imported",
        SortKey::Year => "r.year",
        SortKey::Length => "r.duration_ms",
        SortKey::LastPlayed => "r.last_played",
        SortKey::PlayCount => "r.play_count",
        SortKey::Path => "sp.path_key",
        SortKey::Genre => "r.genre COLLATE NOCASE",
        SortKey::Colour => "r.colour",
    }
}

fn col_expr(c: Column) -> &'static str {
    match c {
        Column::Title => "r.title",
        Column::Artist => "r.artist",
        Column::Album => "r.album",
        Column::Bpm => "r.bpm",
        Column::Key => "r.key_text",
        Column::Rating => "r.rating",
        Column::DateAdded => "r.first_imported",
        Column::Year => "r.year",
        Column::Length => "(r.duration_ms / 1000.0)",
        Column::LastPlayed => "r.last_played",
        Column::PlayCount => "r.play_count",
        Column::Path => "(SELECT p.rel_path FROM record_path p WHERE p.record = r.id AND p.is_primary = 1)",
        Column::Cues => "(SELECT count(*) FROM cue c WHERE c.record = r.id)",
        Column::Comment => "r.comment",
        Column::Genre => "r.genre",
        Column::Colour => "r.colour",
    }
}

const ALL_COLUMNS: [Column; 16] = [
    Column::Title,
    Column::Artist,
    Column::Album,
    Column::Bpm,
    Column::Key,
    Column::Rating,
    Column::DateAdded,
    Column::Year,
    Column::Length,
    Column::LastPlayed,
    Column::PlayCount,
    Column::Path,
    Column::Cues,
    Column::Comment,
    Column::Genre,
    Column::Colour,
];

// ---- the cursor: tag byte, value, then the 8-byte record id --------------------------------

fn enc(v: &Value, id: i64) -> Cursor {
    let mut b = Vec::new();
    match v {
        Value::Null => b.push(0),
        Value::Integer(i) => {
            b.push(1);
            b.extend(i.to_be_bytes());
        }
        Value::Real(f) => {
            b.push(2);
            b.extend(f.to_be_bytes());
        }
        Value::Text(s) => {
            b.push(3);
            b.extend(s.as_bytes());
        }
        Value::Blob(x) => {
            b.push(4);
            b.extend(x);
        }
    }
    b.extend(id.to_be_bytes());
    Cursor(b)
}

fn dec(c: &Cursor) -> Option<(Value, i64)> {
    let b = &c.0;
    if b.len() < 9 {
        return None;
    }
    let (body, idb) = b.split_at(b.len() - 8);
    let id = i64::from_be_bytes(idb.try_into().ok()?);
    let v = match body[0] {
        0 => Value::Null,
        1 => Value::Integer(i64::from_be_bytes(body[1..].try_into().ok()?)),
        2 => Value::Real(f64::from_be_bytes(body[1..].try_into().ok()?)),
        3 => Value::Text(String::from_utf8(body[1..].to_vec()).ok()?),
        4 => Value::Blob(body[1..].to_vec()),
        _ => return None,
    };
    Some((v, id))
}

fn bad(msg: &str) -> Refused {
    refused(ErrorCode::Storage(msg.to_string()), msg)
}

fn playlist_lookup(c: &Connection, name: &str) -> Option<c6::compile::PlaylistRef> {
    c.query_row("SELECT id, name, kind, rule FROM playlist WHERE name = ?1 COLLATE NOCASE LIMIT 1", [name], |r| {
        Ok(c6::compile::PlaylistRef { id: r.get(0)?, name: r.get(1)?, kind: r.get(2)?, rule: r.get(3)? })
    })
    .ok()
}

/// How many levels of smart lists a rule may go through: itself, a smart list it names, one that names, one more (the product limit).
pub const SMART_LEVELS_MAX: usize = 4;

/// The smart list being made or changed: (its id when it has one, its name, its new rule).
type Over<'a> = Option<(Option<i64>, &'a str, &'a str)>;

fn lookup_over(c: &Connection, over: Over, name: &str) -> Option<c6::compile::PlaylistRef> {
    if let Some((id, n, rule)) = over {
        if name.eq_ignore_ascii_case(n) {
            return Some(c6::compile::PlaylistRef { id: id.unwrap_or(-1), name: n.to_string(), kind: "smart".to_string(), rule: Some(rule.to_string()) });
        }
    }
    playlist_lookup(c, name)
}

fn names_in(e: &c6::Expr, out: &mut Vec<String>) {
    match e {
        c6::Expr::All(v) | c6::Expr::Any(v) => v.iter().for_each(|x| names_in(x, out)),
        c6::Expr::Not(x) => names_in(x, out),
        c6::Expr::Rule(r) => {
            if let c6::Op::InPlaylist(n) = &r.op {
                out.push(n.clone());
            }
        }
    }
}

/// 1 for a rule that names no smart list, else one more than its deepest smart list.
fn levels(c: &Connection, over: Over, e: &c6::Expr, guard: usize) -> usize {
    if guard > 16 {
        return 99;
    }
    let mut names = Vec::new();
    names_in(e, &mut names);
    let mut deepest = 0;
    for n in names {
        if let Some(p) = lookup_over(c, over, &n) {
            if p.kind == "smart" {
                if let Ok((e2, _)) = c6::parse(p.rule.as_deref().unwrap_or("")) {
                    deepest = deepest.max(levels(c, over, &e2, guard + 1));
                }
            }
        }
    }
    1 + deepest
}

/// A smart list's rule, checked as a whole library would see it after the change: it reads, names only lists that exist, no smart list
/// reaches itself, and none (the changed one, or one that names it) goes more than `SMART_LEVELS_MAX` levels deep. Nothing is written.
pub(crate) fn check_smart(c: &Connection, over: (Option<i64>, &str, &str)) -> Result<(), Refused> {
    let over: Over = Some(over);
    let look = |n: &str| lookup_over(c, over, n);
    let ctx = c6::compile::Ctx { now_ms: cs::now_ms(), playlist: &look };
    let (_, name, rule) = over.unwrap();
    let (e, _) = c6::parse(rule).map_err(|e| bad(&format!("The rule does not read: {}", e.why)))?;
    c6::compile::compile(&e, &ctx, Some(name)).map_err(|e| match e {
        c6::compile::CompileError::Cycle(chain) => bad(&format!("A smart playlist cannot contain itself: {}", chain.join(" > "))),
        c6::compile::CompileError::NoSuchPlaylist(n) => bad(&format!("There is no playlist called {n}.")),
        other => bad(&format!("The rule cannot be used: {other:?}")),
    })?;
    // every smart list as it would be after the change (the changed one with its new rule)
    let mut st = c.prepare("SELECT id, name, rule FROM playlist WHERE kind = 'smart'").map_err(storage)?;
    let all: Vec<(i64, String, Option<String>)> = st.query_map([], |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?))).map_err(storage)?.filter_map(|x| x.ok()).collect();
    let mut every: Vec<(String, String)> = all.into_iter().filter(|(id, n, _)| Some(*id) != over.unwrap().0 && !n.eq_ignore_ascii_case(name)).map(|(_, n, r)| (n, r.unwrap_or_default())).collect();
    every.push((name.to_string(), rule.to_string()));
    for (n, r) in every {
        let Ok((e, _)) = c6::parse(&r) else { continue };
        if let Err(c6::compile::CompileError::Cycle(chain)) = c6::compile::compile(&e, &ctx, Some(&n)) {
            return Err(bad(&format!("A smart playlist cannot contain itself: {}", chain.join(" > "))));
        }
        let l = levels(c, over, &e, 0);
        if l > SMART_LEVELS_MAX {
            return Err(bad(&format!("{n} would go {l} levels deep: a smart playlist may go {SMART_LEVELS_MAX} levels (itself and {} smart lists below it).", SMART_LEVELS_MAX - 1)));
        }
    }
    Ok(())
}

impl LibraryHandle {
    /// Change a smart list's rule. Refused (nothing written) when the rule does not read, names a list that does not exist, would make a smart
    /// list contain itself (directly or through others), or would take it, or a list that names it, past `SMART_LEVELS_MAX` levels.
    pub fn set_playlist_rule(&self, role: Role, id: i64, rule: &str) -> Result<Saved, Refused> {
        let rule = rule.trim().to_string();
        self.run_value(role, move |b| {
            let tx = b.tx();
            let (name, kind): (String, String) = tx
                .query_row("SELECT name, kind FROM playlist WHERE id = ?1", [id], |r| Ok((r.get(0)?, r.get(1)?)))
                .optional()
                .map_err(storage)?
                .ok_or_else(|| refused(ErrorCode::NotFound, "That playlist is not in the library."))?;
            if kind != "smart" {
                return Err(bad("Only a smart playlist has a rule."));
            }
            check_smart(tx, (Some(id), &name, &rule))?;
            let rev = b.next_rev()?;
            tx.execute("UPDATE playlist SET rule = ?1, modified_at = ?2, rev = ?3 WHERE id = ?4", params![rule, cs::now_ms(), rev, id]).map_err(storage)?;
            Ok(Saved { rev, to: WriteTarget::Library, count: 1 })
        })
    }
}

/// The WHERE condition of a filter and its numbered parameters.
fn where_of(c: &Connection, f: &Filter) -> Result<(String, Vec<Value>), Refused> {
    let mut conds: Vec<String> = Vec::new();
    match f.visibility {
        Visibility::Visible => conds.push("r.state NOT IN ('hidden', 'removed')".to_string()),
        Visibility::Hidden => conds.push("r.state = 'hidden'".to_string()),
        Visibility::Removed => conds.push("r.state = 'removed'".to_string()),
        Visibility::All => {}
    }
    let mut params: Vec<Value> = Vec::new();
    let text = f.canonical.as_deref().or(f.text.as_deref()).map(str::trim).filter(|t| !t.is_empty());
    if let Some(t) = text {
        let (e, _) = c6::parse(t).map_err(|e| bad(&format!("search: {}", e.why)))?;
        let look = |n: &str| playlist_lookup(c, n);
        let ctx = c6::compile::Ctx { now_ms: cs::now_ms(), playlist: &look };
        let sql = c6::compile::compile(&e, &ctx, None).map_err(|e| bad(&format!("search: {e:?}")))?;
        conds.push(format!("({})", sql.cond));
        params = sql.params;
    }
    if let Some(pl) = f.playlist {
        let kind: Option<(String, Option<String>)> = c.query_row("SELECT kind, rule FROM playlist WHERE id = ?1", [pl], |r| Ok((r.get(0)?, r.get(1)?))).optional().map_err(storage)?;
        let Some((kind, rule)) = kind else { return Err(refused(ErrorCode::NotFound, "That playlist is not in the library.")) };
        if kind == "smart" {
            let (e, _) = c6::parse(rule.as_deref().unwrap_or("")).map_err(|e| bad(&format!("smart list rule: {}", e.why)))?;
            let look = |n: &str| playlist_lookup(c, n);
            let ctx = c6::compile::Ctx { now_ms: cs::now_ms(), playlist: &look };
            // the compiler numbers its parameters from 1: shift them past ours
            let sql = c6::compile::compile(&e, &ctx, None).map_err(|e| bad(&format!("smart list: {e:?}")))?;
            let shifted = shift_params(&sql.cond, params.len());
            conds.push(format!("({shifted})"));
            params.extend(sql.params);
        } else {
            params.push(Value::Integer(pl));
            conds.push(format!(
                "r.id IN (WITH RECURSIVE sub(id) AS (SELECT ?{n} UNION ALL SELECT p.id FROM playlist p JOIN sub ON p.parent = sub.id) SELECT record FROM playlist_item WHERE playlist IN (SELECT id FROM sub))",
                n = params.len()
            ));
        }
    }
    Ok((if conds.is_empty() { "1".to_string() } else { conds.join(" AND ") }, params))
}

/// Add `by` to every `?N` in a condition.
fn shift_params(cond: &str, by: usize) -> String {
    if by == 0 {
        return cond.to_string();
    }
    let mut out = String::with_capacity(cond.len() + 8);
    let b = cond.as_bytes();
    let mut i = 0;
    while i < b.len() {
        if b[i] == b'?' && i + 1 < b.len() && b[i + 1].is_ascii_digit() {
            let mut j = i + 1;
            while j < b.len() && b[j].is_ascii_digit() {
                j += 1;
            }
            let n: usize = cond[i + 1..j].parse().unwrap_or(0);
            out.push_str(&format!("?{}", n + by));
            i = j;
        } else {
            out.push(b[i] as char);
            i += 1;
        }
    }
    out
}

fn select_cols(cols: &ColumnSet) -> (String, Vec<Column>) {
    let want: Vec<Column> = if cols.0.is_empty() { ALL_COLUMNS.to_vec() } else { cols.0.clone() };
    (want.iter().map(|c| col_expr(*c)).collect::<Vec<_>>().join(", "), want)
}

fn build_row(r: &SqlRow, base: usize, want: &[Column]) -> rusqlite::Result<Row> {
    let mut row = Row { uid: [0; 16], rev: r.get(1)?, ..Default::default() };
    let u: Vec<u8> = r.get(0)?;
    row.uid = <Uid>::try_from(u.as_slice()).unwrap_or([0; 16]);
    for (i, c) in want.iter().enumerate() {
        let k = base + i;
        match c {
            Column::Title => row.title = r.get(k)?,
            Column::Artist => row.artist = r.get(k)?,
            Column::Album => row.album = r.get(k)?,
            Column::Bpm => row.bpm = r.get(k)?,
            Column::Key => row.key = r.get(k)?,
            Column::Rating => row.rating = r.get(k)?,
            Column::DateAdded => row.date_added = r.get(k)?,
            Column::Year => row.year = r.get(k)?,
            Column::Length => row.length_s = r.get(k)?,
            Column::LastPlayed => row.last_played = r.get(k)?,
            Column::PlayCount => row.play_count = r.get(k)?,
            Column::Path => row.path = r.get(k)?,
            Column::Cues => row.cues = r.get::<_, Option<i64>>(k)?.map(|n| n as u32),
            Column::Comment => row.comment = r.get(k)?,
            Column::Genre => row.genre = r.get(k)?,
            Column::Colour => row.colour = r.get(k)?,
        }
    }
    Ok(row)
}

pub(crate) fn list_page(c: &Connection, q: &ListQuery) -> Result<Page, Refused> {
    let limit = q.limit.unwrap_or(PAGE_DEFAULT).clamp(1, PAGE_MAX);
    let (mut cond, mut params) = where_of(c, &q.filter)?;
    let se = sort_expr(q.sort);
    // sorting by path walks the primary-path index (record_path_sort); songs with no primary path are not in that order
    let by_path = q.sort == SortKey::Path;
    let (ie, from) = if by_path { ("sp.record", "record_path sp JOIN record r ON r.id = sp.record") } else { ("r.id", "record r") };
    if by_path {
        cond = format!("sp.is_primary = 1 AND {cond}");
    }
    let (asc, cmp) = match q.dir {
        Dir::Asc => (true, ">"),
        Dir::Desc => (false, "<"),
    };
    if let Some(cur) = &q.after {
        let (v, id) = dec(cur).ok_or_else(|| bad("that page marker is not valid"))?;
        let idc = if asc { ">" } else { "<" };
        let k = if matches!(v, Value::Null) {
            params.push(Value::Integer(id));
            let n = params.len();
            // NULLs sort first ascending: after a NULL come the rest of the NULLs, then every value
            if asc {
                format!("(({se} IS NULL AND {ie} {idc} ?{n}) OR {se} IS NOT NULL)")
            } else {
                format!("({se} IS NULL AND {ie} {idc} ?{n})")
            }
        } else {
            params.push(v);
            let nv = params.len();
            params.push(Value::Integer(id));
            let ni = params.len();
            if asc {
                format!("({se} {cmp} ?{nv} OR ({se} = ?{nv} AND {ie} {idc} ?{ni}))")
            } else {
                format!("({se} {cmp} ?{nv} OR ({se} = ?{nv} AND {ie} {idc} ?{ni}) OR {se} IS NULL)")
            }
        };
        cond = format!("{cond} AND {k}");
    }
    let (cols, want) = select_cols(&q.columns);
    let d = if asc { "ASC" } else { "DESC" };
    let sql = format!(
        "SELECT r.uid, r.rev, r.id, {se} AS sv, {cols} FROM {from} WHERE {cond} ORDER BY {se} {d}, {ie} {d} LIMIT {}",
        limit + 1
    );
    let mut st = c.prepare(&sql).map_err(storage)?;
    let mut rows: Vec<(Row, Value, i64)> = Vec::new();
    let mut it = st.query(rusqlite::params_from_iter(params.iter())).map_err(storage)?;
    while let Some(r) = it.next().map_err(storage)? {
        let id: i64 = r.get(2).map_err(storage)?;
        let sv: Value = r.get(3).map_err(storage)?;
        rows.push((build_row(r, 4, &want).map_err(storage)?, sv, id));
    }
    let more = rows.len() > limit;
    rows.truncate(limit);
    let next = if more { rows.last().map(|(_, v, id)| enc(v, *id)) } else { None };
    Ok(Page { rows: rows.into_iter().map(|(r, _, _)| r).collect(), next, total_hint: None })
}

pub(crate) fn count(c: &Connection, f: &Filter) -> Result<u64, Refused> {
    let (cond, params) = where_of(c, f)?;
    let n: i64 = c.query_row(&format!("SELECT count(*) FROM record r WHERE {cond}"), rusqlite::params_from_iter(params.iter()), |r| r.get(0)).map_err(storage)?;
    Ok(n as u64)
}

/// The values a field takes among the songs a filter keeps, each with its number of songs, by value (the empty ones first). Only text-like
/// fields make sense here; `limit` caps the list.
pub(crate) fn value_counts(c: &Connection, col: Column, f: &Filter, limit: usize) -> Result<Vec<ValueCount>, Refused> {
    let (cond, params) = where_of(c, f)?;
    if matches!(col, Column::Key) {
        // a key is searched for by its musical identity (8A, Am and 1m are one key), so the groups are the same
        let sql = format!("SELECT min(CASE WHEN r.key_index IS NOT NULL THEN nullif(r.key_text, '') END), count(*) FROM record r WHERE {cond} GROUP BY r.key_index ORDER BY r.key_index IS NOT NULL, r.key_index LIMIT {}", limit.clamp(1, 100_000));
        let mut st = c.prepare(&sql).map_err(storage)?;
        let rows = st.query_map(rusqlite::params_from_iter(params.iter()), |r| Ok(ValueCount { value: r.get(0)?, count: r.get::<_, i64>(1)? as u64 })).map_err(storage)?;
        return rows.collect::<rusqlite::Result<Vec<_>>>().map_err(storage);
    }
    let e = col_expr(col);
    // grouped without regard to case, as a search for the value ("genre:=house") reads it: one row per value, spelled as its first song has it
    let k = format!("ulower(nullif(CAST({e} AS TEXT), ''))");
    let sql = format!("SELECT min(nullif(CAST({e} AS TEXT), '')), count(*) FROM record r WHERE {cond} GROUP BY {k} ORDER BY {k} IS NOT NULL, {k} LIMIT {}", limit.clamp(1, 100_000));
    let mut st = c.prepare(&sql).map_err(storage)?;
    let rows = st.query_map(rusqlite::params_from_iter(params.iter()), |r| Ok(ValueCount { value: r.get(0)?, count: r.get::<_, i64>(1)? as u64 })).map_err(storage)?;
    rows.collect::<rusqlite::Result<Vec<_>>>().map_err(storage)
}

/// The songs of a playlist in its own order (a plain list); a folder or a smart list goes through
/// `list_page` by title. The cursor is the item position.
pub(crate) fn playlist_page(c: &Connection, id: i64, after: Option<&Cursor>, limit: usize, cols: &ColumnSet) -> Result<Page, Refused> {
    let kind: Option<String> = c.query_row("SELECT kind FROM playlist WHERE id = ?1", [id], |r| r.get(0)).optional().map_err(storage)?;
    let Some(kind) = kind else { return Err(refused(ErrorCode::NotFound, "That playlist is not in the library.")) };
    if kind != "list" {
        let q = ListQuery { sort: SortKey::Title, dir: Dir::Asc, after: after.cloned(), limit: Some(limit), filter: Filter { playlist: Some(id), ..Default::default() }, columns: cols.clone() };
        return list_page(c, &q);
    }
    let limit = limit.clamp(1, PAGE_MAX);
    let from = match after {
        Some(cur) => dec(cur).and_then(|(v, _)| if let Value::Integer(i) = v { Some(i) } else { None }).ok_or_else(|| bad("that page marker is not valid"))?,
        None => i64::MIN,
    };
    let (colsql, want) = select_cols(cols);
    let sql = format!(
        "SELECT r.uid, r.rev, i.position, {colsql} FROM playlist_item i JOIN record r ON r.id = i.record WHERE i.playlist = ?1 AND i.position > ?2 AND r.state NOT IN ('hidden', 'removed') ORDER BY i.position LIMIT {}",
        limit + 1
    );
    let mut st = c.prepare(&sql).map_err(storage)?;
    let mut it = st.query(params![id, from]).map_err(storage)?;
    let mut rows: Vec<(Row, i64)> = Vec::new();
    while let Some(r) = it.next().map_err(storage)? {
        let pos: i64 = r.get(2).map_err(storage)?;
        rows.push((build_row(r, 3, &want).map_err(storage)?, pos));
    }
    let more = rows.len() > limit;
    rows.truncate(limit);
    let next = if more { rows.last().map(|(_, p)| enc(&Value::Integer(*p), 0)) } else { None };
    Ok(Page { rows: rows.into_iter().map(|(r, _)| r).collect(), next, total_hint: None })
}

impl LibraryHandle {
    pub fn list_page(&self, q: ListQuery) -> Result<Page, Refused> {
        self.read(|r| Read::List(q, r))
    }
    pub fn get_cues(&self, uid: Uid) -> Result<Vec<CueView>, Refused> {
        self.read(|r| Read::GetCues(uid, r))
    }
    pub fn get_grid(&self, uid: Uid) -> Result<Option<GridView>, Refused> {
        self.read(|r| Read::GetGrid(uid, r))
    }
    pub fn count(&self, f: Filter) -> Result<u64, Refused> {
        self.read(|r| Read::Count(f, r))
    }
    pub fn value_counts(&self, col: Column, f: Filter, limit: usize) -> Result<Vec<ValueCount>, Refused> {
        self.read(|r| Read::ValueCounts(col, f, limit, r))
    }
    pub fn playlist_page(&self, id: i64, after: Option<Cursor>, limit: usize, cols: ColumnSet) -> Result<Page, Refused> {
        self.read(|r| Read::PlaylistPage(id, after, limit, cols, r))
    }
}

pub(crate) fn get_cues(c: &Connection, uid: &Uid) -> Result<Vec<CueView>, Refused> {
    let mut st = c
        .prepare(
            "SELECT k.kind, k.slot, coalesce(k.name, ''), k.pos_frames, k.end_frames, k.pending, json_extract(k.extra, '$.pos_ms'), json_extract(k.extra, '$.len_ms'), \
             coalesce(json_extract(k.extra, '$.unverified'), 0) FROM cue k JOIN record r ON r.id = k.record WHERE r.uid = ?1 AND coalesce(k.bank, '') != 'history' AND coalesce(k.bank, '') NOT LIKE 'set:%' ORDER BY k.sort_order, k.id",
        )
        .map_err(storage)?;
    let rows = st
        .query_map([&uid[..]], |r| {
            Ok(CueView {
                kind: r.get(0)?,
                slot: r.get(1)?,
                name: r.get(2)?,
                pos_frames: r.get(3)?,
                end_frames: r.get(4)?,
                pending: r.get::<_, i64>(5)? != 0,
                pos_ms: r.get(6)?,
                len_ms: r.get(7)?,
                unverified: r.get::<_, i64>(8)? != 0,
            })
        })
        .map_err(storage)?;
    rows.collect::<rusqlite::Result<Vec<_>>>().map_err(storage)
}

pub(crate) fn get_grid(c: &Connection, uid: &Uid) -> Result<Option<GridView>, Refused> {
    c.query_row(
        "SELECT g.kind, g.bpm, g.first_frame, g.first_ms, g.pending, g.unverified, g.locked, g.anchor_count FROM grid g JOIN record r ON r.id = g.record WHERE r.uid = ?1",
        [&uid[..]],
        |r| {
            Ok(GridView {
                kind: r.get(0)?,
                bpm: r.get(1)?,
                first_frame: r.get(2)?,
                first_ms: r.get(3)?,
                pending: r.get::<_, i64>(4)? != 0,
                unverified: r.get::<_, i64>(5)? != 0,
                locked: r.get::<_, i64>(6)? != 0,
                anchor_count: r.get(7)?,
            })
        },
    )
    .optional()
    .map_err(storage)
}
