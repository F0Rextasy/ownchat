use crate::model::{
    Attachment, Chat, ChatSummary, CodeSnippet, LanguageCount, Message, Provider, ProviderCount,
    SearchHit, VaultStats,
};
use rusqlite::{params, Connection, OptionalExtension};
use sha2::{Digest, Sha256};
use std::collections::HashMap;
use std::path::Path;
use std::str::FromStr;

pub struct VaultDb {
    conn: Connection,
}

#[derive(Debug, Default)]
pub struct ParsedSearchQuery {
    pub provider: Option<Provider>,
    pub language: Option<String>,
    pub has_code: bool,
    pub terms: Vec<String>,
}

impl VaultDb {
    pub fn open(path: &Path) -> Result<Self, String> {
        if let Some(parent) = path.parent() {
            std::fs::create_dir_all(parent).map_err(|e| format!("create db dir: {e}"))?;
        }
        let conn = Connection::open(path).map_err(|e| format!("open sqlite: {e}"))?;
        let db = Self { conn };
        db.init_schema()?;
        Ok(db)
    }

    pub fn open_in_memory() -> Result<Self, String> {
        let conn = Connection::open_in_memory().map_err(|e| format!("open memory sqlite: {e}"))?;
        let db = Self { conn };
        db.init_schema()?;
        Ok(db)
    }

    fn init_schema(&self) -> Result<(), String> {
        self.conn
            .execute_batch(
                "
                PRAGMA journal_mode = WAL;
                PRAGMA synchronous = NORMAL;
                PRAGMA foreign_keys = ON;

                CREATE TABLE IF NOT EXISTS chats (
                    id TEXT PRIMARY KEY,
                    external_id TEXT,
                    provider TEXT NOT NULL,
                    title TEXT NOT NULL,
                    source_url TEXT,
                    created_at INTEGER NOT NULL,
                    updated_at INTEGER NOT NULL,
                    message_count INTEGER NOT NULL DEFAULT 0,
                    snippet_count INTEGER NOT NULL DEFAULT 0,
                    preview TEXT NOT NULL DEFAULT ''
                );

                CREATE INDEX IF NOT EXISTS idx_chats_updated ON chats(updated_at DESC);
                CREATE INDEX IF NOT EXISTS idx_chats_provider ON chats(provider);

                CREATE TABLE IF NOT EXISTS messages (
                    id TEXT NOT NULL,
                    chat_id TEXT NOT NULL,
                    seq INTEGER NOT NULL,
                    role TEXT NOT NULL,
                    content TEXT NOT NULL,
                    created_at INTEGER NOT NULL,
                    branch_id TEXT,
                    parent_id TEXT,
                    attachments_json TEXT NOT NULL DEFAULT '[]',
                    PRIMARY KEY (chat_id, id),
                    FOREIGN KEY (chat_id) REFERENCES chats(id) ON DELETE CASCADE
                );

                CREATE INDEX IF NOT EXISTS idx_messages_chat_seq ON messages(chat_id, seq);

                CREATE TABLE IF NOT EXISTS snippets (
                    id INTEGER PRIMARY KEY AUTOINCREMENT,
                    chat_id TEXT NOT NULL,
                    chat_title TEXT NOT NULL,
                    provider TEXT NOT NULL,
                    language TEXT NOT NULL,
                    code TEXT NOT NULL,
                    created_at INTEGER NOT NULL,
                    FOREIGN KEY (chat_id) REFERENCES chats(id) ON DELETE CASCADE
                );

                CREATE INDEX IF NOT EXISTS idx_snippets_lang ON snippets(language);
                CREATE INDEX IF NOT EXISTS idx_snippets_chat ON snippets(chat_id);

                CREATE VIRTUAL TABLE IF NOT EXISTS messages_fts USING fts5(
                    chat_id UNINDEXED,
                    message_id UNINDEXED,
                    title,
                    content,
                    provider UNINDEXED,
                    tokenize = 'unicode61'
                );
                ",
            )
            .map_err(|e| format!("init schema: {e}"))
    }

