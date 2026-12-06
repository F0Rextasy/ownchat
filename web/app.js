(() => {
  "use strict";

  const tokenMeta = document.querySelector('meta[name="ownchat-token"]');
  const TOKEN = tokenMeta ? tokenMeta.getAttribute("content") || "" : "";

  const state = {
    view: "chats",
    provider: "all",
    query: "",
    chats: [],
    selectedChat: null,
    snippets: [],
    snippetLang: "",
    teleportTarget: "claude",
    teleportData: null,
  };

  const els = {
    statsPill: document.getElementById("stats-pill"),
    chatList: document.getElementById("chat-list"),
    providerChips: document.getElementById("provider-chips"),
    searchInput: document.getElementById("search-input"),
    searchTiming: document.getElementById("search-timing"),
    emptyReader: document.getElementById("empty-reader"),
    chatReader: document.getElementById("chat-reader"),
    readerProvider: document.getElementById("reader-provider"),
    readerMeta: document.getElementById("reader-meta"),
    readerTitle: document.getElementById("reader-title"),
    messageStream: document.getElementById("message-stream"),
    fileImport: document.getElementById("file-import-input"),
    dropZone: document.getElementById("drop-zone"),
    themeToggle: document.getElementById("theme-toggle"),
    langChips: document.getElementById("lang-chips"),
    snippetGrid: document.getElementById("snippet-grid"),
    snippetFilter: document.getElementById("snippet-filter"),
    pairingToken: document.getElementById("pairing-token"),
    syncStatus: document.getElementById("sync-status"),
    exportStatus: document.getElementById("export-status"),
    exportPath: document.getElementById("export-path"),
    exportRedact: document.getElementById("export-redact"),
    teleportDialog: document.getElementById("teleport-dialog"),
    teleportPreview: document.getElementById("teleport-preview"),
    teleportRedact: document.getElementById("teleport-redact"),
    teleportBanner: document.getElementById("teleport-redaction-banner"),
    toastRegion: document.getElementById("toast-region"),
  };

  function escapeHtml(str) {
    return String(str)
      .replace(/&/g, "&amp;")
      .replace(/</g, "&lt;")
      .replace(/>/g, "&gt;")
      .replace(/"/g, "&quot;")
      .replace(/'/g, "&#39;");
  }

  function showToast(msg) {
    const div = document.createElement("div");
    div.className = "toast";
    div.textContent = msg;
    els.toastRegion.appendChild(div);
    setTimeout(() => div.remove(), 3000);
  }

  async function api(path, options = {}) {
    const headers = Object.assign({}, options.headers || {}, {
      Authorization: `Bearer ${TOKEN}`,
    });
    const res = await fetch(path, Object.assign({}, options, { headers }));
    if (!res.ok) {
      const text = await res.text();
      throw new Error(text || `HTTP ${res.status}`);
    }
    return res.json();
  }

  function formatDate(epoch) {
    if (!epoch) return "";
    return new Date(epoch * 1000).toLocaleDateString(undefined, {
      year: "numeric",
      month: "short",
      day: "numeric",
    });
  }

  function renderRichContent(raw) {
    const text = String(raw || "");
    const parts = text.split(/(```[\s\S]*?```)/g);
    let html = "";
    for (const part of parts) {
      if (part.startsWith("```") && part.endsWith("```")) {
        const inner = part.slice(3, -3);
        const firstNl = inner.indexOf("\n");
        const lang = firstNl === -1 ? "text" : inner.slice(0, firstNl).trim() || "text";
        const code = firstNl === -1 ? inner : inner.slice(firstNl + 1);
        const safeLang = escapeHtml(lang);
        const safeCode = escapeHtml(code);
        html += `<div class="code-wrap"><div class="code-header"><span>${safeLang}</span><button type="button" class="code-copy-btn" data-copy-code="1">Copy</button></div><pre role="region" aria-label="Code block (${safeLang})" tabindex="0"><code>${safeCode}</code></pre></div>`;
      } else if (part.trim()) {
        const escaped = escapeHtml(part.trim()).replace(
          /`([^`\n]+)`/g,
          "<code>$1</code>"
        );
        html += `<p>${escaped}</p>`;
      }
    }
    return html;
  }

  function renderExcerpt(excerpt) {
    return escapeHtml(excerpt || "")
      .replace(/\[\[/g, '<mark class="hit">')
      .replace(/\]\]/g, "</mark>");
  }

  async function loadStats() {
    const data = await api("/api/stats");
    const s = data.stats;
    els.statsPill.textContent = `${s.total_chats} chats · ${s.total_messages} messages · ${s.total_snippets} snippets`;
    els.pairingToken.textContent = TOKEN;

    els.providerChips.innerHTML = "";
    const allBtn = document.createElement("button");
    allBtn.type = "button";
    allBtn.className = `chip ${state.provider === "all" ? "is-active" : ""}`;
    allBtn.dataset.provider = "all";
    allBtn.setAttribute("aria-pressed", String(state.provider === "all"));
    allBtn.textContent = `All (${s.total_chats})`;
    els.providerChips.appendChild(allBtn);

    for (const p of s.providers) {
      const btn = document.createElement("button");
      btn.type = "button";
      btn.className = `chip ${state.provider === p.provider ? "is-active" : ""}`;
      btn.dataset.provider = p.provider;
      btn.setAttribute("aria-pressed", String(state.provider === p.provider));
      btn.textContent = `${p.provider} (${p.count})`;
      els.providerChips.appendChild(btn);
    }

    els.langChips.innerHTML = "";
    const allLang = document.createElement("button");
    allLang.type = "button";
    allLang.className = `chip ${state.snippetLang === "" ? "is-active" : ""}`;
    allLang.dataset.lang = "";
    allLang.textContent = "All languages";
    els.langChips.appendChild(allLang);

    for (const l of s.top_languages) {
      const btn = document.createElement("button");
      btn.type = "button";
      btn.className = `chip ${state.snippetLang === l.language ? "is-active" : ""}`;
      btn.dataset.lang = l.language;
      btn.textContent = `${l.language} (${l.count})`;
      els.langChips.appendChild(btn);
    }
  }

  async function loadChats() {
    if (state.query.trim()) {
      const q =
        state.provider !== "all" && !state.query.includes("from:")
          ? `from:${state.provider} ${state.query}`
          : state.query;
      const res = await api(`/api/search?q=${encodeURIComponent(q)}&limit=80`);
      els.searchTiming.textContent = `${res.hits.length} matches in ${res.elapsed_ms} ms`;
      renderSearchHits(res.hits);
      return;
    }

    els.searchTiming.textContent = "";
    const prov = state.provider === "all" ? "" : `&provider=${encodeURIComponent(state.provider)}`;
    const chats = await api(`/api/chats?limit=150${prov}`);
    state.chats = chats;
    renderChatList(chats);
    if (!state.selectedChat && chats.length > 0) {
      await openChat(chats[0].id);
    }
  }

  function renderChatList(chats) {
    els.chatList.innerHTML = "";
    for (const c of chats) {
      const li = document.createElement("li");
      const btn = document.createElement("button");
      btn.type = "button";
      btn.className = `chat-item ${state.selectedChat && state.selectedChat.id === c.id ? "is-selected" : ""}`;
      btn.dataset.chatId = c.id;
      btn.innerHTML = `
        <span class="chat-item-top">
          <span class="badge badge-${escapeHtml(c.provider)}">${escapeHtml(c.provider)}</span>
          <span class="meta-text">${escapeHtml(formatDate(c.updated_at))}</span>
        </span>
        <span class="chat-item-title">${escapeHtml(c.title)}</span>
        <span class="chat-item-preview">${escapeHtml(c.preview)}</span>
      `;
      li.appendChild(btn);
      els.chatList.appendChild(li);
    }
  }

  function renderSearchHits(hits) {
    els.chatList.innerHTML = "";
    for (const h of hits) {
      const li = document.createElement("li");
      const btn = document.createElement("button");
      btn.type = "button";
      btn.className = `chat-item ${state.selectedChat && state.selectedChat.id === h.chat_id ? "is-selected" : ""}`;
      btn.dataset.chatId = h.chat_id;
      btn.innerHTML = `
        <span class="chat-item-top">
          <span class="badge badge-${escapeHtml(h.provider)}">${escapeHtml(h.provider)}</span>
          <span class="meta-text">${escapeHtml(h.role)}</span>
        </span>
        <span class="chat-item-title">${escapeHtml(h.title)}</span>
        <span class="chat-item-preview">${renderExcerpt(h.excerpt)}</span>
      `;
      li.appendChild(btn);
      els.chatList.appendChild(li);
    }
  }

  async function openChat(id) {
    const chat = await api(`/api/chats/${encodeURIComponent(id)}`);
    state.selectedChat = chat;
    els.emptyReader.hidden = true;
    els.chatReader.hidden = false;
    els.readerProvider.textContent = chat.provider;
    els.readerProvider.className = `badge badge-${chat.provider}`;
    els.readerMeta.textContent = `${chat.messages.length} messages · ${formatDate(chat.updated_at)}`;
    els.readerTitle.textContent = chat.title;

    els.messageStream.innerHTML = "";
    for (const m of chat.messages) {
      const li = document.createElement("li");
      li.className = `msg-card ${m.role === "user" ? "is-user" : ""}`;
      const branch = m.branch_id && m.branch_id !== "main" ? ` · branch: ${escapeHtml(m.branch_id)}` : "";
      li.innerHTML = `
        <div class="msg-role">
          <span>${escapeHtml(m.role === "user" ? "User" : chat.provider)}${branch}</span>
          <span>${escapeHtml(formatDate(m.created_at))}</span>
        </div>
        <div class="msg-body">${renderRichContent(m.content)}</div>
      `;
      els.messageStream.appendChild(li);
    }

    for (const el of els.chatList.querySelectorAll(".chat-item")) {
      el.classList.toggle("is-selected", el.dataset.chatId === id);
    }
  }

  async function loadSnippets() {
    const q = els.snippetFilter.value.trim();
    const params = new URLSearchParams();
    if (state.snippetLang) params.set("lang", state.snippetLang);
    if (q) params.set("q", q);
    const snips = await api(`/api/snippets?${params.toString()}`);
    state.snippets = snips;
    els.snippetGrid.innerHTML = "";
    if (snips.length === 0) {
      els.snippetGrid.innerHTML = `<p class="meta-text">No code snippets match this filter.</p>`;
      return;
    }
    for (const s of snips) {
      const card = document.createElement("article");
      card.className = "card";
      const safeLang = escapeHtml(s.language);
      card.innerHTML = `
        <div class="chat-item-top">
          <span class="badge badge-${escapeHtml(s.provider)}">${escapeHtml(s.provider)}</span>
          <button type="button" class="btn btn-secondary" data-jump-chat="${escapeHtml(s.chat_id)}">Open chat</button>
        </div>
        <h3>${escapeHtml(s.chat_title)}</h3>
        <div class="code-wrap">
          <div class="code-header">
            <span>${safeLang}</span>
            <button type="button" class="code-copy-btn" data-copy-code="1">Copy</button>
          </div>
          <pre role="region" aria-label="Snippet (${safeLang})" tabindex="0"><code>${escapeHtml(s.code)}</code></pre>
        </div>
      `;
      els.snippetGrid.appendChild(card);
    }
  }

  function switchView(nextView) {
    state.view = nextView;
    for (const btn of document.querySelectorAll(".nav-btn")) {
      const active = btn.dataset.view === nextView;
      btn.classList.toggle("is-active", active);
      if (active) btn.setAttribute("aria-current", "page");
      else btn.removeAttribute("aria-current");
    }
    document.getElementById("view-chats").hidden = nextView !== "chats";
    document.getElementById("view-snippets").hidden = nextView !== "snippets";
    document.getElementById("view-sync").hidden = nextView !== "sync";
    if (nextView === "snippets") {
      loadSnippets().catch((e) => showToast(e.message));
    }
  }

  async function importFiles(fileList) {
    if (!fileList || fileList.length === 0) return;
    const form = new FormData();
    for (const f of fileList) {
      form.append("file", f, f.name);
    }
    const res = await api("/api/import", { method: "POST", body: form });
    showToast(`Imported ${res.imported_chats} chats (${res.imported_messages} msgs) in ${res.elapsed_ms} ms`);
    await loadStats();
    await loadChats();
  }

  async function refreshTeleport() {
    if (!state.selectedChat) return;
    const data = await api(`/api/teleport/${encodeURIComponent(state.selectedChat.id)}`, {
      method: "POST",
      headers: { "Content-Type": "application/json" },
      body: JSON.stringify({
        target: state.teleportTarget,
        redact: els.teleportRedact.checked,
      }),
    });
    state.teleportData = data;
    els.teleportPreview.value = data.brief;
    const totalRedacted = (data.redactions || []).reduce((acc, r) => acc + r.count, 0);
    els.teleportBanner.textContent =
      totalRedacted > 0
        ? `Scrubbed ${totalRedacted} secret(s) before handoff (${data.char_count} chars).`
        : `Clean handoff ready (${data.char_count} chars).`;
  }

  function applyTheme(theme) {
    document.documentElement.setAttribute("data-theme", theme);
    localStorage.setItem("ownchat-theme", theme);
    const isDark = theme === "dark";
    els.themeToggle.textContent = isDark ? "Light" : "Dark";
    els.themeToggle.setAttribute("aria-pressed", String(isDark));
  }

  // Event bindings
  document.querySelector(".view-nav").addEventListener("click", (e) => {
    const btn = e.target.closest(".nav-btn");
    if (btn) switchView(btn.dataset.view);
  });

  els.providerChips.addEventListener("click", async (e) => {
    const btn = e.target.closest(".chip");
    if (!btn) return;
    state.provider = btn.dataset.provider;
    await loadStats();
    await loadChats();
  });

  els.langChips.addEventListener("click", async (e) => {
    const btn = e.target.closest(".chip");
    if (!btn) return;
    state.snippetLang = btn.dataset.lang || "";
    await loadStats();
    await loadSnippets();
  });

  let searchTimer = null;
  els.searchInput.addEventListener("input", () => {
    state.query = els.searchInput.value;
    clearTimeout(searchTimer);
    searchTimer = setTimeout(() => {
      loadChats().catch((e) => showToast(e.message));
    }, 90);
  });

  document.getElementById("search-form").addEventListener("submit", (e) => {
    e.preventDefault();
    loadChats().catch((err) => showToast(err.message));
  });

  els.snippetFilter.addEventListener("input", () => {
    clearTimeout(searchTimer);
    searchTimer = setTimeout(() => {
      loadSnippets().catch((e) => showToast(e.message));
    }, 120);
  });

  els.chatList.addEventListener("click", (e) => {
    const btn = e.target.closest(".chat-item");
    if (btn && btn.dataset.chatId) {
      switchView("chats");
      openChat(btn.dataset.chatId).catch((err) => showToast(err.message));
    }
  });

  document.addEventListener("click", async (e) => {
    const copyBtn = e.target.closest("[data-copy-code]");
    if (copyBtn) {
      const code = copyBtn.closest(".code-wrap")?.querySelector("code")?.textContent || "";
      await navigator.clipboard.writeText(code);
      showToast("Code copied to clipboard");
      return;
    }
    const jump = e.target.closest("[data-jump-chat]");
    if (jump) {
      switchView("chats");
      await openChat(jump.dataset.jumpChat);
    }
  });

  els.fileImport.addEventListener("change", () => {
    importFiles(els.fileImport.files).catch((e) => showToast(e.message));
    els.fileImport.value = "";
  });

  ["dragenter", "dragover"].forEach((ev) => {
    els.dropZone.addEventListener(ev, (e) => {
      e.preventDefault();
      els.dropZone.classList.add("is-dragover");
    });
  });
  ["dragleave", "drop"].forEach((ev) => {
    els.dropZone.addEventListener(ev, (e) => {
      e.preventDefault();
      els.dropZone.classList.remove("is-dragover");
    });
  });
  els.dropZone.addEventListener("drop", (e) => {
    if (e.dataTransfer?.files?.length) {
      importFiles(e.dataTransfer.files).catch((err) => showToast(err.message));
    }
  });

  document.getElementById("btn-teleport").addEventListener("click", async () => {
    if (!state.selectedChat) return;
    await refreshTeleport();
    els.teleportDialog.showModal();
  });

  document.getElementById("btn-close-teleport").addEventListener("click", () => {
    els.teleportDialog.close();
  });

  const teleportSelect = document.getElementById("teleport-target-select");

  els.teleportDialog.querySelector(".target-group").addEventListener("click", async (e) => {
    const btn = e.target.closest(".chip");
    if (!btn) return;
    state.teleportTarget = btn.dataset.target;
    if (teleportSelect) teleportSelect.value = "";
    for (const c of els.teleportDialog.querySelectorAll(".target-group .chip")) {
      const active = c === btn;
      c.classList.toggle("is-active", active);
      c.setAttribute("aria-pressed", String(active));
    }
    await refreshTeleport();
  });

  if (teleportSelect) {
    teleportSelect.addEventListener("change", async () => {
      if (!teleportSelect.value) return;
      state.teleportTarget = teleportSelect.value;
      for (const c of els.teleportDialog.querySelectorAll(".target-group .chip")) {
        c.classList.remove("is-active");
        c.setAttribute("aria-pressed", "false");
      }
      await refreshTeleport();
    });
  }

  els.teleportRedact.addEventListener("change", () => {
    refreshTeleport().catch((e) => showToast(e.message));
  });

  document.getElementById("btn-copy-brief").addEventListener("click", async () => {
    await navigator.clipboard.writeText(els.teleportPreview.value);
    showToast("Handoff brief copied");
  });

  document.getElementById("btn-open-target").addEventListener("click", async () => {
    await navigator.clipboard.writeText(els.teleportPreview.value);
    if (state.teleportData?.target_url) {
      window.open(state.teleportData.target_url, "_blank", "noopener,noreferrer");
      showToast("Brief copied — paste with Ctrl+V in target AI");
    } else {
      showToast("Brief copied for your local IDE / CLI");
    }
  });

  document.getElementById("btn-copy-md").addEventListener("click", async () => {
    if (!state.selectedChat) return;
    const md = state.selectedChat.messages
      .map((m) => `## ${m.role}\n\n${m.content}`)
      .join("\n\n---\n\n");
    await navigator.clipboard.writeText(`# ${state.selectedChat.title}\n\n${md}`);
    showToast("Conversation copied as Markdown");
  });

  document.getElementById("btn-delete-chat").addEventListener("click", async () => {
    if (!state.selectedChat) return;
    await api(`/api/chats/${encodeURIComponent(state.selectedChat.id)}`, {
      method: "DELETE",
    });
    state.selectedChat = null;
    els.chatReader.hidden = true;
    els.emptyReader.hidden = false;
    showToast("Conversation removed from local archive");
    await loadStats();
    await loadChats();
  });

  document.getElementById("btn-copy-token").addEventListener("click", async () => {
    await navigator.clipboard.writeText(TOKEN);
    showToast("Local pairing token copied");
  });

  document.getElementById("btn-sync-local").addEventListener("click", async () => {
    const res = await api("/api/sync-local", { method: "POST" });
    els.syncStatus.textContent = `Synced ${res.synced_chats} local CLI sessions (${res.synced_messages} messages).`;
    showToast("Local CLI sessions synced");
    await loadStats();
    await loadChats();
  });

  document.getElementById("btn-export-vault").addEventListener("click", async () => {
    const res = await api("/api/export", {
      method: "POST",
      headers: { "Content-Type": "application/json" },
      body: JSON.stringify({
        out_dir: els.exportPath.value.trim() || null,
        redact: els.exportRedact.checked,
      }),
    });
    els.exportStatus.textContent = `Exported ${res.exported_chats} chats to ${res.out_dir} (${res.redactions} secrets scrubbed).`;
    showToast("Obsidian Markdown vault exported");
  });

  els.themeToggle.addEventListener("click", () => {
    const current = document.documentElement.getAttribute("data-theme") || "light";
    applyTheme(current === "dark" ? "light" : "dark");
  });

  document.addEventListener("keydown", (e) => {
    if (e.key === "/" && document.activeElement !== els.searchInput && document.activeElement.tagName !== "INPUT" && document.activeElement.tagName !== "TEXTAREA") {
      e.preventDefault();
      els.searchInput.focus();
    }
  });

  // Boot
  const savedTheme =
    localStorage.getItem("ownchat-theme") ||
    (window.matchMedia("(prefers-color-scheme: dark)").matches ? "dark" : "light");
  applyTheme(savedTheme);

  Promise.all([loadStats(), loadChats()]).catch((err) => {
    showToast(`Failed to load archive: ${err.message}`);
  });
})();
