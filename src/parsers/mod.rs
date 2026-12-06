pub mod chatgpt;
pub mod claude;
pub mod gemini;
pub mod grok;
pub mod local_cli;

use crate::db::compute_chat_id;
use crate::model::{Chat, Message, Provider};
use chrono::Utc;
use std::io::Read;
use std::path::Path;

const MAX_ZIP_ENTRY_BYTES: u64 = 128 * 1024 * 1024;
const MAX_ZIP_ENTRIES: usize = 512;

pub fn parse_path(path: &Path) -> Result<Vec<Chat>, String> {
    if path.is_dir() {
        let mut all = Vec::new();
        collect_dir(path, &mut all)?;
        return Ok(all);
    }
    let ext = path
        .extension()
        .and_then(|e| e.to_str())
        .unwrap_or("")
        .to_ascii_lowercase();
    let name = path.file_name().and_then(|n| n.to_str()).unwrap_or("file");
    let bytes = std::fs::read(path).map_err(|e| format!("read {}: {e}", path.display()))?;
    parse_bytes(name, &ext, &bytes)
}

fn collect_dir(dir: &Path, out: &mut Vec<Chat>) -> Result<(), String> {
    let entries = std::fs::read_dir(dir).map_err(|e| format!("read dir {}: {e}", dir.display()))?;
    for entry in entries.flatten() {
        let p = entry.path();
        if p.is_dir() {
            let name = p.file_name().and_then(|n| n.to_str()).unwrap_or("");
            if matches!(name, ".git" | "node_modules" | "target") {
                continue;
            }
            collect_dir(&p, out)?;
        } else {
            let ext = p
                .extension()
                .and_then(|e| e.to_str())
                .unwrap_or("")
                .to_ascii_lowercase();
            if matches!(ext.as_str(), "zip" | "json" | "jsonl" | "html" | "md") {
                if let Ok(mut chats) = parse_path(&p) {
                    out.append(&mut chats);
                }
            }
        }
    }
    Ok(())
}

pub fn parse_bytes(filename: &str, ext: &str, bytes: &[u8]) -> Result<Vec<Chat>, String> {
    let lower_ext = if ext.is_empty() {
        Path::new(filename)
            .extension()
            .and_then(|e| e.to_str())
            .unwrap_or("")
            .to_ascii_lowercase()
    } else {
        ext.to_ascii_lowercase()
    };

    if lower_ext == "zip" || (bytes.len() >= 4 && &bytes[0..4] == b"PK\x03\x04") {
        return parse_zip_bytes(bytes);
    }

    let text = String::from_utf8_lossy(bytes);
    if lower_ext == "jsonl" {
        if let Ok(chats) = local_cli::parse_jsonl_str(filename, &text) {
            if !chats.is_empty() {
                return Ok(chats);
            }
        }
    }

    if lower_ext == "html" || lower_ext == "htm" {
        return gemini::parse_takeout_html(&text);
    }

    if lower_ext == "md" || lower_ext == "markdown" {
        return Ok(parse_markdown_chat(filename, &text));
    }

    parse_json_auto(filename, &text)
}

