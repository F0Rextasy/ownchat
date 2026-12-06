use axum::body::Body;
use axum::http::{header, Request, StatusCode};
use http_body_util::BodyExt;
use ownchat::db::VaultDb;
use ownchat::demo::generate_demo_chats;
use ownchat::markdown::{build_teleport_brief, export_vault, mirror_chat_to_dir};
use ownchat::mcp::handle_mcp_request;
use ownchat::model::{Provider, TeleportTarget};
use ownchat::parsers::{parse_bytes, parse_zip_bytes};
use ownchat::redact::{redact_secrets, total_redactions};
use ownchat::server::{build_router, AppState};
use serde_json::json;
use std::io::Write;
use std::sync::{Arc, Mutex};
use tower::ServiceExt;

#[test]
fn parses_chatgpt_mapping_tree_and_branches() {
    let sample = json!([
        {
            "conversation_id": "conv-gpt-1",
            "title": "Rust Async Channels",
            "create_time": 1764000000.0,
            "update_time": 1764000200.0,
            "current_node": "n3",
            "mapping": {
                "root": { "id": "root", "parent": null, "children": ["n1"], "message": null },
                "n1": {
                    "id": "n1",
                    "parent": "root",
                    "children": ["n2", "n2_alt"],
                    "message": {
                        "id": "m1",
                        "author": { "role": "user" },
                        "create_time": 1764000010.0,
                        "content": { "content_type": "text", "parts": ["Explain tokio mpsc vs broadcast"] }
                    }
                },
                "n2": {
                    "id": "n2",
                    "parent": "n1",
                    "children": ["n3"],
                    "message": {
                        "id": "m2",
                        "author": { "role": "assistant" },
                        "create_time": 1764000020.0,
                        "content": { "content_type": "text", "parts": ["```rust\nlet (tx, mut rx) = tokio::sync::mpsc::channel::<String>(32);\n```"] }
                    }
                },
                "n2_alt": {
                    "id": "n2_alt",
                    "parent": "n1",
                    "children": [],
                    "message": {
                        "id": "m2_alt",
                        "author": { "role": "assistant" },
                        "create_time": 1764000015.0,
                        "content": { "content_type": "text", "parts": ["Alternate branch answer"] }
                    }
                },
                "n3": {
                    "id": "n3",
                    "parent": "n2",
                    "children": [],
                    "message": {
                        "id": "m3",
                        "author": { "role": "user" },
                        "create_time": 1764000050.0,
                        "content": { "content_type": "text", "parts": ["Thanks!"] }
                    }
                }
            }
        }
    ]);

    let chats = parse_bytes("conversations.json", "json", sample.to_string().as_bytes())
        .expect("parse chatgpt");
    assert_eq!(chats.len(), 1);
    assert_eq!(chats[0].provider, Provider::Chatgpt);
    assert_eq!(chats[0].messages.len(), 4);
    assert_eq!(
        chats[0].messages[0].content,
        "Explain tokio mpsc vs broadcast"
    );
    assert_eq!(chats[0].messages[3].branch_id.as_deref(), Some("alt"));
}

