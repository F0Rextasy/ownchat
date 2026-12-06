use clap::{Parser, Subcommand};
use ownchat::db::VaultDb;
use ownchat::demo::generate_demo_chats;
use ownchat::markdown::{build_teleport_brief, export_vault, mirror_chat_to_dir};
use ownchat::mcp::run_stdio_server;
use ownchat::model::{Chat, Message, Provider, TeleportTarget};
use ownchat::parsers::{local_cli, parse_path};
use ownchat::server::{build_router, load_or_create_token, AppState};
use std::net::SocketAddr;
use std::path::{Path, PathBuf};
use std::str::FromStr;
use std::sync::{Arc, Mutex};
use std::time::Instant;

#[derive(Parser, Debug)]
#[command(
    name = "ownchat",
    version,
    about = "100% local multi-AI chat archive, <5ms FTS5 search, live Markdown mirror, cross-AI Teleport, and read-only MCP."
)]
struct Cli {
    /// Custom data directory (defaults to ~/.ownchat)
    #[arg(long, global = true)]
    data_dir: Option<PathBuf>,

    /// Live Markdown mirror directory (defaults to <data_dir>/chats)
    #[arg(long, global = true)]
    mirror_dir: Option<PathBuf>,

    /// Load realistic multi-AI demo archive in memory (zero disk writes)
    #[arg(long)]
    demo: bool,

    /// Port for the local web UI & Chrome extension bridge
    #[arg(long, default_value_t = 4190)]
    port: u16,

    /// Do not automatically open the browser when starting the server
    #[arg(long)]
    no_open: bool,

    #[command(subcommand)]
    command: Option<Commands>,
}

#[derive(Subcommand, Debug)]
enum Commands {
    /// Start the local web UI and Chrome extension bridge on 127.0.0.1
    Serve {
        #[arg(long, default_value_t = 4190)]
        port: u16,
        #[arg(long)]
        demo: bool,
        #[arg(long)]
        no_open: bool,
    },
    /// Import a ZIP archive, JSON, JSONL, HTML Takeout, Markdown file, or folder
    Import { path: PathBuf },
    /// Auto-discover local Claude Code, Codex CLI, and Gemini CLI sessions
    SyncLocal,
    /// Search all saved chats in <5ms (supports from:, lang:, has:code)
    Search {
        query: Vec<String>,
        #[arg(long, default_value_t = 15)]
        limit: usize,
    },
    /// Export all saved chats as clean Obsidian-ready Markdown files
    Export {
        out_dir: PathBuf,
        #[arg(long, default_value_t = true)]
        redact: bool,
    },
    /// Build a secret-scrubbed handoff brief to continue a chat in another AI or IDE
    Teleport {
        chat_id: String,
        #[arg(long, default_value = "ide")]
        target: String,
        #[arg(long, default_value_t = 24000)]
        max_chars: usize,
        #[arg(long, default_value_t = true)]
        redact: bool,
    },
    /// Run the read-only local MCP server over stdio (JSON-RPC 2.0)
    Mcp,
    /// Run a reproducible local ingestion & FTS5 search benchmark
    Bench {
        #[arg(long, default_value_t = 10000)]
        messages: usize,
    },
}

fn default_data_dir(override_dir: Option<PathBuf>) -> PathBuf {
    override_dir.unwrap_or_else(|| {
        dirs::home_dir()
            .unwrap_or_else(|| PathBuf::from("."))
            .join(".ownchat")
    })
}

#[tokio::main]
async fn main() {
    let cli = Cli::parse();
    let data_dir = default_data_dir(cli.data_dir.clone());
    let mirror_dir = cli
        .mirror_dir
        .clone()
        .or_else(|| Some(data_dir.join("chats")));

    let res = match cli.command {
        None => run_serve(data_dir, mirror_dir, cli.port, cli.demo, cli.no_open).await,
        Some(Commands::Serve {
            port,
            demo,
            no_open,
        }) => {
            run_serve(
                data_dir,
                mirror_dir,
                port,
                demo || cli.demo,
                no_open || cli.no_open,
            )
            .await
        }
        Some(Commands::Import { path }) => run_import(&data_dir, mirror_dir.as_deref(), &path),
        Some(Commands::SyncLocal) => run_sync_local(&data_dir, mirror_dir.as_deref()),
        Some(Commands::Search { query, limit }) => run_search(&data_dir, &query.join(" "), limit),
        Some(Commands::Export { out_dir, redact }) => run_export(&data_dir, &out_dir, redact),
        Some(Commands::Teleport {
            chat_id,
            target,
            max_chars,
            redact,
        }) => run_teleport(&data_dir, &chat_id, &target, max_chars, redact),
        Some(Commands::Mcp) => run_mcp(&data_dir),
        Some(Commands::Bench { messages }) => run_bench(messages),
    };

    if let Err(e) = res {
        eprintln!("ownchat error: {e}");
        std::process::exit(1);
    }
}