    pub fn upsert_chat(&mut self, mut chat: Chat) -> Result<Chat, String> {
        if chat.id.trim().is_empty() {
            chat.id = compute_chat_id(
                chat.provider,
                chat.external_id.as_deref(),
                &chat.title,
                chat.messages
                    .first()
                    .map(|m| m.content.as_str())
                    .unwrap_or(""),
            );
        }
        if chat.title.trim().is_empty() {
            chat.title = derive_title(&chat.messages);
        }

        let extracted = extract_all_snippets(&chat);
        let preview = build_preview(&chat.messages);
        let msg_count = chat.messages.len();
        let snip_count = extracted.len();

        let tx = self
            .conn
            .transaction()
            .map_err(|e| format!("begin tx: {e}"))?;

        tx.execute(
            "DELETE FROM messages_fts WHERE chat_id = ?1",
            params![chat.id],
        )
        .map_err(|e| format!("clear fts: {e}"))?;
        tx.execute("DELETE FROM messages WHERE chat_id = ?1", params![chat.id])
            .map_err(|e| format!("clear messages: {e}"))?;
        tx.execute("DELETE FROM snippets WHERE chat_id = ?1", params![chat.id])
            .map_err(|e| format!("clear snippets: {e}"))?;

        tx.execute(
            "INSERT INTO chats (id, external_id, provider, title, source_url, created_at, updated_at, message_count, snippet_count, preview)
             VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10)
             ON CONFLICT(id) DO UPDATE SET
               external_id = excluded.external_id,
               provider = excluded.provider,
               title = excluded.title,
               source_url = excluded.source_url,
               created_at = MIN(chats.created_at, excluded.created_at),
               updated_at = MAX(chats.updated_at, excluded.updated_at),
               message_count = excluded.message_count,
               snippet_count = excluded.snippet_count,
               preview = excluded.preview",
            params![
                chat.id,
                chat.external_id,
                chat.provider.as_str(),
                chat.title,
                chat.source_url,
                chat.created_at,
                chat.updated_at,
                msg_count as i64,
                snip_count as i64,
                preview,
            ],
        )
        .map_err(|e| format!("upsert chat: {e}"))?;

        {
            let mut msg_stmt = tx
                .prepare(
                    "INSERT OR REPLACE INTO messages
                     (id, chat_id, seq, role, content, created_at, branch_id, parent_id, attachments_json)
                     VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9)",
                )
                .map_err(|e| format!("prep msg: {e}"))?;
            let mut fts_stmt = tx
                .prepare(
                    "INSERT INTO messages_fts (chat_id, message_id, title, content, provider)
                     VALUES (?1, ?2, ?3, ?4, ?5)",
                )
                .map_err(|e| format!("prep fts: {e}"))?;