#[test]
fn parses_claude_attachments_and_grok_and_gemini() {
    let claude = json!([
        {
            "uuid": "cl-1",
            "name": "SQL Tuning",
            "created_at": "2026-11-20T10:00:00Z",
            "updated_at": "2026-11-20T10:05:00Z",
            "chat_messages": [
                {
                    "uuid": "cm-1",
                    "sender": "human",
                    "text": "Review schema.sql",
                    "created_at": "2026-11-20T10:00:00Z",
                    "attachments": [
                        {
                            "file_name": "schema.sql",
                            "file_type": "text/plain",
                            "extracted_content": "CREATE TABLE users (id INT PRIMARY KEY);"
                        }
                    ]
                },
                {
                    "uuid": "cm-2",
                    "sender": "assistant",
                    "text": "Looks clean.\n```sql\nCREATE INDEX idx_users_id ON users(id);\n```",
                    "created_at": "2026-11-20T10:01:00Z"
                }
            ]
        }
    ]);
    let claude_chats = parse_bytes("conversations.json", "json", claude.to_string().as_bytes())
        .expect("parse claude");
    assert_eq!(claude_chats.len(), 1);
    assert_eq!(claude_chats[0].provider, Provider::Claude);
    assert_eq!(claude_chats[0].messages[0].attachments.len(), 1);

    let grok = json!({
        "conversations": [
            {
                "conversation": {
                    "id": "grok-1",
                    "title": "Nginx Proxying",
                    "create_time": "2026-11-25T12:00:00Z"
                },
                "responses": [
                    { "response": { "sender": "human", "message": "How to proxy websockets?" } },
                    { "response": { "sender": "assistant", "message": "Use proxy_http_version 1.1;" } }
                ]
            }
        ]
    });
    let grok_chats = parse_bytes(
        "prod-grok-backend.json",
        "json",
        grok.to_string().as_bytes(),
    )
    .expect("parse grok");
    assert_eq!(grok_chats.len(), 1);
    assert_eq!(grok_chats[0].provider, Provider::Grok);

    // Two Gemini prompts 2 hours apart should group into 2 separate sessions.
    let gemini = json!([
        {
            "header": "Gemini Apps",
            "title": "Prompted Explain Rust lifetimes",
            "time": "2026-11-25T10:00:00Z",
            "safeHtmlItem": [{ "html": "<p>Lifetimes ensure references stay valid.</p>" }]
        },
        {
            "header": "Gemini Apps",
            "title": "Prompted Give a Docker example",
            "time": "2026-11-25T13:00:00Z",
            "safeHtmlItem": [{ "html": "<p>Use multi-stage builds.</p>" }]
        }
    ]);
    let gem_chats = parse_bytes("MyActivity.json", "json", gemini.to_string().as_bytes())
        .expect("parse gemini");
    assert_eq!(gem_chats.len(), 2);
    assert_eq!(gem_chats[0].provider, Provider::Gemini);
}

#[test]
fn parses_claude_code_jsonl_skipping_noise() {
    let jsonl = concat!(
        r#"{"type":"queue-operation","operation":"enqueue","sessionId":"s1","timestamp":"2026-12-01T10:00:00Z"}"#,
        "\n",
        r#"{"type":"user","uuid":"u1","sessionId":"s1","timestamp":"2026-12-01T10:01:00Z","message":{"role":"user","content":"Fix the clippy warning"}}"#,
        "\n",
        r#"{"type":"attachment","uuid":"a1","sessionId":"s1","timestamp":"2026-12-01T10:01:01Z"}"#,
        "\n",
        r#"{"type":"assistant","uuid":"u2","parentUuid":"u1","sessionId":"s1","timestamp":"2026-12-01T10:01:05Z","message":{"role":"assistant","content":[{"type":"text","text":"Fixed in src/main.rs"}]}}"#,
        "\n"
    );
    let chats = parse_bytes("session.jsonl", "jsonl", jsonl.as_bytes()).expect("parse jsonl");
    assert_eq!(chats.len(), 1);
    assert_eq!(chats[0].provider, Provider::ClaudeCode);
    assert_eq!(chats[0].messages.len(), 2);
}

#[test]
fn zip_import_handles_valid_archive_and_skips_zip_slip() {
    let mut buf = Vec::new();
    {
        let cursor = std::io::Cursor::new(&mut buf);
        let mut zw = zip::ZipWriter::new(cursor);
        let opts = zip::write::SimpleFileOptions::default();
        zw.start_file("../evil.json", opts).expect("evil entry");
        zw.write_all(b"[]").expect("write evil");
        zw.start_file("conversations.json", opts)
            .expect("good entry");
        let payload = json!([{
            "uuid": "z-1",
            "name": "Zip Test",
            "created_at": "2026-12-01T00:00:00Z",
            "chat_messages": [
                { "uuid": "zm1", "sender": "human", "text": "Hello from zip" },
                { "uuid": "zm2", "sender": "assistant", "text": "Hi there!" }
            ]
        }]);
        zw.write_all(payload.to_string().as_bytes())
            .expect("write good");
        zw.finish().expect("finish zip");
    }
    let chats = parse_zip_bytes(&buf).expect("parse zip");
    assert_eq!(chats.len(), 1);
    assert_eq!(chats[0].title, "Zip Test");
}

