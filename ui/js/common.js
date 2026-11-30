// common.js — settings, theme, AI calls and tiny DOM helpers shared by every page.
import { core, http, kv, today } from "./platform.js";

export const DEFAULTS = {
  ai: { provider: "ollama", base_url: "", api_key: "", model: "", temperature: 0.3, think: null },
  live_check: true,
  picky: false,
  auto_deep_check: false,
  dictionary: [],
  ignore_rules: [],
  blocked_sites: [],
  theme: "system", // system | light | dark
  popup_opacity: 0.96,
  google_client_id: "",
  google_client_secret: "",
  drive_token: null,
  machine: { ram_gb: 0, vram_gb: 0, prefer_cloud: false },
  onboarded: false,
};

let cache = null;

export async function getSettings() {
  if (!cache) {
    const saved = (await kv.get("settings")) || {};
    cache = { ...structuredClone(DEFAULTS), ...saved, ai: { ...DEFAULTS.ai, ...(saved.ai || {}) }, machine: { ...DEFAULTS.machine, ...(saved.machine || {}) } };
  }
  return cache;
}

export async function saveSettings(patch) {
  const s = await getSettings();
  Object.assign(s, patch);
  await kv.set("settings", s);
  applyTheme(s);
  return s;
}

kv.onChange((key, value) => {
  if (key === "settings" && value) {
    cache = { ...structuredClone(DEFAULTS), ...value };
    applyTheme(cache);
  }
});

export function applyTheme(s) {
  const root = document.documentElement;
  if (s.theme === "light" || s.theme === "dark") root.dataset.theme = s.theme;
  else delete root.dataset.theme;
  root.style.setProperty("--popup-opacity", String(s.popup_opacity ?? 0.96));
}

export function checkOptions(s) {
  return { picky: !!s.picky, dictionary: s.dictionary || [], ignore_rules: s.ignore_rules || [] };
}

/** Run an AI task end to end: the core builds the request and parses the reply; the platform does the HTTP. */
export async function ai(task, params = {}) {
  const s = await getSettings();
  const req = await core("llm.request", { settings: s.ai, task, params });
  const res = await http(req);
  try {
    return await core("llm.parse", { settings: s.ai, task, params, body: res.body });
  } catch (e) {
    if (res.status === 403 && s.ai.provider === "ollama") throw new Error("Ollama refused the request (403). See Help → Connect Ollama for the one-line fix.");
    if (res.status === 404 && s.ai.provider === "ollama") throw new Error(`Ollama does not have “${s.ai.model}” yet. Run:  ollama pull ${s.ai.model}`);
    throw e;
  }
}

export async function listModels() {
  const s = await getSettings();
  const req = await core("llm.models_request", { settings: s.ai });
  const res = await http(req);
  return core("llm.parse_models", { settings: s.ai, body: res.body });
}

export async function recordHabits(text) {
  const s = await getSettings();
  const habits = (await kv.get("habits")) || {};
  await kv.set("habits", await core("habits.record", { habits, text, options: checkOptions(s), date: today() }));
}

// ----------------------------------------------------------------- DOM -------
/** h("button.primary", {onclick}, "Save")  →  <button class="primary">Save</button> */
export function h(spec, attrs = {}, ...children) {
  const [tag, ...classes] = spec.split(".");
  const el = document.createElement(tag || "div");
  if (classes.length) el.className = classes.join(" ");
  for (const [k, v] of Object.entries(attrs || {})) {
    if (v == null || v === false) continue;
    if (k.startsWith("on")) el.addEventListener(k.slice(2), v);
    else if (k === "style" && typeof v === "object") Object.assign(el.style, v);
    else if (k in el && k !== "list") el[k] = v;
    else el.setAttribute(k, v === true ? "" : v);
  }
  for (const c of children.flat()) if (c != null && c !== false) el.append(c.nodeType ? c : document.createTextNode(String(c)));
  return el;
}

export const $ = (sel, root = document) => root.querySelector(sel);
export const $$ = (sel, root = document) => [...root.querySelectorAll(sel)];

let toastTimer;
export function toast(message, kind = "") {
  let el = $("#toast");
  if (!el) document.body.append((el = h("div#toast", { id: "toast", role: "status" })));
  el.textContent = message;
  el.className = "show " + kind;
  clearTimeout(toastTimer);
  toastTimer = setTimeout(() => (el.className = ""), kind === "error" ? 6000 : 2600);
}

/** Wrap an async handler: disables the button, shows a spinner label, toasts errors. */
export function busy(button, label, fn) {
  return async (...args) => {
    if (button.disabled) return;
    const old = button.textContent;
    button.disabled = true;
    button.textContent = label;
    try {
      return await fn(...args);
    } catch (e) {
      toast(e.message || String(e), "error");
    } finally {
      button.disabled = false;
      button.textContent = old;
    }
  };
}

export async function copyText(text) {
  try {
    await navigator.clipboard.writeText(text);
  } catch {
    const t = h("textarea", { value: text, style: { position: "fixed", opacity: 0 } });
    document.body.append(t);
    t.select();
    document.execCommand("copy");
    t.remove();
  }
  toast("Copied");
}

export function debounce(fn, ms) {
  let t;
  const d = (...a) => { clearTimeout(t); t = setTimeout(() => fn(...a), ms); };
  d.flush = (...a) => { clearTimeout(t); return fn(...a); };
  return d;
}

export function slug(s) {
  return (s || "untitled").toLowerCase().replace(/[^a-z0-9]+/g, "-").replace(/^-|-$/g, "").slice(0, 50) || "untitled";
}

/** Ask a quick question with buttons. Resolves with the chosen value, or null if dismissed. */
export function choose(title, body, options) {
  return new Promise((resolve) => {
    const dlg = h("dialog.dialog");
    const done = (v) => { dlg.close(); dlg.remove(); resolve(v); };
    dlg.append(
      h("h3", {}, title),
      typeof body === "string" ? h("p.muted", {}, body) : body,
      h("div.row.end", {}, options.map((o) => h("button" + (o.primary ? ".primary" : ""), { onclick: () => done(typeof o.value === "function" ? o.value() : o.value) }, o.label)))
    );
    dlg.addEventListener("cancel", () => done(null));
    document.body.append(dlg);
    dlg.showModal();
  });
}

export function ask(title, label, value = "") {
  const input = h("input", { value, placeholder: label, "aria-label": label });
  setTimeout(() => { input.focus(); input.select(); }, 30);
  const body = h("div", {}, input);
  input.addEventListener("keydown", (e) => { if (e.key === "Enter") body.closest("dialog").querySelector("button.primary").click(); });
  return choose(title, body, [{ label: "Cancel", value: null }, { label: "OK", primary: true, value: () => input.value.trim() }]);
}