            for (idx, msg) in chat.messages.iter_mut().enumerate() {
                if msg.id.trim().is_empty() {
                    msg.id = format!("m-{idx}");
                }
                let att_json =
                    serde_json::to_string(&msg.attachments).unwrap_or_else(|_| "[]".to_string());
                msg_stmt
                    .execute(params![
                        msg.id,
                        chat.id,
                        idx as i64,
                        msg.role,
                        msg.content,
                        msg.created_at,
                        msg.branch_id,
                        msg.parent_id,
                        att_json,
                    ])
                    .map_err(|e| format!("insert msg: {e}"))?;

                let mut searchable = msg.content.clone();
                for att in &msg.attachments {
                    if !att.extracted_text.is_empty() {
                        searchable.push('\n');
                        searchable.push_str(&att.name);
                        searchable.push('\n');
                        searchable.push_str(&att.extracted_text);
                    }
                }
                fts_stmt
                    .execute(params![
                        chat.id,
                        msg.id,
                        chat.title,
                        searchable,
                        chat.provider.as_str(),
                    ])
                    .map_err(|e| format!("insert fts: {e}"))?;
            }
        }

        {
            let mut snip_stmt = tx
                .prepare(
                    "INSERT INTO snippets (chat_id, chat_title, provider, language, code, created_at)
                     VALUES (?1, ?2, ?3, ?4, ?5, ?6)",
                )
                .map_err(|e| format!("prep snip: {e}"))?;
            for (lang, code, ts) in extracted {
                snip_stmt
                    .execute(params![
                        chat.id,
                        chat.title,
                        chat.provider.as_str(),
                        lang,
                        code,
                        ts,
                    ])
                    .map_err(|e| format!("insert snip: {e}"))?;
            }
        }

        tx.commit().map_err(|e| format!("commit tx: {e}"))?;
        Ok(chat)
    }

    pub fn upsert_many(&mut self, chats: Vec<Chat>) -> Result<Vec<Chat>, String> {
        let mut out = Vec::with_capacity(chats.len());
        for chat in chats {
            if !chat.messages.is_empty() {
                out.push(self.upsert_chat(chat)?);
            }
        }
        Ok(out)
    }

    pub fn list_chats(
        &self,
        provider: Option<Provider>,
        limit: usize,
        offset: usize,
    ) -> Result<Vec<ChatSummary>, String> {
        let mut out = Vec::new();
        if let Some(p) = provider {
            let mut stmt = self
                .conn
                .prepare(
                    "SELECT id, provider, title, source_url, created_at, updated_at, message_count, snippet_count, preview
                     FROM chats
                     WHERE provider = ?1
                     ORDER BY updated_at DESC
                     LIMIT ?2 OFFSET ?3",
                )
                .map_err(|e| format!("list chats provider: {e}"))?;
            let rows = stmt
                .query_map(
                    params![p.as_str(), limit as i64, offset as i64],
                    map_summary,
                )
                .map_err(|e| format!("query chats: {e}"))?;
            for row in rows {
                out.push(row.map_err(|e| format!("row chat: {e}"))?);
            }
        } else {
            let mut stmt = self
                .conn
                .prepare(
                    "SELECT id, provider, title, source_url, created_at, updated_at, message_count, snippet_count, preview
                     FROM chats
                     ORDER BY updated_at DESC
                     LIMIT ?1 OFFSET ?2",
                )
                .map_err(|e| format!("list chats: {e}"))?;
            let rows = stmt
                .query_map(params![limit as i64, offset as i64], map_summary)
                .map_err(|e| format!("query chats: {e}"))?;
            for row in rows {
                out.push(row.map_err(|e| format!("row chat: {e}"))?);
            }
        }
        Ok(out)
    }

    pub fn get_chat(&self, id: &str) -> Result<Option<Chat>, String> {
        let header = self
            .conn
            .query_row(
                "SELECT id, external_id, provider, title, source_url, created_at, updated_at
                 FROM chats WHERE id = ?1",
                params![id],
                |row| {
                    let prov_s: String = row.get(2)?;
                    Ok((
                        row.get::<_, String>(0)?,
                        row.get::<_, Option<String>>(1)?,
                        Provider::from_str(&prov_s).unwrap_or(Provider::Unknown),
                        row.get::<_, String>(3)?,
                        row.get::<_, Option<String>>(4)?,
                        row.get::<_, i64>(5)?,
                        row.get::<_, i64>(6)?,
                    ))
                },
            )
            .optional()
            .map_err(|e| format!("get chat: {e}"))?;

        let Some((id, external_id, provider, title, source_url, created_at, updated_at)) = header
        else {
            return Ok(None);
        };

        let mut stmt = self
            .conn
            .prepare(
                "SELECT id, role, content, created_at, branch_id, parent_id, attachments_json
                 FROM messages WHERE chat_id = ?1 ORDER BY seq ASC",
            )
            .map_err(|e| format!("prep get msgs: {e}"))?;
        let rows = stmt
            .query_map(params![id], |row| {
                let att_raw: String = row.get(6)?;
                let attachments: Vec<Attachment> =
                    serde_json::from_str(&att_raw).unwrap_or_default();
                Ok(Message {
                    id: row.get(0)?,
                    role: row.get(1)?,
                    content: row.get(2)?,
                    created_at: row.get(3)?,
                    branch_id: row.get(4)?,
                    parent_id: row.get(5)?,
                    attachments,
                })
            })
            .map_err(|e| format!("query msgs: {e}"))?;

        let mut messages = Vec::new();
        for r in rows {
            messages.push(r.map_err(|e| format!("row msg: {e}"))?);
        }

        Ok(Some(Chat {
            id,
            external_id,
            provider,
            title,
            source_url,
            created_at,
            updated_at,
            messages,
        }))
    }

    pub fn delete_chat(&self, id: &str) -> Result<bool, String> {
        self.conn
            .execute("DELETE FROM messages_fts WHERE chat_id = ?1", params![id])
            .map_err(|e| format!("delete fts: {e}"))?;
        let affected = self
            .conn
            .execute("DELETE FROM chats WHERE id = ?1", params![id])
            .map_err(|e| format!("delete chat: {e}"))?;
        Ok(affected > 0)
    }

    pub fn search(&self, raw_query: &str, limit: usize) -> Result<Vec<SearchHit>, String> {
        let parsed = parse_search_query(raw_query);
        let limit = limit.clamp(1, 200);

        if parsed.terms.is_empty() {
            return self.search_filter_only(&parsed, limit);
        }

        let fts_expr = parsed
            .terms
            .iter()
            .map(|t| format!("\"{}\"*", t.replace('"', "")))
            .collect::<Vec<_>>()
            .join(" AND ");

        let mut sql = String::from(
            "SELECT f.chat_id, f.message_id, c.provider, c.title, m.role,
                    snippet(messages_fts, 3, '[[', ']]', '...', 24) AS ex,
                    m.created_at, bm25(messages_fts) AS rank
             FROM messages_fts f
             JOIN chats c ON c.id = f.chat_id
             JOIN messages m ON m.chat_id = f.chat_id AND m.id = f.message_id
             WHERE messages_fts MATCH ?1",
        );

        let mut bound: Vec<String> = vec![fts_expr];
        if let Some(p) = parsed.provider {
            bound.push(p.as_str().to_string());
            sql.push_str(&format!(" AND c.provider = ?{}", bound.len()));
        }
        if parsed.has_code {
            sql.push_str(" AND c.snippet_count > 0");
        }
        if let Some(lang) = &parsed.language {
            bound.push(lang.to_ascii_lowercase());
            sql.push_str(&format!(
                " AND EXISTS (SELECT 1 FROM snippets s WHERE s.chat_id = c.id AND LOWER(s.language) = ?{})",
                bound.len()
            ));
        }

        sql.push_str(&format!(
            " ORDER BY rank ASC LIMIT {}",
            limit.saturating_mul(4).min(500)
        ));

        let mut stmt = self
            .conn
            .prepare(&sql)
            .map_err(|e| format!("prep search: {e}"))?;

        let params_refs: Vec<&dyn rusqlite::ToSql> =
            bound.iter().map(|s| s as &dyn rusqlite::ToSql).collect();
        let rows = stmt
            .query_map(params_refs.as_slice(), |row| {
                let prov_s: String = row.get(2)?;
                Ok(SearchHit {
                    chat_id: row.get(0)?,
                    message_id: row.get(1)?,
                    provider: Provider::from_str(&prov_s).unwrap_or(Provider::Unknown),
                    title: row.get(3)?,
                    role: row.get(4)?,
                    excerpt: row.get(5)?,
                    created_at: row.get(6)?,
                    rank: row.get(7)?,
                })
            })
            .map_err(|e| format!("run search: {e}"))?;

        let mut hits = Vec::new();
        let mut seen_chats = std::collections::HashSet::new();
        for r in rows {
            let hit = r.map_err(|e| format!("row hit: {e}"))?;
            if seen_chats.insert(hit.chat_id.clone()) {
                hits.push(hit);
                if hits.len() >= limit {
                    break;
                }
            }
        }
        Ok(hits)
    }

    fn search_filter_only(
        &self,
        parsed: &ParsedSearchQuery,
        limit: usize,
    ) -> Result<Vec<SearchHit>, String> {
        let mut sql = String::from(
            "SELECT c.id, c.provider, c.title, c.preview, c.updated_at
             FROM chats c WHERE 1=1",
        );
        let mut bound: Vec<String> = Vec::new();
        if let Some(p) = parsed.provider {
            bound.push(p.as_str().to_string());
            sql.push_str(&format!(" AND c.provider = ?{}", bound.len()));
        }
        if parsed.has_code {
            sql.push_str(" AND c.snippet_count > 0");
        }
        if let Some(lang) = &parsed.language {
            bound.push(lang.to_ascii_lowercase());
            sql.push_str(&format!(
                " AND EXISTS (SELECT 1 FROM snippets s WHERE s.chat_id = c.id AND LOWER(s.language) = ?{})",
                bound.len()
            ));
        }
        sql.push_str(&format!(" ORDER BY c.updated_at DESC LIMIT {limit}"));

        let mut stmt = self
            .conn
            .prepare(&sql)
            .map_err(|e| format!("prep filter search: {e}"))?;
        let params_refs: Vec<&dyn rusqlite::ToSql> =
            bound.iter().map(|s| s as &dyn rusqlite::ToSql).collect();
        let rows = stmt
            .query_map(params_refs.as_slice(), |row| {
                let prov_s: String = row.get(1)?;
                Ok(SearchHit {
                    chat_id: row.get(0)?,
                    message_id: String::new(),
                    provider: Provider::from_str(&prov_s).unwrap_or(Provider::Unknown),
                    title: row.get(2)?,
                    role: "summary".to_string(),
                    excerpt: row.get(3)?,
                    created_at: row.get(4)?,
                    rank: 0.0,
                })
            })
            .map_err(|e| format!("run filter search: {e}"))?;

        let mut hits = Vec::new();
        for r in rows {
            hits.push(r.map_err(|e| format!("row filter hit: {e}"))?);
        }
        Ok(hits)
    }

    pub fn list_snippets(
        &self,
        language: Option<&str>,
        query: Option<&str>,
        limit: usize,
    ) -> Result<Vec<CodeSnippet>, String> {
        let limit = limit.clamp(1, 200);
        let mut sql = String::from(
            "SELECT id, chat_id, chat_title, provider, language, code, created_at
             FROM snippets WHERE 1=1",
        );
        let mut bound: Vec<String> = Vec::new();
        if let Some(lang) = language.filter(|s| !s.trim().is_empty()) {
            bound.push(lang.trim().to_ascii_lowercase());
            sql.push_str(&format!(" AND LOWER(language) = ?{}", bound.len()));
        }
        if let Some(q) = query.filter(|s| !s.trim().is_empty()) {
            bound.push(format!("%{}%", q.trim().to_ascii_lowercase()));
            sql.push_str(&format!(
                " AND (LOWER(code) LIKE ?{0} OR LOWER(chat_title) LIKE ?{0})",
                bound.len()
            ));
        }
        sql.push_str(&format!(" ORDER BY created_at DESC, id DESC LIMIT {limit}"));

        let mut stmt = self
            .conn
            .prepare(&sql)
            .map_err(|e| format!("prep snippets: {e}"))?;
        let params_refs: Vec<&dyn rusqlite::ToSql> =
            bound.iter().map(|s| s as &dyn rusqlite::ToSql).collect();
        let rows = stmt
            .query_map(params_refs.as_slice(), |row| {
                let prov_s: String = row.get(3)?;
                Ok(CodeSnippet {
                    id: row.get(0)?,
                    chat_id: row.get(1)?,
                    chat_title: row.get(2)?,
                    provider: Provider::from_str(&prov_s).unwrap_or(Provider::Unknown),
                    language: row.get(4)?,
                    code: row.get(5)?,
                    created_at: row.get(6)?,
                })
            })
            .map_err(|e| format!("run snippets: {e}"))?;

        let mut out = Vec::new();
        for r in rows {
            out.push(r.map_err(|e| format!("row snip: {e}"))?);
        }
        Ok(out)
    }

    pub fn stats(&self) -> Result<VaultStats, String> {
        let total_chats: i64 = self
            .conn
            .query_row("SELECT COUNT(*) FROM chats", [], |r| r.get(0))
            .map_err(|e| format!("count chats: {e}"))?;
        let total_messages: i64 = self
            .conn
            .query_row("SELECT COUNT(*) FROM messages", [], |r| r.get(0))
            .map_err(|e| format!("count messages: {e}"))?;
        let total_snippets: i64 = self
            .conn
            .query_row("SELECT COUNT(*) FROM snippets", [], |r| r.get(0))
            .map_err(|e| format!("count snippets: {e}"))?;

        let mut providers = Vec::new();
        let mut p_stmt = self
            .conn
            .prepare(
                "SELECT provider, COUNT(*) FROM chats GROUP BY provider ORDER BY COUNT(*) DESC",
            )
            .map_err(|e| format!("prep prov stats: {e}"))?;
        let p_rows = p_stmt
            .query_map([], |r| {
                let p_str: String = r.get(0)?;
                let cnt: i64 = r.get(1)?;
                Ok(ProviderCount {
                    provider: Provider::from_str(&p_str).unwrap_or(Provider::Unknown),
                    count: cnt as usize,
                })
            })
            .map_err(|e| format!("query prov stats: {e}"))?;
        for r in p_rows {
            providers.push(r.map_err(|e| format!("row prov stats: {e}"))?);
        }

        let mut top_languages = Vec::new();
        let mut l_stmt = self
            .conn
            .prepare(
                "SELECT LOWER(language), COUNT(*) FROM snippets
                 WHERE language != '' AND language != 'text'
                 GROUP BY LOWER(language) ORDER BY COUNT(*) DESC LIMIT 12",
            )
            .map_err(|e| format!("prep lang stats: {e}"))?;
        let l_rows = l_stmt
            .query_map([], |r| {
                Ok(LanguageCount {
                    language: r.get(0)?,
                    count: r.get::<_, i64>(1)? as usize,
                })
            })
            .map_err(|e| format!("query lang stats: {e}"))?;
        for r in l_rows {
            top_languages.push(r.map_err(|e| format!("row lang stats: {e}"))?);
        }

        Ok(VaultStats {
            total_chats: total_chats as usize,
            total_messages: total_messages as usize,
            total_snippets: total_snippets as usize,
            providers,
            top_languages,
        })
    }

    pub fn all_chats(&self) -> Result<Vec<Chat>, String> {
        let summaries = self.list_chats(None, 100_000, 0)?;
        let mut out = Vec::with_capacity(summaries.len());
        for s in summaries {
            if let Some(chat) = self.get_chat(&s.id)? {
                out.push(chat);
            }
        }
        Ok(out)
    }
}

