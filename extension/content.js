(() => {
  "use strict";

  function detectProvider(host, pathname) {
    const h = host.toLowerCase();
    const p = (pathname || "").toLowerCase();
    if (h.includes("chatgpt.com") || h.includes("chat.openai.com")) return "chatgpt";
    if (h.includes("claude.ai")) return "claude";
    if (h.includes("gemini.google.com")) return "gemini";
    if (h.includes("aistudio.google.com")) return "ai-studio";
    if (h.includes("perplexity.ai")) return "perplexity";
    if (h.includes("grok.com")) return "grok";
    if (h.includes("chat.deepseek.com")) return "deepseek";
    if (h.includes("chat.mistral.ai")) return "mistral";
    if (h.includes("chat.qwen.ai")) return "qwen";
    if (h.includes("kimi.com") || h.includes("kimi.moonshot.cn")) return "kimi";
    if (h.includes("poe.com")) return "poe";
    if (h.includes("copilot.microsoft.com")) return "copilot";
    if (h.includes("meta.ai")) return "meta-ai";
    if (h.includes("duck.ai") || (h.includes("duckduckgo.com") && p.includes("aichat"))) return "duck-ai";
    if (h.includes("t3.chat")) return "t3-chat";
    if (h.includes("huggingface.co") && p.startsWith("/chat")) return "huggingchat";
    if (h.includes("openrouter.ai") && p.startsWith("/chat")) return "openrouter";
    if (h.includes("chat.z.ai")) return "zai";
    return "unknown";
  }

  function nodeToMarkdown(root) {
    if (!root) return "";
    const clone = root.cloneNode(true);
    for (const junk of clone.querySelectorAll("button, svg, style, script")) {
      junk.remove();
    }
    for (const pre of clone.querySelectorAll("pre")) {
      const codeEl = pre.querySelector("code");
      const cls = (codeEl && codeEl.className) || "";
      const langMatch = cls.match(/language-([a-z0-9_+#-]+)/i);
      const lang = langMatch ? langMatch[1] : "";
      const rawCode = (codeEl ? codeEl.textContent : pre.textContent) || "";
      const replacement = document.createTextNode(`\n\`\`\`${lang}\n${rawCode.trimEnd()}\n\`\`\`\n`);
      pre.replaceWith(replacement);
    }
    return (clone.textContent || "").replace(/\n{3,}/g, "\n\n").trim();
  }

  function extractByPairSelectors(userSel, assistantSel) {
    const combined = `${userSel}, ${assistantSel}`;
    const nodes = document.querySelectorAll(combined);
    const out = [];
    for (const el of nodes) {
      const isUser = el.matches(userSel);
      const content = nodeToMarkdown(el);
      if (content) out.push({ role: isUser ? "user" : "assistant", content });
    }
    return out;
  }

  function extractMessages(provider) {
    let messages = [];

    // Layer 1: Provider-specific semantic selectors
    if (provider === "chatgpt") {
      for (const el of document.querySelectorAll("[data-message-author-role]")) {
        const role = el.getAttribute("data-message-author-role");
        if (role !== "user" && role !== "assistant") continue;
        const content = nodeToMarkdown(el);
        if (content) messages.push({ role, content });
      }
    } else if (provider === "claude") {
      messages = extractByPairSelectors(
        '[data-testid="user-message"], .font-user-message',
        '[data-testid="assistant-message"], .font-claude-message'
      );
    } else if (provider === "gemini") {
      messages = extractByPairSelectors("user-query", "model-response");
    } else if (provider === "ai-studio") {
      messages = extractByPairSelectors(
        'ms-chat-turn[data-turn-role="User"], .chat-turn-container.user',
        'ms-chat-turn[data-turn-role="Model"], .chat-turn-container.model'
      );
    } else if (provider === "mistral") {
      messages = extractByPairSelectors(
        '[data-message-author-role="user"], [data-testid="user-message"]',
        '[data-message-author-role="assistant"], [data-testid="assistant-message"]'
      );
    } else if (provider === "qwen" || provider === "deepseek" || provider === "zai") {
      messages = extractByPairSelectors(
        '[data-role="user"], [class*="user-message"], [class*="chat-user"]',
        '[data-role="assistant"], [class*="assistant-message"], [class*="markdown"]'
      );
    } else if (provider === "poe") {
      messages = extractByPairSelectors(
        '[class*="Message_humanMessageBubble"]',
        '[class*="Message_botMessageBubble"]'
      );
    } else if (provider === "t3-chat" || provider === "openrouter" || provider === "huggingchat") {
      messages = extractByPairSelectors(
        '[data-role="user"], [data-message-author-role="user"]',
        '[data-role="assistant"], [data-message-author-role="assistant"]'
      );
    }

    // Layer 2: Broad semantic & structural fallback across all 18 web AIs
    if (messages.length === 0) {
      const genericRoleNodes = document.querySelectorAll(
        "[data-message-author-role], [data-role='user'], [data-role='assistant'], [data-testid*='message']"
      );
      genericRoleNodes.forEach((el, idx) => {
        const attr =
          el.getAttribute("data-message-author-role") ||
          el.getAttribute("data-role") ||
          el.getAttribute("data-testid") ||
          "";
        const role = /user|human/i.test(attr)
          ? "user"
          : /assistant|bot|model|claude|ai/i.test(attr)
            ? "assistant"
            : idx % 2 === 0
              ? "user"
              : "assistant";
        const content = nodeToMarkdown(el);
        if (content.length > 2) messages.push({ role, content });
      });
    }

    if (messages.length === 0) {
      const articles = document.querySelectorAll(
        "main article, main [role='article'], main .prose, [data-message-id]"
      );
      articles.forEach((el, idx) => {
        const content = nodeToMarkdown(el);
        if (content.length > 2) {
          messages.push({
            role: idx % 2 === 0 ? "user" : "assistant",
            content,
          });
        }
      });
    }

    return messages;
  }

  function showToast(text) {
    requestAnimationFrame(() => {
      let host = document.getElementById("ownchat-toast-host");
      if (!host) {
        host = document.createElement("div");
        host.id = "ownchat-toast-host";
        host.style.position = "fixed";
        host.style.right = "18px";
        host.style.bottom = "18px";
        host.style.zIndex = "2147483647";
        document.documentElement.appendChild(host);
      }
      const shadow = host.shadowRoot || host.attachShadow({ mode: "open" });
      shadow.innerHTML = "";
      const style = document.createElement("style");
      style.textContent =
        ".t{background:#17191e;color:#fbf9f5;padding:10px 14px;border-radius:8px;font:600 13px/1.4 system-ui,sans-serif;box-shadow:0 8px 24px rgba(0,0,0,.28);border:1px solid #313847;}";
      const box = document.createElement("div");
      box.className = "t";
      box.textContent = text;
      shadow.appendChild(style);
      shadow.appendChild(box);
      setTimeout(() => {
        if (shadow.contains(box)) box.remove();
      }, 3600);
    });
  }

  function findPromptInput(provider) {
    const selectors = {
      chatgpt: ["#prompt-textarea", 'textarea[data-id="root"]', 'div[contenteditable="true"]'],
      claude: ['div.ProseMirror[contenteditable="true"]', 'div[contenteditable="true"]'],
      gemini: ['div.ql-editor[contenteditable="true"]', 'rich-textarea div[contenteditable="true"]', 'div[contenteditable="true"]'],
      "ai-studio": ['textarea[aria-label*="prompt" i]', "ms-autosize-textarea textarea", "textarea"],
      mistral: ['textarea[placeholder*="Ask" i]', 'div[contenteditable="true"]', "textarea"],
      qwen: ["#chat-input", "textarea", 'div[contenteditable="true"]'],
      kimi: ['div[contenteditable="true"]', "textarea"],
      poe: ['textarea[class*="GrowingTextArea"]', "textarea"],
      copilot: ["#userInput", 'textarea[name="q"]', "textarea", 'div[contenteditable="true"]'],
      "meta-ai": ['div[contenteditable="true"]', "textarea"],
      "duck-ai": ['textarea[name="user-prompt"]', "textarea"],
      "t3-chat": ["#chat-input", "textarea", 'div[contenteditable="true"]'],
      huggingchat: ['textarea[placeholder*="Ask" i]', "textarea"],
      openrouter: ["textarea", 'div[contenteditable="true"]'],
      zai: ["#chat-input", "textarea", 'div[contenteditable="true"]'],
      grok: ["textarea", 'div[contenteditable="true"]'],
      perplexity: ["textarea", 'div[contenteditable="true"]'],
      deepseek: ["#chat-input", "textarea", 'div[contenteditable="true"]'],
    };
    const list = selectors[provider] || ["textarea", 'div[contenteditable="true"]'];
    for (const sel of list) {
      const el = document.querySelector(sel);
      if (el) return el;
    }
    return null;
  }

  async function tryAutofillBrief(provider, brief) {
    for (let attempt = 0; attempt < 15; attempt++) {
      const input = findPromptInput(provider);
      if (input) {
        input.focus();
        if (input.tagName === "TEXTAREA") {
          const setter = Object.getOwnPropertyDescriptor(
            window.HTMLTextAreaElement.prototype,
            "value"
          )?.set;
          if (setter) setter.call(input, brief);
          else input.value = brief;
          input.dispatchEvent(new Event("input", { bubbles: true }));
        } else {
          input.textContent = brief;
          input.dispatchEvent(
            new InputEvent("input", { bubbles: true, inputType: "insertText", data: brief })
          );
        }
        showToast("ownchat: Conversation brief filled — review & press Enter");
        return;
      }
      await new Promise((r) => setTimeout(r, 350));
    }

    try {
      await navigator.clipboard.writeText(brief);
      showToast("ownchat: Brief copied to clipboard — press Ctrl+V");
    } catch {
      showToast("ownchat: Open extension popup to copy the handoff brief");
    }
  }

  chrome.runtime.onMessage.addListener((message, _sender, sendResponse) => {
    (async () => {
      if (message?.type === "CAPTURE_CHAT") {
        const provider = detectProvider(location.hostname, location.pathname);
        const messages = extractMessages(provider);
        const title = (document.title || "Captured AI Chat")
          .replace(
            /\s*[-|·]\s*(ChatGPT|Claude|Gemini|Google AI Studio|Grok|Perplexity|DeepSeek|Le Chat|Mistral|Qwen|Kimi|Poe|Copilot|Meta AI|Duck\.ai|T3 Chat|HuggingChat|OpenRouter|Z\.ai).*$/i,
            ""
          )
          .trim();
        sendResponse({
          ok: true,
          payload: {
            provider,
            title: title || "Captured AI Chat",
            source_url: location.href,
            external_id: location.href,
            messages,
          },
        });
        if (messages.length > 0) {
          showToast(`ownchat: Captured ${messages.length} messages (${provider})`);
        }
        return;
      }
      sendResponse({ ok: false });
    })();
    return true;
  });

  // Check if this tab was opened by a cross-AI Teleport action.
  (async () => {
    const provider = detectProvider(location.hostname, location.pathname);
    if (provider === "unknown") return;
    try {
      const res = await chrome.runtime.sendMessage({
        type: "CONSUME_TELEPORT",
        provider,
      });
      if (res?.ok && res.brief) {
        await tryAutofillBrief(provider, res.brief);
      }
    } catch {
      // Ignore if service worker is waking up on unrelated pages.
    }
  })();
})();
