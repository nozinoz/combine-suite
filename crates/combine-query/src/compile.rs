//! The compiler: a rule tree to one SQL condition on Crate's `record` table (alias `r`), with
//! every value bound (never pasted into the text) and field names only from the fixed table.
//! Every rule is wrapped as `coalesce((...), 0)`, so a missing value makes a rule false, never
//! NULL: `-genre:house` then keeps the songs with no genre, as a user expects.
//! Text is compared through `ulower()`, a Unicode lower case registered on the connection
//! (`register`), so "CAFÉ" finds "café" in a field just as the trigram index does for words.

use crate::{keys, Cmp, Expr, Op, Rule};
use rusqlite::types::Value;

/// The tempo window of `~bpm:` (IR-036): pitch range 8 % times search range 75 %.
pub const TEMPO_WINDOW: f64 = 0.08 * 0.75;
/// Playlist references may go this many levels deep (a smart list naming a smart list ...).
pub const MAX_PLAYLIST_DEPTH: usize = 8;
const DAY_MS: i64 = 86_400_000;

/// A playlist as the compiler needs it.
#[derive(Clone, Debug)]
pub struct PlaylistRef {
    pub id: i64,
    pub name: String,
    /// list | folder | smart
    pub kind: String,
    /// A smart list's rule (search text).
    pub rule: Option<String>,
}

#[derive(Debug, PartialEq)]
pub enum CompileError {
    /// A smart list that (through others) names itself: the chain of names.
    Cycle(Vec<String>),
    NoSuchPlaylist(String),
    TooDeep,
    /// A smart list's stored rule does not parse.
    BadRule(String, String),
}

pub struct Ctx<'a> {
    pub now_ms: i64,
    pub playlist: &'a dyn Fn(&str) -> Option<PlaylistRef>,
}

pub struct Sql {
    pub cond: String,
    pub params: Vec<Value>,
}

/// Register `ulower(text)`: Unicode lower case (SQLite's own lower() folds only A-Z). Call on
/// every connection that runs compiled rules.
pub fn register(conn: &rusqlite::Connection) -> rusqlite::Result<()> {
    use rusqlite::functions::FunctionFlags;
    conn.create_scalar_function("ulower", 1, FunctionFlags::SQLITE_UTF8 | FunctionFlags::SQLITE_DETERMINISTIC, |ctx| {
        let s: Option<String> = ctx.get(0)?;
        Ok(s.map(|s| s.to_lowercase()))
    })
}

fn like(s: &str) -> String {
    s.replace('\\', "\\\\").replace('%', "\\%").replace('_', "\\_")
}

fn text_col(f: &str) -> Option<&'static str> {
    Some(match f {
        "title" => "r.title",
        "artist" => "r.artist",
        "album" => "r.album",
        "label" => "r.label",
        "genre" => "r.genre",
        "comment" => "r.comment",
        "comment2" => "r.comment2",
        "remixer" => "r.remixer",
        "producer" => "r.producer",
        "mix" => "r.mix",
        "catno" => "r.catalog_no",
        "keytext" => "r.key_text",
        "lyrics" => "r.lyrics",
        "release" => "r.release_name",
        "shelf" => "r.shelf",
        "format" => "r.format",
        _ => return None,
    })
}

fn num_col(f: &str) -> Option<&'static str> {
    Some(match f {
        "bpm" => "r.bpm",
        "rating" => "r.rating",
        "colour" => "r.colour",
        "plays" => "r.play_count",
        "year" => "r.year",
        "bitrate" => "r.bitrate_kbps",
        "loudness" => "r.loudness_lufs",
        "cues" => "(SELECT count(*) FROM cue c WHERE c.record = r.id)",
        "duration" => "(r.duration_frames * 1.0 / nullif(r.sample_rate, 0))",
        "key" => "r.key_index",
        "added" => "r.first_imported",
        "played" => "r.last_played",
        _ => return None,
    })
}

