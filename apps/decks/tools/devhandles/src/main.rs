//! devhandles: see README.md. Counts open handles to a device's kernel objects, per process.

#[cfg(not(windows))]
fn main() {
    eprintln!("devhandles is Windows-only");
    std::process::exit(2);
}

#[cfg(windows)]
fn main() {
    std::process::exit(run());
}

#[cfg(windows)]
fn run() -> i32 {
    use devhandles::win::*;
    use devhandles::*;
    use std::collections::HashMap;
    use std::time::{Duration, Instant};

    let argv: Vec<String> = std::env::args().skip(1).collect();
    if argv.iter().any(|a| a == "-h" || a == "--help") {
        println!("{USAGE}");
        return 0;
    }
    let args = match parse_args(&argv) {
        Ok(a) => a,
        Err(e) => {
            eprintln!("devhandles: {e}\n{USAGE}");
            return 2;
        }
    };

    let elevated = is_elevated();
    let start = Instant::now();
    let mut reader = NameReader::new(100);
    let mut file_type: Option<u16> = None;
    let mut first = true;
    if args.csv {
        println!("{}", csv_header(&args.patterns));
    }

    loop {
        let entries = match fetch_table() {
            Ok(e) => e,
            Err(e) => {
                eprintln!("devhandles: {e}");
                return 1;
            }
        };
        if file_type.is_none() {
            // The File object type index varies by Windows build: learn it from our own NUL handle.
            let probe = match open_probe_handle() {
                Ok(h) => h,
                Err(e) => {
                    eprintln!("devhandles: {e}");
                    return 1;
                }
            };
            let me = own_pid();
            let entries2 = match fetch_table() {
                Ok(e) => e,
                Err(e) => {
                    eprintln!("devhandles: {e}");
                    return 1;
                }
            };
            file_type = entries2.iter().find(|e| e.pid == me && e.handle == probe as u64).map(|e| e.type_index);
            close(probe);
            if file_type.is_none() {
                eprintln!("devhandles: could not determine the File object type index");
                return 1;
            }
        }
        let ft = file_type.unwrap();

        let mut procs: HashMap<u64, Option<Proc>> = HashMap::new();
        let mut denied = 0usize;
        let t = start.elapsed().as_millis();
        let before_timeouts = reader.timeouts;
        let rows = tally(
            &entries,
            ft,
            &args.patterns,
            &args.filter,
            &mut |pid| process_name(pid),
            &mut |e| {
                let p = procs.entry(e.pid).or_insert_with(|| match open_for_dup(e.pid) {
                    Ok(p) => Some(p),
                    Err(_) => {
                        denied += 1;
                        None
                    }
                });
                match p {
                    Some(p) => reader.name_of(p, e.handle),
                    None => None,
                }
            },
        );
        drop(procs);

        let selected = args.filter.pid.is_some() || args.filter.name.is_some();
        if !args.csv {
            if !first {
                println!();
            }
            println!("[{:.1} s] {} handles in the system", t as f64 / 1000.0, entries.len());
        }
        let mut shown = 0;
        for r in &rows {
            if !(args.all || selected || r.hits > 0) {
                continue;
            }
            shown += 1;
            if args.csv {
                println!("{}", csv_line(t, r));
            } else {
                println!("{}", text_line(r, &args.patterns));
                if args.names {
                    for n in &r.names {
                        println!("    {n}");
                    }
                }
            }
        }
        if !args.csv && shown == 0 {
            println!("no process holds a matching handle");
        }
        if denied > 0 {
            if !elevated {
                eprintln!("devhandles: access denied opening {denied} process(es): run from an elevated prompt (Run as administrator)");
            } else if !args.csv {
                eprintln!("devhandles: {denied} protected process(es) could not be opened (normal even when elevated)");
            }
            if args.filter.pid.is_some() && !elevated && rows.iter().all(|r| r.hits == 0) {
                eprintln!("devhandles: counts for --pid {} may be incomplete without elevation", args.filter.pid.unwrap());
            }
        }
        if reader.timeouts > before_timeouts && !args.csv {
            eprintln!("devhandles: {} handle name(s) timed out (skipped)", reader.timeouts - before_timeouts);
        }
        first = false;
        match args.every_ms {
            Some(ms) => std::thread::sleep(Duration::from_millis(ms)),
            None => return 0,
        }
    }
}
