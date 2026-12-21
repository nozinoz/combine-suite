//! LAN peer discovery, Pro DJ Link `dbserver` metadata inspection, and summary responder
//! for Combine Crate (`239.255.42.99:47420`).
use combine_sync::{
    query_dbserver_track_metadata, CdjTrackMetadata, DbMediaSlot, DbServerPortQuery,
    DEFAULT_DBSERVER_DISCOVERY_PORT,
};
use std::io::{Read, Write};
use std::net::{IpAddr, Ipv4Addr, SocketAddr, SocketAddrV4, TcpStream, UdpSocket};
use std::sync::{Mutex, OnceLock};
use std::time::Duration;

pub const MULTICAST_ADDR: Ipv4Addr = Ipv4Addr::new(239, 255, 42, 99);
pub const MULTICAST_PORT: u16 = 47420;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct LanPeer {
    pub name: String,
    pub addr: String,
    pub tracks: u64,
    pub online: bool,
}

static PEERS: OnceLock<Mutex<Vec<LanPeer>>> = OnceLock::new();

pub fn discovered_peers() -> Vec<LanPeer> {
    PEERS.get_or_init(|| Mutex::new(Vec::new())).lock().unwrap().clone()
}

pub fn format_beacon(name: &str, tracks: u64) -> String {
    format!("{{\"app\":\"crate\",\"name\":\"{}\",\"tracks\":{tracks}}}", name.replace('"', ""))
}

pub fn parse_beacon(raw: &str, addr: &str) -> Option<LanPeer> {
    if !raw.contains("\"app\":\"crate\"") {
        return None;
    }
    let name = raw.split("\"name\":\"").nth(1)?.split('"').next()?.to_string();
    let tracks = raw.split("\"tracks\":").nth(1)?.split(|c: char| !c.is_ascii_digit()).next()?.parse::<u64>().ok()?;
    Some(LanPeer { name, addr: addr.to_string(), tracks, online: true })
}

/// Returns `true` when `crate` should avoid wildcard `0.0.0.0` / multicast LAN bindings
/// (unit tests, `--screenshot` UI captures, or explicit loopback env overrides).
pub fn loopback_only() -> bool {
    cfg!(test)
        || std::env::var_os("CRATE_LOOPBACK").is_some()
        || std::env::var_os("COMBINE_LINK_LOOPBACK").is_some()
        || std::env::args_os().any(|a| a == "--screenshot")
}

pub fn start_discovery(device_name: String, tracks: u64) {
    if crate::board_sample::on() || loopback_only() {
        return;
    }
    static STARTED: OnceLock<()> = OnceLock::new();
    STARTED.get_or_init(|| {
        std::thread::spawn(move || {
            let bind_addr = SocketAddrV4::new(Ipv4Addr::UNSPECIFIED, MULTICAST_PORT);
            if let Ok(sock) = UdpSocket::bind(bind_addr) {
                let _ = sock.join_multicast_v4(&MULTICAST_ADDR, &Ipv4Addr::UNSPECIFIED);
                let _ = sock.set_nonblocking(true);
                let msg = format_beacon(&device_name, tracks);
                let target = SocketAddrV4::new(MULTICAST_ADDR, MULTICAST_PORT);
                let _ = sock.send_to(msg.as_bytes(), target);
                let mut buf = [0u8; 1024];
                for _ in 0..4 {
                    std::thread::sleep(std::time::Duration::from_millis(250));
                    if let Ok((n, from)) = sock.recv_from(&mut buf) {
                        if let Ok(txt) = std::str::from_utf8(&buf[..n]) {
                            if let Some(peer) = parse_beacon(txt, &from.ip().to_string()) {
                                if peer.name != device_name {
                                    let mut guard = PEERS.get_or_init(|| Mutex::new(Vec::new())).lock().unwrap();
                                    if !guard.iter().any(|p| p.name == peer.name) {
                                        guard.push(peer);
                                    }
                                }
                            }
                        }
                    }
                }
            }
        });
    });
}