pub fn parse_zip_bytes(bytes: &[u8]) -> Result<Vec<Chat>, String> {
    let cursor = std::io::Cursor::new(bytes);
    let mut archive = zip::ZipArchive::new(cursor).map_err(|e| format!("open zip: {e}"))?;
    let mut chats = Vec::new();
    let count = archive.len().min(MAX_ZIP_ENTRIES);

    for i in 0..count {
        let mut file = archive
            .by_index(i)
            .map_err(|e| format!("zip entry {i}: {e}"))?;
        if file.is_dir() {
            continue;
        }
        // Guard against ZIP slip path traversal.
        if file.enclosed_name().is_none() {
            continue;
        }
        let name = file.name().to_string();
        let lower = name.to_ascii_lowercase();
        let interesting = lower.ends_with("conversations.json")
            || lower.ends_with("prod-grok-backend.json")
            || lower.ends_with("myactivity.json")
            || lower.ends_with("myactivity.html")
            || (lower.ends_with(".json")
                && !lower.contains("shared_conversations")
                && !lower.contains("user.json")
                && !lower.contains("model_comparisons"));
        if !interesting {
            continue;
        }
        if file.size() > MAX_ZIP_ENTRY_BYTES {
            return Err(format!("zip entry {name} exceeds 128 MB safety cap"));
        }
        let mut buf = Vec::new();
        file.by_ref()
            .take(MAX_ZIP_ENTRY_BYTES + 1)
            .read_to_end(&mut buf)
            .map_err(|e| format!("read zip entry {name}: {e}"))?;
        if (buf.len() as u64) > MAX_ZIP_ENTRY_BYTES {
            return Err(format!("zip entry {name} exceeds decompressed safety cap"));
        }

        let ext = Path::new(&name)
            .extension()
            .and_then(|e| e.to_str())
            .unwrap_or("");
        if let Ok(mut parsed) = parse_bytes(&name, ext, &buf) {
            chats.append(&mut parsed);
        }
    }

    Ok(chats)
}

pub fn parse_json_auto(filename: &str, text: &str) -> Result<Vec<Chat>, String> {
    let value: serde_json::Value =
        serde_json::from_str(text).map_err(|e| format!("invalid json in {filename}: {e}"))?;

    // ChatGPT array of { mapping: { ... }, current_node: ... }
    if let Some(arr) = value.as_array() {
        if arr.iter().any(|v| v.get("mapping").is_some()) {
            return chatgpt::parse_value(&value);
        }
        if arr.iter().any(|v| v.get("chat_messages").is_some()) {
            return claude::parse_value(&value);
        }
        if arr
            .iter()
            .any(|v| v.get("conversation").is_some() && v.get("responses").is_some())
        {
            return grok::parse_value(&value);
        }
        if arr
            .iter()
            .any(|v| v.get("header").is_some() && v.get("time").is_some())
        {
            return gemini::parse_takeout_json_value(&value);
        }
    }

    // Grok wrapper object { conversations: [ { conversation, responses } ] } or single object
    if value.get("conversations").is_some()
        || (value.get("conversation").is_some() && value.get("responses").is_some())
    {
        return grok::parse_value(&value);
    }

    // Single ChatGPT conversation object
    if value.get("mapping").is_some() {
        return chatgpt::parse_value(&serde_json::Value::Array(vec![value]));
    }

    // Single Claude conversation object
    if value.get("chat_messages").is_some() {
        return claude::parse_value(&serde_json::Value::Array(vec![value]));
    }

    // Gemini CLI local chat JSON
    if value.get("messages").is_some() {
        return local_cli::parse_gemini_cli_value(filename, &value);
    }

    // DeepSeek / generic transcript fallback
    if let Some(chats) = parse_generic_deepseek_or_transcript(filename, &value) {
        return Ok(chats);
    }

    Ok(Vec::new())
}

fn parse_generic_deepseek_or_transcript(
    filename: &str,
    value: &serde_json::Value,
) -> Option<Vec<Chat>> {
    let arr = value.as_array()?;
    let mut messages = Vec::new();
    let now = Utc::now().timestamp();
    for (idx, item) in arr.iter().enumerate() {
        let role = item
            .get("role")
            .or_else(|| item.get("sender"))
            .or_else(|| item.get("type"))
            .and_then(|v| v.as_str())
            .unwrap_or("");
        let content = item
            .get("content")
            .or_else(|| item.get("text"))
            .or_else(|| item.get("message"))
            .and_then(|v| v.as_str())
            .unwrap_or("");
        if content.trim().is_empty() {
            continue;
        }
        let norm_role = match role.to_ascii_lowercase().as_str() {
            "user" | "human" | "request" => "user",
            "assistant" | "model" | "response" => "assistant",
            "think" | "thinking" => "assistant",
            _ => continue,
        };
        messages.push(Message {
            id: format!("g-{idx}"),
            role: norm_role.to_string(),
            content: content.trim().to_string(),
            created_at: now,
            branch_id: None,
            parent_id: None,
            attachments: Vec::new(),
        });
    }
    if messages.is_empty() {
        return None;
    }
    let provider = if filename.to_ascii_lowercase().contains("deepseek") {
        Provider::Deepseek
    } else {
        Provider::Unknown
    };
    let title = filename.trim_end_matches(".json").to_string();
    let id = compute_chat_id(provider, Some(filename), &title, &messages[0].content);
    Some(vec![Chat {
        id,
        external_id: Some(filename.to_string()),
        provider,
        title,
        source_url: None,
        created_at: now,
        updated_at: now,
        messages,
    }])
}