fn bool_cond(f: &str) -> Option<&'static str> {
    Some(match f {
        "analyzed" => "r.analyzed = 1",
        "locked" => "EXISTS (SELECT 1 FROM grid g WHERE g.record = r.id AND g.locked = 1)",
        "constant" => "EXISTS (SELECT 1 FROM grid g WHERE g.record = r.id AND g.kind = 'constant')",
        "missing" => "r.state = 'missing'",
        "edited" => "r.edited_fields <> '[]'",
        "stems" => "EXISTS (SELECT 1 FROM stem_cache s WHERE s.record = r.id)",
        "trellis" => "EXISTS (SELECT 1 FROM section s WHERE s.record = r.id AND s.owner = 'trellis')",
        "hotcue" => "EXISTS (SELECT 1 FROM cue c WHERE c.record = r.id AND c.kind = 'hot')",
        "playedmark" => "r.played_mark = 1",
        _ => return None,
    })
}

const WORD_COLS: [&str; 7] = ["r.title", "r.artist", "r.album", "r.label", "r.genre", "r.comment", "r.remixer"];

struct C<'a, 'b> {
    ctx: &'a Ctx<'b>,
    p: Vec<Value>,
    stack: Vec<String>,
}

impl C<'_, '_> {
    fn bind(&mut self, v: Value) -> String {
        self.p.push(v);
        format!("?{}", self.p.len())
    }

    fn expr(&mut self, e: &Expr) -> Result<String, CompileError> {
        Ok(match e {
            Expr::All(v) if v.is_empty() => "1".into(),
            Expr::Any(v) if v.is_empty() => "0".into(),
            Expr::All(v) => format!("({})", v.iter().map(|x| self.expr(x)).collect::<Result<Vec<_>, _>>()?.join(" AND ")),
            Expr::Any(v) => format!("({})", v.iter().map(|x| self.expr(x)).collect::<Result<Vec<_>, _>>()?.join(" OR ")),
            Expr::Not(x) => {
                if let Expr::Rule(r) = x.as_ref() {
                    if let Op::Contains(v) = &r.op {
                        if let Some(c) = text_col(r.field) {
                            let inner = self.contains_any(&[c], v);
                            return Ok(format!("NOT coalesce(({inner}), 0)"));
                        }
                    }
                    let sql = self.rule(r)?;
                    if let Some(rest) = sql.strip_prefix("r.id IN (") {
                        return Ok(format!("r.id NOT IN ({rest}"));
                    }
                    return Ok(format!("NOT coalesce(({sql}), 0)"));
                }
                format!("NOT {}", self.expr(x)?)
            }
            Expr::Rule(r) => format!("coalesce(({}), 0)", self.rule(r)?),
        })
    }

    fn contains_any(&mut self, cols: &[&str], v: &str) -> String {
        let pat = self.bind(Value::Text(format!("%{}%", like(&v.to_lowercase()))));
        format!("({})", cols.iter().map(|c| format!("ulower({c}) LIKE {pat} ESCAPE '\\'")).collect::<Vec<_>>().join(" OR "))
    }

