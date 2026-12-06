use crate::db::compute_chat_id;
use crate::model::{Chat, Message, Provider};
use crate::parsers::claude::parse_iso_ts;
use serde_json::Value;
use std::path::{Path, PathBuf};

pub fn discover_local_cli_chats() -> Vec<Chat> {
    let Some(home) = dirs::home_dir() else {
        return Vec::new();
    };
    let mut chats = Vec::new();

    // 1. Claude Code: ~/.claude/projects/**/*.jsonl
    let claude_root = home.join(".claude").join("projects");
    if claude_root.exists() {
        for path in walk_files(&claude_root, "jsonl", 200) {
            if let Ok(text) = std::fs::read_to_string(&path) {
                let name = path.to_string_lossy().to_string();
                if let Ok(mut parsed) = parse_jsonl_str(&name, &text) {
                    chats.append(&mut parsed);
                }
            }
        }
    }

    // 2. Codex CLI: ~/.codex/sessions/**/*.jsonl
    let codex_root = home.join(".codex").join("sessions");
    if codex_root.exists() {
        for path in walk_files(&codex_root, "jsonl", 200) {
            if let Ok(text) = std::fs::read_to_string(&path) {
                let name = path.to_string_lossy().to_string();
                if let Ok(mut parsed) = parse_jsonl_str(&name, &text) {
                    chats.append(&mut parsed);
                }
            }
        }
    }

    // 3. Gemini CLI: ~/.gemini/tmp/**/chats/*.json
    let gemini_root = home.join(".gemini").join("tmp");
    if gemini_root.exists() {
        for path in walk_files(&gemini_root, "json", 200) {
            if !path.to_string_lossy().contains("chats") {
                continue;
            }
            if let Ok(text) = std::fs::read_to_string(&path) {
                if let Ok(val) = serde_json::from_str::<Value>(&text) {
                    let name = path.to_string_lossy().to_string();
                    if let Ok(mut parsed) = parse_gemini_cli_value(&name, &val) {
                        chats.append(&mut parsed);
                    }
                }
            }
        }
    }

    chats
}

pub fn parse_jsonl_str(source_name: &str, text: &str) -> Result<Vec<Chat>, String> {
    let mut messages = Vec::new();
    let mut session_id: Option<String> = None;
    let mut slug: Option<String> = None;
    let mut created_at = i64::MAX;
    let mut updated_at = 0i64;
    let mut is_codex = source_name.to_ascii_lowercase().contains("codex");

    for (idx, line) in text.lines().enumerate() {
        let trimmed = line.trim();
        if trimmed.is_empty() {
            continue;
        }
        let Ok(val) = serde_json::from_str::<Value>(trimmed) else {
            continue;
        };

        if session_id.is_none() {
            session_id = val
                .get("sessionId")
                .or_else(|| val.get("session_id"))
                .and_then(|v| v.as_str())
                .map(str::to_string);
        }
        if slug.is_none() {
            slug = val
                .get("slug")
                .or_else(|| val.get("cwd"))
                .and_then(|v| v.as_str())
                .map(str::to_string);
        }

        let record_type = val.get("type").and_then(|v| v.as_str()).unwrap_or("");
        if record_type == "session_meta" || record_type == "response_item" {
            is_codex = true;
        }

        // Skip non-dialogue noise records observed in real Claude Code JSONL files.
        if matches!(
            record_type,
            "queue-operation" | "attachment" | "system" | "summary" | "file-history-snapshot"
        ) {
            continue;
        }

        let ts = parse_iso_ts(val.get("timestamp").and_then(|v| v.as_str()));

        // Claude Code format: { type: "user"|"assistant", message: { role, content } }
        if matches!(record_type, "user" | "assistant") {
            let content = extract_message_text(val.get("message"));
            if !content.trim().is_empty() {
                if ts > 0 {
                    created_at = created_at.min(ts);
                    updated_at = updated_at.max(ts);
                }
                messages.push(Message {
                    id: val
                        .get("uuid")
                        .and_then(|v| v.as_str())
                        .map(str::to_string)
                        .unwrap_or_else(|| format!("cli-{idx}")),
                    role: record_type.to_string(),
                    content,
                    created_at: ts,
                    branch_id: Some("main".to_string()),
                    parent_id: val
                        .get("parentUuid")
                        .and_then(|v| v.as_str())
                        .map(str::to_string),
                    attachments: Vec::new(),
                });
            }
            continue;
        }

        // Codex CLI format: { type: "response_item", payload: { role, content: [...] } }
        if record_type == "response_item" {
            if let Some(payload) = val.get("payload") {
                let role = payload.get("role").and_then(|v| v.as_str()).unwrap_or("");
                if matches!(role, "user" | "assistant") {
                    let content = extract_message_text(Some(payload));
                    if !content.trim().is_empty() {
                        if ts > 0 {
                            created_at = created_at.min(ts);
                            updated_at = updated_at.max(ts);
                        }
                        messages.push(Message {
                            id: format!("codex-{idx}"),
                            role: role.to_string(),
                            content,
                            created_at: ts,
                            branch_id: Some("main".to_string()),
                            parent_id: None,
                            attachments: Vec::new(),
                        });
                    }
                }
            }
        }
    }

    if messages.is_empty() {
        return Ok(Vec::new());
    }

    if created_at == i64::MAX {
        created_at = 0;
    }
    let provider = if is_codex {
        Provider::Codex
    } else {
        Provider::ClaudeCode
    };
    let title = messages
        .iter()
        .find(|m| m.role == "user")
        .map(|m| {
            m.content
                .lines()
                .next()
                .unwrap_or("")
                .chars()
                .take(72)
                .collect::<String>()
        })
        .filter(|s| !s.trim().is_empty())
        .or(slug)
        .unwrap_or_else(|| "Local CLI Session".to_string());

    let ext = session_id.or_else(|| Some(source_name.to_string()));
    let id = compute_chat_id(provider, ext.as_deref(), &title, &messages[0].content);

    Ok(vec![Chat {
        id,
        external_id: ext,
        provider,
        title,
        source_url: None,
        created_at,
        updated_at: updated_at.max(created_at),
        messages,
    }])
}