fn map_summary(row: &rusqlite::Row<'_>) -> rusqlite::Result<ChatSummary> {
    let prov_s: String = row.get(1)?;
    Ok(ChatSummary {
        id: row.get(0)?,
        provider: Provider::from_str(&prov_s).unwrap_or(Provider::Unknown),
        title: row.get(2)?,
        source_url: row.get(3)?,
        created_at: row.get(4)?,
        updated_at: row.get(5)?,
        message_count: row.get::<_, i64>(6)? as usize,
        snippet_count: row.get::<_, i64>(7)? as usize,
        preview: row.get(8)?,
    })
}

pub fn parse_search_query(raw: &str) -> ParsedSearchQuery {
    let mut parsed = ParsedSearchQuery::default();
    for token in raw.split_whitespace() {
        let lower = token.to_ascii_lowercase();
        if let Some(val) = lower.strip_prefix("from:") {
            if !val.is_empty() {
                parsed.provider = Some(Provider::from_str(val).unwrap_or(Provider::Unknown));
            }
        } else if let Some(val) = lower.strip_prefix("lang:") {
            if !val.is_empty() {
                parsed.language = Some(normalize_lang(val));
            }
        } else if lower == "has:code" {
            parsed.has_code = true;
        } else {
            let cleaned: String = token
                .chars()
                .filter(|c| c.is_alphanumeric() || *c == '_' || *c == '-' || *c == '.')
                .collect();
            if !cleaned.is_empty() {
                parsed.terms.push(cleaned);
            }
        }
    }
    parsed
}

