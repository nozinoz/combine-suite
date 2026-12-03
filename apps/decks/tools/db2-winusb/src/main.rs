//! db2-winusb: the HV-036 P1 harness. See README.md before running anything with `run`.
//!
//!   db2-winusb dry-run <probe|sweep|deep|recover|all> [fake options]   simulated DB2, no hardware
//!   db2-winusb list [--guid G]                                         read-only enumeration
//!   db2-winusb run <probe|sweep|deep|recover> --armed [options]        the real DB2 on WinUSB

use db2_winusb::experiments::*;
use db2_winusb::fake::{FakeConfig, FakeDb2, Revive};
use db2_winusb::stream::Dir;
use db2_winusb::usb::Usb;
use std::process::ExitCode;

const USAGE: &str = "usage:
  db2-winusb dry-run <probe|sweep|deep|recover|all> [--seconds N] [--set-cur N]
                     [--halt-in-ms N|none] [--halt-out-ms N] [--revive never|abort|alt|config|reset]
                     [--refuse-set-config] [--version 1.0.2]
  db2-winusb list [--guid {GUID}]
  db2-winusb run <probe|sweep|deep|recover> --armed [--guid {GUID}] [--seconds N] [--set-cur N]
                 [--depths 16,8,4] [--starve-ms 30,50,65,70,100,200] [--freeze-ms 100,200]
                 [--induce in:200|out:200] [--then-recover]

Real runs need the DB2 bound to WinUSB (see README.md). While WinUSB owns the DB2, Traktor and
Harvesta cannot use it. Never on a gig day.";

#[derive(Clone)]
struct Opts {
    seconds: u64,
    set_cur: u32,
    halt_in: Option<u64>,
    halt_out: Option<u64>,
    revive: Revive,
    refuse_set_config: bool,
    version: [u8; 3],
    guid: String,
    armed: bool,
    depths: Vec<usize>,
    starve: Vec<u32>,
    freeze: Vec<u32>,
    induce: Option<(Dir, u32)>,
    then_recover: bool,
}

fn list<T: std::str::FromStr>(s: &str) -> Result<Vec<T>, String> {
    s.split(',').map(|x| x.trim().parse::<T>().map_err(|_| format!("bad list item '{x}'"))).collect()
}

fn parse(args: &[String]) -> Result<Opts, String> {
    let mut o = Opts {
        seconds: 180,
        set_cur: 2,
        halt_in: Some(65_000),
        halt_out: None,
        revive: Revive::AltCycle,
        refuse_set_config: false,
        version: [0x33, 0x01, 0x14],
        guid: guid_default(),
        armed: false,
        depths: vec![16, 8, 4],
        starve: vec![30, 50, 65, 70, 100, 200],
        freeze: vec![100, 200],
        induce: Some((Dir::In, 200)),
        then_recover: false,
    };
    let mut it = args.iter();
    while let Some(a) = it.next() {
        let mut val = || it.next().cloned().ok_or_else(|| format!("{a} needs a value"));
        match a.as_str() {
            "--seconds" => o.seconds = val()?.parse().map_err(|_| "bad --seconds")?,
            "--set-cur" => o.set_cur = val()?.parse().map_err(|_| "bad --set-cur")?,
            "--halt-in-ms" => {
                let v = val()?;
                o.halt_in = if v == "none" { None } else { Some(v.parse::<u64>().map_err(|_| "bad --halt-in-ms")? * 1000) };
            }
            "--halt-out-ms" => o.halt_out = Some(val()?.parse::<u64>().map_err(|_| "bad --halt-out-ms")? * 1000),
            "--revive" => {
                o.revive = match val()?.as_str() {
                    "never" => Revive::Never,
                    "abort" => Revive::AbortResubmit,
                    "alt" => Revive::AltCycle,
                    "config" => Revive::ConfigCycle,
                    "reset" => Revive::SoftReset,
                    x => return Err(format!("unknown --revive {x}")),
                }
            }
            "--refuse-set-config" => o.refuse_set_config = true,
            "--version" => {
                let v = val()?;
                o.version = match v.as_str() {
                    "1.2.0" => [0x33, 0x01, 0x14],
                    "1.0.2" => [0x33, 0x01, 0x02],
                    x => return Err(format!("unknown --version {x}")),
                }
            }
            "--guid" => o.guid = val()?,
            "--armed" => o.armed = true,
            "--depths" => o.depths = list(&val()?)?,
            "--starve-ms" => o.starve = list(&val()?)?,
            "--freeze-ms" => o.freeze = list(&val()?)?,
            "--induce" => {
                let v = val()?;
                let (d, ms) = v.split_once(':').ok_or("--induce wants in:MS or out:MS")?;
                let dir = match d {
                    "in" => Dir::In,
                    "out" => Dir::Out,
                    _ => return Err("--induce wants in:MS or out:MS".into()),
                };
                o.induce = Some((dir, ms.parse().map_err(|_| "bad --induce ms")?));
            }
            "--then-recover" => o.then_recover = true,
            x => return Err(format!("unknown option {x}")),
        }
    }
    Ok(o)
}

#[cfg(windows)]
fn guid_default() -> String {
    db2_winusb::winusb::GUID_USB_DEVICE.to_string()
}

#[cfg(not(windows))]
fn guid_default() -> String {
    "{A5DCBF10-6530-11D2-901F-00C04FB951ED}".to_string()
}

