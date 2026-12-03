//! devhandles: per-process counts of open handles whose kernel object name contains given text.
//! Pure logic lives here (table parsing, matching, tallying, CSV, args) so it is unit-tested
//! without Windows; `win` holds the raw NT calls.

#[cfg(windows)]
pub mod win;

use std::collections::HashMap;

/// One row of SYSTEM_HANDLE_TABLE_ENTRY_INFO_EX (SystemExtendedHandleInformation = 64), x64.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct HandleEntry {
    pub object: u64,
    pub pid: u64,
    pub handle: u64,
    pub access: u32,
    pub type_index: u16,
    pub attributes: u32,
}

/// SYSTEM_HANDLE_INFORMATION_EX header: NumberOfHandles (usize) + Reserved (usize).
pub const HEADER_LEN: usize = 16;
/// sizeof(SYSTEM_HANDLE_TABLE_ENTRY_INFO_EX) on x64:
/// Object 8, UniqueProcessId 8, HandleValue 8, GrantedAccess 4, CreatorBackTraceIndex 2,
/// ObjectTypeIndex 2, HandleAttributes 4, Reserved 4.
pub const ENTRY_LEN: usize = 40;

/// Access masks of handles whose name query can block (synchronous pipe/file handles).
pub const SKIP_ACCESS: [u32; 3] = [0x0012019F, 0x001A019F, 0x00120189];

fn u16le(b: &[u8], o: usize) -> u16 {
    u16::from_le_bytes([b[o], b[o + 1]])
}
fn u32le(b: &[u8], o: usize) -> u32 {
    u32::from_le_bytes(b[o..o + 4].try_into().unwrap())
}
fn u64le(b: &[u8], o: usize) -> u64 {
    u64::from_le_bytes(b[o..o + 8].try_into().unwrap())
}

/// Parses the buffer returned by NtQuerySystemInformation(64). A count that runs past the
/// buffer is an error.
pub fn parse_handle_table(buf: &[u8]) -> Result<Vec<HandleEntry>, String> {
    if buf.len() < HEADER_LEN {
        return Err(format!("buffer too short for the header ({} bytes)", buf.len()));
    }
    let n = u64le(buf, 0) as usize;
    let need = n
        .checked_mul(ENTRY_LEN)
        .and_then(|x| x.checked_add(HEADER_LEN))
        .ok_or("handle count overflows")?;
    if buf.len() < need {
        return Err(format!("buffer holds {} bytes, {} handles need {}", buf.len(), n, need));
    }
    let mut v = Vec::with_capacity(n);
    for i in 0..n {
        let o = HEADER_LEN + i * ENTRY_LEN;
        v.push(HandleEntry {
            object: u64le(buf, o),
            pid: u64le(buf, o + 8),
            handle: u64le(buf, o + 16),
            access: u32le(buf, o + 24),
            // o + 28: CreatorBackTraceIndex (u16)
            type_index: u16le(buf, o + 30),
            attributes: u32le(buf, o + 32),
        });
    }
    Ok(v)
}

/// Case-insensitive substring test of `name` against each pattern.
pub fn match_flags(name: &str, patterns: &[String]) -> Vec<bool> {
    let n = name.to_lowercase();
    patterns.iter().map(|p| n.contains(&p.to_lowercase())).collect()
}

pub fn skip_access(access: u32) -> bool {
    SKIP_ACCESS.contains(&access)
}

#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct ProcRow {
    pub pid: u64,
    pub name: String,
    /// All handles the process holds, of every type.
    pub total: usize,
    /// Handles matching each pattern (same order as `--match`).
    pub counts: Vec<usize>,
    /// Handles matching at least one pattern.
    pub hits: usize,
    /// Names of matching handles (for `--names`).
    pub names: Vec<String>,
}

/// Which processes to inspect.
#[derive(Debug, Clone, Default)]
pub struct Filter {
    pub pid: Option<u64>,
    pub name: Option<String>,
}

