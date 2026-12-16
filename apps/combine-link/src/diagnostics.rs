use serde::{Deserialize, Serialize};
use std::io::{Read, Write};
use std::net::{SocketAddr, TcpStream, ToSocketAddrs, UdpSocket};
use std::process::Command;
use std::time::{Duration, Instant};

#[cfg(windows)]
use std::os::windows::process::CommandExt;

#[cfg(windows)]
const CREATE_NO_WINDOW: u32 = 0x0800_0000;

/// Local IPv4 interface entry detected on the host.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct LocalInterfaceInfo {
    pub name: String,
    pub ipv4: String,
    pub subnet_mask: String,
}

/// Result of querying Windows Firewall profiles and inbound rules (read-only).
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct FirewallRuleReport {
    pub profile_summary: String,
    pub rule_found: bool,
    pub detail: String,
    pub raw_checked: bool,
}

/// Live TCP + HTTP `/v1/health` reachability state for a discovered peer.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum PeerReachability {
    Reachable { latency_ms: u64, detail: String },
    InboundTcpBlockedByFirewall { detail: String },
    Offline { detail: String },
}

impl PeerReachability {
    pub fn label(&self) -> &str {
        match self {
            PeerReachability::Reachable { detail, .. } => detail,
            PeerReachability::InboundTcpBlockedByFirewall { detail } => detail,
            PeerReachability::Offline { detail } => detail,
        }
    }

    pub fn is_reachable(&self) -> bool {
        matches!(self, PeerReachability::Reachable { .. })
    }
}

/// Full local network, UDP beacon, TCP loopback, and firewall diagnostic snapshot.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct NetworkDiagnosticsReport {
    pub checked_at_ms: i64,
    pub local_ipv4_addrs: Vec<LocalInterfaceInfo>,
    pub discovery_port: u16,
    pub discovery_bound_port: u16,
    pub discovery_port_fallback: bool,
    pub discovery_status: String,
    pub transfer_port_configured: u16,
    pub transfer_port_bound: u16,
    pub tcp_loopback_ok: bool,
    pub tcp_loopback_status: String,
    pub firewall: FirewallRuleReport,
}

fn now_ms() -> i64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_millis() as i64)
        .unwrap_or(0)
}

/// Collects local LAN IPv4 addresses/subnets, UDP beacon status, TCP loopback health,
/// and optionally read-only Windows Firewall rules.
pub fn collect_diagnostics(
    discovery_port: u16,
    discovery_bound_port: u16,
    discovery_port_fallback: bool,
    transfer_port_configured: u16,
    transfer_port_bound: u16,
    run_firewall_query: bool,
) -> NetworkDiagnosticsReport {
    let local_ipv4_addrs = detect_local_ipv4_addresses();
    let discovery_status = if discovery_port_fallback {
        format!(
            "UDP {discovery_port} held by another local Combine app — using fallback port {discovery_bound_port}"
        )
    } else if discovery_bound_port == 0 {
        "UDP discovery inactive".to_string()
    } else {
        format!("Listening on UDP {discovery_bound_port} (configured {discovery_port})")
    };

    let (tcp_loopback_ok, tcp_loopback_status) = if transfer_port_bound == 0 {
        (false, "Transfer server not bound".to_string())
    } else {
        probe_tcp_loopback_health(transfer_port_bound, Duration::from_millis(500))
    };

    let firewall = if run_firewall_query {
        query_windows_firewall_rules(discovery_port, transfer_port_bound.max(transfer_port_configured))
    } else {
        FirewallRuleReport {
            profile_summary: "Not queried (offline/test mode)".to_string(),
            rule_found: false,
            detail: "Firewall query skipped".to_string(),
            raw_checked: false,
        }
    };

    NetworkDiagnosticsReport {
        checked_at_ms: now_ms(),
        local_ipv4_addrs,
        discovery_port,
        discovery_bound_port,
        discovery_port_fallback,
        discovery_status,
        transfer_port_configured,
        transfer_port_bound,
        tcp_loopback_ok,
        tcp_loopback_status,
        firewall,
    }
}

/// Detects local LAN IPv4 interfaces via `ipconfig` on Windows with a zero-packet UDP route fallback.
pub fn detect_local_ipv4_addresses() -> Vec<LocalInterfaceInfo> {
    let mut results = Vec::new();

    #[cfg(windows)]
    if let Ok(output) = Command::new("ipconfig")
        .creation_flags(CREATE_NO_WINDOW)
        .output()
    {
        if output.status.success() {
            let text = String::from_utf8_lossy(&output.stdout);
            results = parse_ipconfig_ipv4(&text);
        }
    }

    if results.is_empty() {
        if let Some(ip) = detect_primary_outbound_ipv4() {
            results.push(LocalInterfaceInfo {
                name: "Primary Interface".to_string(),
                ipv4: ip,
                subnet_mask: String::new(),
            });
        }
    }

    results
}