fn exp_config(o: &Opts) -> ExpConfig {
    let mut c = ExpConfig::default();
    c.handshake.set_cur_count = o.set_cur;
    c
}

/// Runs one experiment on any transport. Returns whether it "passed" in the sense of producing
/// a usable answer (the probe: all checks; the others: they ran to the end).
fn run_one<U: Usb>(usb: &mut U, what: &str, o: &Opts) -> Result<bool, String> {
    let exp = exp_config(o);
    match what {
        "probe" => {
            let r = probe(usb, &exp, o.seconds).map_err(|e| e.to_string())?;
            print!("{}", probe_report(&r));
            Ok(r.pass())
        }
        "sweep" => {
            let cfg = SweepConfig { exp, starve_ms: o.starve.clone(), ..SweepConfig::default() };
            let (r, s) = sweep(usb, &cfg).map_err(|e| e.to_string())?;
            print!("{}", sweep_report(&r));
            if r.halted_on.is_some() {
                if o.then_recover {
                    let rc = RecoverConfig { exp, ..RecoverConfig::default() };
                    let rr = recover(usb, &rc, Some(s)).map_err(|e| e.to_string())?;
                    print!("{}", recover_report(&rr));
                } else {
                    println!("  the device is left halted: {PORT_CYCLE_ADVICE}");
                }
            }
            Ok(true)
        }
        "deep" => {
            let cfg = DeepConfig { exp, depths: o.depths.clone(), freeze_ms: o.freeze.clone() };
            let (r, _) = deep_rings(usb, &cfg).map_err(|e| e.to_string())?;
            print!("{}", deep_report(&r));
            if r.halted_on.is_some() {
                println!("  the device is left halted: {PORT_CYCLE_ADVICE}");
            }
            Ok(true)
        }
        "recover" => {
            let cfg = RecoverConfig { exp, induce: o.induce, ..RecoverConfig::default() };
            let r = recover(usb, &cfg, None).map_err(|e| e.to_string())?;
            print!("{}", recover_report(&r));
            Ok(true)
        }
        x => Err(format!("unknown experiment {x}")),
    }
}

fn fake(o: &Opts) -> FakeDb2 {
    FakeDb2::new(FakeConfig {
        in_starve_halt_us: o.halt_in,
        out_starve_halt_us: o.halt_out,
        revive: o.revive,
        refuse_set_configuration: o.refuse_set_config,
        version: o.version,
        ..FakeConfig::default()
    })
}

fn dry_run(what: &str, o: &Opts) -> Result<bool, String> {
    println!("DRY RUN on the simulated DB2 (halt after IN starvation > {:?} us, revive by {:?})", o.halt_in, o.revive);
    if what == "all" {
        let mut ok = true;
        for w in ["probe", "sweep", "deep", "recover"] {
            let mut f = fake(o);
            let o2 = Opts { then_recover: true, ..o.clone() };
            ok &= run_one(&mut f, w, &o2)?;
            if !f.violations.is_empty() {
                println!("  PROTOCOL RULE BROKEN: {:?}", f.violations);
                ok = false;
            }
        }
        return Ok(ok);
    }
    let mut f = fake(o);
    let ok = run_one(&mut f, what, o)?;
    if !f.violations.is_empty() {
        println!("  PROTOCOL RULE BROKEN: {:?}", f.violations);
        return Ok(false);
    }
    Ok(ok)
}

#[cfg(windows)]
fn list_devices(o: &Opts) -> Result<bool, String> {
    let found = db2_winusb::winusb::enumerate(&o.guid)?;
    if found.is_empty() {
        println!("no Xone:DB2 interface of class {} present", o.guid);
    }
    for f in &found {
        println!("{}  service={}  {}", f.path, f.service, if f.is_winusb() { "(WinUSB: runnable)" } else { "(not WinUSB: run refuses)" });
    }
    Ok(true)
}

#[cfg(windows)]
fn real(what: &str, o: &Opts) -> Result<bool, String> {
    if !o.armed {
        return Err("real runs need --armed (read README.md first: Traktor loses the DB2 while WinUSB owns it)".into());
    }
    let mut d = db2_winusb::winusb::WinUsbDevice::open(&o.guid)?;
    for n in &d.notes {
        println!("note: {n}");
    }
    run_one(&mut d, what, o)
}

#[cfg(not(windows))]
fn list_devices(_: &Opts) -> Result<bool, String> {
    Err("WinUSB is Windows only".into())
}

#[cfg(not(windows))]
fn real(_: &str, _: &Opts) -> Result<bool, String> {
    Err("WinUSB is Windows only".into())
}

fn main() -> ExitCode {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let (cmd, rest) = match args.split_first() {
        Some((c, r)) => (c.as_str(), r),
        None => {
            eprintln!("{USAGE}");
            return ExitCode::from(2);
        }
    };
    let res = match cmd {
        "dry-run" | "run" => match rest.split_first() {
            Some((what, opts)) => parse(opts).and_then(|o| if cmd == "dry-run" { dry_run(what, &o) } else { real(what, &o) }),
            None => Err("which experiment?".into()),
        },
        "list" => parse(rest).and_then(|o| list_devices(&o)),
        _ => Err(String::new()),
    };
    match res {
        Ok(true) => ExitCode::SUCCESS,
        Ok(false) => ExitCode::from(1),
        Err(e) => {
            if !e.is_empty() {
                eprintln!("error: {e}");
            }
            eprintln!("{USAGE}");
            ExitCode::from(2)
        }
    }
}
