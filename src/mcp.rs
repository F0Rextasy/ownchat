use crate::db::VaultDb;
use crate::markdown::build_teleport_brief;
use crate::model::TeleportTarget;
use serde_json::{json, Value};
use std::io::{BufRead, Write};
use std::str::FromStr;

pub fn handle_mcp_request(db: &VaultDb, req: &Value) -> Option<Value> {
    let method = req.get("method").and_then(|v| v.as_str()).unwrap_or("");
    let id = req.get("id").cloned();

    // JSON-RPC notifications have no id and require no response.
    if method.starts_with("notifications/") || id.is_none() {
        return None;
    }

    let id = id.unwrap_or(Value::Null);
    let result = match method {
        "initialize" => Ok(json!({
            "protocolVersion": "2024-11-05",
            "capabilities": {
                "tools": {}
            },
            "serverInfo": {
                "name": "ownchat",
                "version": env!("CARGO_PKG_VERSION")
            }
        })),
        "tools/list" => Ok(json!({
            "tools": [
                {
                    "name": "search_chats",
                    "description": "Search your local multi-AI chat archive (ChatGPT, Claude, Gemini, Grok, Perplexity, Claude Code, Codex) in <5ms. Supports operators: from:<provider>, lang:<language>, has:code.",
                    "inputSchema": {
                        "type": "object",
                        "properties": {
                            "query": { "type": "string", "description": "Search query with optional from:, lang:, has:code filters" },
                            "limit": { "type": "integer", "default": 10 }
                        },
                        "required": ["query"]
                    }
                },
                {
                    "name": "get_chat",
                    "description": "Read a full saved conversation by chat_id from your local ownchat archive.",
                    "inputSchema": {
                        "type": "object",
                        "properties": {
                            "chat_id": { "type": "string" }
                        },
                        "required": ["chat_id"]
                    }
                },
                {
                    "name": "list_snippets",
                    "description": "List extracted fenced code snippets across all saved AI chats, optionally filtered by programming language or keyword.",
                    "inputSchema": {
                        "type": "object",
                        "properties": {
                            "language": { "type": "string" },
                            "query": { "type": "string" },
                            "limit": { "type": "integer", "default": 15 }
                        }
                    }
                },
                {
                    "name": "build_handoff",
                    "description": "Generate a secret-scrubbed, token-budgeted handoff brief for continuing a saved conversation inside your IDE or another AI.",
                    "inputSchema": {
                        "type": "object",
                        "properties": {
                            "chat_id": { "type": "string" },
                            "target": { "type": "string", "default": "ide" },
                            "max_chars": { "type": "integer", "default": 24000 },
                            "redact": { "type": "boolean", "default": true }
                        },
                        "required": ["chat_id"]
                    }
                }
            ]
        })),
        "tools/call" => {
            let params = req.get("params").cloned().unwrap_or(Value::Null);
            let tool_name = params.get("name").and_then(|v| v.as_str()).unwrap_or("");
            let args = params
                .get("arguments")
                .cloned()
                .unwrap_or_else(|| json!({}));
            call_tool(db, tool_name, &args)
        }
        other => Err((-32601, format!("Method not found: {other}"))),
    };

    match result {
        Ok(res) => Some(json!({
            "jsonrpc": "2.0",
            "id": id,
            "result": res
        })),
        Err((code, message)) => Some(json!({
            "jsonrpc": "2.0",
            "id": id,
            "error": { "code": code, "message": message }
        })),
    }
}

fn call_tool(db: &VaultDb, name: &str, args: &Value) -> Result<Value, (i32, String)> {
    let text = match name {
        "search_chats" => {
            let query = args.get("query").and_then(|v| v.as_str()).unwrap_or("");
            let limit = args.get("limit").and_then(|v| v.as_u64()).unwrap_or(10) as usize;
            let hits = db.search(query, limit).map_err(|e| (-32000, e))?;
            serde_json::to_string_pretty(&hits).map_err(|e| (-32000, e.to_string()))?
        }
        "get_chat" => {
            let chat_id = args.get("chat_id").and_then(|v| v.as_str()).unwrap_or("");
            let chat = db.get_chat(chat_id).map_err(|e| (-32000, e))?;
            match chat {
                Some(c) => serde_json::to_string_pretty(&c).map_err(|e| (-32000, e.to_string()))?,
                None => return Err((-32004, format!("Chat not found: {chat_id}"))),
            }
        }
        "list_snippets" => {
            let language = args.get("language").and_then(|v| v.as_str());
            let query = args.get("query").and_then(|v| v.as_str());
            let limit = args.get("limit").and_then(|v| v.as_u64()).unwrap_or(15) as usize;
            let snips = db
                .list_snippets(language, query, limit)
                .map_err(|e| (-32000, e))?;
            serde_json::to_string_pretty(&snips).map_err(|e| (-32000, e.to_string()))?
        }
        "build_handoff" => {
            let chat_id = args.get("chat_id").and_then(|v| v.as_str()).unwrap_or("");
            let target_str = args.get("target").and_then(|v| v.as_str()).unwrap_or("ide");
            let target = TeleportTarget::from_str(target_str).unwrap_or(TeleportTarget::Ide);
            let max_chars = args
                .get("max_chars")
                .and_then(|v| v.as_u64())
                .unwrap_or(24_000) as usize;
            let redact = args.get("redact").and_then(|v| v.as_bool()).unwrap_or(true);
            let chat = db
                .get_chat(chat_id)
                .map_err(|e| (-32000, e))?
                .ok_or_else(|| (-32004, format!("Chat not found: {chat_id}")))?;
            let brief = build_teleport_brief(&chat, target, max_chars, redact);
            serde_json::to_string_pretty(&brief).map_err(|e| (-32000, e.to_string()))?
        }
        other => return Err((-32602, format!("Unknown tool: {other}"))),
    };

    Ok(json!({
        "content": [
            { "type": "text", "text": text }
        ]
    }))
}

pub fn run_stdio_server(db: &VaultDb) -> Result<(), String> {
    let stdin = std::io::stdin();
    let stdout = std::io::stdout();
    let mut out = stdout.lock();

    for line in stdin.lock().lines() {
        let line = line.map_err(|e| format!("read stdin: {e}"))?;
        let trimmed = line.trim();
        if trimmed.is_empty() {
            continue;
        }
        let req: Value = match serde_json::from_str(trimmed) {
            Ok(v) => v,
            Err(e) => {
                let err = json!({
                    "jsonrpc": "2.0",
                    "id": null,
                    "error": { "code": -32700, "message": format!("Parse error: {e}") }
                });
                writeln!(out, "{err}").map_err(|e| format!("write stdout: {e}"))?;
                out.flush().map_err(|e| format!("flush stdout: {e}"))?;
                continue;
            }
        };
        if let Some(resp) = handle_mcp_request(db, &req) {
            writeln!(out, "{resp}").map_err(|e| format!("write stdout: {e}"))?;
            out.flush().map_err(|e| format!("flush stdout: {e}"))?;
        }
    }

    Ok(())
}