/// Builds the per-process rows. `proc_name` gives a process's exe name; `resolve` returns the
/// object name of a File-type handle (None = could not be read: access denied, timeout).
/// Only File-type handles of processes passing the filter, and not on the skip list, are resolved.
pub fn tally(
    entries: &[HandleEntry],
    file_type: u16,
    patterns: &[String],
    filter: &Filter,
    proc_name: &mut dyn FnMut(u64) -> String,
    resolve: &mut dyn FnMut(&HandleEntry) -> Option<String>,
) -> Vec<ProcRow> {
    let mut rows: HashMap<u64, ProcRow> = HashMap::new();
    let mut names: HashMap<u64, String> = HashMap::new();
    for e in entries {
        if let Some(p) = filter.pid {
            if e.pid != p {
                continue;
            }
        }
        if let Some(want) = &filter.name {
            let nm = names.entry(e.pid).or_insert_with(|| proc_name(e.pid));
            if !nm.eq_ignore_ascii_case(want) {
                continue;
            }
        }
        let row = rows.entry(e.pid).or_insert_with(|| ProcRow {
            pid: e.pid,
            counts: vec![0; patterns.len()],
            ..Default::default()
        });
        row.total += 1;
        if e.type_index != file_type || skip_access(e.access) || patterns.is_empty() {
            continue;
        }
        if let Some(name) = resolve(e) {
            let f = match_flags(&name, patterns);
            if f.iter().any(|&b| b) {
                row.hits += 1;
                for (c, b) in row.counts.iter_mut().zip(&f) {
                    if *b {
                        *c += 1;
                    }
                }
                row.names.push(name);
            }
        }
    }
    let mut out: Vec<ProcRow> = rows.into_values().collect();
    for r in &mut out {
        r.name = match names.get(&r.pid) {
            Some(n) => n.clone(),
            None => proc_name(r.pid),
        };
    }
    out.sort_by_key(|r| r.pid);
    out
}

fn csv_field(s: &str) -> String {
    if s.contains([',', '"', '\n']) {
        format!("\"{}\"", s.replace('"', "\"\""))
    } else {
        s.to_string()
    }
}

pub fn csv_header(patterns: &[String]) -> String {
    let mut s = String::from("time_ms,pid,process,total");
    for p in patterns {
        s.push_str(&format!(",{}", csv_field(&format!("match:{p}"))));
    }
    s.push_str(",hits");
    s
}

pub fn csv_line(time_ms: u128, r: &ProcRow) -> String {
    let mut s = format!("{},{},{},{}", time_ms, r.pid, csv_field(&r.name), r.total);
    for c in &r.counts {
        s.push_str(&format!(",{c}"));
    }
    s.push_str(&format!(",{}", r.hits));
    s
}

pub fn text_line(r: &ProcRow, patterns: &[String]) -> String {
    let mut s = format!("{} (pid {}): total {}", r.name, r.pid, r.total);
    for (p, c) in patterns.iter().zip(&r.counts) {
        s.push_str(&format!(", {p}={c}"));
    }
    s
}

#[derive(Debug, Clone, Default)]
pub struct Args {
    pub patterns: Vec<String>,
    pub filter: Filter,
    pub every_ms: Option<u64>,
    pub csv: bool,
    pub names: bool,
    /// Also list processes with no matching handle (default: only processes with hits, or the
    /// processes selected by --pid/--name).
    pub all: bool,
}

pub const USAGE: &str = "usage: devhandles --match <text> [--match <text> ...] [--pid <n>] [--name <exe>]
                  [--every <ms>] [--csv] [--names] [--all]

Counts, per process, the open File-type handles whose kernel object name contains any --match
text (case-insensitive), plus the process's total handle count. Needs an elevated prompt.";

