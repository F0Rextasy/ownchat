---
name: ownchat
description: Search your local multi-AI chat archive across 18 Web AIs (ChatGPT, Claude, Gemini, AI Studio, Perplexity, Grok, DeepSeek, Mistral, Qwen, Kimi, T3 Chat, Duck.ai, Poe, Copilot, Meta AI, HuggingChat, OpenRouter, Z.ai) and local CLIs (Claude Code, Codex, Gemini CLI), extract code snippets, and generate secret-scrubbed cross-AI handoff briefs locally via ownchat CLI or MCP.
license: MIT
---

# ownchat

`ownchat` keeps all your web and CLI AI conversations in a 100% local SQLite FTS5 archive + plain Markdown mirror with zero cloud dependency.

## Quick Commands

- Launch local archival Web UI and Chrome extension bridge on `127.0.0.1:4190`:
  ```bash
  ownchat
  ```
- Try with built-in multi-provider synthetic data (zero disk writes):
  ```bash
  ownchat --demo
  ```
- Import ChatGPT, Claude, Grok, Gemini Takeout ZIP/JSON, or Markdown files:
  ```bash
  ownchat import ./chatgpt-export.zip
  ```
- Auto-discover local Claude Code, Codex CLI, and Gemini CLI sessions:
  ```bash
  ownchat sync-local
  ```
- Search all saved conversations in `<5ms` (supports `from:<provider>`, `lang:<language>`, `has:code`):
  ```bash
  ownchat search "from:chatgpt lang:sql partition"
  ```
- Build a secret-scrubbed handoff brief to continue a thread in your IDE or another AI:
  ```bash
  ownchat teleport <chat_id> --target ide
  ```
- Export the entire vault to Obsidian-ready Markdown files:
  ```bash
  ownchat export ./obsidian-vault
  ```
- Run the read-only local MCP server over stdio:
  ```bash
  ownchat mcp
  ```

## MCP Configuration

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