    fn rule(&mut self, r: &Rule) -> Result<String, CompileError> {
        let f = r.field;
        Ok(match &r.op {
            Op::Words(w) | Op::Phrase(w) => {
                if w.chars().count() >= 3 {
                    // the trigram index (C1): a contains search on the seven text fields
                    let q = self.bind(Value::Text(format!("\"{}\"", w.replace('"', "\"\""))));
                    format!("r.id IN (SELECT rowid FROM record_fts WHERE record_fts MATCH {q})")
                } else {
                    self.contains_any(&WORD_COLS, w)
                }
            }
            Op::Contains(v) if f == "file" => {
                let pat = self.bind(Value::Text(format!("%{}%", like(&v.to_lowercase()))));
                format!("EXISTS (SELECT 1 FROM record_path p WHERE p.record = r.id AND ulower(p.rel_path) LIKE {pat} ESCAPE '\\')")
            }
            Op::Contains(v) => {
                let c = text_col(f).expect("a text field");
                if v.chars().count() >= 3
                    && matches!(f, "title" | "artist" | "album" | "label" | "genre" | "comment" | "remixer")
                {
                    let q = self.bind(Value::Text(format!("{f} : \"{}\"", v.replace('"', "\"\""))));
                    format!("r.id IN (SELECT rowid FROM record_fts WHERE record_fts MATCH {q})")
                } else {
                    self.contains_any(&[c], v)
                }
            }
            Op::Is(v) => {
                let c = text_col(f).expect("a text field");
                format!("ulower({c}) = {}", self.bind(Value::Text(v.to_lowercase())))
            }
            Op::StartsWith(v) => {
                let c = text_col(f).expect("a text field");
                format!("ulower({c}) LIKE {} ESCAPE '\\'", self.bind(Value::Text(format!("{}%", like(&v.to_lowercase())))))
            }
            Op::EndsWith(v) => {
                let c = text_col(f).expect("a text field");
                format!("ulower({c}) LIKE {} ESCAPE '\\'", self.bind(Value::Text(format!("%{}", like(&v.to_lowercase())))))
            }
            Op::InSet(v) => {
                let c = text_col(f).expect("a text field");
                let ps: Vec<String> = v.iter().map(|x| self.bind(Value::Text(x.to_lowercase()))).collect();
                format!("ulower({c}) IN ({})", ps.join(", "))
            }
            Op::Empty => match (text_col(f), num_col(f)) {
                (Some(c), _) => format!("coalesce({c}, '') = ''"),
                (_, Some(c)) => format!("{c} IS NULL"),
                _ => "0".into(),
            },
            Op::Num(cmp, x) => {
                let c = num_col(f).expect("a number field");
                let o = match cmp {
                    Cmp::Eq => "=",
                    Cmp::Lt => "<",
                    Cmp::Le => "<=",
                    Cmp::Gt => ">",
                    Cmp::Ge => ">=",
                };
                if *cmp == Cmp::Eq && (f == "bpm" || f == "loudness" || f == "duration") {
                    // "bpm:124" means 124.00 to 124.99 (a decimal tempo shows as its whole part)
                    let a = self.bind(Value::Real(x.floor()));
                    let b = self.bind(Value::Real(x.floor() + 1.0));
                    format!("({c} >= {a} AND {c} < {b})")
                } else {
                    format!("{c} {o} {}", self.bind(Value::Real(*x)))
                }
            }
            Op::Range(a, b) => {
                let c = num_col(f).expect("a number field");
                let (a, b) = (self.bind(Value::Real(*a)), self.bind(Value::Real(*b)));
                format!("{c} BETWEEN {a} AND {b}")
            }
            Op::NumSet(v) => {
                let c = num_col(f).expect("a number field");
                let ps: Vec<String> = v.iter().map(|x| self.bind(Value::Real(*x))).collect();
                format!("{c} IN ({})", ps.join(", "))
            }
            Op::TempoNear(b) => {
                // the tempo, and half and double time, each within the window
                let mut parts = Vec::new();
                for m in [1.0, 2.0, 0.5] {
                    let t = b * m;
                    let (lo, hi) = (self.bind(Value::Real(t * (1.0 - TEMPO_WINDOW))), self.bind(Value::Real(t * (1.0 + TEMPO_WINDOW))));
                    parts.push(format!("r.bpm BETWEEN {lo} AND {hi}"));
                }
                format!("({})", parts.join(" OR "))
            }
            Op::Key(k) => format!("r.key_index = {}", self.bind(Value::Integer(*k as i64))),
            Op::KeyHarmonic(k) => {
                let ps: Vec<String> = keys::harmonic(*k).into_iter().map(|x| self.bind(Value::Integer(x as i64))).collect();
                format!("r.key_index IN ({})", ps.join(", "))
            }
            Op::InLast(d) => {
                let c = num_col(f).expect("a date field");
                format!("{c} >= {}", self.bind(Value::Integer(self.ctx.now_ms - (d * DAY_MS as f64) as i64)))
            }
            Op::Before(t) => format!("{} < {}", num_col(f).expect("a date field"), self.bind(Value::Integer(*t))),
            // "after 2026-01-01": from the next day on
            Op::After(t) => format!("{} >= {}", num_col(f).expect("a date field"), self.bind(Value::Integer(*t + DAY_MS))),
            Op::Yes(b) => {
                let c = bool_cond(f).expect("a yes/no field");
                if *b { c.to_string() } else { format!("NOT ({c})") }
            }
            Op::HasTag(v) => {
                if let Some((g, t)) = v.split_once('/') {
                    let (g, t) = (self.bind(Value::Text(g.to_lowercase())), self.bind(Value::Text(t.to_lowercase())));
                    format!("EXISTS (SELECT 1 FROM record_tag rt JOIN tag t ON t.id = rt.tag JOIN tag_group g ON g.id = t.tag_group WHERE rt.record = r.id AND ulower(g.name) = {g} AND ulower(t.name) = {t})")
                } else {
                    let t = self.bind(Value::Text(v.to_lowercase()));
                    format!("EXISTS (SELECT 1 FROM record_tag rt JOIN tag t ON t.id = rt.tag WHERE rt.record = r.id AND ulower(t.name) = {t})")
                }
            }
            Op::InPlaylist(name) => self.playlist(name)?,
        })
    }

