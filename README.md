<p align="center">
  <img src="https://raw.githubusercontent.com/F0Rextasy/ownchat/main/assets/logo.svg" alt="ownchat logo" width="240">
</p>

<h1 align="center">ownchat</h1>

<p align="center">
  <strong>Own every AI chat you have ever had.</strong><br>
  Save conversations from <strong>18 Web AIs</strong> locally in 1 click, teleport threads across AIs and local IDEs when you hit rate limits, and search your entire multi-AI history in milliseconds.
</p>

<p align="center">
  <a href="https://crates.io/crates/ownchat"><img src="https://img.shields.io/crates/v/ownchat.svg?color=1D4ED8" alt="crates.io"></a>
  <a href="https://github.com/F0Rextasy/ownchat/blob/main/LICENSE"><img src="https://img.shields.io/badge/license-MIT-1D4ED8.svg" alt="MIT License"></a>
  <img src="https://img.shields.io/badge/rust-3.85%20MB%20single%20binary-B45309.svg" alt="Rust 3.85 MB binary">
  <a href="https://github.com/F0Rextasy/ownchat/actions/workflows/ci.yml"><img src="https://github.com/F0Rextasy/ownchat/actions/workflows/ci.yml/badge.svg" alt="CI"></a>
  <a href="https://t.me/BigBull_App"><img src="https://img.shields.io/badge/Telegram-Community-26A5E4.svg" alt="Telegram Community"></a>
  <a href="https://kreosus.com/f0rextasy"><img src="https://img.shields.io/badge/Kreosus-Support-F59E0B.svg" alt="Kreosus Support"></a>
</p>

---

<p align="center">
  <img src="https://raw.githubusercontent.com/F0Rextasy/ownchat/main/assets/demo.gif" alt="ownchat live demo: instant FTS5 search, secret-scrubbed Teleport handoff, Code Vault, and dark mode" width="100%">
</p>

## Why ownchat?

Your work is split across ChatGPT, Claude, Gemini, Perplexity, Grok, Claude Code, and Codex. When you hit a 5-hour usage cap or want to cancel a \$20/month subscription, your history is either trapped behind a login wall or dumped into an unreadable 150 MB `conversations.json` archive.

`ownchat` fixes both problems in a single **3.85 MB** Rust binary with a companion Chrome Manifest V3 extension:

1. **1-Click Capture & Cross-AI Teleport (Chrome MV3, 18 Web AIs):** Click **Save to Local ownchat** on ChatGPT, Claude, Gemini, Google AI Studio, Perplexity, Grok, DeepSeek, Mistral Le Chat, Qwen, Kimi, T3 Chat, Duck.ai, Poe, Copilot, Meta AI, HuggingChat, OpenRouter Chat, or Z.ai, or click **Continue in...** to generate a secret-scrubbed handoff brief and continue right inside another AI or your local IDE/CLI.
2. **Instant Local Archive & Code Vault:** Stores everything in bundled SQLite FTS5 (`ownchat.db`) and mirrors clean YAML-frontmatter `.md` files to disk (`~/ownchat/chats/`) so you can `@mention` web chats in Cursor, Claude Code, or Obsidian with zero vendor lock-in.
3. **Bulk History Rescue + Local CLI Auto-Discovery:** Drag and drop official ChatGPT (`mapping` tree + branches), Claude (`chat_messages` + `attachments`), Grok (`prod-grok-backend.json`), and Gemini Takeout (`MyActivity.json`) ZIP archives, plus auto-read local `~/.claude/projects`, `~/.codex/sessions`, and `~/.gemini/tmp`.
4. **Automatic Secret Scrubbing:** Redacts OpenAI (`sk-...`), Anthropic (`sk-ant-...`), GitHub (`ghp_...`), AWS (`AKIA...`), Slack, Google, Stripe, JWT, Bearer tokens, PEM keys, and `.env` secrets before Teleporting or exporting.
5. **Local Read-Only MCP Bridge:** Optional `ownchat mcp` stdio server lets Claude Code, Cursor, or Codex query your entire saved web history locally.

---

## Supported Platforms (18 Web AIs + 3 Local CLIs)

| Category | Platforms | Capture / Import | Cross-AI Teleport |
|---|---|---|---|
| **Frontier Web AIs** | ChatGPT (`chatgpt.com`), Claude (`claude.ai`), Gemini (`gemini.google.com`), Google AI Studio (`aistudio.google.com`), Grok (`grok.com`), Perplexity (`perplexity.ai`) | 1-click Chrome MV3 + Official ZIP/JSON | Auto-fill + Clipboard fallback |
| **Open & Global Web AIs** | DeepSeek (`chat.deepseek.com`), Mistral Le Chat (`chat.mistral.ai`), Qwen Chat (`chat.qwen.ai`), Kimi (`kimi.com`), Z.ai (`chat.z.ai`), HuggingChat (`huggingface.co/chat`) | 1-click Chrome MV3 + JSON/MD | Auto-fill + Clipboard fallback |
| **Multi-Model & Privacy Web AIs** | T3 Chat (`t3.chat`), OpenRouter Chat (`openrouter.ai/chat`), Duck.ai (`duck.ai`), Poe (`poe.com`), Microsoft Copilot (`copilot.microsoft.com`), Meta AI (`meta.ai`) | 1-click Chrome MV3 | Auto-fill + Clipboard fallback |
| **Local Coding CLIs** | Claude Code (`~/.claude/projects`), Codex CLI (`~/.codex/sessions`), Gemini CLI (`~/.gemini/tmp`) | Auto-discovered (`ownchat sync-local`) | IDE/CLI handoff + Local MCP |