pub fn parse_args(a: &[String]) -> Result<Args, String> {
    let mut o = Args::default();
    let mut i = 0;
    let val = |i: usize| a.get(i + 1).cloned().ok_or_else(|| format!("{} needs a value", a[i]));
    while i < a.len() {
        match a[i].as_str() {
            "--match" => {
                o.patterns.push(val(i)?);
                i += 1;
            }
            "--pid" => {
                o.filter.pid = Some(val(i)?.parse().map_err(|_| "bad --pid".to_string())?);
                i += 1;
            }
            "--name" => {
                o.filter.name = Some(val(i)?);
                i += 1;
            }
            "--every" => {
                let ms: u64 = val(i)?.parse().map_err(|_| "bad --every".to_string())?;
                if ms == 0 {
                    return Err("--every must be at least 1".into());
                }
                o.every_ms = Some(ms);
                i += 1;
            }
            "--csv" => o.csv = true,
            "--names" => o.names = true,
            "--all" => o.all = true,
            x => return Err(format!("unknown option '{x}'")),
        }
        i += 1;
    }
    if o.patterns.is_empty() {
        return Err("at least one --match is required".into());
    }
    Ok(o)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn entry_bytes(obj: u64, pid: u64, h: u64, access: u32, ty: u16, attr: u32) -> Vec<u8> {
        let mut b = Vec::new();
        b.extend(obj.to_le_bytes());
        b.extend(pid.to_le_bytes());
        b.extend(h.to_le_bytes());
        b.extend(access.to_le_bytes());
        b.extend(7u16.to_le_bytes()); // backtrace index
        b.extend(ty.to_le_bytes());
        b.extend(attr.to_le_bytes());
        b.extend(0u32.to_le_bytes());
        assert_eq!(b.len(), ENTRY_LEN);
        b
    }

    fn table(entries: &[Vec<u8>]) -> Vec<u8> {
        let mut b = (entries.len() as u64).to_le_bytes().to_vec();
        b.extend(0u64.to_le_bytes());
        for e in entries {
            b.extend(e);
        }
        b
    }

    #[test]
    fn parses_fake_buffer() {
        let buf = table(&[
            entry_bytes(0xFFFF_8001_2345_6780, 4321, 0x1A4, 0x0012019F, 37, 2),
            entry_bytes(0x1111, 99, 0x8, 0x001F0003, 42, 0),
        ]);
        let v = parse_handle_table(&buf).unwrap();
        assert_eq!(v.len(), 2);
        assert_eq!(
            v[0],
            HandleEntry { object: 0xFFFF_8001_2345_6780, pid: 4321, handle: 0x1A4, access: 0x0012019F, type_index: 37, attributes: 2 }
        );
        assert_eq!(v[1].pid, 99);
        assert_eq!(v[1].type_index, 42);
        assert_eq!(v[1].access, 0x001F0003);
    }

    #[test]
    fn rejects_short_or_lying_buffers() {
        assert!(parse_handle_table(&[0; 8]).is_err());
        let mut buf = table(&[entry_bytes(1, 2, 3, 4, 5, 6)]);
        buf.truncate(buf.len() - 1);
        assert!(parse_handle_table(&buf).is_err());
        let mut lie = table(&[]);
        lie[..8].copy_from_slice(&u64::MAX.to_le_bytes());
        assert!(parse_handle_table(&lie).is_err());
        assert_eq!(parse_handle_table(&table(&[])).unwrap().len(), 0);
    }

    #[test]
    fn matching_is_case_insensitive_substring() {
        let p = vec!["XONE".to_string(), "control".to_string()];
        assert_eq!(match_flags("\\Device\\xone_db2\\CONTROL", &p), vec![true, true]);
        assert_eq!(match_flags("\\Device\\HarddiskVolume3\\a.wav", &p), vec![false, false]);
        assert_eq!(match_flags("\\Device\\Xone#0", &p), vec![true, false]);
    }

    #[test]
    fn skip_masks() {
        assert!(skip_access(0x0012019F) && skip_access(0x001A019F) && skip_access(0x00120189));
        assert!(!skip_access(0x0012019E));
    }

    fn e(pid: u64, h: u64, access: u32, ty: u16) -> HandleEntry {
        HandleEntry { object: 0, pid, handle: h, access, type_index: ty, attributes: 0 }
    }

    #[test]
    fn tally_counts_per_process() {
        let entries = vec![
            e(10, 4, 0x12, 37),        // control
            e(10, 8, 0x12, 37),        // file object
            e(10, 12, 0x12, 37),       // unrelated file
            e(10, 16, 0x12, 20),       // not a file
            e(10, 20, 0x0012019F, 37), // skip-listed
            e(20, 4, 0x12, 37),        // control (other process)
            e(30, 4, 0x12, 37),
        ];
        let pats = vec!["XONE".to_string(), "CONTROL".to_string()];
        let mut resolved = Vec::new();
        let rows = tally(
            &entries,
            37,
            &pats,
            &Filter::default(),
            &mut |pid| format!("p{pid}.exe"),
            &mut |en| {
                resolved.push((en.pid, en.handle));
                match (en.pid, en.handle) {
                    (10, 4) | (20, 4) => Some("\\Device\\XONE\\CONTROL".into()),
                    (10, 8) => Some("\\Device\\XONE".into()),
                    (10, 12) => Some("\\Device\\Harddisk\\x.wav".into()),
                    _ => None,
                }
            },
        );
        assert!(!resolved.contains(&(10, 16)), "non-file handle must not be resolved");
        assert!(!resolved.contains(&(10, 20)), "skip-listed access must not be resolved");
        assert_eq!(rows.len(), 3);
        assert_eq!(rows[0].pid, 10);
        assert_eq!(rows[0].name, "p10.exe");
        assert_eq!(rows[0].total, 5);
        assert_eq!(rows[0].counts, vec![2, 1]);
        assert_eq!(rows[0].hits, 2);
        assert_eq!(rows[1].hits, 1);
        assert_eq!(rows[2].hits, 0);
        assert_eq!(rows[2].total, 1);
    }

    #[test]
    fn tally_filters_by_pid_and_name() {
        let entries = vec![e(10, 4, 0x12, 37), e(20, 4, 0x12, 37)];
        let pats = vec!["X".to_string()];
        let mut nm = |pid: u64| if pid == 10 { "Harvesta.exe".to_string() } else { "other.exe".to_string() };
        let mut res = |_: &HandleEntry| Some("X".to_string());
        let r = tally(&entries, 37, &pats, &Filter { pid: Some(20), name: None }, &mut nm, &mut res);
        assert_eq!(r.len(), 1);
        assert_eq!(r[0].pid, 20);
        let r = tally(&entries, 37, &pats, &Filter { pid: None, name: Some("harvesta.EXE".into()) }, &mut nm, &mut res);
        assert_eq!(r.len(), 1);
        assert_eq!((r[0].pid, r[0].hits), (10, 1));
    }

    #[test]
    fn csv_output() {
        let pats = vec!["XONE".to_string(), "a,b".to_string()];
        assert_eq!(csv_header(&pats), "time_ms,pid,process,total,match:XONE,\"match:a,b\",hits");
        let r = ProcRow { pid: 5, name: "x.exe".into(), total: 9, counts: vec![1, 0], hits: 1, names: vec![] };
        assert_eq!(csv_line(1500, &r), "1500,5,x.exe,9,1,0,1");
        assert_eq!(text_line(&r, &pats), "x.exe (pid 5): total 9, XONE=1, a,b=0");
    }

    #[test]
    fn args() {
        let s = |v: &[&str]| v.iter().map(|x| x.to_string()).collect::<Vec<_>>();
        let a = parse_args(&s(&["--match", "XONE", "--match", "CONTROL", "--pid", "12", "--every", "500", "--csv"])).unwrap();
        assert_eq!(a.patterns, vec!["XONE", "CONTROL"]);
        assert_eq!(a.filter.pid, Some(12));
        assert_eq!(a.every_ms, Some(500));
        assert!(a.csv);
        let a = parse_args(&s(&["--match", "x", "--name", "harvesta.exe"])).unwrap();
        assert_eq!(a.filter.name.as_deref(), Some("harvesta.exe"));
        assert!(parse_args(&s(&[])).is_err());
        assert!(parse_args(&s(&["--match"])).is_err());
        assert!(parse_args(&s(&["--match", "x", "--every", "0"])).is_err());
        assert!(parse_args(&s(&["--match", "x", "--bogus"])).is_err());
    }
}