#[test]
fn redacts_secrets_across_export_and_teleport() {
    let leaky = "OPENAI_API_KEY=sk-proj-abcdefghijklmnopqrstuvwxyz1234\nGITHUB_TOKEN=ghp_1234567890abcdefghij1234567890\nAWS=AKIAIOSFODNN7EXAMPLE\nAuthorization: Bearer super_secret_token_value_123456";
    let (clean, hits) = redact_secrets(leaky);
    assert!(total_redactions(&hits) >= 4);
    assert!(!clean.contains("sk-proj-"));
    assert!(!clean.contains("ghp_1234567890"));
    assert!(!clean.contains("AKIAIOSFODNN7EXAMPLE"));
    assert!(!clean.contains("super_secret_token_value"));

    let mut db = VaultDb::open_in_memory().expect("db");
    let saved = db.upsert_many(generate_demo_chats()).expect("seed");
    let pg = saved
        .iter()
        .find(|c| c.title.contains("PostgreSQL"))
        .expect("pg chat");

    let brief = build_teleport_brief(pg, TeleportTarget::Claude, 24_000, true);
    assert!(!brief.brief.contains("sk-demo-"));
    assert!(total_redactions(&brief.redactions) >= 1);

    let tmp = tempfile::tempdir().expect("tmp");
    let (mirror_path, _) = mirror_chat_to_dir(pg, tmp.path(), true).expect("mirror");
    assert!(mirror_path.exists());
    let md_content = std::fs::read_to_string(mirror_path).expect("read md");
    assert!(!md_content.contains("sk-demo-"));

    let out_dir = tmp.path().join("vault");
    let (count, redacted) = export_vault(&saved, &out_dir, true).expect("export");
    assert_eq!(count, saved.len());
    assert!(redacted >= 1);
}

#[test]
fn fts5_search_filters_and_mcp_protocol_work() {
    let mut db = VaultDb::open_in_memory().expect("db");
    let saved = db.upsert_many(generate_demo_chats()).expect("seed");
    assert_eq!(saved.len(), 6);

    let hits = db
        .search("from:chatgpt lang:rust partition", 10)
        .expect("search");
    assert_eq!(hits.len(), 1);
    assert_eq!(hits[0].provider, Provider::Chatgpt);

    let rust_snips = db.list_snippets(Some("rust"), None, 10).expect("snips");
    assert!(!rust_snips.is_empty());

    // MCP initialize + tools/list + search_chats
    let init = handle_mcp_request(
        &db,
        &json!({"jsonrpc": "2.0", "id": 1, "method": "initialize"}),
    )
    .expect("init resp");
    assert_eq!(init["result"]["serverInfo"]["name"], "ownchat");

    let call = handle_mcp_request(
        &db,
        &json!({
            "jsonrpc": "2.0",
            "id": 2,
            "method": "tools/call",
            "params": {
                "name": "search_chats",
                "arguments": { "query": "from:claude backoff" }
            }
        }),
    )
    .expect("call resp");
    let text = call["result"]["content"][0]["text"].as_str().unwrap_or("");
    assert!(text.contains("Sync Queue"));
}

