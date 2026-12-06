use crate::db::extract_fenced_code_blocks;
use crate::model::{Chat, TeleportTarget};
use crate::redact::{redact_secrets, RedactionHit};
use chrono::{DateTime, Utc};
use serde::{Deserialize, Serialize};
use std::collections::BTreeSet;
use std::path::{Path, PathBuf};

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct TeleportBrief {
    pub chat_id: String,
    pub target: TeleportTarget,
    pub target_url: Option<String>,
    pub brief: String,
    pub char_count: usize,
    pub redactions: Vec<RedactionHit>,
}

pub fn sanitize_filename(input: &str) -> String {
    let mut out = String::with_capacity(64);
    let mut prev_dash = false;
    for ch in input.chars() {
        let ok = ch.is_ascii_alphanumeric() || ch == '-' || ch == '_';
        if ok {
            out.push(ch.to_ascii_lowercase());
            prev_dash = false;
        } else if !prev_dash && !out.is_empty() {
            out.push('-');
            prev_dash = true;
        }
        if out.len() >= 56 {
            break;
        }
    }
    let trimmed = out.trim_matches('-').to_string();
    if trimmed.is_empty() {
        "untitled-chat".to_string()
    } else {
        trimmed
    }
}

pub fn format_ts(epoch_secs: i64) -> String {
    DateTime::<Utc>::from_timestamp(epoch_secs, 0)
        .map(|dt| dt.format("%Y-%m-%d %H:%M UTC").to_string())
        .unwrap_or_else(|| "1970-01-01 00:00 UTC".to_string())
}

pub fn format_date(epoch_secs: i64) -> String {
    DateTime::<Utc>::from_timestamp(epoch_secs, 0)
        .map(|dt| dt.format("%Y-%m-%d").to_string())
        .unwrap_or_else(|| "1970-01-01".to_string())
}

pub fn render_chat_markdown(chat: &Chat, redact: bool) -> (String, Vec<RedactionHit>) {
    let mut langs = BTreeSet::new();
    for msg in &chat.messages {
        for (lang, _) in extract_fenced_code_blocks(&msg.content) {
            if lang != "text" {
                langs.insert(lang);
            }
        }
    }

    let safe_title = chat.title.replace('"', "\\\"").replace('\n', " ");
    let mut body = String::new();
    body.push_str("---\n");
    body.push_str(&format!("id: \"{}\"\n", chat.id));
    body.push_str(&format!("title: \"{safe_title}\"\n"));
    body.push_str(&format!("provider: \"{}\"\n", chat.provider.as_str()));
    body.push_str(&format!("created_at: \"{}\"\n", format_ts(chat.created_at)));
    body.push_str(&format!("updated_at: \"{}\"\n", format_ts(chat.updated_at)));
    if let Some(url) = &chat.source_url {
        body.push_str(&format!("source_url: \"{}\"\n", url.replace('"', "")));
    }
    body.push_str(&format!("message_count: {}\n", chat.messages.len()));
    if !langs.is_empty() {
        let joined = langs
            .iter()
            .map(|l| format!("\"{l}\""))
            .collect::<Vec<_>>()
            .join(", ");
        body.push_str(&format!("languages: [{joined}]\n"));
    }
    body.push_str(&format!("redacted: {redact}\n"));
    body.push_str("---\n\n");
    body.push_str(&format!("# {}\n\n", chat.title));

    for msg in &chat.messages {
        let role_label = match msg.role.as_str() {
            "user" | "human" => "User",
            "assistant" | "model" => chat.provider.display_name(),
            "system" => "System",
            other => other,
        };
        body.push_str(&format!("## {role_label}\n\n"));
        body.push_str(msg.content.trim());
        body.push_str("\n\n");
        for att in &msg.attachments {
            if !att.extracted_text.trim().is_empty() {
                body.push_str(&format!(
                    "<details>\n<summary>Attachment: {}</summary>\n\n```\n{}\n```\n\n</details>\n\n",
                    att.name,
                    att.extracted_text.trim()
                ));
            }
        }
    }

    if redact {
        redact_secrets(&body)
    } else {
        (body, Vec::new())
    }
}