pub fn compute_chat_id(
    provider: Provider,
    external_id: Option<&str>,
    title: &str,
    first_msg: &str,
) -> String {
    let mut hasher = Sha256::new();
    hasher.update(provider.as_str().as_bytes());
    hasher.update(b":");
    if let Some(ext) = external_id.filter(|s| !s.trim().is_empty()) {
        hasher.update(ext.trim().as_bytes());
    } else {
        hasher.update(title.trim().as_bytes());
        hasher.update(b":");
        hasher.update(first_msg.chars().take(200).collect::<String>().as_bytes());
    }
    let digest = hasher.finalize();
    let mut hex = String::with_capacity(24);
    for b in &digest[..12] {
        use std::fmt::Write;
        let _ = write!(&mut hex, "{b:02x}");
    }
    hex
}

fn derive_title(messages: &[Message]) -> String {
    let first = messages
        .iter()
        .find(|m| m.role == "user" && !m.content.trim().is_empty())
        .or_else(|| messages.first())
        .map(|m| m.content.trim())
        .unwrap_or("Untitled Chat");

    let first_line = first.lines().next().unwrap_or("Untitled Chat").trim();
    let clipped: String = first_line.chars().take(72).collect();
    if clipped.is_empty() {
        "Untitled Chat".to_string()
    } else {
        clipped
    }
}