#[tokio::test]
async fn http_api_enforces_bearer_token_and_origin() {
    let mut db = VaultDb::open_in_memory().expect("db");
    db.upsert_many(generate_demo_chats()).expect("seed");
    let tmp = tempfile::tempdir().expect("tmp");
    let token = "test-secret-bearer-token-1234567890abcdef".to_string();
    let state = Arc::new(AppState {
        db: Mutex::new(db),
        token: token.clone(),
        mirror_dir: Some(tmp.path().join("chats")),
        data_dir: tmp.path().to_path_buf(),
    });
    let app = build_router(state);

    // 1. Health endpoint works without auth
    let health = app
        .clone()
        .oneshot(
            Request::builder()
                .uri("/api/health")
                .body(Body::empty())
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(health.status(), StatusCode::OK);

    // 2. Missing bearer token -> 401
    let unauth = app
        .clone()
        .oneshot(
            Request::builder()
                .uri("/api/stats")
                .body(Body::empty())
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(unauth.status(), StatusCode::UNAUTHORIZED);

    // 3. Evil cross-site Origin even with token -> 403
    let evil = app
        .clone()
        .oneshot(
            Request::builder()
                .uri("/api/stats")
                .header(header::ORIGIN, "https://evil.example.com")
                .header(header::AUTHORIZATION, format!("Bearer {token}"))
                .body(Body::empty())
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(evil.status(), StatusCode::FORBIDDEN);

    // 4. Valid chrome-extension Origin + Bearer token capture -> 200 & live .md mirror written
    let cap_body = json!({
        "provider": "chatgpt",
        "title": "Captured Live Thread",
        "source_url": "https://chatgpt.com/c/live-1",
        "messages": [
            { "role": "user", "content": "Write hello world in rust" },
            { "role": "assistant", "content": "```rust\nfn main() { println!(\"hi\"); }\n```" }
        ]
    });
    let cap = app
        .clone()
        .oneshot(
            Request::builder()
                .method("POST")
                .uri("/api/capture")
                .header(header::ORIGIN, "chrome-extension://abcdefghijklmnop")
                .header(header::AUTHORIZATION, format!("Bearer {token}"))
                .header(header::CONTENT_TYPE, "application/json")
                .body(Body::from(cap_body.to_string()))
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(cap.status(), StatusCode::OK);
    let body_bytes = cap.into_body().collect().await.unwrap().to_bytes();
    let parsed: serde_json::Value = serde_json::from_slice(&body_bytes).unwrap();
    assert_eq!(parsed["saved"], true);
    assert!(parsed["mirror_path"]
        .as_str()
        .unwrap_or("")
        .ends_with(".md"));
}

#[test]
fn supports_all_18_web_ai_providers_and_teleport_targets() {
    use std::str::FromStr;

    let all_web = [
        ("chatgpt", Provider::Chatgpt, "https://chatgpt.com/"),
        ("claude", Provider::Claude, "https://claude.ai/new"),
        ("gemini", Provider::Gemini, "https://gemini.google.com/app"),
        ("grok", Provider::Grok, "https://grok.com/"),
        (
            "perplexity",
            Provider::Perplexity,
            "https://www.perplexity.ai/",
        ),
        ("deepseek", Provider::Deepseek, "https://chat.deepseek.com/"),
        (
            "ai-studio",
            Provider::AiStudio,
            "https://aistudio.google.com/prompts/new_chat",
        ),
        ("mistral", Provider::Mistral, "https://chat.mistral.ai/chat"),
        ("qwen", Provider::Qwen, "https://chat.qwen.ai/"),
        ("kimi", Provider::Kimi, "https://www.kimi.com/"),
        ("poe", Provider::Poe, "https://poe.com/"),
        (
            "copilot",
            Provider::Copilot,
            "https://copilot.microsoft.com/",
        ),
        ("meta-ai", Provider::MetaAi, "https://www.meta.ai/"),
        ("duck-ai", Provider::DuckAi, "https://duck.ai/"),
        ("t3-chat", Provider::T3Chat, "https://t3.chat/"),
        (
            "huggingchat",
            Provider::Huggingchat,
            "https://huggingface.co/chat/",
        ),
        (
            "openrouter",
            Provider::Openrouter,
            "https://openrouter.ai/chat",
        ),
        ("zai", Provider::Zai, "https://chat.z.ai/"),
    ];

    for (slug, expected_provider, expected_url) in all_web {
        let p = Provider::from_str(slug).expect("provider parse");
        assert_eq!(p, expected_provider);
        assert_eq!(p.as_str(), slug);

        let target = TeleportTarget::from_str(slug).expect("target parse");
        assert_eq!(target.url(), Some(expected_url));
    }
}
