//! Want list store for Combine Crate (`%LOCALAPPDATA%\Combine\wantlist.json`, honoring `CRATE_WANTLIST_PATH`).
use std::path::PathBuf;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct WantItem {
    pub query: String,
    pub added: String,
    pub note: String,
}

pub fn wantlist_path() -> Option<PathBuf> {
    if let Ok(p) = std::env::var("CRATE_WANTLIST_PATH") {
        if !p.trim().is_empty() {
            return Some(PathBuf::from(p));
        }
    }
    std::env::var_os("LOCALAPPDATA").map(|d| PathBuf::from(d).join("Combine").join("wantlist.json"))
}

pub fn load_wantlist() -> Vec<WantItem> {
    let Some(path) = wantlist_path() else { return Vec::new() };
    let Ok(raw) = std::fs::read_to_string(&path) else { return Vec::new() };
    parse_wantlist(&raw)
}

pub fn parse_wantlist(raw: &str) -> Vec<WantItem> {
    let mut out = Vec::new();
    for obj in raw.split('{').skip(1) {
        let end = obj.find('}').unwrap_or(obj.len());
        let slice = &obj[..end];
        let get_str = |k: &str| -> Option<String> {
            let pat = format!("\"{k}\"");
            let after_k = slice.split(&pat).nth(1)?;
            let after_colon = after_k.split(':').nth(1)?.trim_start();
            let rest = after_colon.strip_prefix('"')?;
            let mut s = String::new();
            let mut esc = false;
            for c in rest.chars() {
                if esc {
                    s.push(c);
                    esc = false;
                } else if c == '\\' {
                    esc = true;
                } else if c == '"' {
                    return Some(s);
                } else {
                    s.push(c);
                }
            }
            None
        };
        if let Some(q) = get_str("query") {
            if !q.trim().is_empty() {
                out.push(WantItem {
                    query: q,
                    added: get_str("added").unwrap_or_default(),
                    note: get_str("note").unwrap_or_default(),
                });
            }
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parse_wantlist_reads_items() {
        let json = r#"[{"query":"Artist - Track","added":"2026-12-04","note":"vinyl"}]"#;
        let items = parse_wantlist(json);
        assert_eq!(items.len(), 1);
        assert_eq!(items[0].query, "Artist - Track");
        assert_eq!(items[0].added, "2026-12-04");
        assert_eq!(items[0].note, "vinyl");
    }
}