fn build_preview(messages: &[Message]) -> String {
    let text = messages
        .iter()
        .find(|m| m.role == "user" && !m.content.trim().is_empty())
        .or_else(|| messages.first())
        .map(|m| m.content.as_str())
        .unwrap_or("");
    let compact: String = text
        .split_whitespace()
        .collect::<Vec<_>>()
        .join(" ")
        .chars()
        .take(180)
        .collect();
    compact
}

pub fn extract_fenced_code_blocks(markdown: &str) -> Vec<(String, String)> {
    let mut blocks = Vec::new();
    let mut in_fence = false;
    let mut fence_marker = "";
    let mut lang = String::new();
    let mut buf = String::new();

    for line in markdown.lines() {
        let trimmed = line.trim_start();
        if !in_fence {
            if let Some(rest) = trimmed.strip_prefix("```") {
                in_fence = true;
                fence_marker = "```";
                lang = normalize_lang(rest.split_whitespace().next().unwrap_or("text"));
                buf.clear();
            } else if let Some(rest) = trimmed.strip_prefix("~~~") {
                in_fence = true;
                fence_marker = "~~~";
                lang = normalize_lang(rest.split_whitespace().next().unwrap_or("text"));
                buf.clear();
            }
        } else if trimmed.starts_with(fence_marker) {
            let code = buf.trim_end().to_string();
            if !code.is_empty() {
                blocks.push((lang.clone(), code));
            }
            in_fence = false;
            lang.clear();
            buf.clear();
        } else {
            buf.push_str(line);
            buf.push('\n');
        }
    }

    blocks
}

