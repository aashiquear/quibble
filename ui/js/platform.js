// platform.js — the only file that knows where Quibble is running.
//
// Three hosts share this UI:
//   "tauri"      desktop + iOS + Android app  (core and I/O are native Rust commands)
//   "extension"  Chrome / Edge                (core is WebAssembly; I/O is the browser's)
//   "web"        any browser via quibble-server (core over HTTP, or WebAssembly if built)

const tauri = globalThis.__TAURI__;
const isTauri = !!tauri?.core?.invoke;
const isExtension = !isTauri && !!globalThis.chrome?.runtime?.id;

export const host = isTauri ? "tauri" : isExtension ? "extension" : "web";
export const isMobile = /Android|iPhone|iPad|iPod/i.test(navigator.userAgent) || (navigator.maxTouchPoints > 1 && /Mac/.test(navigator.platform));

// ---------------------------------------------------------------- core -------
let wasmCall = null;
let wasmTried = false;

async function loadWasm() {
  if (wasmTried) return wasmCall;
  wasmTried = true;
  try {
    const mod = await import("../core/quibble_wasm.js");
    await mod.default();
    wasmCall = mod.call;
  } catch {
    wasmCall = null; // not built: fine on "web" (HTTP fallback), fatal on "extension"
  }
  return wasmCall;
}

/** Call the Rust core. Resolves with the result or throws an Error carrying the core's message. */
export async function core(method, params = {}) {
  let raw;
  if (isTauri) {
    raw = await tauri.core.invoke("core_call", { method, params: JSON.stringify(params) });
  } else {
    const call = await loadWasm();
    if (call) {
      raw = call(method, JSON.stringify(params));
    } else if (isExtension) {
      throw new Error("The Quibble core is missing from this build. Run scripts/build-extension.sh and reload the extension.");
    } else {
      const r = await fetch("/rpc", { method: "POST", body: JSON.stringify({ method, params }) });
      raw = await r.text();
    }
  }
  const out = JSON.parse(raw);
  if (out.error !== undefined) throw new Error(out.error);
  return out.ok;
}

// ---------------------------------------------------------------- http -------
/** Perform a request built by the core ({url, method, headers, body}) → {status, body}. */
export async function http(req) {
  if (isTauri) return tauri.core.invoke("http_fetch", { request: req });
  if (isExtension) {
    // Extension pages hold host permissions, so this is not subject to CORS.
    try {
      const r = await fetch(req.url, { method: req.method, headers: req.headers, body: req.method === "GET" ? undefined : req.body });
      return { status: r.status, body: await r.text() };
    } catch (e) {
      throw new Error(/11434/.test(req.url) ? "Could not reach Ollama. Is the Ollama app running?" : `Network error: ${e.message}`);
    }
  }
  const r = await fetch("/http", { method: "POST", body: JSON.stringify(req) });
  const out = await r.json();
  if (out.error) throw new Error(out.error);
  return out;
}

/** Plain GET of a public web page (for "draft from a website"). */
export async function fetchPage(url) {
  const res = await http({ url, method: "GET", headers: { Accept: "text/html,text/plain" }, body: "" });
  if (res.status >= 400) throw new Error(`That page answered with an error (${res.status}).`);
  return res.body;
}

// ------------------------------------------------------------ key-value ------
let idb;
function db() {
  idb ??= new Promise((resolve, reject) => {
    const open = indexedDB.open("quibble", 1);
    open.onupgradeneeded = () => open.result.createObjectStore("kv");
    open.onsuccess = () => resolve(open.result);
    open.onerror = () => reject(open.error);
  });
  return idb;
}
function idbRun(mode, fn) {
  return db().then((d) => new Promise((resolve, reject) => {
    const tx = d.transaction("kv", mode);
    const req = fn(tx.objectStore("kv"));
    tx.oncomplete = () => resolve(req.result);
    tx.onerror = () => reject(tx.error);
  }));
}

