//! V2-C6: Crate's search grammar and smart-playlist compiler (V2-010, V2-011, IR-005, IR-036,
//! IR-037, crate-record.md 3.10).
//!
//! One grammar everywhere: the search box, the browser panel, and smart playlists, whose stored
//! rule is the search text in its canonical form (IR-037). The parser makes a rule tree (groups
//! `all`, `any`, `none` of rules, nesting at most 8 deep, crate-record.md 3.10) and the chips the
//! screen shows; the compiler turns the tree into one parameterised SQL condition on the Crate
//! schema: field names come only from the fixed table below, values are always bound.
//!
//! ## The grammar
//!
//! | Write | Means |
//! |---|---|
//! | `deep house` | every word somewhere in title, artist, album, label, genre, comment or remixer |
//! | `"deep house"` | the phrase |
//! | `artist:kerri` | the field contains it |
//! | `artist:=Moodymann` | the field is exactly it (case ignored) |
//! | `title:^Call` / `title:Night$` | starts with / ends with |
//! | `genre:""` / `-genre:""` | the field is empty / is not empty |
//! | `genre:house,techno` | the field is one of these (in set) |
//! | `bpm:124` `bpm:120-126` `bpm:>120` `bpm:<=126` | number equal, in range, greater, at most |
//! | `duration:5:00-7:30` | durations as m:ss or seconds |
//! | `~bpm:100` | tempo window: plus or minus 6 % (pitch range 8 % x search range 75 %), half and double time too |
//! | `key:8A` `key:Am` `key:1m` | the key (Camelot, musical or Open Key) |
//! | `~key:8A` | harmonic: the key, one step either way, and the relative major or minor |
//! | `added:30d` `played:2w` `added:>2026-01-01` `played:<2025-06-01` | in the last N days (d, w, m = 30 d, y = 365 d) / after / before a date |
//! | `analyzed:yes` `locked:no` `constant:yes` `missing:yes` `stems:yes` `trellis:yes` `hotcue:yes` `edited:yes` | yes / no fields |
//! | `crate:Saturday` `tag:Peak` `tag:Mood/Happy` | in that playlist (a smart one included, checked for cycles) / has that tag (or group/tag) |
//! | `-x` | not x (a word, a field rule or a group) |
//! | `a OR b` | either (AND binds tighter: `a b OR c` is `(a b) OR c`) |
//! | `( ... )` | a group |

pub mod compile;
pub mod keys;
pub mod v1;

use std::fmt::Write as _;

/// Groups may nest at most this deep (crate-record.md 3.10).
pub const MAX_DEPTH: usize = 8;

#[derive(Clone, Debug, PartialEq)]
pub enum Expr {
    All(Vec<Expr>),
    Any(Vec<Expr>),
    Not(Box<Expr>),
    Rule(Rule),
}

#[derive(Clone, Debug, PartialEq)]
pub struct Rule {
    /// A field from `FIELDS`, or "" for free words.
    pub field: &'static str,
    pub op: Op,
}

