use serde::{Deserialize, Serialize};
use std::fmt;
use std::str::FromStr;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum Provider {
    Chatgpt,
    Claude,
    Gemini,
    Grok,
    Perplexity,
    Deepseek,
    AiStudio,
    Mistral,
    Qwen,
    Kimi,
    Poe,
    Copilot,
    MetaAi,
    DuckAi,
    T3Chat,
    Huggingchat,
    Openrouter,
    Zai,
    ClaudeCode,
    Codex,
    GeminiCli,
    Markdown,
    Unknown,
}

impl Provider {
    pub fn as_str(&self) -> &'static str {
        match self {
            Provider::Chatgpt => "chatgpt",
            Provider::Claude => "claude",
            Provider::Gemini => "gemini",
            Provider::Grok => "grok",
            Provider::Perplexity => "perplexity",
            Provider::Deepseek => "deepseek",
            Provider::AiStudio => "ai-studio",
            Provider::Mistral => "mistral",
            Provider::Qwen => "qwen",
            Provider::Kimi => "kimi",
            Provider::Poe => "poe",
            Provider::Copilot => "copilot",
            Provider::MetaAi => "meta-ai",
            Provider::DuckAi => "duck-ai",
            Provider::T3Chat => "t3-chat",
            Provider::Huggingchat => "huggingchat",
            Provider::Openrouter => "openrouter",
            Provider::Zai => "zai",
            Provider::ClaudeCode => "claude-code",
            Provider::Codex => "codex",
            Provider::GeminiCli => "gemini-cli",
            Provider::Markdown => "markdown",
            Provider::Unknown => "unknown",
        }
    }

    pub fn display_name(&self) -> &'static str {
        match self {
            Provider::Chatgpt => "ChatGPT",
            Provider::Claude => "Claude",
            Provider::Gemini => "Gemini",
            Provider::Grok => "Grok",
            Provider::Perplexity => "Perplexity",
            Provider::Deepseek => "DeepSeek",
            Provider::AiStudio => "Google AI Studio",
            Provider::Mistral => "Mistral Le Chat",
            Provider::Qwen => "Qwen Chat",
            Provider::Kimi => "Kimi",
            Provider::Poe => "Poe",
            Provider::Copilot => "Microsoft Copilot",
            Provider::MetaAi => "Meta AI",
            Provider::DuckAi => "Duck.ai",
            Provider::T3Chat => "T3 Chat",
            Provider::Huggingchat => "HuggingChat",
            Provider::Openrouter => "OpenRouter Chat",
            Provider::Zai => "Z.ai",
            Provider::ClaudeCode => "Claude Code",
            Provider::Codex => "Codex",
            Provider::GeminiCli => "Gemini CLI",
            Provider::Markdown => "Markdown",
            Provider::Unknown => "Unknown",
        }
    }
}

impl fmt::Display for Provider {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(self.as_str())
    }
}

impl FromStr for Provider {
    type Err = ();