/// Parses `ipconfig` stdout for active IPv4 addresses and subnet masks.
pub fn parse_ipconfig_ipv4(output: &str) -> Vec<LocalInterfaceInfo> {
    let mut out = Vec::new();
    let mut current_adapter = "LAN Adapter".to_string();
    let mut current_ip: Option<String> = None;
    let mut current_mask: Option<String> = None;

    let flush_pending =
        |out: &mut Vec<LocalInterfaceInfo>, adapter: &str, ip: &mut Option<String>, mask: &mut Option<String>| {
            if let Some(addr) = ip.take() {
                if !addr.starts_with("127.") && !addr.starts_with("169.254.") {
                    out.push(LocalInterfaceInfo {
                        name: adapter.to_string(),
                        ipv4: addr,
                        subnet_mask: mask.take().unwrap_or_default(),
                    });
                } else {
                    *mask = None;
                }
            } else {
                *mask = None;
            }
        };

    for raw_line in output.lines() {
        let trimmed = raw_line.trim();
        if trimmed.is_empty() {
            continue;
        }
        if !raw_line.starts_with(' ') && !raw_line.starts_with('\t') && trimmed.ends_with(':') {
            flush_pending(&mut out, &current_adapter, &mut current_ip, &mut current_mask);
            current_adapter = trimmed.trim_end_matches(':').to_string();
            continue;
        }
        let lower = trimmed.to_ascii_lowercase();
        if lower.contains("ipv4 address") || lower.starts_with("ip address") {
            if let Some((_, rhs)) = trimmed.split_once(':') {
                let ip = rhs
                    .trim()
                    .trim_end_matches("(Preferred)")
                    .trim()
                    .to_string();
                if ip.parse::<std::net::Ipv4Addr>().is_ok() {
                    current_ip = Some(ip);
                }
            }
        } else if lower.contains("subnet mask") {
            if let Some((_, rhs)) = trimmed.split_once(':') {
                let mask = rhs.trim().to_string();
                if mask.parse::<std::net::Ipv4Addr>().is_ok() {
                    current_mask = Some(mask);
                }
            }
        }
    }
    flush_pending(&mut out, &current_adapter, &mut current_ip, &mut current_mask);
    out
}

fn detect_primary_outbound_ipv4() -> Option<String> {
    let sock = UdpSocket::bind("0.0.0.0:0").ok()?;
    sock.connect("192.0.2.1:80").ok()?;
    match sock.local_addr().ok()?.ip() {
        std::net::IpAddr::V4(v4) if !v4.is_loopback() => Some(v4.to_string()),
        _ => None,
    }
}

/// Probes `127.0.0.1:<port>/v1/health` to verify the local transfer server responds over TCP.
pub fn probe_tcp_loopback_health(port: u16, timeout: Duration) -> (bool, String) {
    let addr = SocketAddr::from(([127, 0, 0, 1], port));
    match http_health_probe(addr, "127.0.0.1", timeout) {
        Ok(ms) => (true, format!("TCP :{port} loopback OK ({ms} ms)")),
        Err(err) => (false, format!("TCP :{port} loopback failed: {err}")),
    }
}

/// Probes a discovered peer's HTTP `/v1/health` endpoint and distinguishes firewall-blocked
/// inbound TCP (when a UDP beacon was recently seen) from offline peers.
pub fn probe_peer_connection(
    peer_addr: &str,
    sync_port: u16,
    udp_beacon_seen: bool,
    timeout: Duration,
) -> PeerReachability {
    let target = format!("{peer_addr}:{sync_port}");
    let Ok(mut addrs) = target.to_socket_addrs() else {
        return PeerReachability::Offline {
            detail: format!("Offline — invalid address '{target}'"),
        };
    };
    let Some(sock_addr) = addrs.next() else {
        return PeerReachability::Offline {
            detail: format!("Offline — could not resolve '{target}'"),
        };
    };

    match http_health_probe(sock_addr, peer_addr, timeout) {
        Ok(latency_ms) => PeerReachability::Reachable {
            latency_ms,
            detail: format!("Reachable ({latency_ms} ms)"),
        },
        Err(err) => {
            if udp_beacon_seen {
                PeerReachability::InboundTcpBlockedByFirewall {
                    detail: "UDP beacon seen — inbound TCP blocked by firewall".to_string(),
                }
            } else {
                PeerReachability::Offline {
                    detail: format!("Offline — {err}"),
                }
            }
        }
    }
}

