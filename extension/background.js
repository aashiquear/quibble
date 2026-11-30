// background.js — the extension's service worker.
//
// It hosts the Rust core (WebAssembly) for content scripts, makes the AI calls
// (content scripts cannot, because of the page's CORS rules), and owns the
// side panel, context menu and keyboard shortcuts.
import init, { call } from "./ui/core/quibble_wasm.js";

const ready = init();

async function core(method, params = {}) {
  await ready;
  const out = JSON.parse(call(method, JSON.stringify(params)));
  if (out.error !== undefined) throw new Error(out.error);
  return out.ok;
}

const AI_DEFAULTS = { provider: "ollama", base_url: "", api_key: "", model: "", temperature: 0.3, think: null };
async function settings() {
  const s = (await chrome.storage.local.get("settings")).settings || {};
  return { ...s, ai: { ...AI_DEFAULTS, ...(s.ai || {}) } };
}

async function ai(task, params) {
  const s = await settings();
  const req = await core("llm.request", { settings: s.ai, task, params });
  let res;
  try {
    res = await fetch(req.url, { method: req.method, headers: req.headers, body: req.body });
  } catch {
    throw new Error(s.ai.provider === "ollama" ? "Could not reach Ollama. Is the Ollama app running?" : "Could not reach the AI service. Check your connection.");
  }
  const body = await res.text();
  try {
    return await core("llm.parse", { settings: s.ai, task, params, body });
  } catch (e) {
    if (res.status === 403 && s.ai.provider === "ollama") throw new Error("Ollama refused the request (403). Open Quibble → Help → Connect Ollama.");
    if (res.status === 404 && s.ai.provider === "ollama") throw new Error(`Ollama does not have “${s.ai.model}” yet. Run: ollama pull ${s.ai.model}`);
    throw e;
  }
}

// ── Ollama rejects requests whose Origin is chrome-extension://… unless the user
//    sets OLLAMA_ORIGINS. Rewrite the Origin header on *our own* requests to the
//    Ollama server instead, so it works out of the box. Scoped to this extension.
async function syncOllamaRule() {
  const s = await settings();
  const origins = new Set(["http://localhost:11434", "http://127.0.0.1:11434"]);
  if (s.ai.provider === "ollama" && s.ai.base_url) {
    try { origins.add(new URL(s.ai.base_url).origin); } catch { /* invalid URL: ignore */ }
  }
  const rules = [...origins].map((origin, i) => ({
    id: i + 1,
    priority: 1,
    action: { type: "modifyHeaders", requestHeaders: [{ header: "Origin", operation: "set", value: origin }] },
    condition: { urlFilter: `|${origin}/`, initiatorDomains: [chrome.runtime.id], resourceTypes: ["xmlhttprequest"] },
  }));
  const old = await chrome.declarativeNetRequest.getDynamicRules();
  await chrome.declarativeNetRequest.updateDynamicRules({ removeRuleIds: old.map((r) => r.id), addRules: rules });
}

function today() {
  const d = new Date();
  return `${d.getFullYear()}-${String(d.getMonth() + 1).padStart(2, "0")}-${String(d.getDate()).padStart(2, "0")}`;
}

chrome.runtime.onInstalled.addListener(async ({ reason }) => {
  chrome.sidePanel.setPanelBehavior({ openPanelOnActionClick: true });
  chrome.contextMenus.removeAll(() => {
    chrome.contextMenus.create({ id: "check", title: "Check with Quibble", contexts: ["selection"] });
    chrome.contextMenus.create({ id: "draft", title: "Draft from this with Quibble", contexts: ["selection"] });
    chrome.contextMenus.create({ id: "notebook", title: "Send to Quibble notebook", contexts: ["selection"] });
  });
  await syncOllamaRule();
  if (reason === "install") chrome.tabs.create({ url: chrome.runtime.getURL("ui/index.html#help") });
});
chrome.runtime.onStartup.addListener(syncOllamaRule);
chrome.storage.onChanged.addListener((changes, area) => area === "local" && changes.settings && syncOllamaRule());

chrome.contextMenus.onClicked.addListener(async (info, tab) => {
  const text = info.selectionText || "";
  if (info.menuItemId === "notebook") {
    await chrome.storage.local.set({ "notebook-inbox": { text, title: (tab?.title || "").slice(0, 60), at: Date.now() } });
    chrome.tabs.create({ url: chrome.runtime.getURL("ui/notebook.html") });
    return;
  }
  // open first: the side panel may only be opened while the click still counts as a user gesture
  chrome.sidePanel.open({ tabId: tab.id }).catch(() => {});
  await chrome.storage.local.set({ handoff: { tab: info.menuItemId === "draft" ? "write" : "check", text, at: Date.now() } });
});

chrome.commands.onCommand.addListener((command, tab) => {
  if (command === "open-quibble" && tab) chrome.sidePanel.open({ tabId: tab.id }).catch(() => {});
  if (command === "open-notebook") chrome.tabs.create({ url: chrome.runtime.getURL("ui/notebook.html") });
});

chrome.runtime.onMessage.addListener((msg, sender, respond) => {
  const reply = (promise) => { promise.then((ok) => respond({ ok }), (e) => respond({ error: e.message || String(e) })); return true; };
  switch (msg?.type) {
    case "core": return reply(core(msg.method, msg.params));
    case "ai": return reply(ai(msg.task, msg.params));
    case "open-panel":
      if (sender.tab) chrome.sidePanel.open({ tabId: sender.tab.id }).catch(() => {});
      return reply(msg.handoff ? chrome.storage.local.set({ handoff: { ...msg.handoff, at: Date.now() } }) : Promise.resolve());
    case "habits":
      return reply((async () => {
        const s = await settings();
        const habits = (await chrome.storage.local.get("habits")).habits || {};
        await chrome.storage.local.set({ habits: await core("habits.record", { habits, text: msg.text, options: { picky: !!s.picky, dictionary: s.dictionary || [], ignore_rules: s.ignore_rules || [] }, date: today() }) });
      })());
    default: return false; // e.g. "quibble:selection", which the side panel listens for itself
  }
});
