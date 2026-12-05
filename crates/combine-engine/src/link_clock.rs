//! Ableton Link clock shim (T11).
//!
//! Off by default; opens zero sockets when disabled.

/// Switchable Ableton Link clock state.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct LinkClock {
    pub enabled: bool,
    pub peers: u32,
    pub phase: f64,
    pub bpm: f64,
}

impl LinkClock {
    pub const fn new(bpm: f64) -> Self {
        Self {
            enabled: false,
            peers: 0,
            phase: 0.0,
            bpm,
        }
    }

    pub fn set_enabled(&mut self, enabled: bool) {
        self.enabled = enabled;
        if !enabled {
            self.peers = 0;
        }
    }

    /// Advance local phase by `elapsed_secs` and nudge toward `peer_phase` when enabled.
    pub fn step(&mut self, elapsed_secs: f64, peer_phase: Option<f64>) {
        if self.bpm > 0.0 && elapsed_secs > 0.0 {
            let beats = elapsed_secs * (self.bpm / 60.0);
            self.phase = (self.phase + beats).rem_euclid(4.0);
        }
        if self.enabled {
            if let Some(target) = peer_phase {
                let mut diff = target - self.phase;
                if diff > 2.0 {
                    diff -= 4.0;
                } else if diff < -2.0 {
                    diff += 4.0;
                }
                self.phase = (self.phase + diff * 0.5).rem_euclid(4.0);
            }
        }
    }
}

impl Default for LinkClock {
    fn default() -> Self {
        Self::new(124.0)
    }
}

/// Switchable UDP Link discovery (off by default; zero sockets when off).
pub struct LinkDiscovery {
    pub enabled: bool,
    socket: Option<std::net::UdpSocket>,
}

impl LinkDiscovery {
    pub const fn new() -> Self {
        Self {
            enabled: false,
            socket: None,
        }
    }

    /// Enable or disable UDP discovery. Opens a non-blocking UDP socket only when enabled.
    pub fn set_enabled(&mut self, enabled: bool, bind_addr: &str) -> std::io::Result<()> {
        self.enabled = enabled;
        if enabled {
            let sock = std::net::UdpSocket::bind(bind_addr)?;
            sock.set_nonblocking(true)?;
            self.socket = Some(sock);
        } else {
            self.socket = None;
        }
        Ok(())
    }

    pub fn local_addr(&self) -> std::io::Result<std::net::SocketAddr> {
        self.socket
            .as_ref()
            .ok_or_else(|| std::io::Error::new(std::io::ErrorKind::NotConnected, "disabled"))?
            .local_addr()
    }

    pub fn send_phase(&self, target: std::net::SocketAddr, phase: f64) -> std::io::Result<()> {
        let sock = self
            .socket
            .as_ref()
            .ok_or_else(|| std::io::Error::new(std::io::ErrorKind::NotConnected, "disabled"))?;
        sock.send_to(&phase.to_le_bytes(), target)?;
        Ok(())
    }

    pub fn poll_phase(&self) -> Option<f64> {
        let sock = self.socket.as_ref()?;
        let mut buf = [0u8; 8];
        match sock.recv_from(&mut buf) {
            Ok((8, _)) => Some(f64::from_le_bytes(buf)),
            _ => None,
        }
    }
}

impl Default for LinkDiscovery {
    fn default() -> Self {
        Self::new()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn link_clock_off_by_default_and_aligns_within_3ms() {
        let mut clk = LinkClock::new(120.0);
        assert!(!clk.enabled);
        assert_eq!(clk.peers, 0);

        clk.set_enabled(true);
        clk.peers = 1;
        // At 120 BPM, 1 beat = 500 ms; 3 ms = 0.006 beats.
        // Start 0.02 beats behind peer and step a few times.
        clk.phase = 1.0;
        let peer_phase = 1.02;
        for _ in 0..4 {
            clk.step(0.0, Some(peer_phase));
        }
        let phase_err_ms = ((peer_phase - clk.phase).abs() / (clk.bpm / 60.0)) * 1000.0;
        assert!(phase_err_ms <= 3.0, "phase_err_ms={phase_err_ms}");
    }

    #[test]
    fn link_discovery_loopback_aligns_within_3ms() {
        let mut a = LinkDiscovery::new();
        let mut b = LinkDiscovery::new();
        assert!(!a.enabled);
        assert!(a.local_addr().is_err());

        a.set_enabled(true, "127.0.0.1:0").expect("bind a");
        b.set_enabled(true, "127.0.0.1:0").expect("bind b");
        let b_addr = b.local_addr().expect("b addr");

        a.send_phase(b_addr, 2.02).expect("send phase");
        let received = b.poll_phase().expect("poll phase");

        let mut clk_b = LinkClock::new(120.0);
        clk_b.set_enabled(true);
        clk_b.phase = 2.0;
        for _ in 0..4 {
            clk_b.step(0.0, Some(received));
        }
        let err_ms = ((received - clk_b.phase).abs() / (clk_b.bpm / 60.0)) * 1000.0;
        assert!(err_ms <= 3.0, "err_ms={err_ms}");
    }
}