fn http_health_probe(addr: SocketAddr, host: &str, timeout: Duration) -> Result<u64, String> {
    let started = Instant::now();
    let mut stream = TcpStream::connect_timeout(&addr, timeout).map_err(|e| e.to_string())?;
    let _ = stream.set_read_timeout(Some(timeout));
    let _ = stream.set_write_timeout(Some(timeout));
    let req = format!("GET /v1/health HTTP/1.1\r\nHost: {host}\r\nConnection: close\r\n\r\n");
    stream.write_all(req.as_bytes()).map_err(|e| e.to_string())?;
    let mut resp = String::new();
    stream.read_to_string(&mut resp).map_err(|e| e.to_string())?;
    if resp.contains("200 OK") && resp.contains("\"status\"") {
        Ok(started.elapsed().as_millis() as u64)
    } else {
        Err("unexpected /v1/health response".to_string())
    }
}

/// Read-only `netsh advfirewall` query checking firewall profiles and inbound Combine Link rules.
/// Never modifies Windows Firewall rules or settings.
#[cfg(windows)]
pub fn query_windows_firewall_rules(discovery_port: u16, transfer_port: u16) -> FirewallRuleReport {
    let profiles_out = Command::new("netsh")
        .args(["advfirewall", "show", "allprofiles", "state"])
        .creation_flags(CREATE_NO_WINDOW)
        .output()
        .map(|o| String::from_utf8_lossy(&o.stdout).to_string())
        .unwrap_or_default();

    let rules_out = Command::new("netsh")
        .args(["advfirewall", "firewall", "show", "rule", "name=all", "dir=in"])
        .creation_flags(CREATE_NO_WINDOW)
        .output()
        .map(|o| String::from_utf8_lossy(&o.stdout).to_string())
        .unwrap_or_default();

    parse_netsh_firewall_output(&profiles_out, &rules_out, discovery_port, transfer_port)
}

#[cfg(not(windows))]
pub fn query_windows_firewall_rules(discovery_port: u16, transfer_port: u16) -> FirewallRuleReport {
    FirewallRuleReport {
        profile_summary: "Non-Windows host".to_string(),
        rule_found: false,
        detail: format!("Check OS firewall for UDP {discovery_port} / TCP {transfer_port}"),
        raw_checked: false,
    }
}

