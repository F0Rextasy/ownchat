use crate::db::compute_chat_id;
use crate::model::{Attachment, Chat, Message, Provider};
use chrono::DateTime;
use serde_json::Value;

pub fn parse_value(root: &Value) -> Result<Vec<Chat>, String> {
    let arr = root
        .as_array()
        .ok_or_else(|| "Claude export root must be a JSON array".to_string())?;
    let mut chats = Vec::new();

    for conv in arr {
        let Some(raw_msgs) = conv.get("chat_messages").and_then(|m| m.as_array()) else {
            continue;
        };
        let ext_id = conv
            .get("uuid")
            .and_then(|v| v.as_str())
            .map(str::to_string);
        let title = conv
            .get("name")
            .and_then(|v| v.as_str())
            .filter(|s| !s.trim().is_empty())
            .unwrap_or("Untitled Claude Chat")
            .to_string();
        let created_at = parse_iso_ts(conv.get("created_at").and_then(|v| v.as_str()));
        let updated_at =
            parse_iso_ts(conv.get("updated_at").and_then(|v| v.as_str())).max(created_at);

        let mut messages = Vec::new();
        for (idx, m) in raw_msgs.iter().enumerate() {
            let sender = m.get("sender").and_then(|v| v.as_str()).unwrap_or("");
            let role = match sender {
                "human" | "user" => "user",
                "assistant" => "assistant",
                _ => continue,
            };

            let mut text = m
                .get("text")
                .and_then(|v| v.as_str())
                .unwrap_or("")
                .trim()
                .to_string();

            if text.is_empty() {
                if let Some(blocks) = m.get("content").and_then(|v| v.as_array()) {
                    let joined: Vec<&str> = blocks
                        .iter()
                        .filter_map(|b| b.get("text").and_then(|t| t.as_str()))
                        .collect();
                    text = joined.join("\n\n").trim().to_string();
                }
            }

            let mut attachments = Vec::new();
            if let Some(atts) = m.get("attachments").and_then(|a| a.as_array()) {
                for att in atts {
                    let name = att
                        .get("file_name")
                        .and_then(|v| v.as_str())
                        .unwrap_or("attachment")
                        .to_string();
                    let mime_type = att
                        .get("file_type")
                        .and_then(|v| v.as_str())
                        .unwrap_or("")
                        .to_string();
                    let extracted_text = att
                        .get("extracted_content")
                        .and_then(|v| v.as_str())
                        .unwrap_or("")
                        .to_string();
                    attachments.push(Attachment {
                        name,
                        mime_type,
                        extracted_text,
                    });
                }
            }

            if text.is_empty() && attachments.is_empty() {
                continue;
            }

            let msg_ts = parse_iso_ts(m.get("created_at").and_then(|v| v.as_str()));
            messages.push(Message {
                id: m
                    .get("uuid")
                    .and_then(|v| v.as_str())
                    .map(str::to_string)
                    .unwrap_or_else(|| format!("claude-{idx}")),
                role: role.to_string(),
                content: text,
                created_at: if msg_ts > 0 { msg_ts } else { created_at },
                branch_id: Some("main".to_string()),
                parent_id: None,
                attachments,
            });
        }

        if messages.is_empty() {
            continue;
        }

        let id = compute_chat_id(
            Provider::Claude,
            ext_id.as_deref(),
            &title,
            &messages[0].content,
        );
        let source_url = ext_id
            .as_deref()
            .map(|u| format!("https://claude.ai/chat/{u}"));
        chats.push(Chat {
            id,
            external_id: ext_id,
            provider: Provider::Claude,
            title,
            source_url,
            created_at,
            updated_at,
            messages,
        });
    }

    Ok(chats)
}

pub fn parse_iso_ts(raw: Option<&str>) -> i64 {
    let Some(s) = raw else {
        return 0;
    };
    DateTime::parse_from_rfc3339(s)
        .map(|dt| dt.timestamp())
        .unwrap_or(0)
}
