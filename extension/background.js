const TARGET_URLS = {
  claude: "https://claude.ai/new",
  chatgpt: "https://chatgpt.com/",
  gemini: "https://gemini.google.com/app",
  grok: "https://grok.com/",
  perplexity: "https://www.perplexity.ai/",
  deepseek: "https://chat.deepseek.com/",
  "ai-studio": "https://aistudio.google.com/prompts/new_chat",
  mistral: "https://chat.mistral.ai/chat",
  qwen: "https://chat.qwen.ai/",
  kimi: "https://www.kimi.com/",
  poe: "https://poe.com/",
  copilot: "https://copilot.microsoft.com/",
  "meta-ai": "https://www.meta.ai/",
  "duck-ai": "https://duck.ai/",
  "t3-chat": "https://t3.chat/",
  huggingchat: "https://huggingface.co/chat/",
  openrouter: "https://openrouter.ai/chat",
  zai: "https://chat.z.ai/",
};

chrome.runtime.onMessage.addListener((message, _sender, sendResponse) => {
  (async () => {
    try {
      if (message?.type === "OPEN_AND_TELEPORT") {
        const target = message.target;
        const url = TARGET_URLS[target];
        if (!url) {
          sendResponse({ ok: false, error: `Unknown target: ${target}` });
          return;
        }
        await chrome.storage.local.set({
          pendingTeleport: {
            target,
            brief: message.brief,
            createdAt: Date.now(),
          },
        });
        const tab = await chrome.tabs.create({ url });
        sendResponse({ ok: true, tabId: tab.id });
        return;
      }

      if (message?.type === "CONSUME_TELEPORT") {
        const { pendingTeleport } = await chrome.storage.local.get("pendingTeleport");
        if (
          pendingTeleport &&
          pendingTeleport.target === message.provider &&
          Date.now() - pendingTeleport.createdAt < 60_000
        ) {
          await chrome.storage.local.remove("pendingTeleport");
          sendResponse({ ok: true, brief: pendingTeleport.brief });
          return;
        }
        sendResponse({ ok: false });
        return;
      }

      sendResponse({ ok: false, error: "Unhandled message type" });
    } catch (err) {
      sendResponse({ ok: false, error: String(err?.message || err) });
    }
  })();
  return true;
});