    fn playlist(&mut self, name: &str) -> Result<String, CompileError> {
        let p = (self.ctx.playlist)(name).ok_or_else(|| CompileError::NoSuchPlaylist(name.to_string()))?;
        match p.kind.as_str() {
            "smart" => {
                if self.stack.iter().any(|x| x.eq_ignore_ascii_case(&p.name)) {
                    let mut chain = self.stack.clone();
                    chain.push(p.name.clone());
                    return Err(CompileError::Cycle(chain));
                }
                if self.stack.len() >= MAX_PLAYLIST_DEPTH {
                    return Err(CompileError::TooDeep);
                }
                let text = p.rule.clone().unwrap_or_default();
                let (e, _) = crate::parse(&text).map_err(|e| CompileError::BadRule(p.name.clone(), e.why))?;
                self.stack.push(p.name.clone());
                let c = self.expr(&e)?;
                self.stack.pop();
                Ok(c)
            }
            "folder" => {
                // every list in the folder and the folders under it
                let id = self.bind(Value::Integer(p.id));
                Ok(format!("r.id IN (WITH RECURSIVE sub(id) AS (SELECT {id} UNION SELECT pl.id FROM playlist pl JOIN sub ON pl.parent = sub.id) SELECT pi.record FROM playlist_item pi WHERE pi.playlist IN (SELECT id FROM sub))"))
            }
            _ => {
                let id = self.bind(Value::Integer(p.id));
                Ok(format!("r.id IN (SELECT record FROM playlist_item WHERE playlist = {id})"))
            }
        }
    }
}

/// Compile a tree. `top`: the smart list being compiled (its own name starts the cycle check).
pub fn compile(e: &Expr, ctx: &Ctx, top: Option<&str>) -> Result<Sql, CompileError> {
    let mut c = C { ctx, p: Vec::new(), stack: top.map(|t| vec![t.to_string()]).unwrap_or_default() };
    let cond = c.expr(e)?;
    Ok(Sql { cond, params: c.p })
}

/// The ids of the records a condition selects, sorted by title (for tests and the CLI).
pub fn run(conn: &rusqlite::Connection, sql: &Sql) -> rusqlite::Result<Vec<i64>> {
    let q = format!("SELECT r.id FROM record r WHERE {} ORDER BY r.id", sql.cond);
    let mut s = conn.prepare(&q)?;
    let rows = s.query_map(rusqlite::params_from_iter(sql.params.iter()), |r| r.get(0))?;
    rows.collect()
}