async fn run_serve(
    data_dir: PathBuf,
    mirror_dir: Option<PathBuf>,
    port: u16,
    demo: bool,
    no_open: bool,
) -> Result<(), String> {
    let (db, token, active_mirror) = if demo {
        let mut mem = VaultDb::open_in_memory()?;
        mem.upsert_many(generate_demo_chats())?;
        (
            mem,
            "demo-local-token-0000000000000000000000".to_string(),
            None,
        )
    } else {
        let db_path = data_dir.join("ownchat.db");
        let mut disk = VaultDb::open(&db_path)?;
        let token = load_or_create_token(&data_dir)?;
        // Auto-discover local CLI sessions on first empty launch.
        if disk.stats()?.total_chats == 0 {
            let discovered = local_cli::discover_local_cli_chats();
            if !discovered.is_empty() {
                let saved = disk.upsert_many(discovered)?;
                if let Some(m) = &mirror_dir {
                    for c in &saved {
                        let _ = mirror_chat_to_dir(c, m, false);
                    }
                }
            }
        }
        (disk, token, mirror_dir)
    };

    let stats = db.stats()?;
    let url = format!("http://127.0.0.1:{port}");
    println!("ownchat v{}", env!("CARGO_PKG_VERSION"));
    println!("  Local UI:    {url}");
    println!(
        "  Archive:     {} chats · {} messages · {} code snippets",
        stats.total_chats, stats.total_messages, stats.total_snippets
    );
    if demo {
        println!("  Mode:        DEMO (in-memory synthetic dataset)");
    } else {
        println!("  Vault DB:    {}", data_dir.join("ownchat.db").display());
        println!("  Token file:  {}", data_dir.join("token").display());
    }

    let state = Arc::new(AppState {
        db: Mutex::new(db),
        token,
        mirror_dir: active_mirror,
        data_dir,
    });
    let app = build_router(state);
    let addr = SocketAddr::from(([127, 0, 0, 1], port));
    let listener = tokio::net::TcpListener::bind(addr)
        .await
        .map_err(|e| format!("bind {addr}: {e}"))?;

    if !no_open {
        let _ = open::that(&url);
    }

    axum::serve(listener, app)
        .with_graceful_shutdown(async {
            let _ = tokio::signal::ctrl_c().await;
        })
        .await
        .map_err(|e| format!("serve error: {e}"))
}

fn run_import(data_dir: &Path, mirror_dir: Option<&Path>, path: &Path) -> Result<(), String> {
    let start = Instant::now();
    let parsed = parse_path(path)?;
    let mut db = VaultDb::open(&data_dir.join("ownchat.db"))?;
    let saved = db.upsert_many(parsed)?;
    if let Some(m) = mirror_dir {
        for c in &saved {
            let _ = mirror_chat_to_dir(c, m, false);
        }
    }
    let msg_total: usize = saved.iter().map(|c| c.messages.len()).sum();
    println!(
        "Imported {} chats ({} messages) in {:.1} ms",
        saved.len(),
        msg_total,
        start.elapsed().as_secs_f64() * 1000.0
    );
    Ok(())
}

fn run_sync_local(data_dir: &Path, mirror_dir: Option<&Path>) -> Result<(), String> {
    let discovered = local_cli::discover_local_cli_chats();
    let mut db = VaultDb::open(&data_dir.join("ownchat.db"))?;
    let saved = db.upsert_many(discovered)?;
    if let Some(m) = mirror_dir {
        for c in &saved {
            let _ = mirror_chat_to_dir(c, m, false);
        }
    }
    println!("Synced {} local CLI sessions.", saved.len());
    Ok(())
}

fn run_search(data_dir: &Path, query: &str, limit: usize) -> Result<(), String> {
    let db = VaultDb::open(&data_dir.join("ownchat.db"))?;
    let start = Instant::now();
    let hits = db.search(query, limit)?;
    let ms = start.elapsed().as_secs_f64() * 1000.0;
    println!("{} hits in {:.2} ms:", hits.len(), ms);
    for h in hits {
        println!(
            "  [{}] {} ({}) — {}",
            h.provider.display_name(),
            h.title,
            h.chat_id,
            h.excerpt.replace('\n', " ")
        );
    }
    Ok(())
}