/// Pure parser for read-only `netsh advfirewall` output.
pub fn parse_netsh_firewall_output(
    profiles_out: &str,
    rules_out: &str,
    discovery_port: u16,
    transfer_port: u16,
) -> FirewallRuleReport {
    let mut active_profiles = Vec::new();
    let mut current_profile: Option<&str> = None;
    for line in profiles_out.lines() {
        let lower = line.trim().to_ascii_lowercase();
        if lower.contains("domain profile") {
            current_profile = Some("Domain");
        } else if lower.contains("private profile") {
            current_profile = Some("Private");
        } else if lower.contains("public profile") {
            current_profile = Some("Public");
        } else if lower.starts_with("state") {
            if let Some(p) = current_profile.take() {
                if lower.contains("on") {
                    active_profiles.push(format!("{p}:ON"));
                } else if lower.contains("off") {
                    active_profiles.push(format!("{p}:OFF"));
                }
            }
        }
    }

    let profile_summary = if active_profiles.is_empty() {
        "Firewall profile status unavailable".to_string()
    } else {
        active_profiles.join(" · ")
    };

    let t_port_str = transfer_port.to_string();
    let d_port_str = discovery_port.to_string();
    let mut matched_rules: Vec<String> = Vec::new();

    for block in rules_out.split("\r\n\r\n").flat_map(|b| b.split("\n\n")) {
        let lower = block.to_ascii_lowercase();
        if !lower.contains("enabled:") || !lower.contains("yes") {
            continue;
        }
        if !lower.contains("action:") || !lower.contains("allow") {
            continue;
        }
        let rule_name = block
            .lines()
            .find_map(|l| {
                let lt = l.trim();
                if lt.to_ascii_lowercase().starts_with("rule name:") {
                    lt.split_once(':').map(|(_, v)| v.trim().to_string())
                } else {
                    None
                }
            })
            .unwrap_or_default();

        let matches_combine = rule_name.to_ascii_lowercase().contains("combine");
        let matches_port = (transfer_port > 0 && lower.contains(&t_port_str))
            || (discovery_port > 0 && lower.contains(&d_port_str));

        if (matches_combine || matches_port) && !rule_name.is_empty() {
            if !matched_rules.contains(&rule_name) {
                matched_rules.push(rule_name);
            }
        }
    }

    let rule_found = !matched_rules.is_empty();
    let detail = if rule_found {
        format!(
            "Inbound allow rule(s) active: {}",
            matched_rules.into_iter().take(3).collect::<Vec<_>>().join(", ")
        )
    } else {
        format!(
            "No explicit inbound allow rule found for Combine Link (UDP {discovery_port} / TCP {transfer_port})"
        )
    };

    FirewallRuleReport {
        profile_summary,
        rule_found,
        detail,
        raw_checked: !profiles_out.is_empty() || !rules_out.is_empty(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::net::TcpListener;

    #[test]
    fn parses_ipconfig_ipv4_and_skips_loopback_and_link_local() {
        let sample = "\
Windows IP Configuration

Wireless LAN adapter Wi-Fi:

   Connection-specific DNS Suffix  . : home.arpa
   IPv4 Address. . . . . . . . . . . : 192.168.1.42(Preferred)
   Subnet Mask . . . . . . . . . . . : 255.255.255.0
   Default Gateway . . . . . . . . . : 192.168.1.1

Ethernet adapter vEthernet (Default Switch):

   IPv4 Address. . . . . . . . . . . : 169.254.10.12
   Subnet Mask . . . . . . . . . . . : 255.255.0.0

Loopback Pseudo-Interface 1:

   IPv4 Address. . . . . . . . . . . : 127.0.0.1
   Subnet Mask . . . . . . . . . . . : 255.0.0.0
";
        let ifaces = parse_ipconfig_ipv4(sample);
        assert_eq!(ifaces.len(), 1);
        assert_eq!(ifaces[0].name, "Wireless LAN adapter Wi-Fi");
        assert_eq!(ifaces[0].ipv4, "192.168.1.42");
        assert_eq!(ifaces[0].subnet_mask, "255.255.255.0");
    }

    #[test]
    fn parses_netsh_advfirewall_profiles_and_inbound_allow_rules() {
        let profiles = "\
Domain Profile Settings:
State                                 ON

Private Profile Settings:
State                                 ON

Public Profile Settings:
State                                 OFF
";
        let rules = "\
Rule Name:                            Combine Link Sync Inbound
Enabled:                              Yes
Direction:                            In
Action:                               Allow
LocalPort:                            47422

Rule Name:                            Disabled Old Rule
Enabled:                              No
Direction:                            In
Action:                               Allow
LocalPort:                            47421
";
        let rep = parse_netsh_firewall_output(profiles, rules, 47421, 47422);
        assert!(rep.raw_checked);
        assert!(rep.rule_found);
        assert_eq!(rep.profile_summary, "Domain:ON · Private:ON · Public:OFF");
        assert!(rep.detail.contains("Combine Link Sync Inbound"));

        let rep_missing = parse_netsh_firewall_output(profiles, "", 47421, 47422);
        assert!(!rep_missing.rule_found);
        assert!(rep_missing.detail.contains("No explicit inbound allow rule"));
    }

    #[test]
    fn probe_peer_distinguishes_reachable_from_firewall_blocked_and_offline() {
        // Bind a TCP listener that speaks minimal /v1/health
        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        let port = listener.local_addr().unwrap().port();
        let srv = std::thread::spawn(move || {
            if let Ok((mut sock, _)) = listener.accept() {
                let mut buf = [0u8; 512];
                let _ = sock.read(&mut buf);
                let _ = sock.write_all(
                    b"HTTP/1.1 200 OK\r\nContent-Type: application/json\r\nConnection: close\r\n\r\n{\"status\":\"ok\"}",
                );
            }
        });
        let ok_res = probe_peer_connection("127.0.0.1", port, true, Duration::from_millis(500));
        assert!(ok_res.is_reachable());
        let _ = srv.join();

        // Bind & immediately drop to guarantee a closed port
        let closed_port = {
            let l = TcpListener::bind("127.0.0.1:0").unwrap();
            l.local_addr().unwrap().port()
        };
        let fw_blocked =
            probe_peer_connection("127.0.0.1", closed_port, true, Duration::from_millis(300));
        assert!(matches!(
            fw_blocked,
            PeerReachability::InboundTcpBlockedByFirewall { .. }
        ));
        assert_eq!(
            fw_blocked.label(),
            "UDP beacon seen — inbound TCP blocked by firewall"
        );

        let offline =
            probe_peer_connection("127.0.0.1", closed_port, false, Duration::from_millis(300));
        assert!(matches!(offline, PeerReachability::Offline { .. }));
    }
}
