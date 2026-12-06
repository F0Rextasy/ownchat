use regex::Regex;
use serde::{Deserialize, Serialize};
use std::sync::OnceLock;

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct RedactionHit {
    pub kind: String,
    pub count: usize,
}

struct SecretRule {
    kind: &'static str,
    regex: Regex,
    replacement: &'static str,
}

fn rules() -> &'static [SecretRule] {
    static RULES: OnceLock<Vec<SecretRule>> = OnceLock::new();
    RULES.get_or_init(|| {
        vec![
            SecretRule {
                kind: "pem_private_key",
                regex: Regex::new(
                    r"(?s)-----BEGIN [A-Z0-9 ]*PRIVATE KEY-----.*?-----END [A-Z0-9 ]*PRIVATE KEY-----",
                )
                .expect("pem regex"),
                replacement: "[REDACTED:PRIVATE_KEY]",
            },
            SecretRule {
                kind: "anthropic_key",
                regex: Regex::new(r"\bsk-ant-[A-Za-z0-9_-]{16,}\b").expect("anthropic regex"),
                replacement: "[REDACTED:ANTHROPIC_KEY]",
            },
            SecretRule {
                kind: "openai_key",
                regex: Regex::new(r"\bsk-(?:proj-|svcacct-|live-|test-|demo-)?[A-Za-z0-9_-]{16,}\b")
                    .expect("openai regex"),
                replacement: "[REDACTED:API_KEY]",
            },
            SecretRule {
                kind: "github_token",
                regex: Regex::new(r"\b(?:ghp|gho|ghu|ghs|ghr)_[A-Za-z0-9]{20,}\b|\bgithub_pat_[A-Za-z0-9_]{22,}\b")
                    .expect("github regex"),
                replacement: "[REDACTED:GITHUB_TOKEN]",
            },
            SecretRule {
                kind: "aws_access_key",
                regex: Regex::new(r"\b(?:AKIA|ASIA)[0-9A-Z]{16}\b").expect("aws regex"),
                replacement: "[REDACTED:AWS_KEY]",
            },
            SecretRule {
                kind: "google_api_key",
                regex: Regex::new(r"\bAIza[0-9A-Za-z_-]{30,}\b").expect("google regex"),
                replacement: "[REDACTED:GOOGLE_KEY]",
            },
            SecretRule {
                kind: "slack_token",
                regex: Regex::new(r"\bxox[baprs]-[0-9A-Za-z-]{10,}\b").expect("slack regex"),
                replacement: "[REDACTED:SLACK_TOKEN]",
            },
            SecretRule {
                kind: "jwt_token",
                regex: Regex::new(r"\beyJ[A-Za-z0-9_-]{10,}\.eyJ[A-Za-z0-9_-]{10,}\.[A-Za-z0-9_-]{10,}\b")
                    .expect("jwt regex"),
                replacement: "[REDACTED:JWT]",
            },
            SecretRule {
                kind: "bearer_token",
                regex: Regex::new(r"(?i)\bBearer\s+[A-Za-z0-9._~+/=-]{16,}").expect("bearer regex"),
                replacement: "Bearer [REDACTED:TOKEN]",
            },
            SecretRule {
                kind: "env_secret",
                regex: Regex::new(
                    r#"(?im)^(\s*(?:export\s+)?[A-Z0-9_]*(?:SECRET|TOKEN|PASSWORD|PASSWD|API_KEY|PRIVATE_KEY|ACCESS_KEY)[A-Z0-9_]*\s*=\s*)(?:"[^"\r\n]{6,}"|'[^'\r\n]{6,}'|[^\s#\r\n]{6,})"#,
                )
                .expect("env regex"),
                replacement: "${1}[REDACTED:ENV_SECRET]",
            },
        ]
    })
}

pub fn redact_secrets(input: &str) -> (String, Vec<RedactionHit>) {
    let mut output = input.to_string();
    let mut hits = Vec::new();

    for rule in rules() {
        let count = rule.regex.find_iter(&output).count();
        if count > 0 {
            output = rule
                .regex
                .replace_all(&output, rule.replacement)
                .into_owned();
            hits.push(RedactionHit {
                kind: rule.kind.to_string(),
                count,
            });
        }
    }

    (output, hits)
}

pub fn total_redactions(hits: &[RedactionHit]) -> usize {
    hits.iter().map(|h| h.count).sum()
}