pub fn mirror_chat_to_dir(
    chat: &Chat,
    mirror_root: &Path,
    redact: bool,
) -> Result<(PathBuf, Vec<RedactionHit>), String> {
    let provider_dir = mirror_root.join(chat.provider.as_str());
    std::fs::create_dir_all(&provider_dir).map_err(|e| format!("create mirror dir: {e}"))?;

    let date = format_date(chat.updated_at);
    let slug = sanitize_filename(&chat.title);
    let short_id: String = chat.id.chars().take(8).collect();
    let filename = format!("{date}-{slug}-{short_id}.md");
    let full_path = provider_dir.join(filename);

    let (md, hits) = render_chat_markdown(chat, redact);
    std::fs::write(&full_path, md).map_err(|e| format!("write markdown mirror: {e}"))?;
    Ok((full_path, hits))
}

pub fn export_vault(
    chats: &[Chat],
    out_dir: &Path,
    redact: bool,
) -> Result<(usize, usize), String> {
    std::fs::create_dir_all(out_dir).map_err(|e| format!("create export dir: {e}"))?;
    let mut written = 0usize;
    let mut redaction_count = 0usize;
    for chat in chats {
        let (_, hits) = mirror_chat_to_dir(chat, out_dir, redact)?;
        written += 1;
        redaction_count += hits.iter().map(|h| h.count).sum::<usize>();
    }
    Ok((written, redaction_count))
}

pub fn build_teleport_brief(
    chat: &Chat,
    target: TeleportTarget,
    max_chars: usize,
    redact: bool,
) -> TeleportBrief {
    let budget = max_chars.clamp(2_000, 120_000);
    let mut raw = String::new();

    raw.push_str(&format!(
        "# Conversation Handoff (from {} via ownchat)\n",
        chat.provider.display_name()
    ));
    raw.push_str(&format!("Title: {}\n", chat.title));
    raw.push_str(&format!(
        "Date: {} | Messages: {}\n\n",
        format_ts(chat.updated_at),
        chat.messages.len()
    ));

    let instruction = match target {
        TeleportTarget::Ide => {
            "Context below was captured locally from a prior AI session. Continue the engineering work directly in this workspace without repeating prior explanations."
        }
        _ => {
            "I am continuing an earlier conversation from another AI tool. Read the context below, preserve all technical decisions and code snippets, and continue seamlessly from the final message."
        }
    };
    raw.push_str(instruction);
    raw.push_str("\n\n---\n\n");

    let mut turns = Vec::new();
    for msg in &chat.messages {
        let role = match msg.role.as_str() {
            "user" | "human" => "USER",
            "assistant" | "model" => "ASSISTANT",
            other => other,
        };
        turns.push(format!("### {role}\n{}\n\n", msg.content.trim()));
    }

    let total_turns_len: usize = turns.iter().map(|t| t.len()).sum();
    if raw.len() + total_turns_len <= budget {
        for t in &turns {
            raw.push_str(t);
        }
    } else if !turns.is_empty() {
        // Keep the opening context + as many recent turns as fit the character budget.
        let first = &turns[0];
        let reserve_first = first.len().min(budget / 4);
        let first_clipped: String = first.chars().take(reserve_first).collect();
        raw.push_str(&first_clipped);
        raw.push_str("\n[... earlier middle turns trimmed to fit handoff budget ...]\n\n");

        let mut tail = Vec::new();
        let mut used = raw.len();
        for t in turns.iter().skip(1).rev() {
            if used + t.len() > budget {
                break;
            }
            used += t.len();
            tail.push(t.as_str());
        }
        tail.reverse();
        if tail.is_empty() {
            if let Some(last) = turns.last() {
                let remain = budget.saturating_sub(raw.len());
                let clipped: String = last.chars().take(remain).collect();
                raw.push_str(&clipped);
            }
        } else {
            for t in tail {
                raw.push_str(t);
            }
        }
    }

    raw.push_str(
        "\n---\nPlease acknowledge the handoff briefly and continue from the last request.\n",
    );

    let (final_brief, hits) = if redact {
        redact_secrets(&raw)
    } else {
        (raw, Vec::new())
    };
    let char_count = final_brief.chars().count();

    TeleportBrief {
        chat_id: chat.id.clone(),
        target,
        target_url: target.url().map(str::to_string),
        brief: final_brief,
        char_count,
        redactions: hits,
    }
}
