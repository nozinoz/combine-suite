//! Local stdio JSON-RPC 2.0 MCP server over Crate's read-only SQLite library.

use crate::drafts;
use crate::librarian;
use serde_json::{json, Value};
use std::io::{self, BufRead, Write};
use std::path::Path;

pub fn handle_json_rpc_line(line: &str, db_path: &Path) -> Option<String> {
    let trimmed = line.trim();
    if trimmed.is_empty() {
        return None;
    }
    let req: Value = match serde_json::from_str(trimmed) {
        Ok(v) => v,
        Err(e) => {
            return Some(
                json!({
                    "jsonrpc": "2.0",
                    "id": null,
                    "error": { "code": -32700, "message": format!("Parse error: {e}") }
                })
                .to_string(),
            );
        }
    };

    let id = req.get("id").cloned().unwrap_or(Value::Null);
    let method = req.get("method").and_then(Value::as_str).unwrap_or("");
    let params = req.get("params").cloned().unwrap_or_else(|| json!({}));

    let resp = match method {
        "initialize" => json!({
            "jsonrpc": "2.0",
            "id": id,
            "result": {
                "protocolVersion": "2024-11-05",
                "serverInfo": { "name": "combine-assist", "version": env!("CARGO_PKG_VERSION") },
                "capabilities": { "tools": {} }
            }
        }),
        "notifications/initialized" => return None,
        "tools/list" => json!({
            "jsonrpc": "2.0",
            "id": id,
            "result": {
                "tools": [
                    {
                        "name": "audit_library",
                        "description": "Audit active Crate tracks read-only for missing BPM, key, genre, cues, and duplicates.",
                        "inputSchema": { "type": "object", "properties": {} }
                    },
                    {
                        "name": "build_set",
                        "description": "Build a BPM-ordered Camelot harmonic set from the read-only Crate library.",
                        "inputSchema": {
                            "type": "object",
                            "properties": {
                                "min_bpm": { "type": "number" },
                                "max_bpm": { "type": "number" },
                                "start_key": { "type": "string" },
                                "limit": { "type": "integer" }
                            }
                        }
                    },
                    {
                        "name": "search_tracks",
                        "description": "Search active tracks read-only by title, artist, genre, or key.",
                        "inputSchema": {
                            "type": "object",
                            "properties": {
                                "query": { "type": "string" },
                                "limit": { "type": "integer" }
                            },
                            "required": ["query"]
                        }
                    },
                    {
                        "name": "generate_draft_bundle",
                        "description": "Run all 5 read-only autonomous studio draft pipelines (Camelot set arc, Smart Set & Mashup planner, Ghost-Cue/forensics triage, Trellis automation lanes, missing-track diagnostics) emitting reviewable diff JSON.",
                        "inputSchema": {
                            "type": "object",
                            "properties": {
                                "min_bpm": { "type": "number" },
                                "max_bpm": { "type": "number" },
                                "start_key": { "type": "string" },
                                "limit": { "type": "integer" }
                            }
                        }
                    },
                    {
                        "name": "plan_smart_set",
                        "description": "On-device Smart Set & Mashup planner scoring Camelot harmony, vocal/bass frequency-band compatibility, and phrase boundary / missing cue readiness read-only.",
                        "inputSchema": {
                            "type": "object",
                            "properties": {
                                "min_bpm": { "type": "number" },
                                "max_bpm": { "type": "number" },
                                "start_key": { "type": "string" },
                                "limit": { "type": "integer" }
                            }
                        }
                    },
                    {
                        "name": "plan_mashup_pairs",
                        "description": "Score top harmonic + vocal/bass compatible Mashup pairs and generate EQ/stem curve presets read-only.",
                        "inputSchema": {
                            "type": "object",
                            "properties": {
                                "min_bpm": { "type": "number" },
                                "max_bpm": { "type": "number" },
                                "limit": { "type": "integer" }
                            }
                        }
                    },
                    {
                        "name": "generate_smart_mashup_draft",
                        "description": "Generate an inspectable Smart Set Gig Order + Mashup curve preset + phrase check diff draft for Field Diff Table review.",
                        "inputSchema": {
                            "type": "object",
                            "properties": {
                                "min_bpm": { "type": "number" },
                                "max_bpm": { "type": "number" },
                                "start_key": { "type": "string" },
                                "limit": { "type": "integer" }
                            }
                        }
                    }
                ]
            }
        }),
        "tools/call" => dispatch_tool_call(&id, &params, db_path),
        _ => json!({
            "jsonrpc": "2.0",
            "id": id,
            "error": { "code": -32601, "message": format!("Method not found: {method}") }
        }),
    };

    Some(resp.to_string())
}