#[derive(Clone, Debug, PartialEq)]
pub enum Op {
    Words(String),
    Phrase(String),
    Contains(String),
    Is(String),
    StartsWith(String),
    EndsWith(String),
    Empty,
    InSet(Vec<String>),
    Num(Cmp, f64),
    Range(f64, f64),
    NumSet(Vec<f64>),
    TempoNear(f64),
    Key(u8),
    KeyHarmonic(u8),
    /// In the last N days.
    InLast(f64),
    /// Before / after a date (UTC ms).
    Before(i64),
    After(i64),
    Yes(bool),
    InPlaylist(String),
    HasTag(String),
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Cmp {
    Eq,
    Lt,
    Le,
    Gt,
    Ge,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Kind {
    Text,
    Num,
    Duration,
    Date,
    Bool,
    Key,
    Playlist,
    Tag,
}

/// The fields: name, kind, and the other names a user may type.
pub const FIELDS: &[(&str, Kind, &[&str])] = &[
    ("title", Kind::Text, &["t"]),
    ("artist", Kind::Text, &["a"]),
    ("album", Kind::Text, &[]),
    ("label", Kind::Text, &[]),
    ("genre", Kind::Text, &["g"]),
    ("comment", Kind::Text, &[]),
    ("comment2", Kind::Text, &[]),
    ("remixer", Kind::Text, &[]),
    ("producer", Kind::Text, &[]),
    ("mix", Kind::Text, &[]),
    ("catno", Kind::Text, &["catalog"]),
    ("keytext", Kind::Text, &[]),
    ("lyrics", Kind::Text, &[]),
    ("release", Kind::Text, &[]),
    ("file", Kind::Text, &["path"]),
    ("shelf", Kind::Text, &[]),
    ("format", Kind::Text, &[]),
    ("bpm", Kind::Num, &["tempo"]),
    ("rating", Kind::Num, &["stars"]),
    ("colour", Kind::Num, &["color"]),
    ("plays", Kind::Num, &["playcount"]),
    ("year", Kind::Num, &[]),
    ("bitrate", Kind::Num, &[]),
    ("loudness", Kind::Num, &[]),
    ("cues", Kind::Num, &[]),
    ("duration", Kind::Duration, &["time", "length"]),
    ("key", Kind::Key, &[]),
    ("added", Kind::Date, &["imported"]),
    ("played", Kind::Date, &["lastplayed"]),
    ("analyzed", Kind::Bool, &[]),
    ("locked", Kind::Bool, &[]),
    ("constant", Kind::Bool, &[]),
    ("missing", Kind::Bool, &[]),
    ("edited", Kind::Bool, &[]),
    ("stems", Kind::Bool, &[]),
    ("trellis", Kind::Bool, &[]),
    ("hotcue", Kind::Bool, &[]),
    ("playedmark", Kind::Bool, &["checked"]),
    ("crate", Kind::Playlist, &["playlist", "in"]),
    ("tag", Kind::Tag, &["mytag"]),
];

pub fn field(name: &str) -> Option<(&'static str, Kind)> {
    let n = name.to_ascii_lowercase();
    FIELDS.iter().find(|(f, _, alias)| *f == n || alias.contains(&n.as_str())).map(|(f, k, _)| (*f, *k))
}

/// A chip on screen: where the part is in the text, and what it means.
#[derive(Clone, Debug, PartialEq)]
pub struct Chip {
    pub start: usize,
    pub end: usize,
    pub label: String,
    pub negated: bool,
}

#[derive(Debug, PartialEq)]
pub struct ParseError {
    pub at: usize,
    pub why: String,
}

// ---- tokens -------------------------------------------------------------------------------

#[derive(Clone, Debug, PartialEq)]
enum Tok {
    Open,
    Close,
    Or,
    /// A term, with its byte span and whether `-` (not) and `~` (near) were in front.
    Term { text: String, quoted_value: bool, neg: bool, near: bool, start: usize, end: usize },
}

fn lex(s: &str) -> Result<Vec<Tok>, ParseError> {
    let b: Vec<(usize, char)> = s.char_indices().collect();
    let mut out = Vec::new();
    let mut i = 0;
    while i < b.len() {
        let (pos, c) = b[i];
        if c.is_whitespace() {
            i += 1;
            continue;
        }
        if c == '(' {
            out.push(Tok::Open);
            i += 1;
            continue;
        }
        if c == ')' {
            out.push(Tok::Close);
            i += 1;
            continue;
        }
        let start = pos;
        let mut neg = false;
        let mut near = false;
        while i < b.len() && (b[i].1 == '-' || b[i].1 == '~') {
            // a leading "-" or "~" only counts in front of something
            if i + 1 >= b.len() || b[i + 1].1.is_whitespace() {
                break;
            }
            if b[i].1 == '-' {
                neg = !neg;
            } else {
                near = true;
            }
            i += 1;
        }
        // "-(" negates a group
        if neg && i < b.len() && b[i].1 == '(' {
            out.push(Tok::Term { text: String::new(), quoted_value: false, neg: true, near: false, start, end: start + 1 });
            continue;
        }
        let mut text = String::new();
        let mut quoted_value = false;
        while i < b.len() {
            let c = b[i].1;
            if c == '"' {
                // a quoted part: to the closing quote, kept verbatim
                let open_at = b[i].0;
                i += 1;
                let mut q = String::new();
                let mut closed = false;
                while i < b.len() {
                    if b[i].1 == '"' {
                        closed = true;
                        i += 1;
                        break;
                    }
                    q.push(b[i].1);
                    i += 1;
                }
                if !closed {
                    return Err(ParseError { at: open_at, why: "a quote is not closed".into() });
                }
                if text.is_empty() {
                    text.push('"');
                    text.push_str(&q);
                    text.push('"');
                } else {
                    let after_colon = text.ends_with(':');
                    text.push_str(&q);
                    if after_colon {
                        quoted_value = true;
                    }
                    if q.is_empty() {
                        text.push('\u{0}'); // field:"" (empty)
                    }
                }
                continue;
            }
            if c.is_whitespace() || c == '(' || c == ')' {
                break;
            }
            if quoted_value && c == '$' {
                quoted_value = false;
            }
            text.push(c);
            i += 1;
        }
        let end = if i < b.len() { b[i].0 } else { s.len() };
        if text == "OR" && !neg && !near {
            out.push(Tok::Or);
        } else if text.is_empty() {
            return Err(ParseError { at: start, why: "\"-\" or \"~\" with nothing after it".into() });
        } else {
            out.push(Tok::Term { text, quoted_value, neg, near, start, end });
        }
    }
    Ok(out)
}

// ---- values -------------------------------------------------------------------------------

fn num(s: &str) -> Option<f64> {
    s.trim().parse::<f64>().ok().filter(|x| x.is_finite())
}

/// Seconds from "m:ss", "h:mm:ss" or plain seconds.
pub fn duration(s: &str) -> Option<f64> {
    let p: Vec<&str> = s.trim().split(':').collect();
    let mut t = 0.0;
    for x in &p {
        t = t * 60.0 + num(x)?;
    }
    (p.len() <= 3).then_some(t)
}

/// A date "YYYY-MM-DD" as UTC ms at midnight.
pub fn date(s: &str) -> Option<i64> {
    let p: Vec<&str> = s.trim().split('-').collect();
    if p.len() != 3 {
        return None;
    }
    let (y, m, d): (i64, i64, i64) = (p[0].parse().ok()?, p[1].parse().ok()?, p[2].parse().ok()?);
    if !(1..=12).contains(&m) || !(1..=31).contains(&d) {
        return None;
    }
    // days from 1970-01-01 (civil from days, Howard Hinnant's algorithm)
    let (y2, m2) = if m <= 2 { (y - 1, m + 9) } else { (y, m - 3) };
    let era = y2.div_euclid(400);
    let yoe = y2 - era * 400;
    let doy = (153 * m2 + 2) / 5 + d - 1;
    let doe = yoe * 365 + yoe / 4 - yoe / 100 + doy;
    Some((era * 146_097 + doe - 719_468) * 86_400_000)
}

fn days(s: &str) -> Option<f64> {
    let s = s.trim().to_ascii_lowercase();
    let (n, unit) = s.split_at(s.find(|c: char| c.is_ascii_alphabetic()).unwrap_or(s.len()));
    let n = num(n)?;
    Some(n * match unit {
        "" | "d" => 1.0,
        "w" => 7.0,
        "m" => 30.0,
        "y" => 365.0,
        _ => return None,
    })
}

fn yes(s: &str) -> Option<bool> {
    match s.trim().to_ascii_lowercase().as_str() {
        "yes" | "y" | "true" | "1" | "on" => Some(true),
        "no" | "n" | "false" | "0" | "off" => Some(false),
        _ => None,
    }
}

/// A range "a-b" (also with m:ss on both sides). A leading "-" belongs to the number.
fn range(v: &str, f: impl Fn(&str) -> Option<f64>) -> Option<(f64, f64)> {
    let k = v.char_indices().skip(1).find(|&(_, c)| c == '-').map(|(i, _)| i)?;
    let (a, b) = (f(&v[..k])?, f(&v[k + 1..])?);
    Some((a.min(b), a.max(b)))
}

fn field_rule(f: &'static str, kind: Kind, v: &str, quoted: bool, near: bool, at: usize) -> Result<Rule, ParseError> {
    let bad = |why: String| ParseError { at, why };
    let empty = v == "\u{0}";
    if empty {
        return if matches!(kind, Kind::Text | Kind::Num | Kind::Duration | Kind::Date | Kind::Key) {
            Ok(Rule { field: f, op: Op::Empty })
        } else {
            Err(bad(format!("{f} cannot be empty")))
        };
    }
    if near && !matches!(kind, Kind::Num | Kind::Key) {
        return Err(bad(format!("~ works on bpm and key, not {f}")));
    }
    let op = match kind {
        Kind::Text => {
            if quoted {
                Op::Contains(v.to_string())
            } else if let Some(x) = v.strip_prefix('=') {
                Op::Is(x.to_string())
            } else if let Some(x) = v.strip_prefix('^') {
                Op::StartsWith(x.to_string())
            } else if let Some(x) = v.strip_suffix('$').filter(|x| !x.is_empty()) {
                Op::EndsWith(x.to_string())
            } else if v.contains(',') {
                Op::InSet(v.split(',').map(|x| x.trim().to_string()).filter(|x| !x.is_empty()).collect())
            } else {
                Op::Contains(v.to_string())
            }
        }
        Kind::Num | Kind::Duration => {
            let conv = |x: &str| if kind == Kind::Duration { duration(x) } else { num(x) };
            if near {
                if f != "bpm" {
                    return Err(bad(format!("~ works on bpm and key, not {f}")));
                }
                Op::TempoNear(conv(v).ok_or_else(|| bad(format!("~bpm takes a tempo, not \"{v}\"")))?)
            } else if let Some(x) = v.strip_prefix(">=") {
                Op::Num(Cmp::Ge, conv(x).ok_or_else(|| bad(format!("not a number: {x}")))?)
            } else if let Some(x) = v.strip_prefix("<=") {
                Op::Num(Cmp::Le, conv(x).ok_or_else(|| bad(format!("not a number: {x}")))?)
            } else if let Some(x) = v.strip_prefix('>') {
                Op::Num(Cmp::Gt, conv(x).ok_or_else(|| bad(format!("not a number: {x}")))?)
            } else if let Some(x) = v.strip_prefix('<') {
                Op::Num(Cmp::Lt, conv(x).ok_or_else(|| bad(format!("not a number: {x}")))?)
            } else if let Some((a, b)) = range(v, conv) {
                Op::Range(a, b)
            } else if v.contains(',') {
                Op::NumSet(v.split(',').map(|x| conv(x).ok_or_else(|| bad(format!("not a number: {x}")))).collect::<Result<_, _>>()?)
            } else {
                Op::Num(Cmp::Eq, conv(v.trim_start_matches('=')).ok_or_else(|| bad(format!("{f} takes a number, not \"{v}\"")))?)
            }
        }
        Kind::Key => {
            let k = keys::parse_key(v).ok_or_else(|| bad(format!("not a key: \"{v}\" (try 8A, Am or 1m)")))?;
            if near { Op::KeyHarmonic(k) } else { Op::Key(k) }
        }
        Kind::Date => {
            if let Some(x) = v.strip_prefix('>') {
                Op::After(date(x).ok_or_else(|| bad(format!("a date is YYYY-MM-DD, not {x}")))?)
            } else if let Some(x) = v.strip_prefix('<') {
                Op::Before(date(x).ok_or_else(|| bad(format!("a date is YYYY-MM-DD, not {x}")))?)
            } else {
                Op::InLast(days(v).ok_or_else(|| bad(format!("{f} takes 30d, 2w, 6m, 1y, >YYYY-MM-DD or <YYYY-MM-DD, not \"{v}\"")))?)
            }
        }
        Kind::Bool => Op::Yes(yes(v).ok_or_else(|| bad(format!("{f} takes yes or no, not \"{v}\"")))?),
        Kind::Playlist => Op::InPlaylist(v.to_string()),
        Kind::Tag => Op::HasTag(v.to_string()),
    };
    Ok(Rule { field: f, op })
}

fn term(text: &str, quoted: bool, near: bool, at: usize) -> Result<Rule, ParseError> {
    if let Some(p) = text.strip_prefix('"').and_then(|x| x.strip_suffix('"')) {
        return Ok(Rule { field: "", op: Op::Phrase(p.to_string()) });
    }
    if let Some((name, v)) = text.split_once(':') {
        if let Some((f, kind)) = field(name) {
            if v.is_empty() {
                return Err(ParseError { at, why: format!("{f}: needs a value") });
            }
            return field_rule(f, kind, v, quoted, near, at);
        }
        // "word:with:colons" that names no field is a word
    }
    if near {
        return Err(ParseError { at, why: "~ goes in front of bpm: or key:".into() });
    }
    Ok(Rule { field: "", op: Op::Words(text.to_string()) })
}

// ---- the parser ---------------------------------------------------------------------------

struct P {
    toks: Vec<Tok>,
    i: usize,
    chips: Vec<Chip>,
}

impl P {
    // or := and ("OR" and)*
    fn or(&mut self, depth: usize) -> Result<Expr, ParseError> {
        let mut parts = vec![self.and(depth)?];
        while self.toks.get(self.i) == Some(&Tok::Or) {
            self.i += 1;
            parts.push(self.and(depth)?);
        }
        Ok(if parts.len() == 1 { parts.pop().unwrap() } else { Expr::Any(parts) })
    }
    // and := unit+
    fn and(&mut self, depth: usize) -> Result<Expr, ParseError> {
        let mut parts = Vec::new();
        while let Some(t) = self.toks.get(self.i) {
            match t {
                Tok::Or | Tok::Close => break,
                _ => parts.push(self.unit(depth)?),
            }
        }
        if parts.is_empty() {
            return Err(ParseError { at: 0, why: "OR, or a group, with nothing on one side".into() });
        }
        Ok(if parts.len() == 1 { parts.pop().unwrap() } else { Expr::All(parts) })
    }
    fn unit(&mut self, depth: usize) -> Result<Expr, ParseError> {
        match self.toks.get(self.i).cloned() {
            Some(Tok::Open) => {
                if depth + 1 > MAX_DEPTH {
                    return Err(ParseError { at: 0, why: format!("groups nest at most {MAX_DEPTH} deep") });
                }
                self.i += 1;
                let e = self.or(depth + 1)?;
                if self.toks.get(self.i) != Some(&Tok::Close) {
                    return Err(ParseError { at: 0, why: "a ( is not closed".into() });
                }
                self.i += 1;
                Ok(e)
            }
            Some(Tok::Term { text, neg: true, start, .. }) if text.is_empty() => {
                // -( group )
                self.i += 1;
                let _ = start;
                Ok(Expr::Not(Box::new(self.unit(depth)?)))
            }
            Some(Tok::Term { text, quoted_value, neg, near, start, end }) => {
                self.i += 1;
                let r = term(&text, quoted_value, near, start)?;
                self.chips.push(Chip { start, end, label: label(&r), negated: neg });
                let e = Expr::Rule(r);
                Ok(if neg { Expr::Not(Box::new(e)) } else { e })
            }
            Some(Tok::Close) => Err(ParseError { at: 0, why: "a ) with no (".into() }),
            _ => Err(ParseError { at: 0, why: "something is missing".into() }),
        }
    }
}

/// Parse search text (or a stored rule) into its tree and its chips. Empty text matches all.
pub fn parse(s: &str) -> Result<(Expr, Vec<Chip>), ParseError> {
    let toks = lex(s)?;
    if toks.is_empty() {
        return Ok((Expr::All(vec![]), vec![]));
    }
    let mut p = P { toks, i: 0, chips: Vec::new() };
    let e = p.or(0)?;
    if p.i < p.toks.len() {
        return Err(ParseError { at: 0, why: "a ) with no (".into() });
    }
    Ok((e, p.chips))
}

fn label(r: &Rule) -> String {
    let mut s = String::new();
    write_rule(&mut s, r);
    s
}

// ---- the canonical text (what a smart playlist stores) ------------------------------------

fn q(s: &str) -> String {
    if s.is_empty() || s.chars().any(|c| c.is_whitespace() || "()\"".contains(c)) || s == "OR" || s.starts_with('-') || s.starts_with('~') {
        format!("\"{}\"", s.replace('"', ""))
    } else {
        s.to_string()
    }
}

fn n(x: f64) -> String {
    if x.fract() == 0.0 && x.abs() < 1e15 { format!("{}", x as i64) } else { format!("{x}") }
}

fn ymd(ms: i64) -> String {
    let z = ms.div_euclid(86_400_000) + 719_468;
    let era = z.div_euclid(146_097);
    let doe = z - era * 146_097;
    let yoe = (doe - doe / 1460 + doe / 36_524 - doe / 146_096) / 365;
    let y = yoe + era * 400;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let d = doy - (153 * mp + 2) / 5 + 1;
    let m = if mp < 10 { mp + 3 } else { mp - 9 };
    format!("{:04}-{:02}-{:02}", if m <= 2 { y + 1 } else { y }, m, d)
}

fn write_rule(s: &mut String, r: &Rule) {
    let f = r.field;
    let _ = match &r.op {
        Op::Words(w) => write!(s, "{}", q(w)),
        Op::Phrase(p) => write!(s, "\"{p}\""),
        Op::Contains(v) => write!(s, "{f}:{}", q(v)),
        Op::Is(v) => write!(s, "{f}:={}", q(v)),
        Op::StartsWith(v) => write!(s, "{f}:^{}", q(v)),
        Op::EndsWith(v) => write!(s, "{f}:{}$", q(v)),
        Op::Empty => write!(s, "{f}:\"\""),
        Op::InSet(v) => write!(s, "{f}:{}", v.iter().map(|x| q(x)).collect::<Vec<_>>().join(",")),
        Op::Num(c, x) => {
            let x = if f == "duration" { format!("{}:{:02}", (*x as i64) / 60, (*x as i64) % 60) } else { n(*x) };
            write!(s, "{f}:{}{x}", match c {
                Cmp::Eq => "",
                Cmp::Lt => "<",
                Cmp::Le => "<=",
                Cmp::Gt => ">",
                Cmp::Ge => ">=",
            })
        }
        Op::Range(a, b) => {
            if f == "duration" {
                write!(s, "{f}:{}:{:02}-{}:{:02}", (*a as i64) / 60, (*a as i64) % 60, (*b as i64) / 60, (*b as i64) % 60)
            } else {
                write!(s, "{f}:{}-{}", n(*a), n(*b))
            }
        }
        Op::NumSet(v) => write!(s, "{f}:{}", v.iter().map(|x| n(*x)).collect::<Vec<_>>().join(",")),
        Op::TempoNear(x) => write!(s, "~{f}:{}", n(*x)),
        Op::Key(k) => {
            let (num, l) = keys::camelot(*k);
            write!(s, "{f}:{num}{l}")
        }
        Op::KeyHarmonic(k) => {
            let (num, l) = keys::camelot(*k);
            write!(s, "~{f}:{num}{l}")
        }
        Op::InLast(d) => write!(s, "{f}:{}d", n(*d)),
        Op::Before(t) => write!(s, "{f}:<{}", ymd(*t)),
        Op::After(t) => write!(s, "{f}:>{}", ymd(*t)),
        Op::Yes(b) => write!(s, "{f}:{}", if *b { "yes" } else { "no" }),
        Op::InPlaylist(v) => write!(s, "{f}:{}", q(v)),
        Op::HasTag(v) => write!(s, "{f}:{}", q(v)),
    };
}

/// The canonical text of a tree: `parse(to_text(e))` gives `e` back.
pub fn to_text(e: &Expr) -> String {
    fn go(e: &Expr, s: &mut String, _top: bool) {
        match e {
            Expr::Rule(r) => write_rule(s, r),
            Expr::Not(x) => {
                s.push('-');
                match &**x {
                    Expr::Rule(_) => go(x, s, false),
                    _ => {
                        s.push('(');
                        go(x, s, true);
                        s.push(')');
                    }
                }
            }
            Expr::All(v) => {
                for (i, x) in v.iter().enumerate() {
                    if i > 0 {
                        s.push(' ');
                    }
                    // a group inside a group keeps its parentheses, so the text parses back to the same tree
                    let paren = matches!(x, Expr::Any(_) | Expr::All(_));
                    if paren {
                        s.push('(');
                    }
                    go(x, s, false);
                    if paren {
                        s.push(')');
                    }
                }
            }
            Expr::Any(v) => {
                for (i, x) in v.iter().enumerate() {
                    if i > 0 {
                        s.push_str(" OR ");
                    }
                    let paren = matches!(x, Expr::Any(_));
                    if paren {
                        s.push('(');
                    }
                    go(x, s, false);
                    if paren {
                        s.push(')');
                    }
                }
            }
        }
    }
    let mut s = String::new();
    go(e, &mut s, true);
    s
}

/// How deep the groups go.
pub fn depth(e: &Expr) -> usize {
    match e {
        Expr::Rule(_) => 0,
        Expr::Not(x) => depth(x),
        Expr::All(v) | Expr::Any(v) => 1 + v.iter().map(depth).max().unwrap_or(0),
    }
}

#[cfg(test)]
mod tests;

#[cfg(test)]
mod roundtrip_tests {
    use super::*;

    #[test]
    fn quoted_field_operators_roundtrip() {
        for q in [
            "genre:=\"Deep House\"",
            "genre:=\"House, Techno\"",
            "genre:^\"Deep House\"",
            "genre:\"Deep House\"$",
        ] {
            let parsed = parse(q).unwrap_or_else(|e| panic!("parse {q}: {e:?}"));
            let written = to_text(&parsed.0);
            let reparsed = parse(&written).unwrap_or_else(|e| panic!("reparse {written}: {e:?}"));
            assert_eq!(parsed.0, reparsed.0, "roundtrip mismatch for {q}");
        }
        let lit = parse("genre:\"=literal\"").unwrap();
        assert_eq!(lit.0, Expr::Rule(Rule { field: "genre".into(), op: Op::Contains("=literal".into()) }));
    }
}
