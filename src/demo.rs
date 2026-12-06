use crate::db::compute_chat_id;
use crate::model::{Chat, Message, Provider};

pub fn generate_demo_chats() -> Vec<Chat> {
    let base: i64 = 1_764_900_000;
    let items = vec![
        (
            Provider::Chatgpt,
            "demo-chatgpt-postgres",
            "PostgreSQL Partitioning & Zero-Downtime Index Migration",
            Some("https://chatgpt.com/c/demo-pg-partition"),
            base + 42_000,
            vec![
                (
                    "user",
                    "Our events table hit 420M rows in PostgreSQL 17 and queries are slowing down. How do we partition by month and add a composite index without locking writes?",
                ),
                (
                    "assistant",
                    "Use declarative RANGE partitioning on `created_at` and build indexes `CONCURRENTLY` on each child partition before attaching.\n\n```sql\nCREATE TABLE events_partitioned (\n  id BIGINT GENERATED ALWAYS AS IDENTITY,\n  tenant_id UUID NOT NULL,\n  created_at TIMESTAMPTZ NOT NULL,\n  payload JSONB NOT NULL,\n  PRIMARY KEY (id, created_at)\n) PARTITION BY RANGE (created_at);\n\nCREATE INDEX CONCURRENTLY idx_events_2026_12_tenant\n  ON events_2026_12 (tenant_id, created_at DESC);\n```\n\nAttach partitions with a `CHECK` constraint first so Postgres skips the full-table validation lock.",
                ),
                (
                    "user",
                    "Can you give me the Rust sqlx migration snippet and make sure we never leak our staging connection token?",
                ),
                (
                    "assistant",
                    "Here is a clean Rust helper. Notice how `ownchat` will automatically scrub secrets like `sk-demo-9f8e7d6c5b4a32109876543210` if you teleport this thread to another AI:\n\n```rust\npub async fn attach_month_partition(pool: &sqlx::PgPool, table: &str, start: &str, end: &str) -> Result<(), sqlx::Error> {\n    let sql = format!(\n        \"ALTER TABLE events_partitioned ATTACH PARTITION {table} FOR VALUES FROM ('{start}') TO ('{end}')\"\n    );\n    sqlx::query(&sql).execute(pool).await?;\n    Ok(())\n}\n```",
                ),
            ],
        ),
        (
            Provider::Claude,
            "demo-claude-rate-limit",
            "Design Local-First Sync Queue & Retry Backoff in TypeScript",
            Some("https://claude.ai/chat/demo-sync-queue"),
            base + 86_400,
            vec![
                (
                    "user",
                    "I hit my usage cap halfway through building an offline IndexedDB mutation queue. Give me a minimal exponential backoff scheduler with jitter in TypeScript.",
                ),
                (
                    "assistant",
                    "Use full jitter so reconnecting clients do not thundering-herd your API:\n\n```typescript\nexport function nextBackoffMs(attempt: number, baseMs = 500, capMs = 30_000): number {\n  const exp = Math.min(capMs, baseMs * 2 ** Math.min(attempt, 10));\n  return Math.floor(Math.random() * exp);\n}\n\nexport async function flushQueue<T>(items: T[], send: (item: T) => Promise<void>): Promise<void> {\n  for (const item of items) {\n    let attempt = 0;\n    while (true) {\n      try {\n        await send(item);\n        break;\n      } catch (err) {\n        if (++attempt >= 5) throw err;\n        await new Promise((r) => setTimeout(r, nextBackoffMs(attempt)));\n      }\n    }\n  }\n}\n```",
                ),
            ],
        ),
        (
            Provider::ClaudeCode,
            "demo-cc-fts5",
            "Benchmark SQLite FTS5 BM25 Ranking in Rust",
            None,
            base + 125_000,
            vec![
                (
                    "user",
                    "We need sub-5ms search over 10,000 chat messages in a single Rust binary without shipping an embedding model. How should we configure FTS5?",
                ),
                (
                    "assistant",
                    "Use `unicode61` tokenization, store `chat_id` and `provider` as `UNINDEXED`, and wrap multi-word terms with prefix matching:\n\n```sql\nCREATE VIRTUAL TABLE messages_fts USING fts5(\n  chat_id UNINDEXED,\n  message_id UNINDEXED,\n  title,\n  content,\n  provider UNINDEXED,\n  tokenize = 'unicode61'\n);\n```\n\nWrap bulk imports in a single SQLite transaction with `PRAGMA journal_mode = WAL; PRAGMA synchronous = NORMAL;` for 50x faster ingestion.",
                ),
            ],
        ),
        (
            Provider::Gemini,
            "demo-gemini-docker",
            "Shrink Multi-Stage Rust Docker Image to 12 MB with Distroless",
            Some("https://gemini.google.com/app"),
            base + 150_000,
            vec![
                (
                    "user",
                    "Our Rust microservice image is 1.1 GB. Give me a minimal multi-stage Dockerfile.",
                ),
                (
                    "assistant",
                    "Compile with `musl` in the builder stage and copy only the static binary into `scratch` or `distroless/static`:\n\n```dockerfile\nFROM rust:1.85-alpine AS builder\nRUN apk add --no-cache musl-dev\nWORKDIR /app\nCOPY . .\nRUN cargo build --release --target x86_64-unknown-linux-musl\n\nFROM gcr.io/distroless/static-debian12\nCOPY --from=builder /app/target/x86_64-unknown-linux-musl/release/app /app\nENTRYPOINT [\"/app\"]\n```",
                ),
            ],
        ),
        (
            Provider::Grok,
            "demo-grok-nginx",
            "Nginx Reverse Proxy WebSocket & Rate Limit Config",
            Some("https://grok.com/"),
            base + 170_000,
            vec![
                (
                    "user",
                    "Give me a clean Nginx snippet for WebSockets + 20 req/s burst rate limiting.",
                ),
                (
                    "assistant",
                    "Add a shared `limit_req_zone` in `http {}` and forward the `Upgrade` headers in your `location` block:\n\n```nginx\nlimit_req_zone $binary_remote_addr zone=api_limit:10m rate=20r/s;\n\nlocation /ws {\n  limit_req zone=api_limit burst=40 nodelay;\n  proxy_pass http://127.0.0.1:4190;\n  proxy_http_version 1.1;\n  proxy_set_header Upgrade $http_upgrade;\n  proxy_set_header Connection \"upgrade\";\n}\n```",
                ),
            ],
        ),
        (
            Provider::Perplexity,
            "demo-pplx-csp",
            "Strict Content-Security-Policy Headers for Localhost Apps",
            Some("https://www.perplexity.ai/"),
            base + 195_000,
            vec![
                (
                    "user",
                    "How do I protect a localhost developer web app against DNS rebinding and CSRF from random browser tabs?",
                ),
                (
                    "assistant",
                    "Bind strictly to `127.0.0.1`, require a per-install `Authorization: Bearer` token on every `/api/*` request, reject non-localhost/non-extension `Origin` headers, and set `X-Frame-Options: DENY` plus `Cache-Control: no-store`.",
                ),
            ],
        ),
    ];

    items
        .into_iter()
        .map(|(provider, ext, title, url, ts, msgs)| {
            let messages: Vec<Message> = msgs
                .into_iter()
                .enumerate()
                .map(|(i, (role, content))| Message {
                    id: format!("{ext}-m{i}"),
                    role: role.to_string(),
                    content: content.to_string(),
                    created_at: ts + (i as i64) * 90,
                    branch_id: Some("main".to_string()),
                    parent_id: None,
                    attachments: Vec::new(),
                })
                .collect();
            let id = compute_chat_id(provider, Some(ext), title, &messages[0].content);
            Chat {
                id,
                external_id: Some(ext.to_string()),
                provider,
                title: title.to_string(),
                source_url: url.map(str::to_string),
                created_at: ts,
                updated_at: ts + (messages.len() as i64) * 90,
                messages,
            }
        })
        .collect()
}
