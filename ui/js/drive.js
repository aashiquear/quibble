// drive.js — Google Drive, scoped to files Quibble itself creates (`drive.file`).
// Everything goes in a "Quibble" folder so notebooks follow the user across devices.
import { getSettings, saveSettings } from "./common.js";
import { googleSignIn, googleRefresh } from "./platform.js";

const API = "https://www.googleapis.com/drive/v3";
const UPLOAD = "https://www.googleapis.com/upload/drive/v3";
let folderId = null;

export async function isConnected() {
  return !!(await getSettings()).drive_token?.access_token;
}

export async function connect() {
  const s = await getSettings();
  const t = await googleSignIn(s);
  await saveSettings({ drive_token: { access_token: t.access_token, refresh_token: t.refresh_token || s.drive_token?.refresh_token || "", expires_at: Date.now() + (t.expires_in - 60) * 1000 } });
}

export async function disconnect() {
  folderId = null;
  await saveSettings({ drive_token: null });
}

async function token() {
  const s = await getSettings();
  const t = s.drive_token;
  if (t?.access_token && t.expires_at > Date.now()) return t.access_token;
  if (t?.refresh_token) {
    const fresh = await googleRefresh(s);
    if (fresh?.access_token) {
      await saveSettings({ drive_token: { access_token: fresh.access_token, refresh_token: fresh.refresh_token || t.refresh_token, expires_at: Date.now() + (fresh.expires_in - 60) * 1000 } });
      return fresh.access_token;
    }
  }
  await connect(); // interactive
  return (await getSettings()).drive_token.access_token;
}

async function api(url, init = {}, retry = true) {
  const r = await fetch(url, { ...init, headers: { ...(init.headers || {}), Authorization: `Bearer ${await token()}` } });
  if (r.status === 401 && retry) {
    const s = await getSettings();
    await saveSettings({ drive_token: { ...(s.drive_token || {}), access_token: "", expires_at: 0 } });
    return api(url, init, false);
  }
  if (!r.ok) {
    let msg = `Google Drive error ${r.status}`;
    try { msg = (await r.json()).error?.message || msg; } catch { /* keep default */ }
    throw new Error(msg);
  }
  return r;
}

async function folder() {
  if (folderId) return folderId;
  const q = encodeURIComponent("name='Quibble' and mimeType='application/vnd.google-apps.folder' and trashed=false");
  const found = await (await api(`${API}/files?q=${q}&fields=files(id)`)).json();
  if (found.files?.length) return (folderId = found.files[0].id);
  const made = await (await api(`${API}/files`, { method: "POST", headers: { "Content-Type": "application/json" }, body: JSON.stringify({ name: "Quibble", mimeType: "application/vnd.google-apps.folder" }) })).json();
  return (folderId = made.id);
}

function multipart(metadata, content, mime) {
  const boundary = "quibble" + Math.random().toString(36).slice(2);
  const body = `--${boundary}\r\nContent-Type: application/json; charset=UTF-8\r\n\r\n${JSON.stringify(metadata)}\r\n--${boundary}\r\nContent-Type: ${mime}\r\n\r\n${content}\r\n--${boundary}--`;
  return { body, headers: { "Content-Type": `multipart/related; boundary=${boundary}` } };
}

/** Create (no fileId) or overwrite (fileId) a file. `asGoogleDoc` converts Markdown/HTML into an editable Google Doc. */
export async function save({ name, content, mime = "application/json", fileId = null, asGoogleDoc = false }) {
  const meta = fileId ? { name } : { name, parents: [await folder()], ...(asGoogleDoc ? { mimeType: "application/vnd.google-apps.document" } : {}) };
  const { body, headers } = multipart(meta, content, mime);
  const url = fileId ? `${UPLOAD}/files/${fileId}?uploadType=multipart&fields=id,name,modifiedTime,webViewLink` : `${UPLOAD}/files?uploadType=multipart&fields=id,name,modifiedTime,webViewLink`;
  return (await api(url, { method: fileId ? "PATCH" : "POST", headers, body })).json();
}

export async function load(fileId) {
  return (await api(`${API}/files/${fileId}?alt=media`)).text();
}

export async function meta(fileId) {
  return (await api(`${API}/files/${fileId}?fields=id,name,modifiedTime,trashed`)).json();
}

/** Notebooks Quibble has stored in Drive (from this or any other device). */
export async function listNotebooks() {
  const q = encodeURIComponent(`'${await folder()}' in parents and name contains '.quibble.json' and trashed=false`);
  return (await (await api(`${API}/files?q=${q}&fields=files(id,name,modifiedTime)&orderBy=modifiedTime desc&pageSize=100`)).json()).files || [];
}

export async function trash(fileId) {
  await api(`${API}/files/${fileId}`, { method: "PATCH", headers: { "Content-Type": "application/json" }, body: JSON.stringify({ trashed: true }) });
}