    fn from_str(s: &str) -> Result<Self, Self::Err> {
        let norm = s.trim().to_ascii_lowercase();
        let p = match norm.as_str() {
            "chatgpt" | "openai" | "gpt" => Provider::Chatgpt,
            "claude" | "claude.ai" | "anthropic" => Provider::Claude,
            "gemini" | "google" | "bard" => Provider::Gemini,
            "grok" | "xai" => Provider::Grok,
            "perplexity" | "pplx" => Provider::Perplexity,
            "deepseek" => Provider::Deepseek,
            "ai-studio" | "aistudio" | "google-ai-studio" => Provider::AiStudio,
            "mistral" | "lechat" | "le-chat" => Provider::Mistral,
            "qwen" | "qwen-chat" => Provider::Qwen,
            "kimi" | "moonshot" => Provider::Kimi,
            "poe" => Provider::Poe,
            "copilot" | "ms-copilot" | "microsoft-copilot" => Provider::Copilot,
            "meta" | "meta-ai" | "metaai" => Provider::MetaAi,
            "duck" | "duck-ai" | "duckai" | "duckduckgo" => Provider::DuckAi,
            "t3" | "t3-chat" | "t3chat" => Provider::T3Chat,
            "huggingchat" | "hfchat" | "huggingface" => Provider::Huggingchat,
            "openrouter" | "openrouter-chat" => Provider::Openrouter,
            "zai" | "z.ai" | "glm" => Provider::Zai,
            "claude-code" | "claude_code" | "claudecode" => Provider::ClaudeCode,
            "codex" | "codex-cli" | "codex_cli" => Provider::Codex,
            "gemini-cli" | "gemini_cli" | "geminicli" => Provider::GeminiCli,
            "markdown" | "md" => Provider::Markdown,
            _ => Provider::Unknown,
        };
        Ok(p)
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Attachment {
    pub name: String,
    #[serde(default)]
    pub mime_type: String,
    #[serde(default)]
    pub extracted_text: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Message {
    pub id: String,
    pub role: String,
    pub content: String,
    #[serde(default)]
    pub created_at: i64,
    #[serde(default)]
    pub branch_id: Option<String>,
    #[serde(default)]
    pub parent_id: Option<String>,
    #[serde(default)]
    pub attachments: Vec<Attachment>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Chat {
    pub id: String,
    pub external_id: Option<String>,
    pub provider: Provider,
    pub title: String,
    pub source_url: Option<String>,
    pub created_at: i64,
    pub updated_at: i64,
    pub messages: Vec<Message>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ChatSummary {
    pub id: String,
    pub provider: Provider,
    pub title: String,
    pub source_url: Option<String>,
    pub created_at: i64,
    pub updated_at: i64,
    pub message_count: usize,
    pub snippet_count: usize,
    pub preview: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct CodeSnippet {
    pub id: i64,
    pub chat_id: String,
    pub chat_title: String,
    pub provider: Provider,
    pub language: String,
    pub code: String,
    pub created_at: i64,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct SearchHit {
    pub chat_id: String,
    pub message_id: String,
    pub provider: Provider,
    pub title: String,
    pub role: String,
    pub excerpt: String,
    pub created_at: i64,
    pub rank: f64,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ProviderCount {
    pub provider: Provider,
    pub count: usize,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct LanguageCount {
    pub language: String,
    pub count: usize,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct VaultStats {
    pub total_chats: usize,
    pub total_messages: usize,
    pub total_snippets: usize,
    pub providers: Vec<ProviderCount>,
    pub top_languages: Vec<LanguageCount>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct CaptureMessage {
    pub role: String,
    pub content: String,
    #[serde(default)]
    pub created_at: Option<i64>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct CapturePayload {
    pub provider: String,
    pub title: String,
    #[serde(default)]
    pub source_url: Option<String>,
    #[serde(default)]
    pub external_id: Option<String>,
    pub messages: Vec<CaptureMessage>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum TeleportTarget {
    Ide,
    Claude,
    Chatgpt,
    Gemini,
    Grok,
    Perplexity,
    Deepseek,
    AiStudio,
    Mistral,
    Qwen,
    Kimi,
    Poe,
    Copilot,
    MetaAi,
    DuckAi,
    T3Chat,
    Huggingchat,
    Openrouter,
    Zai,
}

impl TeleportTarget {
    pub fn label(&self) -> &'static str {
        match self {
            TeleportTarget::Ide => "Local IDE / CLI",
            TeleportTarget::Claude => "Claude",
            TeleportTarget::Chatgpt => "ChatGPT",
            TeleportTarget::Gemini => "Gemini",
            TeleportTarget::Grok => "Grok",
            TeleportTarget::Perplexity => "Perplexity",
            TeleportTarget::Deepseek => "DeepSeek",
            TeleportTarget::AiStudio => "Google AI Studio",
            TeleportTarget::Mistral => "Mistral Le Chat",
            TeleportTarget::Qwen => "Qwen Chat",
            TeleportTarget::Kimi => "Kimi",
            TeleportTarget::Poe => "Poe",
            TeleportTarget::Copilot => "Microsoft Copilot",
            TeleportTarget::MetaAi => "Meta AI",
            TeleportTarget::DuckAi => "Duck.ai",
            TeleportTarget::T3Chat => "T3 Chat",
            TeleportTarget::Huggingchat => "HuggingChat",
            TeleportTarget::Openrouter => "OpenRouter Chat",
            TeleportTarget::Zai => "Z.ai",
        }
    }

    pub fn url(&self) -> Option<&'static str> {
        match self {
            TeleportTarget::Ide => None,
            TeleportTarget::Claude => Some("https://claude.ai/new"),
            TeleportTarget::Chatgpt => Some("https://chatgpt.com/"),
            TeleportTarget::Gemini => Some("https://gemini.google.com/app"),
            TeleportTarget::Grok => Some("https://grok.com/"),
            TeleportTarget::Perplexity => Some("https://www.perplexity.ai/"),
            TeleportTarget::Deepseek => Some("https://chat.deepseek.com/"),
            TeleportTarget::AiStudio => Some("https://aistudio.google.com/prompts/new_chat"),
            TeleportTarget::Mistral => Some("https://chat.mistral.ai/chat"),
            TeleportTarget::Qwen => Some("https://chat.qwen.ai/"),
            TeleportTarget::Kimi => Some("https://www.kimi.com/"),
            TeleportTarget::Poe => Some("https://poe.com/"),
            TeleportTarget::Copilot => Some("https://copilot.microsoft.com/"),
            TeleportTarget::MetaAi => Some("https://www.meta.ai/"),
            TeleportTarget::DuckAi => Some("https://duck.ai/"),
            TeleportTarget::T3Chat => Some("https://t3.chat/"),
            TeleportTarget::Huggingchat => Some("https://huggingface.co/chat/"),
            TeleportTarget::Openrouter => Some("https://openrouter.ai/chat"),
            TeleportTarget::Zai => Some("https://chat.z.ai/"),
        }
    }
}

impl FromStr for TeleportTarget {
    type Err = String;

    fn from_str(s: &str) -> Result<Self, Self::Err> {
        match s.trim().to_ascii_lowercase().as_str() {
            "ide" | "cli" | "cursor" | "claude-code" | "codex" => Ok(TeleportTarget::Ide),
            "claude" => Ok(TeleportTarget::Claude),
            "chatgpt" | "gpt" | "openai" => Ok(TeleportTarget::Chatgpt),
            "gemini" => Ok(TeleportTarget::Gemini),
            "grok" => Ok(TeleportTarget::Grok),
            "perplexity" | "pplx" => Ok(TeleportTarget::Perplexity),
            "deepseek" => Ok(TeleportTarget::Deepseek),
            "ai-studio" | "aistudio" => Ok(TeleportTarget::AiStudio),
            "mistral" | "lechat" | "le-chat" => Ok(TeleportTarget::Mistral),
            "qwen" => Ok(TeleportTarget::Qwen),
            "kimi" | "moonshot" => Ok(TeleportTarget::Kimi),
            "poe" => Ok(TeleportTarget::Poe),
            "copilot" => Ok(TeleportTarget::Copilot),
            "meta" | "meta-ai" | "metaai" => Ok(TeleportTarget::MetaAi),
            "duck" | "duck-ai" | "duckai" => Ok(TeleportTarget::DuckAi),
            "t3" | "t3-chat" | "t3chat" => Ok(TeleportTarget::T3Chat),
            "huggingchat" | "hfchat" => Ok(TeleportTarget::Huggingchat),
            "openrouter" => Ok(TeleportTarget::Openrouter),
            "zai" | "z.ai" => Ok(TeleportTarget::Zai),
            other => Err(format!("Unsupported teleport target: {other}")),
        }
    }
}