pub fn parse_markdown_chat(filename: &str, text: &str) -> Vec<Chat> {
    let trimmed = text.trim();
    if trimmed.is_empty() {
        return Vec::new();
    }
    let mut body = trimmed;
    let mut title = Path::new(filename)
        .file_stem()
        .and_then(|s| s.to_str())
        .unwrap_or("Imported Markdown")
        .to_string();
    let mut provider = Provider::Markdown;

    if let Some(rest) = trimmed.strip_prefix("---\n") {
        if let Some(end) = rest.find("\n---") {
            let fm = &rest[..end];
            for line in fm.lines() {
                if let Some(t) = line.strip_prefix("title:") {
                    let clean = t.trim().trim_matches('"').trim_matches('\'');
                    if !clean.is_empty() {
                        title = clean.to_string();
                    }
                } else if let Some(p) = line.strip_prefix("provider:") {
                    let clean = p.trim().trim_matches('"').trim_matches('\'');
                    if let Ok(parsed_p) = clean.parse::<Provider>() {
                        if parsed_p != Provider::Unknown {
                            provider = parsed_p;
                        }
                    }
                }
            }
            body = rest[end + 4..].trim();
        }
    }

    let now = Utc::now().timestamp();
    let mut messages = Vec::new();
    let mut current_role = "user".to_string();
    let mut current_buf = String::new();

    for line in body.lines() {
        if let Some(h) = line.strip_prefix("## ") {
            let role_cand = h.trim().to_ascii_lowercase();
            let next_role = if role_cand.starts_with("user") || role_cand.starts_with("human") {
                Some("user")
            } else if role_cand.starts_with("assistant")
                || role_cand.starts_with("chatgpt")
                || role_cand.starts_with("claude")
                || role_cand.starts_with("gemini")
                || role_cand.starts_with("grok")
            {
                Some("assistant")
            } else {
                None
            };
            if let Some(nr) = next_role {
                if !current_buf.trim().is_empty() {
                    messages.push(Message {
                        id: format!("md-{}", messages.len()),
                        role: current_role.clone(),
                        content: current_buf.trim().to_string(),
                        created_at: now,
                        branch_id: None,
                        parent_id: None,
                        attachments: Vec::new(),
                    });
                    current_buf.clear();
                }
                current_role = nr.to_string();
                continue;
            }
        }
        if line.starts_with("# ") && messages.is_empty() && current_buf.is_empty() {
            title = line.trim_start_matches("# ").trim().to_string();
            continue;
        }
        current_buf.push_str(line);
        current_buf.push('\n');
    }

    if !current_buf.trim().is_empty() {
        messages.push(Message {
            id: format!("md-{}", messages.len()),
            role: current_role,
            content: current_buf.trim().to_string(),
            created_at: now,
            branch_id: None,
            parent_id: None,
            attachments: Vec::new(),
        });
    }

    if messages.is_empty() {
        return Vec::new();
    }

    let id = compute_chat_id(provider, Some(filename), &title, &messages[0].content);
    vec![Chat {
        id,
        external_id: Some(filename.to_string()),
        provider,
        title,
        source_url: None,
        created_at: now,
        updated_at: now,
        messages,
    }]
}