fn dispatch_tool_call(id: &Value, params: &Value, db_path: &Path) -> Value {
    let name = params.get("name").and_then(Value::as_str).unwrap_or("");
    let args = params.get("arguments").cloned().unwrap_or_else(|| json!({}));

    let payload = match name {
        "audit_library" => librarian::audit_library(db_path).map(|a| json!(a)),
        "build_set" => {
            let min_bpm = args.get("min_bpm").and_then(Value::as_f64).unwrap_or(118.0);
            let max_bpm = args.get("max_bpm").and_then(Value::as_f64).unwrap_or(130.0);
            let start_key = args.get("start_key").and_then(Value::as_str).unwrap_or("8A");
            let limit = args.get("limit").and_then(Value::as_u64).unwrap_or(12) as usize;
            librarian::build_camelot_set(db_path, min_bpm, max_bpm, start_key, limit).map(|s| json!(s))
        }
        "search_tracks" => {
            let q = args.get("query").and_then(Value::as_str).unwrap_or("");
            let limit = args.get("limit").and_then(Value::as_u64).unwrap_or(20) as usize;
            librarian::search_tracks(db_path, q, limit).map(|r| json!(r))
        }
        "generate_draft_bundle" => {
            let min_bpm = args.get("min_bpm").and_then(Value::as_f64).unwrap_or(118.0);
            let max_bpm = args.get("max_bpm").and_then(Value::as_f64).unwrap_or(130.0);
            let start_key = args.get("start_key").and_then(Value::as_str).unwrap_or("8A");
            let limit = args.get("limit").and_then(Value::as_u64).unwrap_or(12) as usize;
            drafts::generate_all_drafts(db_path, min_bpm, max_bpm, start_key, limit)
                .map(|b| json!(b))
        }
        "plan_smart_set" => {
            let min_bpm = args.get("min_bpm").and_then(Value::as_f64).unwrap_or(118.0);
            let max_bpm = args.get("max_bpm").and_then(Value::as_f64).unwrap_or(130.0);
            let start_key = args.get("start_key").and_then(Value::as_str).unwrap_or("8A");
            let limit = args.get("limit").and_then(Value::as_u64).unwrap_or(12) as usize;
            librarian::plan_smart_set(db_path, min_bpm, max_bpm, start_key, limit).map(|p| json!(p))
        }
        "plan_mashup_pairs" => {
            let min_bpm = args.get("min_bpm").and_then(Value::as_f64).unwrap_or(118.0);
            let max_bpm = args.get("max_bpm").and_then(Value::as_f64).unwrap_or(130.0);
            let limit = args.get("limit").and_then(Value::as_u64).unwrap_or(8) as usize;
            librarian::plan_mashup_pairs(db_path, min_bpm, max_bpm, limit).map(|p| json!(p))
        }
        "generate_smart_mashup_draft" => {
            let min_bpm = args.get("min_bpm").and_then(Value::as_f64).unwrap_or(118.0);
            let max_bpm = args.get("max_bpm").and_then(Value::as_f64).unwrap_or(130.0);
            let start_key = args.get("start_key").and_then(Value::as_str).unwrap_or("8A");
            let limit = args.get("limit").and_then(Value::as_u64).unwrap_or(12) as usize;
            drafts::generate_smart_set_mashup_draft(db_path, min_bpm, max_bpm, start_key, limit)
                .map(|d| json!(d))
        }
        _ => Err(format!("Unknown tool: {name}")),
    };

    match payload {
        Ok(val) => json!({
            "jsonrpc": "2.0",
            "id": id,
            "result": {
                "content": [{ "type": "text", "text": serde_json::to_string_pretty(&val).unwrap_or_default() }]
            }
        }),
        Err(msg) => json!({
            "jsonrpc": "2.0",
            "id": id,
            "error": { "code": -32000, "message": msg }
        }),
    }
}

