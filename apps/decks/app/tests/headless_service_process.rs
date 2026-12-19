use std::io::{BufRead, BufReader, Write};
use std::net::{SocketAddr, TcpStream};
use std::process::{Child, Command, Stdio};
use std::time::{Duration, Instant};

use combine_engine::json_lite::JsonValue;

struct ChildGuard(Child);

impl Drop for ChildGuard {
    fn drop(&mut self) {
        let _ = self.0.kill();
        let _ = self.0.wait();
    }
}

#[test]
fn decks_headless_service_process_handles_tcp_rpc_and_exits_cleanly() {
    let exe = env!("CARGO_BIN_EXE_decks");

    let build_out = Command::new(exe)
        .arg("--build-info")
        .output()
        .expect("run decks --build-info");
    assert!(build_out.status.success(), "--build-info failed");
    let bi = String::from_utf8_lossy(&build_out.stdout);
    let expected_ver = concat!("version=", env!("CARGO_PKG_VERSION"));
    assert!(
        bi.contains(expected_ver),
        "expected {expected_ver} in --build-info, got: {bi}"
    );

    let mut child = Command::new(exe)
        .args(["--headless-service=127.0.0.1:0", "--headless-ticks", "120"])
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .expect("spawn decks --headless-service");

    let stdout = child.stdout.take().expect("piped stdout");
    let mut guard = ChildGuard(child);
    let mut out_reader = BufReader::new(stdout);
    let mut banner = String::new();
    let n = out_reader
        .read_line(&mut banner)
        .expect("read headless banner line");
    assert!(n > 0, "expected headless service listening banner on stdout");
    let addr_str = banner
        .trim()
        .strip_prefix("DECKS headless EngineService listening on ")
        .unwrap_or_else(|| panic!("unexpected headless banner: {banner}"));
    let addr: SocketAddr = addr_str
        .parse()
        .unwrap_or_else(|e| panic!("invalid bound address '{addr_str}': {e}"));

    let stream = TcpStream::connect(addr).expect("connect to headless EngineService TCP door");
    stream
        .set_read_timeout(Some(Duration::from_secs(3)))
        .expect("set read timeout");
    let mut writer = stream.try_clone().expect("clone tcp stream");
    let mut reader = BufReader::new(stream);

    let commands = [
        r#"{"jsonrpc":"2.0","id":1,"method":"Hello","params":{"scope":"control"}}"#,
        r#"{"jsonrpc":"2.0","id":2,"method":"Do","params":{"target":"active_decks","count":8}}"#,
        r#"{"jsonrpc":"2.0","id":3,"method":"Do","params":{"target":"master_bpm","bpm":136.5}}"#,
        r#"{"jsonrpc":"2.0","id":4,"method":"Do","params":{"target":"perf_capture","action":"start","session_id":"proc-daemon"}}"#,
        r#"{"jsonrpc":"2.0","id":5,"method":"Do","params":{"target":"play_toggle","deck":0}}"#,
        r#"{"jsonrpc":"2.0","id":6,"method":"Do","params":{"target":"synth_note","deck":4,"note":64,"velocity":0.9,"on":true}}"#,
    ];
    for cmd in commands {
        writeln!(writer, "{cmd}").expect("write rpc command");
    }
    writer.flush().expect("flush rpc commands");

    let mut line = String::new();
    for _ in 0..commands.len() {
        line.clear();
        let read = reader.read_line(&mut line).expect("read rpc response");
        assert!(read > 0, "unexpected EOF waiting for rpc response");
        assert!(
            line.contains("\"result\""),
            "expected JSON-RPC result, got: {line}"
        );
    }

    // Wait for several 10ms daemon audio ticks so synth audio & frame_cursor advance deterministically.
    std::thread::sleep(Duration::from_millis(80));

    writeln!(
        writer,
        r#"{{"jsonrpc":"2.0","id":7,"method":"Ask","params":{{"target":"snapshot"}}}}"#
    )
    .expect("send Ask snapshot");
    writeln!(
        writer,
        r#"{{"jsonrpc":"2.0","id":8,"method":"Ask","params":{{"target":"perf_capture"}}}}"#
    )
    .expect("send Ask perf_capture");
    writer.flush().expect("flush Ask requests");

    line.clear();
    reader.read_line(&mut line).expect("read snapshot reply");
    let snap_json = JsonValue::parse(&line).expect("parse snapshot JSON");
    let snap = snap_json.get("result").expect("snapshot result");
    let bpm = snap
        .get("master_bpm")
        .and_then(JsonValue::as_f64)
        .expect("master_bpm");
    assert!((bpm - 136.5).abs() < 0.01, "expected bpm 136.5, got {bpm}");
    assert_eq!(
        snap.get("active_decks").and_then(JsonValue::as_i64),
        Some(8)
    );
    let decks = snap
        .get("decks")
        .and_then(JsonValue::as_array)
        .expect("decks array");
    assert_eq!(decks.len(), 8);
    assert_eq!(decks[0].get("playing").and_then(JsonValue::as_bool), Some(true));
    assert_eq!(decks[4].get("playing").and_then(JsonValue::as_bool), Some(true));
    let deck_e_peak = decks[4]
        .get("level_peak")
        .and_then(JsonValue::as_f64)
        .unwrap_or(0.0);
    assert!(
        deck_e_peak > 0.01,
        "expected synth audio on deck E (peak > 0.01), got {deck_e_peak}"
    );

    line.clear();
    reader.read_line(&mut line).expect("read perf_capture reply");
    let pc_json = JsonValue::parse(&line).expect("parse perf_capture JSON");
    let pc = pc_json.get("result").expect("perf_capture result");
    assert_eq!(pc.get("active").and_then(JsonValue::as_bool), Some(true));
    assert!(
        pc.get("event_count").and_then(JsonValue::as_i64).unwrap_or(0) >= 2,
        "expected perf_capture events recorded, got: {line}"
    );
    assert!(
        pc.get("frame_cursor").and_then(JsonValue::as_i64).unwrap_or(0) > 0,
        "expected frame_cursor > 0, got: {line}"
    );

    drop(reader);
    drop(writer);

    let deadline = Instant::now() + Duration::from_secs(5);
    loop {
        if let Some(status) = guard.0.try_wait().expect("poll child exit") {
            assert!(status.success(), "headless daemon exited with {status}");
            break;
        }
        assert!(
            Instant::now() < deadline,
            "headless daemon did not exit cleanly within bounded --headless-ticks"
        );
        std::thread::sleep(Duration::from_millis(25));
    }
}

