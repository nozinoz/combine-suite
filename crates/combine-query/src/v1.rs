//! Harvesta 1's smartlists into the grammar (crate-record.md 6.3): its 31 fields and 14
//! operators, a flat "match all" or "match any" list. Each maps with no loss, except the two v1
//! fields that are session state, not library data; those are reported and kept as raw text
//! (the migration keeps them in `extra`).

use crate::{field, Cmp, Expr, Op, Rule};

/// v1 field name to the grammar's field. None: no library field (reported).
pub fn field_of(v1: &str) -> Option<&'static str> {
    Some(match v1 {
        "Analysis Lock" => "locked",
        "Analyzed status" => "analyzed",
        "Artist" => "artist",
        "BPM" => "bpm",
        "Bitrate" => "bitrate",
        "Catalog No." => "catno",
        "Color" => "colour",
        "Comment" => "comment",
        "Comment2" => "comment2",
        "Content Type" => "format",
        "File Availability" => "missing",
        "File Name" | "File Path" => "file",
        "Genre" => "genre",
        "Import Date" => "added",
        "Key" => "key",
        "Key Text" => "keytext",
        "Label" => "label",
        "Last Played Date" => "played",
        "Lyrics" => "lyrics",
        "Mix" => "mix",
        "Play Count" => "plays",
        "Producer" => "producer",
        "Rating" => "rating",
        "Release" => "release",
        "Release Date" => "year",
        "Remixer" => "remixer",
        "Time" => "duration",
        "Title" => "title",
        // session state or the source of the file: nothing in the library to match on
        "Played This Session" | "Media Source" => return None,
        _ => return None,
    })
}

#[derive(Debug, PartialEq)]
pub struct Unmapped {
    pub rule: String,
    pub why: String,
}

/// One v1 rule (field, operator, value) to the grammar.
pub fn rule(f: &str, op: &str, v: &str) -> Result<Expr, Unmapped> {
    let un = |why: &str| Unmapped { rule: format!("{f} {op} {v}"), why: why.into() };
    let name = field_of(f).ok_or_else(|| un("session state, not library data"))?;
    let (name, kind) = field(name).ok_or_else(|| un("no such field"))?;
    let text = format!("{name}:");
    let r = |op: Op| Expr::Rule(Rule { field: name, op });
    // the value as the grammar reads it for this field
    let parse = |val: &str| -> Result<Expr, Unmapped> {
        crate::parse(&format!("{text}{}", if val.contains(' ') { format!("\"{val}\"") } else { val.to_string() })).map(|(e, _)| e).map_err(|e| un(&e.why))
    };
    let num = |s: &str| -> Result<f64, Unmapped> {
        if kind == crate::Kind::Duration { crate::duration(s) } else { s.trim().parse().ok() }.ok_or_else(|| un("not a number"))
    };
    let e = match op {
        "contains" => r(Op::Contains(v.to_string())),
        "does not contain" => Expr::Not(Box::new(r(Op::Contains(v.to_string())))),
        "is" => match kind {
            crate::Kind::Text => r(Op::Is(v.to_string())),
            crate::Kind::Num | crate::Kind::Duration => r(Op::Num(Cmp::Eq, num(v)?)),
            _ => parse(v)?,
        },
        "is not" => Expr::Not(Box::new(rule(f, "is", v)?)),
        "starts with" => r(Op::StartsWith(v.to_string())),
        "ends with" => r(Op::EndsWith(v.to_string())),
        "is less than" => r(Op::Num(Cmp::Lt, num(v)?)),
        "is greater than" => r(Op::Num(Cmp::Gt, num(v)?)),
        "is in range" => {
            let (a, b) = v.split_once('-').ok_or_else(|| un("a range is a-b"))?;
            let (a, b) = (num(a)?, num(b)?);
            r(Op::Range(a.min(b), a.max(b)))
        }
        // "File Availability yes" means the file is there: not missing
        "yes" => r(Op::Yes(name != "missing")),
        "no" => r(Op::Yes(name == "missing")),
        "is before" => r(Op::Before(crate::date(v).ok_or_else(|| un("a date is YYYY-MM-DD"))?)),
        "is after" => r(Op::After(crate::date(v).ok_or_else(|| un("a date is YYYY-MM-DD"))?)),
        "in the last (days)" => r(Op::InLast(num(v)?)),
        _ => return Err(un("unknown operator")),
    };
    Ok(e)
}

/// A whole v1 smartlist: match all or any, then its rules. Returns the tree, its canonical text
/// (the rule Crate stores) and the rules that did not map.
pub fn smartlist(match_all: bool, rules: &[(&str, &str, &str)]) -> (Expr, String, Vec<Unmapped>) {
    let mut kids = Vec::new();
    let mut bad = Vec::new();
    for (f, op, v) in rules {
        match rule(f, op, v) {
            Ok(e) => kids.push(e),
            Err(u) => bad.push(u),
        }
    }
    let e = if match_all { Expr::All(kids) } else { Expr::Any(kids) };
    let t = crate::to_text(&e);
    (e, t, bad)
}
