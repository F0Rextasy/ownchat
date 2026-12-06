const API_BASE = "http://127.0.0.1:4190";

const SECRET_PATTERNS = [
  [/-----BEGIN [A-Z0-9 ]*PRIVATE KEY-----[\s\S]*?-----END [A-Z0-9 ]*PRIVATE KEY-----/g, "[REDACTED:PRIVATE_KEY]"],
  [/\bsk-ant-[A-Za-z0-9_-]{16,}\b/g, "[REDACTED:ANTHROPIC_KEY]"],
  [/\bsk-(?:proj-|svcacct-|live-|test-|demo-)?[A-Za-z0-9_-]{16,}\b/g, "[REDACTED:API_KEY]"],
  [/\b(?:ghp|gho|ghu|ghs|ghr)_[A-Za-z0-9]{20,}\b|\bgithub_pat_[A-Za-z0-9_]{22,}\b/g, "[REDACTED:GITHUB_TOKEN]"],
  [/\b(?:AKIA|ASIA)[0-9A-Z]{16}\b/g, "[REDACTED:AWS_KEY]"],
  [/\bAIza[0-9A-Za-z_-]{30,}\b/g, "[REDACTED:GOOGLE_KEY]"],
  [/\bxox[baprs]-[0-9A-Za-z-]{10,}\b/g, "[REDACTED:SLACK_TOKEN]"],
  [/\beyJ[A-Za-z0-9_-]{10,}\.eyJ[A-Za-z0-9_-]{10,}\.[A-Za-z0-9_-]{10,}\b/g, "[REDACTED:JWT]"],
  [/\bBearer\s+[A-Za-z0-9._~+/=-]{16,}/gi, "Bearer [REDACTED:TOKEN]"],
];

function redactSecrets(text) {
  let out = text;
  let count = 0;
  for (const [re, repl] of SECRET_PATTERNS) {
    const matches = out.match(re);
    if (matches) {
      count += matches.length;
      out = out.replace(re, repl);
    }
  }
  return { text: out, count };
}

function buildHandoffBrief(payload, target, doRedact) {
  const header =
    target === "ide"
      ? `# Conversation Handoff (from ${payload.provider} via ownchat)\nTitle: ${payload.title}\n\nContinue this engineering task in the local workspace using the context below.\n\n---\n\n`
      : `# Conversation Handoff (from ${payload.provider} via ownchat)\nTitle: ${payload.title}\n\nI am continuing a conversation from another AI tool. Preserve all decisions and code snippets and continue from the final message.\n\n---\n\n`;

  const body = payload.messages
    .map((m) => `### ${m.role.toUpperCase()}\n${m.content}`)
    .join("\n\n");
  const full = `${header}${body}\n\n---\nPlease acknowledge briefly and continue from the last request.`;
  if (!doRedact) return { text: full, count: 0 };
  return redactSecrets(full);
}

function setFeedback(msg) {
  document.getElementById("feedback").textContent = msg;
}

async function getActiveTab() {
  const [tab] = await chrome.tabs.query({ active: true, currentWindow: true });
  return tab;
}

async function captureActiveTab() {
  const tab = await getActiveTab();
  if (!tab?.id) throw new Error("No active tab found.");
  const res = await chrome.tabs.sendMessage(tab.id, { type: "CAPTURE_CHAT" });
  if (!res?.ok || !res.payload?.messages?.length) {
    throw new Error("No chat messages detected on this page.");
  }
  return res.payload;
}

async function checkDaemon() {
  const badge = document.getElementById("daemon-badge");
  try {
    const res = await fetch(`${API_BASE}/api/health`);
    if (res.ok) {
      badge.textContent = "Local Online";
      badge.classList.add("is-online");
      return true;
    }
  } catch {
    // Offline fallback mode still works.
  }
  badge.textContent = "Offline Mode";
  badge.classList.remove("is-online");
  return false;
}

async function init() {
  const tab = await getActiveTab();
  if (tab?.title) {
    document.getElementById("tab-info").textContent = tab.title;
  }
  const { ownchatToken = "" } = await chrome.storage.local.get("ownchatToken");
  document.getElementById("token-input").value = ownchatToken;
  await checkDaemon();
}

document.getElementById("btn-save-token").addEventListener("click", async () => {
  const token = document.getElementById("token-input").value.trim();
  await chrome.storage.local.set({ ownchatToken: token });
  setFeedback("Local pairing token saved.");
});

document.getElementById("btn-save").addEventListener("click", async () => {
  try {
    const payload = await captureActiveTab();
    const { ownchatToken = "" } = await chrome.storage.local.get("ownchatToken");
    const online = await checkDaemon();

    if (!online || !ownchatToken) {
      const md = `# ${payload.title}\n\n` + payload.messages.map((m) => `## ${m.role}\n\n${m.content}`).join("\n\n");
      await navigator.clipboard.writeText(md);
      setFeedback(
        online
          ? "Paste your pairing token below first (Markdown copied as fallback)."
          : "Local ownchat not running — copied clean Markdown instead."
      );
      return;
    }

    const res = await fetch(`${API_BASE}/api/capture`, {
      method: "POST",
      headers: {
        "Content-Type": "application/json",
        Authorization: `Bearer ${ownchatToken}`,
      },
      body: JSON.stringify(payload),
    });
    if (!res.ok) {
      throw new Error(`Local API error (${res.status}): check pairing token.`);
    }
    const data = await res.json();
    setFeedback(`Saved ${data.message_count} messages to ownchat & .md mirror.`);
  } catch (err) {
    setFeedback(String(err?.message || err));
  }
});

document.getElementById("btn-copy-md").addEventListener("click", async () => {
  try {
    const payload = await captureActiveTab();
    const doRedact = document.getElementById("chk-redact").checked;
    const raw =
      `# ${payload.title}\n\n` +
      payload.messages.map((m) => `## ${m.role}\n\n${m.content}`).join("\n\n");
    const final = doRedact ? redactSecrets(raw) : { text: raw, count: 0 };
    await navigator.clipboard.writeText(final.text);
    setFeedback(
      final.count > 0
        ? `Copied Markdown (${final.count} secrets redacted).`
        : `Copied ${payload.messages.length} messages as Markdown.`
    );
  } catch (err) {
    setFeedback(String(err?.message || err));
  }
});

async function runTeleport(target) {
  const payload = await captureActiveTab();
  const doRedact = document.getElementById("chk-redact").checked;
  const { text, count } = buildHandoffBrief(payload, target, doRedact);
  await navigator.clipboard.writeText(text);

  if (target === "ide") {
    setFeedback(
      count > 0
        ? `IDE handoff copied (${count} secrets redacted).`
        : "IDE handoff copied to clipboard."
    );
    return;
  }

  const resp = await chrome.runtime.sendMessage({
    type: "OPEN_AND_TELEPORT",
    target,
    brief: text,
  });
  if (!resp?.ok) throw new Error(resp?.error || "Failed to open target tab.");
  setFeedback(
    count > 0
      ? `Teleporting to ${target} (${count} secrets scrubbed)...`
      : `Teleporting to ${target}...`
  );
}

for (const btn of document.querySelectorAll("[data-teleport]")) {
  btn.addEventListener("click", async () => {
    try {
      await runTeleport(btn.dataset.teleport);
    } catch (err) {
      setFeedback(String(err?.message || err));
    }
  });
}

document.getElementById("btn-teleport-more").addEventListener("click", async () => {
  try {
    const target = document.getElementById("more-target").value;
    await runTeleport(target);
  } catch (err) {
    setFeedback(String(err?.message || err));
  }
});

init().catch((err) => setFeedback(String(err?.message || err)));