/// Resolve a CDJ player's dynamic `dbserver` TCP port via [`DbServerPortQuery`] on port `discovery_port` (default `12523`).
pub fn query_cdj_dbserver_port(cdj_ip: IpAddr, discovery_port: u16, timeout: Duration) -> Result<u16, String> {
    let port = if discovery_port == 0 {
        DEFAULT_DBSERVER_DISCOVERY_PORT
    } else {
        discovery_port
    };
    let mapper_addr = SocketAddr::new(cdj_ip, port);
    let mut stream = TcpStream::connect_timeout(&mapper_addr, timeout)
        .map_err(|e| format!("CDJ port-mapper connect {mapper_addr} failed: {e}"))?;
    let _ = stream.set_read_timeout(Some(timeout));
    let _ = stream.set_write_timeout(Some(timeout));

    let query = DbServerPortQuery::default();
    let payload = query.encode_bytes().map_err(|e| e.to_string())?;
    stream
        .write_all(&payload)
        .and_then(|()| stream.flush())
        .map_err(|e| format!("CDJ port-mapper write failed: {e}"))?;

    let mut reply = [0u8; 2];
    stream
        .read_exact(&mut reply)
        .map_err(|e| format!("CDJ port-mapper reply read failed: {e}"))?;
    let db_port = u16::from_be_bytes(reply);
    if db_port == 0 {
        return Err("CDJ dbserver port-mapper returned port 0".to_string());
    }
    Ok(db_port)
}

/// Query a CDJ `dbserver` directly at `dbserver_addr` for one track's metadata.
pub fn query_cdj_track_metadata(
    dbserver_addr: SocketAddr,
    local_player: u8,
    target_player: u8,
    slot: DbMediaSlot,
    track_id: u32,
    timeout: Duration,
) -> Result<CdjTrackMetadata, String> {
    query_dbserver_track_metadata(
        dbserver_addr,
        local_player,
        target_player,
        slot,
        track_id,
        timeout,
    )
    .map_err(|e| e.to_string())
}

/// Discover a CDJ's `dbserver` port via [`query_cdj_dbserver_port`] and fetch track metadata.
pub fn inspect_cdj_track_via_port_mapper(
    cdj_ip: IpAddr,
    discovery_port: u16,
    local_player: u8,
    target_player: u8,
    slot: DbMediaSlot,
    track_id: u32,
    timeout: Duration,
) -> Result<CdjTrackMetadata, String> {
    let db_port = query_cdj_dbserver_port(cdj_ip, discovery_port, timeout)?;
    query_cdj_track_metadata(
        SocketAddr::new(cdj_ip, db_port),
        local_player,
        target_player,
        slot,
        track_id,
        timeout,
    )
}

fn slot_slug(slot: DbMediaSlot) -> &'static str {
    match slot {
        DbMediaSlot::Cd => "cd",
        DbMediaSlot::Sd => "sd",
        DbMediaSlot::Usb => "usb",
        DbMediaSlot::Rekordbox => "rekordbox",
        DbMediaSlot::Unknown => "unknown",
    }
}

/// Convert [`CdjTrackMetadata`] into a read-only Crate [`combine_library::api::ImportRecord`].
/// Uses a virtual `prolink://...` path so no live audio file on disk is touched.
pub fn cdj_metadata_to_import_record(
    peer_label: &str,
    meta: &CdjTrackMetadata,
) -> combine_library::api::ImportRecord {
    let clean_peer: String = peer_label
        .trim()
        .chars()
        .map(|c| if c.is_ascii_alphanumeric() || c == '-' || c == '_' { c } else { '-' })
        .collect();
    let peer_slug = if clean_peer.is_empty() { "cdj" } else { clean_peer.as_str() };
    let vpath = format!(
        "prolink://{}/{}/{}",
        peer_slug,
        slot_slug(meta.slot),
        meta.track_id
    );
    let mut facts = vec![
        ("prolink_track_id".to_string(), meta.track_id.to_string()),
        ("prolink_slot".to_string(), slot_slug(meta.slot).to_string()),
        ("prolink_artwork_id".to_string(), meta.artwork_id.to_string()),
    ];
    if !meta.comment.trim().is_empty() {
        facts.push(("prolink_comment".to_string(), meta.comment.clone()));
    }
    combine_library::api::ImportRecord {
        title: if meta.title.trim().is_empty() {
            format!("CDJ Track {}", meta.track_id)
        } else {
            meta.title.clone()
        },
        artist: meta.artist.clone(),
        album: meta.album.clone(),
        genre: meta.genre.clone(),
        key: meta.key.clone(),
        comment: meta.comment.clone(),
        bpm: meta.bpm.filter(|b| b.is_finite() && *b > 0.0),
        length_s: meta.duration_s.filter(|&s| s > 0).map(|s| s as f64),
        original_path: vpath.clone(),
        path: vpath,
        unverified: true,
        positions_unverified: true,
        facts,
        ..Default::default()
    }
}