pub fn parse_gemini_cli_value(source_name: &str, root: &Value) -> Result<Vec<Chat>, String> {
    let Some(raw_msgs) = root.get("messages").and_then(|v| v.as_array()) else {
        return Ok(Vec::new());
    };
    let mut messages = Vec::new();
    let mut created_at = i64::MAX;
    let mut updated_at = 0i64;

    for (idx, m) in raw_msgs.iter().enumerate() {
        let role_raw = m
            .get("type")
            .or_else(|| m.get("role"))
            .and_then(|v| v.as_str())
            .unwrap_or("");
        let role = match role_raw.to_ascii_lowercase().as_str() {
            "user" | "human" => "user",
            "gemini" | "model" | "assistant" => "assistant",
            _ => continue,
        };
        let content = extract_message_text(Some(m));
        if content.trim().is_empty() {
            continue;
        }
        let ts = parse_iso_ts(m.get("timestamp").and_then(|v| v.as_str()));
        if ts > 0 {
            created_at = created_at.min(ts);
            updated_at = updated_at.max(ts);
        }
        messages.push(Message {
            id: m
                .get("id")
                .and_then(|v| v.as_str())
                .map(str::to_string)
                .unwrap_or_else(|| format!("gcli-{idx}")),
            role: role.to_string(),
            content,
            created_at: ts,
            branch_id: Some("main".to_string()),
            parent_id: None,
            attachments: Vec::new(),
        });
    }

    if messages.is_empty() {
        return Ok(Vec::new());
    }
    if created_at == i64::MAX {
        created_at = 0;
    }
    let title: String = messages[0]
        .content
        .lines()
        .next()
        .unwrap_or("Gemini CLI Session")
        .chars()
        .take(72)
        .collect();
    let ext = root
        .get("sessionId")
        .and_then(|v| v.as_str())
        .map(str::to_string)
        .or_else(|| Some(source_name.to_string()));
    let id = compute_chat_id(
        Provider::GeminiCli,
        ext.as_deref(),
        &title,
        &messages[0].content,
    );

    Ok(vec![Chat {
        id,
        external_id: ext,
        provider: Provider::GeminiCli,
        title,
        source_url: None,
        created_at,
        updated_at: updated_at.max(created_at),
        messages,
    }])
}

fn extract_message_text(msg: Option<&Value>) -> String {
    let Some(m) = msg else {
        return String::new();
    };
    if let Some(s) = m.as_str() {
        return s.trim().to_string();
    }
    if let Some(content) = m.get("content") {
        if let Some(s) = content.as_str() {
            return s.trim().to_string();
        }
        if let Some(arr) = content.as_array() {
            let mut parts = Vec::new();
            for item in arr {
                if let Some(s) = item.as_str() {
                    if !s.trim().is_empty() {
                        parts.push(s.trim().to_string());
                    }
                } else if let Some(t) = item.get("text").and_then(|v| v.as_str()) {
                    if !t.trim().is_empty() {
                        parts.push(t.trim().to_string());
                    }
                }
            }
            return parts.join("\n\n");
        }
    }
    String::new()
}

fn walk_files(root: &Path, ext_target: &str, max_files: usize) -> Vec<PathBuf> {
    let mut stack = vec![root.to_path_buf()];
    let mut found = Vec::new();
    while let Some(dir) = stack.pop() {
        if found.len() >= max_files {
            break;
        }
        let Ok(entries) = std::fs::read_dir(&dir) else {
            continue;
        };
        for entry in entries.flatten() {
            if found.len() >= max_files {
                break;
            }
            let p = entry.path();
            if p.is_dir() {
                stack.push(p);
            } else if p
                .extension()
                .and_then(|e| e.to_str())
                .map(|e| e.eq_ignore_ascii_case(ext_target))
                .unwrap_or(false)
            {
                found.push(p);
            }
        }
    }
    found
}
