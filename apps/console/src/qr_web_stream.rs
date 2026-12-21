//! Embedded LAN QR-Code Multi-Stem Web Stream Server (`Churches & Live Events`).
//!
//! Serves a self-contained mobile WebAudio player over LAN HTTP so visitors can scan
//! a QR code on their own phones/headphones (for assistive listening, overflow rooms,
//! or live translations) and independently mute elements (e.g. Mic/Speech) or lower Music.
//!
//! Both host UI and phone player surface an upfront Wi-Fi audio latency notice (~150-400 ms).

use serde::{Deserialize, Serialize};
use std::collections::VecDeque;
use std::io::{BufRead, BufReader, Write};
use std::net::{TcpListener, TcpStream, UdpSocket};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};
use std::thread::JoinHandle;
use std::time::Duration;

pub const WIFI_LATENCY_NOTICE: &str =
    "Wi-Fi Latency Notice: Mobile QR streaming adds ~150-400 ms delay behind the live PA. Best for assistive listening, overflow rooms & translation with headphones.";

pub const QR_WEB_DEFAULT_PORT: u16 = 8788;
const MAX_STEM_SLOTS: usize = 4;
const MAX_RING_CHUNKS: usize = 32;

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct QrStemElement {
    pub id: u8,
    pub label: String,
    pub role_tag: String,
    pub source_label: String,
    pub enabled: bool,
    pub default_muted: bool,
    pub default_gain_pct: f32,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct QrStreamConfig {
    pub enabled: bool,
    pub port: u16,
    pub venue_title: String,
    pub latency_notice: String,
    pub elements: Vec<QrStemElement>,
}

impl Default for QrStreamConfig {
    fn default() -> Self {
        Self {
            enabled: false,
            port: QR_WEB_DEFAULT_PORT,
            venue_title: "Combine Live Assistive Stream".into(),
            latency_notice: WIFI_LATENCY_NOTICE.into(),
            elements: vec![
                QrStemElement {
                    id: 0,
                    label: "Mic / Pastor".into(),
                    role_tag: "SPEECH".into(),
                    source_label: "Ch 5 · Mic / Talk".into(),
                    enabled: true,
                    default_muted: false,
                    default_gain_pct: 100.0,
                },
                QrStemElement {
                    id: 1,
                    label: "Music / Band".into(),
                    role_tag: "MUSIC".into(),
                    source_label: "Bus A · DECKS Sum".into(),
                    enabled: true,
                    default_muted: false,
                    default_gain_pct: 70.0,
                },
                QrStemElement {
                    id: 2,
                    label: "Translation (ES)".into(),
                    role_tag: "TRANS".into(),
                    source_label: "Aux / Alt Bus".into(),
                    enabled: true,
                    default_muted: true,
                    default_gain_pct: 100.0,
                },
                QrStemElement {
                    id: 3,
                    label: "Room Ambience".into(),
                    role_tag: "ROOM".into(),
                    source_label: "Bus B · Ambience".into(),
                    enabled: true,
                    default_muted: false,
                    default_gain_pct: 35.0,
                },
            ],
        }
    }
}

#[derive(Clone, Debug, Serialize)]
struct StemChunkBlock {
    seq: u64,
    sample_rate: u32,
    frames: usize,
    stems: Vec<[i16; 0]>,
    #[serde(skip_serializing)]
    samples_i16: [Vec<i16>; MAX_STEM_SLOTS],
}

struct SharedState {
    config: QrStreamConfig,
    url: String,
    next_seq: u64,
    chunks: VecDeque<StemChunkBlock>,
    requests_served: u64,
}

pub struct QrWebStreamServer {
    running: Arc<AtomicBool>,
    shared: Arc<Mutex<SharedState>>,
    listen_port: u16,
    thread: Option<JoinHandle<()>>,
}

impl QrWebStreamServer {
    pub fn start(bind_host: &str, port: u16, config: QrStreamConfig) -> Result<Self, String> {
        let listener = TcpListener::bind((bind_host, port))
            .map_err(|e| format!("QR stream server bind {bind_host}:{port} failed: {e}"))?;
        let _ = listener.set_nonblocking(true);
        let actual_port = listener.local_addr().map(|a| a.port()).unwrap_or(port);
        let lan_ip = detect_local_lan_ipv4();
        let url = format!("http://{lan_ip}:{actual_port}/");

        let shared = Arc::new(Mutex::new(SharedState {
            config,
            url,
            next_seq: 1,
            chunks: VecDeque::with_capacity(MAX_RING_CHUNKS),
            requests_served: 0,
        }));
        let running = Arc::new(AtomicBool::new(true));
        let running_bg = Arc::clone(&running);
        let shared_bg = Arc::clone(&shared);

        let handle = std::thread::Builder::new()
            .name("combine-qr-stream".into())
            .spawn(move || {
                while running_bg.load(Ordering::Relaxed) {
                    match listener.accept() {
                        Ok((stream, _peer)) => {
                            let s = Arc::clone(&shared_bg);
                            let _ = handle_http_client(stream, &s);
                        }
                        Err(ref e) if e.kind() == std::io::ErrorKind::WouldBlock => {
                            std::thread::sleep(Duration::from_millis(8));
                        }
                        Err(_) => {
                            std::thread::sleep(Duration::from_millis(25));
                        }
                    }
                }
            })
            .map_err(|e| format!("Spawn QR HTTP thread failed: {e}"))?;

        Ok(Self {
            running,
            shared,
            listen_port: actual_port,
            thread: Some(handle),
        })
    }

    pub fn listen_port(&self) -> u16 {
        self.listen_port
    }

    pub fn url(&self) -> String {
        self.shared
            .lock()
            .map(|g| g.url.clone())
            .unwrap_or_else(|_| format!("http://127.0.0.1:{}/", self.listen_port))
    }

    pub fn requests_served(&self) -> u64 {
        self.shared.lock().map(|g| g.requests_served).unwrap_or(0)
    }

    pub fn update_config(&self, config: QrStreamConfig) {
        if let Ok(mut g) = self.shared.lock() {
            g.config = config;
        }
    }

    /// Pushes a mono frame block per enabled element (`<= 4` stems) into the LAN circular ring.
    pub fn push_stem_block(&self, sample_rate: u32, stem_mono: &[&[f32]; MAX_STEM_SLOTS]) {
        let frames = stem_mono.iter().map(|s| s.len()).max().unwrap_or(0);
        if frames == 0 {
            return;
        }
        let samples_i16: [Vec<i16>; MAX_STEM_SLOTS] = std::array::from_fn(|i| {
            let src = stem_mono[i];
            let mut out = Vec::with_capacity(frames);
            for k in 0..frames {
                let s = src.get(k).copied().unwrap_or(0.0).clamp(-1.0, 1.0);
                out.push((s * 32767.0).round() as i16);
            }
            out
        });

        if let Ok(mut g) = self.shared.lock() {
            let seq = g.next_seq;
            g.next_seq += 1;
            if g.chunks.len() >= MAX_RING_CHUNKS {
                let _ = g.chunks.pop_front();
            }
            g.chunks.push_back(StemChunkBlock {
                seq,
                sample_rate,
                frames,
                stems: Vec::new(),
                samples_i16,
            });
        }
    }

    pub fn stop(&mut self) {
        self.running.store(false, Ordering::SeqCst);
        if let Some(h) = self.thread.take() {
            let _ = h.join();
        }
    }
}

impl Drop for QrWebStreamServer {
    fn drop(&mut self) {
        self.stop();
    }
}

/// Probes OS routing table without transmitting packets to obtain the LAN IPv4 for QR links.
pub fn detect_local_lan_ipv4() -> String {
    if let Ok(sock) = UdpSocket::bind("0.0.0.0:0") {
        if sock.connect("8.8.8.8:80").is_ok() {
            if let Ok(addr) = sock.local_addr() {
                let ip = addr.ip().to_string();
                if !ip.starts_with("127.") {
                    return ip;
                }
            }
        }
    }
    "127.0.0.1".to_string()
}

fn handle_http_client(mut stream: TcpStream, shared: &Arc<Mutex<SharedState>>) -> std::io::Result<()> {
    let _ = stream.set_read_timeout(Some(Duration::from_millis(500)));
    let mut reader = BufReader::new(stream.try_clone()?);
    let mut req_line = String::new();
    if reader.read_line(&mut req_line)? == 0 {
        return Ok(());
    }
    // Drain remaining headers quickly
    let mut line = String::new();
    while reader.read_line(&mut line).unwrap_or(0) > 0 {
        if line.trim().is_empty() {
            break;
        }
        line.clear();
    }

    let path = req_line.split_whitespace().nth(1).unwrap_or("/");
    let (status, content_type, body): (&str, &str, Vec<u8>) = if path == "/" || path.starts_with("/?") {
        let html = {
            let mut g = shared.lock().map_err(|_| std::io::Error::other("lock"))?;
            g.requests_served += 1;
            render_player_html(&g.config)
        };
        ("200 OK", "text/html; charset=utf-8", html.into_bytes())
    } else if path == "/qr.svg" {
        let svg = {
            let mut g = shared.lock().map_err(|_| std::io::Error::other("lock"))?;
            g.requests_served += 1;
            combine_api::qr::render_qr_svg(&g.url, 6)
        };
        ("200 OK", "image/svg+xml", svg.into_bytes())
    } else if path == "/api/stems" {
        let json = {
            let mut g = shared.lock().map_err(|_| std::io::Error::other("lock"))?;
            g.requests_served += 1;
            serde_json::json!({
                "venue_title": g.config.venue_title,
                "latency_notice": g.config.latency_notice,
                "seq": g.next_seq.saturating_sub(1),
                "elements": g.config.elements,
            })
            .to_string()
        };
        ("200 OK", "application/json", json.into_bytes())
    } else if path.starts_with("/api/chunk") {
        let since: u64 = path
            .split("since=")
            .nth(1)
            .and_then(|s| s.split('&').next())
            .and_then(|s| s.parse().ok())
            .unwrap_or(0);
        let json = {
            let g = shared.lock().map_err(|_| std::io::Error::other("lock"))?;
            if let Some(chunk) = g.chunks.iter().find(|c| c.seq > since).or_else(|| g.chunks.back()) {
                let stems: Vec<_> = (0..MAX_STEM_SLOTS)
                    .map(|idx| {
                        serde_json::json!({
                            "id": idx,
                            "pcm": &chunk.samples_i16[idx],
                        })
                    })
                    .collect();
                serde_json::json!({
                    "seq": chunk.seq,
                    "sr": chunk.sample_rate,
                    "frames": chunk.frames,
                    "stems": stems,
                })
                .to_string()
            } else {
                serde_json::json!({ "seq": 0, "sr": 48000, "frames": 0, "stems": [] }).to_string()
            }
        };
        ("200 OK", "application/json", json.into_bytes())
    } else {
        ("404 Not Found", "text/plain", b"Not Found".to_vec())
    };

    let header = format!(
        "HTTP/1.1 {status}\r\nContent-Type: {content_type}\r\nContent-Length: {}\r\nCache-Control: no-store\r\nConnection: close\r\n\r\n",
        body.len()
    );
    stream.write_all(header.as_bytes())?;
    stream.write_all(&body)?;
    stream.flush()?;
    Ok(())
}

fn html_escape(s: &str) -> String {
    s.replace('&', "&amp;")
        .replace('<', "&lt;")
        .replace('>', "&gt;")
        .replace('"', "&quot;")
}

fn render_player_html(cfg: &QrStreamConfig) -> String {
    let title = html_escape(&cfg.venue_title);
    let notice = html_escape(&cfg.latency_notice);
    let elements_json = serde_json::to_string(&cfg.elements).unwrap_or_else(|_| "[]".to_string());
    format!(
        r#"<!doctype html>
<html lang="en"><head><meta charset="utf-8"><meta name="viewport" content="width=device-width,initial-scale=1">
<title>{title}</title>
<style>
body{{margin:0;background:#0F0F0F;color:#E6E6E6;font-family:-apple-system,Segoe UI,sans-serif;padding:16px}}
.card{{max-width:460px;margin:0 auto;background:#181818;border:1px solid #3A3A3A;border-radius:4px;padding:14px}}
.notice{{background:#332814;border:1px solid #B4872A;color:#D9B466;padding:10px;font-size:13px;border-radius:3px;margin:10px 0}}
.stem{{background:#121212;border:1px solid #363636;padding:10px;margin:8px 0;border-radius:3px}}
.row{{display:flex;justify-content:space-between;align-items:center;gap:8px}}
button{{background:#262626;color:#E6E6E6;border:1px solid #4A4A4A;padding:6px 12px;border-radius:2px;cursor:pointer}}
button.muted{{background:#361918;border-color:#A3302A;color:#D97E79}}
button.live{{background:#1B3640;border-color:#2B7E96;color:#7EC3D6;width:100%;padding:10px;font-weight:600}}
input[type=range]{{width:100%;margin-top:8px}}
</style></head><body><div class="card">
<h2 style="margin:0 0 4px">{title}</h2>
<div style="font-size:12px;color:#999">Personal Mobile Mixer &mdash; Mute speech/mic or lower music independently</div>
<div class="notice"><strong>&#9888; {notice}</strong></div>
<div class="row" style="margin-bottom:8px">
<button id="playBtn" class="live">Tap to Start Listening</button>
</div>
<label style="font-size:12px;color:#999">Buffer Latency:
<select id="bufSel"><option value="180">Low (~180 ms)</option><option value="280" selected>Balanced (~280 ms)</option><option value="420">Stable (~420 ms)</option></select>
</label>
<div id="stems"></div>
</div>
<script>
const elems={elements_json};
const state={{}};
let ctx=null,nextTime=0,seq=0,running=false;
const root=document.getElementById('stems');
elems.filter(e=>e.enabled).forEach(e=>{{
  state[e.id]={{muted:e.default_muted,gain:e.default_gain_pct/100}};
  const d=document.createElement('div'); d.className='stem';
  d.innerHTML=`<div class="row"><div><b>${{e.label}}</b> <span style="font-size:11px;color:#888">${{e.role_tag}}</span></div><button id="m_${{e.id}}" class="${{e.default_muted?'muted':''}}">${{e.default_muted?'MUTED':'ON'}}</button></div><input type="range" min="0" max="100" value="${{Math.round(e.default_gain_pct)}}" id="g_${{e.id}}">`;
  root.appendChild(d);
  document.getElementById('m_'+e.id).onclick=(ev)=>{{state[e.id].muted=!state[e.id].muted;ev.target.textContent=state[e.id].muted?'MUTED':'ON';ev.target.className=state[e.id].muted?'muted':'';}};
  document.getElementById('g_'+e.id).oninput=(ev)=>{{state[e.id].gain=ev.target.value/100;}};
}});
async function pump(){{
  if(!running) return;
  try{{
    const r=await fetch('/api/chunk?since='+seq); const d=await r.json();
    if(d.frames>0 && d.seq!==seq){{
      seq=d.seq; const buf=ctx.createBuffer(1,d.frames,d.sr||48000); const ch=buf.getChannelData(0);
      for(let i=0;i<d.frames;i++){{let sum=0;for(const s of d.stems){{const st=state[s.id];if(st&&!st.muted){{sum+=(s.pcm[i]||0)/32768*st.gain;}}}}ch[i]=Math.max(-1,Math.min(1,sum));}}
      const src=ctx.createBufferSource(); src.buffer=buf; src.connect(ctx.destination);
      const minLead=parseInt(document.getElementById('bufSel').value,10)/1000;
      if(nextTime<ctx.currentTime+minLead) nextTime=ctx.currentTime+minLead;
      src.start(nextTime); nextTime+=buf.duration;
    }}
  }}catch(_e){{}}
  setTimeout(pump,20);
}}
document.getElementById('playBtn').onclick=()=>{{
  if(!ctx) ctx=new (window.AudioContext||window.webkitAudioContext)();
  if(ctx.state==='suspended') ctx.resume();
  running=!running; document.getElementById('playBtn').textContent=running?'Listening Live (Tap to Pause)':'Tap to Resume Listening';
  if(running) pump();
}};
</script></body></html>"#
    )
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::io::Read;

    fn http_get(addr: &str, path: &str) -> String {
        let mut s = TcpStream::connect(addr).expect("connect");
        let _ = s.set_read_timeout(Some(Duration::from_secs(2)));
        write!(s, "GET {path} HTTP/1.1\r\nHost: localhost\r\n\r\n").unwrap();
        let mut out = String::new();
        let _ = s.read_to_string(&mut out);
        out
    }

    #[test]
    fn qr_web_stream_serves_multi_stem_player_latency_notice_and_svg() {
        let cfg = QrStreamConfig::default();
        let srv = QrWebStreamServer::start("127.0.0.1", 0, cfg).expect("start server");
        let addr = format!("127.0.0.1:{}", srv.listen_port());
        srv.push_stem_block(48_000, &[&[0.5, -0.5], &[0.25, -0.25], &[0.0, 0.0], &[0.1, -0.1]]);

        let html = http_get(&addr, "/");
        assert!(html.contains("200 OK"));
        assert!(html.contains("Wi-Fi Latency Notice"));
        assert!(html.contains("Mic / Pastor"));
        assert!(html.contains("Music / Band"));

        let svg = http_get(&addr, "/qr.svg");
        assert!(svg.contains("<svg "));

        let chunk = http_get(&addr, "/api/chunk?since=0");
        assert!(chunk.contains("\"frames\":2"));
        assert!(chunk.contains("16384"));
    }
}