/// Import a Pro DJ Link [`CdjTrackMetadata`] entry into Crate's library database without touching any audio file.
pub fn import_cdj_metadata_to_library(
    handle: &combine_library::LibraryHandle,
    peer_label: &str,
    meta: &CdjTrackMetadata,
) -> Result<combine_library::api::Uid, String> {
    let rec = cdj_metadata_to_import_record(peer_label, meta);
    let vpath = rec.path.clone();
    let run = handle
        .begin_import(combine_library::Role::Prep, "Pro DJ Link dbserver", &vpath)
        .map_err(|e| format!("{e:?}"))?;
    handle
        .import_records(combine_library::Role::Prep, run, vec![rec])
        .map_err(|e| format!("{e:?}"))?;
    handle
        .find_by_path(&vpath)
        .map_err(|e| format!("{e:?}"))?
        .ok_or_else(|| "Imported CDJ metadata row not found in library".to_string())
}

#[cfg(test)]
mod tests {
    use super::*;
    use combine_sync::DbServerMockResponder;
    use std::collections::BTreeMap;
    use std::net::TcpListener;

    #[test]
    fn beacon_roundtrip() {
        let b = format_beacon("Yoga-Laptop", 3311);
        let p = parse_beacon(&b, "192.168.0.218").unwrap();
        assert_eq!(p.name, "Yoga-Laptop");
        assert_eq!(p.tracks, 3311);
        assert!(p.online);
    }

    #[test]
    fn prolink_dbserver_port_query_and_metadata_loopback_roundtrip() {
        let mut tracks = BTreeMap::new();
        tracks.insert(
            1337,
            CdjTrackMetadata {
                track_id: 1337,
                slot: DbMediaSlot::Usb,
                title: "Loopback CDJ Anthem".to_string(),
                artist: "Pioneer Tester".to_string(),
                album: "Pro DJ Link EP".to_string(),
                genre: "Tech House".to_string(),
                key: "8A".to_string(),
                comment: "dbserver loopback".to_string(),
                bpm: Some(126.5),
                duration_s: Some(365),
                artwork_id: 42,
            },
        );
        let mut db_mock = DbServerMockResponder::start(tracks).expect("start dbserver mock");
        let db_port = db_mock.local_addr().port();

        // Loopback port-mapper speaking DbServerPortQuery ("RemoteDBServer")
        let mapper = TcpListener::bind("127.0.0.1:0").expect("bind loopback port-mapper");
        let mapper_port = mapper.local_addr().unwrap().port();
        let mapper_handle = std::thread::spawn(move || {
            if let Ok((mut stream, _)) = mapper.accept() {
                let mut buf = [0u8; 64];
                if let Ok(n) = stream.read(&mut buf) {
                    let parsed = DbServerPortQuery::decode_bytes(&buf[..n]).unwrap();
                    assert_eq!(parsed.service_name, "RemoteDBServer");
                    let _ = stream.write_all(&db_port.to_be_bytes());
                }
            }
        });

        let fetched = inspect_cdj_track_via_port_mapper(
            IpAddr::V4(Ipv4Addr::LOCALHOST),
            mapper_port,
            5,
            1,
            DbMediaSlot::Usb,
            1337,
            Duration::from_secs(2),
        )
        .expect("query CDJ track metadata via port-mapper + dbserver");

        mapper_handle.join().unwrap();
        assert_eq!(fetched.track_id, 1337);
        assert_eq!(fetched.title, "Loopback CDJ Anthem");
        assert_eq!(fetched.artist, "Pioneer Tester");
        assert_eq!(fetched.key, "8A");
        assert!((fetched.bpm.unwrap() - 126.5).abs() < 0.01);
        assert_eq!(fetched.duration_s, Some(365));
        assert_eq!(fetched.artwork_id, 42);

        // Verify non-destructive metadata import into a scratch Crate library
        let dir = std::env::temp_dir().join(format!("crate-prolink-import-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        let mut lib = crate::library::Library::open(&dir).expect("open scratch library");
        let uid = import_cdj_metadata_to_library(&lib.handle, "CDJ-3000-P1", &fetched)
            .expect("import CDJ metadata into scratch library");
        let found = lib
            .handle
            .find_by_path("prolink://CDJ-3000-P1/usb/1337")
            .unwrap();
        assert_eq!(found, Some(uid));
        lib.close();
        let _ = std::fs::remove_dir_all(&dir);
        db_mock.stop();
    }
}