#[test]
fn decks_service_daemon_mode_runs_headlessly_and_serves_door_rpc() {
    let exe = env!("CARGO_BIN_EXE_decks");

    let mut child = Command::new(exe)
        .args(["--service-daemon=127.0.0.1:0", "--daemon-ticks", "80"])
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .expect("spawn decks --service-daemon");

    let stdout = child.stdout.take().expect("piped stdout");
    let mut guard = ChildGuard(child);
    let mut out_reader = BufReader::new(stdout);
    let mut banner = String::new();
    let n = out_reader
        .read_line(&mut banner)
        .expect("read service daemon banner");
    assert!(n > 0, "expected service daemon listening banner on stdout");
    let addr_str = banner
        .trim()
        .strip_prefix("DECKS service daemon listening on ")
        .unwrap_or_else(|| panic!("unexpected service daemon banner: {banner}"));
    let addr: SocketAddr = addr_str
        .parse()
        .unwrap_or_else(|e| panic!("invalid bound address '{addr_str}': {e}"));

    let stream = TcpStream::connect(addr).expect("connect to service daemon TCP door");
    stream
        .set_read_timeout(Some(Duration::from_secs(3)))
        .expect("set read timeout");
    let mut writer = stream.try_clone().expect("clone tcp stream");
    let mut reader = BufReader::new(stream);

    for cmd in [
        r#"{"jsonrpc":"2.0","id":1,"method":"Hello","params":{"scope":"control"}}"#,
        r#"{"jsonrpc":"2.0","id":2,"method":"Do","params":{"target":"active_decks","count":8}}"#,
        r#"{"jsonrpc":"2.0","id":3,"method":"Do","params":{"target":"master_bpm","bpm":128.0}}"#,
        r#"{"jsonrpc":"2.0","id":4,"method":"Do","params":{"target":"synth_note","deck":4,"note":57,"velocity":0.9,"on":true}}"#,
    ] {
        writeln!(writer, "{cmd}").expect("write jsonrpc");
    }
    writer.flush().expect("flush");

    let mut line = String::new();
    for _ in 0..4 {
        line.clear();
        reader.read_line(&mut line).expect("read jsonrpc reply");
    }

    std::thread::sleep(Duration::from_millis(80));
    writeln!(
        writer,
        "{}",
        r#"{"jsonrpc":"2.0","id":5,"method":"Ask","params":{"target":"snapshot"}}"#
    )
    .expect("ask snapshot");
    writer.flush().expect("flush snapshot ask");

    line.clear();
    reader.read_line(&mut line).expect("read snapshot reply");
    let snap_json = JsonValue::parse(&line).expect("parse snapshot JSON");
    let snap = snap_json.get("result").expect("snapshot result");
    assert_eq!(snap.get("active_decks").and_then(JsonValue::as_i64), Some(8));
    let decks = snap.get("decks").and_then(JsonValue::as_array).expect("decks");
    assert_eq!(decks[4].get("playing").and_then(JsonValue::as_bool), Some(true));

    drop(reader);
    drop(writer);

    let deadline = Instant::now() + Duration::from_secs(5);
    loop {
        if let Some(status) = guard.0.try_wait().expect("poll service daemon exit") {
            assert!(status.success(), "service daemon exited with {status}");
            break;
        }
        assert!(
            Instant::now() < deadline,
            "service daemon did not exit cleanly within bounded --daemon-ticks"
        );
        std::thread::sleep(Duration::from_millis(25));
    }
}