fn run_export(data_dir: &Path, out_dir: &Path, redact: bool) -> Result<(), String> {
    let db = VaultDb::open(&data_dir.join("ownchat.db"))?;
    let chats = db.all_chats()?;
    let (count, redactions) = export_vault(&chats, out_dir, redact)?;
    println!(
        "Exported {} chats to {} ({} secrets redacted).",
        count,
        out_dir.display(),
        redactions
    );
    Ok(())
}

fn run_teleport(
    data_dir: &Path,
    chat_id: &str,
    target_str: &str,
    max_chars: usize,
    redact: bool,
) -> Result<(), String> {
    let db = VaultDb::open(&data_dir.join("ownchat.db"))?;
    let chat = db
        .get_chat(chat_id)?
        .ok_or_else(|| format!("Chat not found: {chat_id}"))?;
    let target = TeleportTarget::from_str(target_str)?;
    let brief = build_teleport_brief(&chat, target, max_chars, redact);
    println!("{}", brief.brief);
    Ok(())
}

fn run_mcp(data_dir: &Path) -> Result<(), String> {
    let db = VaultDb::open(&data_dir.join("ownchat.db"))?;
    run_stdio_server(&db)
}

fn run_bench(total_messages: usize) -> Result<(), String> {
    let total_messages = total_messages.max(100);
    let msgs_per_chat = 20usize;
    let chat_count = total_messages / msgs_per_chat;

    let mut synthetic = Vec::with_capacity(chat_count);
    for c in 0..chat_count {
        let provider = match c % 4 {
            0 => Provider::Chatgpt,
            1 => Provider::Claude,
            2 => Provider::Gemini,
            _ => Provider::ClaudeCode,
        };
        let mut messages = Vec::with_capacity(msgs_per_chat);
        for m in 0..msgs_per_chat {
            let content = if m % 2 == 0 {
                format!("How do we optimize PostgreSQL partition index #{c}-{m} in Rust?")
            } else {
                format!(
                    "Use declarative partitioning and SQLite FTS5 indexing for batch {c}.\n\n```rust\nfn batch_{c}_{m}() -> usize {{ {c} + {m} }}\n```"
                )
            };
            messages.push(Message {
                id: format!("b-{c}-{m}"),
                role: if m % 2 == 0 { "user" } else { "assistant" }.to_string(),
                content,
                created_at: 1_764_900_000 + (c as i64) * 60 + (m as i64),
                branch_id: Some("main".to_string()),
                parent_id: None,
                attachments: Vec::new(),
            });
        }
        synthetic.push(Chat {
            id: format!("bench-chat-{c:05}"),
            external_id: Some(format!("bench-{c}")),
            provider,
            title: format!("Benchmark Conversation #{c}"),
            source_url: None,
            created_at: 1_764_900_000 + (c as i64) * 60,
            updated_at: 1_764_900_000 + (c as i64) * 60 + 20,
            messages,
        });
    }

    let mut db = VaultDb::open_in_memory()?;
    let t_ingest = Instant::now();
    db.upsert_many(synthetic)?;
    let ingest_ms = t_ingest.elapsed().as_secs_f64() * 1000.0;

    let t_search = Instant::now();
    let hits = db.search("from:chatgpt lang:rust PostgreSQL partition", 25)?;
    let search_ms = t_search.elapsed().as_secs_f64() * 1000.0;

    let t_search2 = Instant::now();
    let hits2 = db.search("FTS5 indexing", 25)?;
    let search2_ms = t_search2.elapsed().as_secs_f64() * 1000.0;

    let stats = db.stats()?;
    println!("ownchat benchmark ({total_messages} messages / {chat_count} chats)");
    println!("  Ingest + FTS5 index + snippet extract: {ingest_ms:.1} ms");
    println!(
        "  Filtered search (from:chatgpt lang:rust): {search_ms:.2} ms ({} hits)",
        hits.len()
    );
    println!(
        "  Full-text search (FTS5 indexing):         {search2_ms:.2} ms ({} hits)",
        hits2.len()
    );
    println!(
        "  Extracted code snippets:                  {}",
        stats.total_snippets
    );
    Ok(())
}
