//! Cross-platform OS transport bindings for the headless `combine-engine::service` door
//! (`stdio`, local TCP loopback, and file/stream endpoints).
//!
//! Boundary rule: zero `egui` or `eframe`.

use std::io::{self, BufReader, BufWriter};
use std::net::SocketAddr;

use combine_api::console::Scope;
use combine_api::pipe_door::{DEFAULT_PIPE_NAME, ENV_PIPE_NAME};
use combine_engine::service::{EngineService, EngineServiceState, TcpDoorServer};

/// Resolve the configured local door endpoint name (`COMBINE_PIPE_NAME` or default).
pub fn configured_door_endpoint() -> String {
    std::env::var(ENV_PIPE_NAME)
        .ok()
        .filter(|s| !s.trim().is_empty())
        .unwrap_or_else(|| DEFAULT_PIPE_NAME.to_string())
}

/// Serve the headless `EngineService` synchronously over stdin/stdout streams.
pub fn serve_stdio_door(service: &mut EngineService, max_scope: Scope) -> Result<usize, String> {
    let stdin = io::stdin();
    let stdout = io::stdout();
    let reader = BufReader::new(stdin.lock());
    let writer = BufWriter::new(stdout.lock());
    service
        .serve_stream(reader, writer, max_scope)
        .map_err(|e| format!("stdio door error: {e:?}"))
}

/// Start a headless cross-platform TCP JSON-RPC door on `bind_addr` (e.g. `"127.0.0.1:0"`).
pub fn start_tcp_door(
    bind_addr: &str,
    state: EngineServiceState,
    max_scope: Scope,
) -> io::Result<(TcpDoorServer, SocketAddr)> {
    let server = TcpDoorServer::spawn(bind_addr, state, max_scope)?;
    let addr = server.local_addr();
    Ok((server, addr))
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::io::{BufRead, Write};
    use std::net::TcpStream;

    #[test]
    fn combine_io_tcp_door_wrapper_serves_json_rpc() {
        let (server, addr) =
            start_tcp_door("127.0.0.1:0", EngineServiceState::new(122.0), Scope::Control)
                .expect("start tcp door");
        let stream = TcpStream::connect(addr).expect("connect");
        let mut writer = stream.try_clone().unwrap();
        let mut reader = BufReader::new(stream);
        writer
            .write_all(b"{\"jsonrpc\":\"2.0\",\"id\":1,\"method\":\"Hello\",\"params\":{\"scope\":\"observe\"}}\n{\"jsonrpc\":\"2.0\",\"id\":2,\"method\":\"Manifest\"}\n")
            .unwrap();
        writer.flush().unwrap();

        let mut line1 = String::new();
        let mut line2 = String::new();
        reader.read_line(&mut line1).unwrap();
        reader.read_line(&mut line2).unwrap();
        assert!(line1.contains("\"scope\":\"observe\""));
        assert!(line2.contains("\"max_decks\":8"));
        assert!(!configured_door_endpoint().is_empty());
        server.shutdown();
    }
}