pub fn run_stdio_server(db_path: &Path) -> io::Result<()> {
    let stdin = io::stdin();
    let mut stdout = io::stdout();
    for line in stdin.lock().lines() {
        let line = line?;
        if let Some(reply) = handle_json_rpc_line(&line, db_path) {
            writeln!(stdout, "{reply}")?;
            stdout.flush()?;
        }
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use rusqlite::Connection;

    #[test]
    fn mcp_tools_list_and_audit_call_work_on_scratch_db() {
        let dir = std::env::temp_dir().join(format!("assist-mcp-test-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        let db = dir.join("library.db");
        let conn = Connection::open(&db).unwrap();
        conn.execute_batch(
            "CREATE TABLE record (id INTEGER PRIMARY KEY, title TEXT, artist TEXT, bpm REAL, key_text TEXT, genre TEXT, state TEXT);
             CREATE TABLE cue (id INTEGER PRIMARY KEY, record INTEGER NOT NULL, pos_ms REAL);
             INSERT INTO record VALUES (1, 'Horizon', 'Artist X', 124.0, '8A', 'House', 'ok');",
        )
        .unwrap();
        drop(conn);

        let list_reply = handle_json_rpc_line(
            r#"{"jsonrpc":"2.0","id":1,"method":"tools/list"}"#,
            &db,
        )
        .unwrap();
        assert!(list_reply.contains("audit_library"));
        assert!(list_reply.contains("build_set"));
        assert!(list_reply.contains("generate_draft_bundle"));
        assert!(list_reply.contains("plan_smart_set"));
        assert!(list_reply.contains("plan_mashup_pairs"));
        assert!(list_reply.contains("generate_smart_mashup_draft"));

        let call_reply = handle_json_rpc_line(
            r#"{"jsonrpc":"2.0","id":2,"method":"tools/call","params":{"name":"audit_library","arguments":{}}}"#,
            &db,
        )
        .unwrap();
        assert!(call_reply.contains("total_active"));
        assert!(call_reply.contains("missing_cues"));

        let drafts_reply = handle_json_rpc_line(
            r#"{"jsonrpc":"2.0","id":3,"method":"tools/call","params":{"name":"generate_draft_bundle","arguments":{"start_key":"8A","min_bpm":118,"max_bpm":130,"limit":8}}}"#,
            &db,
        )
        .unwrap();
        assert!(drafts_reply.contains("combine.assist.bundle.v1"));
        assert!(drafts_reply.contains("read_only_enforced"));

        let smart_reply = handle_json_rpc_line(
            r#"{"jsonrpc":"2.0","id":4,"method":"tools/call","params":{"name":"plan_smart_set","arguments":{"start_key":"8A","min_bpm":118,"max_bpm":130,"limit":4}}}"#,
            &db,
        )
        .unwrap();
        assert!(smart_reply.contains("average_compatibility"));
        assert!(smart_reply.contains("phrase_check"));

        let mashup_draft_reply = handle_json_rpc_line(
            r#"{"jsonrpc":"2.0","id":5,"method":"tools/call","params":{"name":"generate_smart_mashup_draft","arguments":{"start_key":"8A","min_bpm":118,"max_bpm":130,"limit":4}}}"#,
            &db,
        )
        .unwrap();
        assert!(mashup_draft_reply.contains("propose_gig_order_slot"));

        let _ = std::fs::remove_dir_all(&dir);
    }
}