/** JSON values by key. Settings, habits, notebook index and local notebooks all live here. */
export const kv = {
  async get(key) {
    if (isTauri) {
      const s = await tauri.core.invoke("kv_get", { key });
      return s == null ? null : JSON.parse(s);
    }
    if (isExtension) return (await chrome.storage.local.get(key))[key] ?? null;
    return (await idbRun("readonly", (s) => s.get(key))) ?? null;
  },
  async set(key, value) {
    if (isTauri) return tauri.core.invoke("kv_set", { key, value: JSON.stringify(value) });
    if (isExtension) return chrome.storage.local.set({ [key]: value });
    return idbRun("readwrite", (s) => s.put(value, key));
  },
  async delete(key) {
    if (isTauri) return tauri.core.invoke("kv_delete", { key });
    if (isExtension) return chrome.storage.local.remove(key);
    return idbRun("readwrite", (s) => s.delete(key));
  },
  /** Fires when another window/tab/the content script changes a key. */
  onChange(fn) {
    if (isExtension) chrome.storage.onChanged.addListener((changes, area) => area === "local" && Object.keys(changes).forEach((k) => fn(k, changes[k].newValue)));
    else if (isTauri) tauri.event?.listen("kv-changed", (e) => fn(e.payload.key, JSON.parse(e.payload.value)));
  },
};

// --------------------------------------------------------------- machine -----
export async function machine() {
  if (isTauri) return tauri.core.invoke("system_info");
  if (host === "web") {
    try { return await (await fetch("/sysinfo")).json(); } catch { /* fall through */ }
  }
  // Browsers cap this at 8 for privacy, so treat it as a floor, not a fact.
  return { ram_gb: navigator.deviceMemory || 0, approximate: true };
}

// ---------------------------------------------------------------- files ------
/** Save text to the device. Desktop shows a save dialog; elsewhere it downloads. */
export async function saveFile(name, text, mime = "text/markdown") {
  if (isTauri) return tauri.core.invoke("save_file", { name, contents: text });
  const a = document.createElement("a");
  a.href = URL.createObjectURL(new Blob([text], { type: mime }));
  a.download = name;
  a.click();
  setTimeout(() => URL.revokeObjectURL(a.href), 5000);
  return name;
}

export function readFileBase64(file) {
  return new Promise((resolve, reject) => {
    const r = new FileReader();
    r.onload = () => resolve(String(r.result).split(",")[1] || "");
    r.onerror = () => reject(r.error);
    r.readAsDataURL(file);
  });
}

// --------------------------------------------------------------- google ------
const DRIVE_SCOPE = "https://www.googleapis.com/auth/drive.file";

/** Interactive Google sign-in → {access_token, expires_in, refresh_token?}. */
export async function googleSignIn(settings) {
  const clientId = (settings.google_client_id || "").trim();
  if (!clientId) throw new Error("Add your Google OAuth client ID in Settings → Google Drive first.");
  if (isTauri) return tauri.core.invoke("google_sign_in", { clientId, clientSecret: settings.google_client_secret || "" });
  if (isExtension) {
    const redirect = chrome.identity.getRedirectURL();
    const url = "https://accounts.google.com/o/oauth2/v2/auth?" + new URLSearchParams({ client_id: clientId, redirect_uri: redirect, response_type: "token", scope: DRIVE_SCOPE, prompt: "consent" });
    const back = await chrome.identity.launchWebAuthFlow({ url, interactive: true });
    const frag = new URLSearchParams(new URL(back).hash.slice(1));
    if (!frag.get("access_token")) throw new Error("Google sign-in was not completed.");
    return { access_token: frag.get("access_token"), expires_in: Number(frag.get("expires_in") || 3600), refresh_token: "" };
  }
  throw new Error("Google Drive sign-in works in the browser extension and the desktop app. This preview page cannot do it.");
}

export async function googleRefresh(settings) {
  if (isTauri && settings.drive_token?.refresh_token) {
    return tauri.core.invoke("google_refresh", { clientId: settings.google_client_id, clientSecret: settings.google_client_secret || "", refreshToken: settings.drive_token.refresh_token });
  }
  return null;
}

export const googleRedirectHint = isExtension ? chrome.identity?.getRedirectURL?.() : null;

// -------------------------------------------------------------- windows ------
export async function openNotebook(params = "") {
  const url = "notebook.html" + (params ? "?" + params : "");
  if (isTauri && !isMobile) return tauri.core.invoke("open_notebook", { query: params });
  if (isExtension) return chrome.tabs.create({ url: chrome.runtime.getURL("ui/" + url) });
  if (isTauri) { location.href = url; return; }
  window.open(url, "_blank");
}

/** Extension side panel: hear about text the user selects on the page. */
export function onPageSelection(fn) {
  if (!isExtension) return;
  chrome.runtime.onMessage.addListener((msg) => { if (msg?.type === "quibble:selection") fn(msg); });
}

export function today(offsetDays = 0) {
  const d = new Date(Date.now() - offsetDays * 86400000);
  return `${d.getFullYear()}-${String(d.getMonth() + 1).padStart(2, "0")}-${String(d.getDate()).padStart(2, "0")}`;
}
