//! Traktor's smart-list expressions in Crate's own search grammar, where the grammar can say the same thing. A list whose expression cannot be
//! put across is not guessed at: the import keeps the expression on a plain list and the tree marks it "not supported".
//! Said: `$RATING op N`, `$BPM op N`, `$PLAYCOUNT op N`, `$IMPORTDATE >= DAYS_AGO(N) | WEEKS_AGO(N) | MONTHS_AGO(N)`,
//! `$ARTIST|$TITLE|$ALBUM|$GENRE contains "x"`, several joined by `&&` or `AND`.

fn num_op(field: &str, op: &str, n: &str) -> Option<String> {
    n.parse::<f64>().ok()?;
    Some(match op {
        "==" => format!("{field}:{n}"),
        ">" | "<" | ">=" | "<=" => format!("{field}:{op}{n}"),
        _ => return None,
    })
}

fn clause(c: &str) -> Option<String> {
    let mut c = c.trim();
    if c.starts_with('(') && c.ends_with(')') {
        c = c[1..c.len() - 1].trim();
    }
    let (field, rest) = c.strip_prefix('$')?.split_once(char::is_whitespace)?;
    let rest = rest.trim();
    match field.to_ascii_uppercase().as_str() {
        "RATING" | "BPM" | "PLAYCOUNT" => {
            let (op, n) = rest.split_once(char::is_whitespace)?;
            let name = match field.to_ascii_uppercase().as_str() {
                "RATING" => "rating",
                "BPM" => "bpm",
                _ => "plays",
            };
            num_op(name, op, n.trim())
        }
        "IMPORTDATE" => {
            let (op, f) = rest.split_once(char::is_whitespace)?;
            if op != ">=" && op != ">" {
                return None;
            }
            let f = f.trim().to_ascii_uppercase();
            let (unit, n) = if let Some(x) = f.strip_prefix("MONTHS_AGO(") {
                ('m', x)
            } else if let Some(x) = f.strip_prefix("WEEKS_AGO(") {
                ('w', x)
            } else if let Some(x) = f.strip_prefix("DAYS_AGO(") {
                ('d', x)
            } else {
                return None;
            };
            let n: u32 = n.strip_suffix(')')?.trim().parse().ok()?;
            Some(format!("added:{n}{unit}"))
        }
        "ARTIST" | "TITLE" | "ALBUM" | "GENRE" => {
            let (op, text) = rest.split_once(char::is_whitespace)?;
            if !op.eq_ignore_ascii_case("contains") {
                return None;
            }
            let t = text.trim().trim_matches('"');
            if t.is_empty() || t.contains('"') {
                return None;
            }
            Some(format!("{}:\"{}\"", field.to_ascii_lowercase(), t))
        }
        _ => None,
    }
}

/// The rule in Crate's grammar, or None when any part of the expression cannot be said in it.
pub fn translate(expr: &str) -> Option<String> {
    let expr = expr.split_once("QUERY=").map(|(_, q)| q).unwrap_or(expr);
    let e = expr.replace("&&", " AND ");
    let mut parts = Vec::new();
    for p in e.split(" AND ") {
        parts.push(clause(p)?);
    }
    let rule = parts.join(" ");
    if rule.is_empty() {
        return None;
    }
    combine_library::parse_query(&rule).ok().map(|p| p.canonical)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::nml::reader::{read_nml, NmlNode, NodeKind};

    fn smart(nodes: &[NmlNode], out: &mut Vec<(String, String)>) {
        for n in nodes {
            if n.kind == NodeKind::Smart {
                out.push((n.name.clone(), n.expression.clone().unwrap_or_default()));
            }
            smart(&n.children, out);
        }
    }

    #[test]
    fn real_smart_list_entries_translate_only_what_their_own_expression_says() {
        let src = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("tests").join("fixtures").join("collection-small.nml");
        let (tree, _) = read_nml(std::io::BufReader::new(std::fs::File::open(src).unwrap()), |_| {});
        let mut found = Vec::new();
        smart(&tree, &mut found);
        assert_eq!(found.len(), 3, "{found:?}");
        let get = |n: &str| found.iter().find(|f| f.0 == n).unwrap().1.clone();
        // "$PLAYED == TRUE" is Traktor's play history for the session: nothing in Crate's grammar says that
        assert_eq!(translate(&get("Played in this session")), None);
        assert_eq!(translate(&get("Recently added")).as_deref(), Some("added:30d"));
        assert_eq!(translate(&get("Top rated tracks")).as_deref(), Some("rating:5"));
    }

    #[test]
    fn operators_and_joins_are_read_as_written_and_anything_else_is_left_alone() {
        assert_eq!(translate("$RATING >= 4 && $BPM > 120").as_deref(), Some("rating:>=4 bpm:>120"));
        assert!(translate("$IMPORTDATE >= DAYS_AGO(7)").unwrap().contains("added:7d"));
        assert!(translate("$ANALYZED == TRUE").is_none());
        assert!(translate("$RATING == 5 || $BPM > 3").is_none());
        assert!(translate("").is_none());
    }
}