use crate::db::compute_chat_id;
use crate::model::{Chat, Message, Provider};
use crate::parsers::claude::parse_iso_ts;
use regex::Regex;
use serde_json::Value;

const SESSION_GAP_SECS: i64 = 30 * 60;

struct GeminiEntry {
    ts: i64,
    prompt: String,
    response: String,
}

pub fn parse_takeout_json_value(root: &Value) -> Result<Vec<Chat>, String> {
    let arr = root
        .as_array()
        .ok_or_else(|| "Gemini Takeout JSON must be an array".to_string())?;
    let mut entries = Vec::new();

    for item in arr {
        let header = item.get("header").and_then(|v| v.as_str()).unwrap_or("");
        if !header.to_ascii_lowercase().contains("gemini")
            && !header.to_ascii_lowercase().contains("bard")
        {
            continue;
        }
        let title_raw = item.get("title").and_then(|v| v.as_str()).unwrap_or("");
        let prompt = title_raw
            .strip_prefix("Prompted ")
            .unwrap_or(title_raw)
            .trim()
            .to_string();
        if prompt.is_empty() {
            continue;
        }
        let ts = parse_iso_ts(item.get("time").and_then(|v| v.as_str()));
        let response = item
            .get("safeHtmlItem")
            .and_then(|v| v.as_array())
            .and_then(|a| a.first())
            .and_then(|x| x.get("html"))
            .and_then(|h| h.as_str())
            .map(strip_html_tags)
            .unwrap_or_default();

        entries.push(GeminiEntry {
            ts,
            prompt,
            response,
        });
    }

    Ok(group_entries_into_chats(entries))
}

pub fn parse_takeout_html(html: &str) -> Result<Vec<Chat>, String> {
    let re =
        Regex::new(r"(?is)Prompted\s+([^<]{3,500})").map_err(|e| format!("html regex: {e}"))?;
    let mut entries = Vec::new();
    for (idx, cap) in re.captures_iter(html).enumerate() {
        let prompt = cap[1].trim().to_string();
        if !prompt.is_empty() {
            entries.push(GeminiEntry {
                ts: (idx as i64) * 60,
                prompt,
                response: String::new(),
            });
        }
    }
    Ok(group_entries_into_chats(entries))
}

fn group_entries_into_chats(mut entries: Vec<GeminiEntry>) -> Vec<Chat> {
    if entries.is_empty() {
        return Vec::new();
    }
    entries.sort_by_key(|e| e.ts);

    let mut groups: Vec<Vec<GeminiEntry>> = Vec::new();
    for entry in entries {
        let start_new = match groups.last().and_then(|g| g.last()) {
            None => true,
            Some(prev) => (entry.ts - prev.ts).abs() > SESSION_GAP_SECS,
        };
        if start_new {
            groups.push(vec![entry]);
        } else if let Some(last) = groups.last_mut() {
            last.push(entry);
        }
    }

    let mut chats = Vec::new();
    for (g_idx, group) in groups.into_iter().enumerate() {
        let created_at = group.first().map(|e| e.ts).unwrap_or(0);
        let updated_at = group.last().map(|e| e.ts).unwrap_or(created_at);
        let title: String = group[0].prompt.chars().take(72).collect();
        let mut messages = Vec::new();
        for (i, e) in group.into_iter().enumerate() {
            messages.push(Message {
                id: format!("gem-{g_idx}-u-{i}"),
                role: "user".to_string(),
                content: e.prompt,
                created_at: e.ts,
                branch_id: Some("main".to_string()),
                parent_id: None,
                attachments: Vec::new(),
            });
            if !e.response.trim().is_empty() {
                messages.push(Message {
                    id: format!("gem-{g_idx}-a-{i}"),
                    role: "assistant".to_string(),
                    content: e.response,
                    created_at: e.ts,
                    branch_id: Some("main".to_string()),
                    parent_id: None,
                    attachments: Vec::new(),
                });
            }
        }
        let ext = format!("gemini-session-{created_at}-{g_idx}");
        let id = compute_chat_id(Provider::Gemini, Some(&ext), &title, &messages[0].content);
        chats.push(Chat {
            id,
            external_id: Some(ext),
            provider: Provider::Gemini,
            title,
            source_url: Some("https://gemini.google.com/app".to_string()),
            created_at,
            updated_at,
            messages,
        });
    }
    chats
}

fn strip_html_tags(input: &str) -> String {
    let mut out = String::with_capacity(input.len());
    let mut in_tag = false;
    for ch in input.chars() {
        match ch {
            '<' => {
                in_tag = true;
                out.push(' ');
            }
            '>' => in_tag = false,
            _ if !in_tag => out.push(ch),
            _ => {}
        }
    }
    out.replace("&quot;", "\"")
        .replace("&amp;", "&")
        .replace("&lt;", "<")
        .replace("&gt;", ">")
        .replace("&#39;", "'")
        .split_whitespace()
        .collect::<Vec<_>>()
        .join(" ")
}
