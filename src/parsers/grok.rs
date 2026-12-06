use crate::db::compute_chat_id;
use crate::model::{Chat, Message, Provider};
use crate::parsers::claude::parse_iso_ts;
use serde_json::Value;

pub fn parse_value(root: &Value) -> Result<Vec<Chat>, String> {
    let items: Vec<&Value> = if let Some(arr) = root.as_array() {
        arr.iter().collect()
    } else if let Some(arr) = root.get("conversations").and_then(|c| c.as_array()) {
        arr.iter().collect()
    } else if root.get("conversation").is_some() {
        vec![root]
    } else {
        return Ok(Vec::new());
    };

    let mut chats = Vec::new();
    for item in items {
        let Some(conv) = item.get("conversation") else {
            continue;
        };
        let Some(responses) = item.get("responses").and_then(|r| r.as_array()) else {
            continue;
        };

        let ext_id = conv.get("id").and_then(|v| v.as_str()).map(str::to_string);
        let title = conv
            .get("title")
            .and_then(|v| v.as_str())
            .filter(|s| !s.trim().is_empty())
            .unwrap_or("Untitled Grok Chat")
            .to_string();
        let created_at = parse_grok_ts(conv.get("create_time"));
        let updated_at = parse_grok_ts(conv.get("modify_time")).max(created_at);

        let mut messages = Vec::new();
        for (idx, r) in responses.iter().enumerate() {
            let inner = r.get("response").unwrap_or(r);
            let sender = inner.get("sender").and_then(|v| v.as_str()).unwrap_or("");
            let role = match sender.to_ascii_lowercase().as_str() {
                "human" | "user" => "user",
                "assistant" | "grok" | "model" => "assistant",
                _ => continue,
            };
            let content = inner
                .get("message")
                .or_else(|| inner.get("text"))
                .and_then(|v| v.as_str())
                .unwrap_or("")
                .trim()
                .to_string();
            if content.is_empty() {
                continue;
            }
            let ts = parse_grok_ts(inner.get("create_time"));
            messages.push(Message {
                id: inner
                    .get("_id")
                    .and_then(|v| v.as_str())
                    .map(str::to_string)
                    .unwrap_or_else(|| format!("grok-{idx}")),
                role: role.to_string(),
                content,
                created_at: if ts > 0 { ts } else { created_at },
                branch_id: Some("main".to_string()),
                parent_id: None,
                attachments: Vec::new(),
            });
        }

        if messages.is_empty() {
            continue;
        }

        let id = compute_chat_id(
            Provider::Grok,
            ext_id.as_deref(),
            &title,
            &messages[0].content,
        );
        chats.push(Chat {
            id,
            external_id: ext_id,
            provider: Provider::Grok,
            title,
            source_url: Some("https://grok.com/".to_string()),
            created_at,
            updated_at,
            messages,
        });
    }

    Ok(chats)
}

fn parse_grok_ts(val: Option<&Value>) -> i64 {
    let Some(v) = val else {
        return 0;
    };
    if let Some(s) = v.as_str() {
        return parse_iso_ts(Some(s));
    }
    if let Some(n) = v.as_i64() {
        return if n > 10_000_000_000 { n / 1000 } else { n };
    }
    // MongoDB Extended JSON { "$date": { "$numberLong": "..." } } or { "$date": "..." }
    if let Some(date) = v.get("$date") {
        if let Some(s) = date.as_str() {
            return parse_iso_ts(Some(s));
        }
        if let Some(ms_str) = date.get("$numberLong").and_then(|n| n.as_str()) {
            if let Ok(ms) = ms_str.parse::<i64>() {
                return ms / 1000;
            }
        }
    }
    0
}