fn extract_all_snippets(chat: &Chat) -> Vec<(String, String, i64)> {
    let mut out = Vec::new();
    let mut seen: HashMap<String, ()> = HashMap::new();
    for msg in &chat.messages {
        let ts = if msg.created_at > 0 {
            msg.created_at
        } else {
            chat.updated_at
        };
        for (lang, code) in extract_fenced_code_blocks(&msg.content) {
            if code.len() < 8 {
                continue;
            }
            let key = format!("{lang}:{code}");
            if seen.insert(key, ()).is_none() {
                out.push((lang, code, ts));
            }
        }
    }
    out
}

pub fn normalize_lang(raw: &str) -> String {
    let lower = raw
        .trim()
        .trim_matches(|c: char| !c.is_alphanumeric() && c != '+' && c != '#')
        .to_ascii_lowercase();
    match lower.as_str() {
        "" => "text".to_string(),
        "rs" => "rust".to_string(),
        "ts" | "tsx" => "typescript".to_string(),
        "js" | "jsx" | "mjs" | "cjs" => "javascript".to_string(),
        "py" | "python3" => "python".to_string(),
        "sh" | "shell" | "zsh" => "bash".to_string(),
        "ps1" | "pwsh" => "powershell".to_string(),
        "yml" => "yaml".to_string(),
        "md" => "markdown".to_string(),
        other => other.to_string(),
    }
}
