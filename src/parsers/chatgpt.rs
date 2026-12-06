use crate::db::compute_chat_id;
use crate::model::{Chat, Message, Provider};
use serde_json::Value;
use std::collections::{HashMap, HashSet};

pub fn parse_value(root: &Value) -> Result<Vec<Chat>, String> {
    let arr = root
        .as_array()
        .ok_or_else(|| "ChatGPT export root must be a JSON array".to_string())?;
    let mut chats = Vec::new();

    for conv in arr {
        let Some(mapping) = conv.get("mapping").and_then(|m| m.as_object()) else {
            continue;
        };

        let title = conv
            .get("title")
            .and_then(|v| v.as_str())
            .unwrap_or("Untitled ChatGPT")
            .to_string();
        let ext_id = conv
            .get("conversation_id")
            .or_else(|| conv.get("id"))
            .and_then(|v| v.as_str())
            .map(str::to_string);
        let created_at = conv
            .get("create_time")
            .and_then(|v| v.as_f64())
            .map(|f| f as i64)
            .unwrap_or(0);
        let updated_at = conv
            .get("update_time")
            .and_then(|v| v.as_f64())
            .map(|f| f as i64)
            .unwrap_or(created_at);

        let mut ordered_nodes: Vec<(&str, Option<&str>)> = Vec::new();
        let mut visited: HashSet<&str> = HashSet::new();

        // Primary branch: walk backwards from current_node to root, then reverse.
        if let Some(current) = conv.get("current_node").and_then(|v| v.as_str()) {
            let mut chain = Vec::new();
            let mut cursor = Some(current);
            while let Some(node_id) = cursor {
                if !visited.insert(node_id) {
                    break;
                }
                chain.push(node_id);
                cursor = mapping
                    .get(node_id)
                    .and_then(|n| n.get("parent"))
                    .and_then(|p| p.as_str());
            }
            chain.reverse();
            for nid in chain {
                ordered_nodes.push((nid, Some("main")));
            }
        }

        // Preserve any alternate regenerated branches not on the main path.
        let mut alt_nodes: Vec<(&str, i64)> = Vec::new();
        for (nid, node) in mapping {
            if visited.contains(nid.as_str()) {
                continue;
            }
            let ts = node
                .get("message")
                .and_then(|m| m.get("create_time"))
                .and_then(|t| t.as_f64())
                .map(|f| f as i64)
                .unwrap_or(0);
            alt_nodes.push((nid.as_str(), ts));
        }
        alt_nodes.sort_by_key(|(_, ts)| *ts);
        let mut alt_index: HashMap<&str, usize> = HashMap::new();
        for (nid, _) in alt_nodes {
            let parent = mapping
                .get(nid)
                .and_then(|n| n.get("parent"))
                .and_then(|p| p.as_str())
                .unwrap_or("alt");
            let branch_num = alt_index.entry(parent).or_insert(0);
            *branch_num += 1;
            ordered_nodes.push((nid, Some("alt")));
        }

        let mut messages = Vec::new();
        for (nid, branch_tag) in ordered_nodes {
            let Some(node) = mapping.get(nid) else {
                continue;
            };
            let Some(msg) = node.get("message").filter(|m| !m.is_null()) else {
                continue;
            };
            let role = msg
                .get("author")
                .and_then(|a| a.get("role"))
                .and_then(|r| r.as_str())
                .unwrap_or("");
            if !matches!(role, "user" | "assistant") {
                continue;
            }
            let content = extract_chatgpt_content(msg.get("content"));
            if content.trim().is_empty() {
                continue;
            }
            let ts = msg
                .get("create_time")
                .and_then(|v| v.as_f64())
                .map(|f| f as i64)
                .unwrap_or(created_at);
            let parent_id = node
                .get("parent")
                .and_then(|p| p.as_str())
                .map(str::to_string);
            messages.push(Message {
                id: msg
                    .get("id")
                    .and_then(|v| v.as_str())
                    .unwrap_or(nid)
                    .to_string(),
                role: role.to_string(),
                content,
                created_at: ts,
                branch_id: branch_tag.map(str::to_string),
                parent_id,
                attachments: Vec::new(),
            });
        }

        if messages.is_empty() {
            continue;
        }

        let id = compute_chat_id(
            Provider::Chatgpt,
            ext_id.as_deref(),
            &title,
            &messages[0].content,
        );
        let source_url = ext_id
            .as_deref()
            .map(|cid| format!("https://chatgpt.com/c/{cid}"));
        chats.push(Chat {
            id,
            external_id: ext_id,
            provider: Provider::Chatgpt,
            title,
            source_url,
            created_at,
            updated_at,
            messages,
        });
    }

    Ok(chats)
}

fn extract_chatgpt_content(content_val: Option<&Value>) -> String {
    let Some(c) = content_val else {
        return String::new();
    };
    let mut parts_out = Vec::new();
    if let Some(parts) = c.get("parts").and_then(|p| p.as_array()) {
        for part in parts {
            if let Some(s) = part.as_str() {
                if !s.trim().is_empty() {
                    parts_out.push(s.to_string());
                }
            } else if let Some(text) = part.get("text").and_then(|t| t.as_str()) {
                if !text.trim().is_empty() {
                    parts_out.push(text.to_string());
                }
            } else if let Some(ct) = part.get("content_type").and_then(|t| t.as_str()) {
                parts_out.push(format!("[{ct}]"));
            }
        }
    }
    if parts_out.is_empty() {
        if let Some(t) = c.get("text").and_then(|v| v.as_str()) {
            parts_out.push(t.to_string());
        } else if let Some(thoughts) = c.get("thoughts").and_then(|v| v.as_array()) {
            for th in thoughts {
                if let Some(summary) = th.get("summary").and_then(|v| v.as_str()) {
                    parts_out.push(format!("> Thinking: {summary}"));
                }
            }
        }
    }
    parts_out.join("\n\n")
}