---

## Live Screenshots (Light & Dark)

<table>
  <tr>
    <td><img src="https://raw.githubusercontent.com/F0Rextasy/ownchat/main/assets/hero-light.png" alt="ownchat Archival Light Theme"></td>
    <td><img src="https://raw.githubusercontent.com/F0Rextasy/ownchat/main/assets/hero-dark.png" alt="ownchat Archival Dark Theme"></td>
  </tr>
</table>

---

## Architecture

<p align="center">
  <img src="https://raw.githubusercontent.com/F0Rextasy/ownchat/main/assets/architecture.svg" alt="ownchat local architecture diagram" width="100%">
</p>

Security model:
- Binds strictly to `127.0.0.1` (never `0.0.0.0`).
- Every `/api/*` call requires a per-install 64-char hex `Authorization: Bearer` token stored in `~/.ownchat/token`.
- Rejects cross-site `Origin` headers (only localhost and browser extensions with the valid bearer token are accepted).
- Guards against ZIP Slip path traversal and caps decompressed ZIP entry sizes.

---

## Measured Benchmarks (Reproducible)

Measured on Windows 11 (`x86_64-pc-windows-msvc`, `rustc 1.99.1`) using the release binary (`cargo build --release` + `ownchat bench --messages 10000`):

| Metric | Measured Result |
|---|---:|
| Release binary size (`ownchat.exe`, bundled SQLite + FTS5 + Axum + Web UI + ZIP + MCP) | **3.85 MB** (`4,037,120` bytes) |
| Ingest + FTS5 index + extract 5,000 code snippets (10,000 messages / 500 chats) | **1,498.9 ms** |
| Filtered search (`from:chatgpt lang:rust PostgreSQL partition`) over 10,000 messages | **11.79 ms** |
| Full-text BM25 search (`FTS5 indexing`) over 10,000 messages | **14.09 ms** |
| External cloud calls / LLM tokens burned | **0** |

Reproduce locally:

```bash
ownchat bench --messages 10000
```

---

## Quick Start

### 1. Install & Try in 5 Seconds

```bash
# Install from crates.io (or download a prebuilt binary from GitHub Releases):
cargo install ownchat

# Try immediately with built-in multi-AI sample data (zero disk writes):
ownchat --demo

# Or launch your real local archive on http://127.0.0.1:4190:
ownchat
```

### 2. CLI Commands

```bash
ownchat import ./chatgpt-export.zip                 # Import ChatGPT / Claude / Grok / Gemini ZIP or JSON
ownchat sync-local                                  # Sync ~/.claude, ~/.codex, ~/.gemini sessions
ownchat search "from:chatgpt lang:sql partition"    # Instant FTS5 search with operators
ownchat teleport <chat_id> --target ide             # Secret-scrubbed handoff brief for IDE or another AI
ownchat export ./obsidian-vault --redact            # Export clean Obsidian-ready Markdown files
ownchat mcp                                         # Start read-only stdio MCP server
```

### 3. Install the Chrome / Edge MV3 Extension

1. Open `chrome://extensions` (or `edge://extensions`) and enable **Developer mode**.
2. Click **Load unpacked** and select the `extension/` folder from this repo.
3. Open `http://127.0.0.1:4190` -> **Sync & Extension** -> copy your local pairing token and paste it into the extension popup.
4. Click **Save to Local ownchat** or **Continue in...** on any ChatGPT, Claude, Gemini, Perplexity, Grok, or DeepSeek tab. *(Offline Markdown copy and cross-AI Teleport work even when the local daemon is stopped.)*

### 4. Agent Skill (`skills.sh`) & Local MCP

```bash
npx skills add F0Rextasy/ownchat
```

```json
{
  "mcpServers": {
    "ownchat": {
      "command": "ownchat",
      "args": ["mcp"]
    }
  }
}
```

---

## Who is this NOT for?

- **If you want a cloud-synced AI memory API with semantic vector graphs for autonomous bots:** use `Supermemory`, `mem0`, or `claude-mem`. `ownchat` is deliberately zero-LLM and zero-cloud: it preserves your exact verbatim conversations and code blocks without summarizing them away.
- **If you want a live chat frontend to talk to Ollama/OpenAI APIs:** use `Open WebUI` or `LibreChat`. `ownchat` is an archive, search engine, Markdown mirror, and cross-AI handoff bridge.
- **If you need automatic real-time scraping of private web chats without a browser extension:** `ownchat` never asks for your OpenAI/Anthropic passwords or session cookies; it only reads official export ZIPs, local CLI logs, or pages you explicitly capture in your own browser.

---

## Community & Support

- Telegram Community: [t.me/BigBull_App](https://t.me/BigBull_App)
- Support on Kreosus: [kreosus.com/f0rextasy](https://kreosus.com/f0rextasy)

## Star History

<a href="https://star-history.com/#F0Rextasy/ownchat&Date">
  <picture>
    <source media="(prefers-color-scheme: dark)" srcset="https://api.star-history.com/svg?repos=F0Rextasy/ownchat&type=Date&theme=dark" />
    <source media="(prefers-color-scheme: light)" srcset="https://api.star-history.com/svg?repos=F0Rextasy/ownchat&type=Date" />
    <img alt="Star History Chart" src="https://api.star-history.com/svg?repos=F0Rextasy/ownchat&type=Date" />
  </picture>
</a>
