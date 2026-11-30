// notebook.js — notebooks with chapters and pages: typed text that sits on the
// rules, free drawing, sticky notes, stickers, images, maths, live checking and an
// AI assistant. One file format (quibble-core `notebook`) on every platform.
import { core, kv, host, saveFile, openNotebook } from "./platform.js";
import { getSettings, applyTheme, ai, h, $, $$, toast, busy, copyText, debounce, slug, choose, ask } from "./common.js";
import { attach, extract } from "./livecheck.js";
import * as drive from "./drive.js";

const W = 816; // logical page width (US Letter at 96 dpi); ink and items live in this space
const H = 1056;
const settings = await getSettings();
applyTheme(settings);
const params = new URLSearchParams(location.search);
const inPanel = params.has("panel");
const app = $(".nb");
const sheet = $("#sheet"), editor = $("#editor"), itemsEl = $("#items"), canvas = $("#ink"), stage = $("#stage");
const ctx = canvas.getContext("2d");

let index = (await kv.get("notebooks")) || []; // [{id, title, storage: "local"|"drive", file_id, updated}]
let nb = null, sec = null, page = null;
let mode = "type";
let scale = 1;
let savedRange = null;
let selectedItem = null;

// ═══════════════════════════════════════════════════════ storage & autosave ══
const statusEl = $("#save-status");
const entry = () => index.find((e) => e.id === nb.id);

async function saveIndex() { await kv.set("notebooks", index); }

const save = debounce(async () => {
  if (!nb) return;
  capturePage();
  nb.updated = Date.now();
  const e = entry();
  e.title = nb.title;
  e.updated = nb.updated;
  statusEl.textContent = "Saving…";
  try {
    await kv.set("notebook:" + nb.id, nb); // always keep a copy on this device
    if (e.storage === "drive") {
      const f = await drive.save({ name: `${nb.title}.quibble.json`, content: JSON.stringify(nb), fileId: e.file_id || null });
      e.file_id = f.id;
      statusEl.textContent = "Saved to Google Drive ✓";
    } else {
      statusEl.textContent = "Saved on this device ✓";
    }
    await saveIndex();
  } catch (err) {
    statusEl.textContent = e.storage === "drive" ? "Drive unreachable — kept on this device" : "Could not save!";
    console.warn(err);
  }
}, 1500);

function dirty() { statusEl.textContent = "Unsaved changes…"; save(); }
addEventListener("pagehide", () => save.flush());
document.addEventListener("visibilitychange", () => document.hidden && save.flush());

async function loadNotebook(e) {
  let data = null;
  if (e.storage === "drive" && e.file_id) {
    try { data = JSON.parse(await drive.load(e.file_id)); }
    catch (err) { toast(`Could not reach Google Drive (${err.message}). Showing the copy on this device.`, "error"); }
  }
  const local = await kv.get("notebook:" + e.id);
  // prefer whichever copy was edited last (covers "edited offline, then reconnected")
  if (!data || (local && (local.updated || 0) > (data.updated || 0))) data = local || data;
  if (!data) throw new Error("This notebook's file is missing.");
  return core("notebook.normalize", { notebook: data, now: Date.now() });
}

async function createNotebook() {
  const title = await ask("New notebook", "Notebook name", "My notebook");
  if (!title) return;
  const storage = await choose("Where should it live?", "You choose once; after that the notebook saves itself. Google Drive keeps it in step across your devices.", [
    { label: "This device", value: "local" },
    { label: "Google Drive", value: "drive", primary: true },
  ]);
  if (!storage) return;
  if (storage === "drive" && !(await drive.isConnected())) {
    try { await drive.connect(); } catch (err) { return toast(err.message, "error"); }
  }
  const fresh = await core("notebook.new", { title, now: Date.now() });
  index.push({ id: fresh.id, title: fresh.title, storage, file_id: null, updated: fresh.updated });
  await kv.set("notebook:" + fresh.id, fresh);
  await saveIndex();
  await open(fresh.id);
  dirty();
}

async function open(id, sectionId, pageId) {
  if (nb) await save.flush();
  const e = index.find((x) => x.id === id) || index[0];
  try { nb = await loadNotebook(e); }
  catch (err) { toast(err.message, "error"); return; }
  await kv.set("notebook-last", { id: nb.id });
  sec = nb.sections.find((s) => s.id === sectionId) || nb.sections[0];
  showPage(sec.pages.find((p) => p.id === pageId) || sec.pages[0]);
  renderRail();
  statusEl.textContent = e.storage === "drive" ? "Synced with Google Drive" : "Saved on this device";
}

// ═════════════════════════════════════════════════════════════════ the rail ══
function renderRail() {
  $("#nb-select").replaceChildren(...index.map((e) => h("option", { value: e.id, selected: e.id === nb.id }, `${e.storage === "drive" ? "☁ " : ""}${e.title}`)));
  const moreMenu = (kind, list, item, rerender) => h("button.more", { title: "Rename, move or delete", "aria-label": `Options for ${item.title}`, onclick: async () => {
    const i = list.indexOf(item);
    const act = await choose(item.title, h("div"), [
      { label: "Rename", value: "rename" }, { label: "Move up", value: "up" }, { label: "Move down", value: "down" }, { label: "Delete", value: "delete" },
    ]);
    if (act === "rename") { const t = await ask(`Rename ${kind}`, "Name", item.title); if (t) item.title = t; }
    if (act === "up" && i > 0) list.splice(i - 1, 0, list.splice(i, 1)[0]);
    if (act === "down" && i < list.length - 1) list.splice(i + 1, 0, list.splice(i, 1)[0]);
    if (act === "delete") {
      if (list.length === 1) return toast(`A notebook needs at least one ${kind}.`, "error");
      const sure = await choose(`Delete “${item.title}”?`, kind === "chapter" ? "All its pages go with it. This cannot be undone." : "This cannot be undone.", [{ label: "Keep", value: false }, { label: "Delete", value: true, primary: true }]);
      if (!sure) return;
      list.splice(i, 1);
      if (kind === "chapter" && item === sec) { sec = nb.sections[0]; showPage(sec.pages[0], false); }
      if (kind === "page" && item === page) showPage(sec.pages[Math.max(0, i - 1)], false);
    }
    if (act) { rerender(); dirty(); }
  } }, "⋯");
  $("#sec-list").replaceChildren(...nb.sections.map((s) => h("li" + (s === sec ? ".on" : ""), {}, h("button.entry", { style: { "--c": s.color }, onclick: () => { capturePage(); sec = s; showPage(s.pages[0]); renderRail(); } }, s.title), moreMenu("chapter", nb.sections, s, renderRail))));
  $("#sec-list").querySelectorAll("button.entry").forEach((b, i) => b.style.setProperty("--c", nb.sections[i].color));
  $("#page-list").replaceChildren(...sec.pages.map((p) => h("li" + (p === page ? ".on" : ""), {}, h("button.entry", { onclick: () => { showPage(p); renderRail(); closeRailOnNarrow(); } }, p.title || "Untitled"), moreMenu("page", sec.pages, p, renderRail))));
}
const closeRailOnNarrow = () => app.classList.remove("rail-open");

$("#nb-select").onchange = (e) => open(e.target.value);
$("#nb-new").onclick = createNotebook;
$("#sec-add").onclick = async () => {
  const title = await ask("New chapter", "Chapter name", `Chapter ${nb.sections.length + 1}`);
  if (!title) return;
  capturePage();
  const out = await core("notebook.add_section", { notebook: nb, title, now: Date.now() });
  adopt(out.notebook, out.id);
};
$("#page-add").onclick = async () => {
  capturePage();
  const out = await core("notebook.add_page", { notebook: nb, section_id: sec.id, title: "", now: Date.now() });
  adopt(out.notebook, sec.id, out.id);
};
function adopt(next, sectionId, pageId) {
  nb = next;
  sec = nb.sections.find((s) => s.id === sectionId) || nb.sections[0];
  showPage(pageId ? sec.pages.find((p) => p.id === pageId) : sec.pages[0], false);
  renderRail();
  dirty();
}

$("#nb-menu").onclick = async () => {
  const e = entry();
  const act = await choose(nb.title, h("p.muted", {}, e.storage === "drive" ? "Stored in your Google Drive (Quibble folder), with a copy on this device." : "Stored on this device only."), [
    { label: "Rename", value: "rename" },
    { label: e.storage === "drive" ? "Keep on this device only" : "Move to Google Drive", value: "storage" },
    { label: "Open from Google Drive…", value: "from-drive" },
    { label: "Export as Markdown", value: "md" },
    { label: "Export notebook file", value: "json" },
    { label: "Import notebook file…", value: "import" },
    { label: "Delete notebook", value: "delete" },
  ]);
  try {
    if (act === "rename") { const t = await ask("Rename notebook", "Name", nb.title); if (t) { nb.title = t; renderRailAfterTitle(); dirty(); } }
    if (act === "storage") {
      if (e.storage === "drive") { e.storage = "local"; toast("Now saved on this device only. The Drive copy was left in place."); }
      else { if (!(await drive.isConnected())) await drive.connect(); e.storage = "drive"; toast("Moving to Google Drive…"); }
      renderRail(); dirty();
    }
    if (act === "from-drive") await openFromDrive();
    if (act === "md") { capturePage(); await saveFile(slug(nb.title) + ".md", await core("notebook.to_markdown", { notebook: nb })); }
    if (act === "json") { capturePage(); await saveFile(slug(nb.title) + ".quibble.json", JSON.stringify(nb), "application/json"); }
    if (act === "import") importFile();
    if (act === "delete") {
      const sure = await choose(`Delete “${nb.title}”?`, e.storage === "drive" ? "It is removed from this device and moved to the bin in Google Drive." : "It is removed from this device. This cannot be undone.", [{ label: "Keep", value: false }, { label: "Delete", value: true, primary: true }]);
      if (!sure) return;
      save.flush = () => {}; // nothing left to save
      if (e.storage === "drive" && e.file_id) await drive.trash(e.file_id).catch(() => {});
      await kv.delete("notebook:" + nb.id);
      index = index.filter((x) => x.id !== nb.id);
      await saveIndex();
      location.reload();
    }
  } catch (err) { toast(err.message, "error"); }
};
function renderRailAfterTitle() { entry().title = nb.title; renderRail(); }

async function openFromDrive() {
  const files = await drive.listNotebooks();
  const fresh = files.filter((f) => !index.some((e) => e.file_id === f.id));
  if (!fresh.length) return toast(files.length ? "Every notebook in your Drive is already here." : "No Quibble notebooks in your Drive yet.");
  const picked = await choose("Open from Google Drive", h("p.muted", {}, "Notebooks saved from your other devices:"), [...fresh.map((f) => ({ label: f.name.replace(".quibble.json", ""), value: f })), { label: "Cancel", value: null }]);
  if (!picked) return;
  const data = await core("notebook.normalize", { notebook: JSON.parse(await drive.load(picked.id)), now: Date.now() });
  index = index.filter((e) => e.id !== data.id);
  index.push({ id: data.id, title: data.title, storage: "drive", file_id: picked.id, updated: data.updated });
  await kv.set("notebook:" + data.id, data);
  await saveIndex();
  await open(data.id);
}

function importFile() {
  const input = h("input", { type: "file", accept: ".json,application/json" });
  input.onchange = async () => {
    try {
      const data = await core("notebook.normalize", { notebook: JSON.parse(await input.files[0].text()), now: Date.now() });
      if (index.some((e) => e.id === data.id)) data.id = data.id + "c" + Date.now().toString(36);
      index.push({ id: data.id, title: data.title, storage: "local", file_id: null, updated: Date.now() });
      await kv.set("notebook:" + data.id, data);
      await saveIndex();
      await open(data.id);
    } catch { toast("That file is not a Quibble notebook.", "error"); }
  };
  input.click();
}

$("#nb-search").addEventListener("input", debounce(async (e) => {
  const q = e.target.value.trim();
  $("#nb-hits").hidden = !q;
  $("#nb-tree").hidden = !!q;
  if (!q) return;
  capturePage();
  const hits = await core("notebook.search", { notebook: nb, query: q });
  $("#nb-hits").replaceChildren(...(hits.length ? hits.map((hit) => h("button", { onclick: () => { sec = nb.sections.find((s) => s.id === hit.section_id); showPage(sec.pages.find((p) => p.id === hit.page_id)); e.target.value = ""; $("#nb-hits").hidden = true; $("#nb-tree").hidden = false; renderRail(); closeRailOnNarrow(); } }, h("strong", {}, `${hit.section} › ${hit.page}`), h("div.small.muted", {}, hit.snippet))) : [h("p.muted", {}, "Nothing found.")]));
}, 250));

$("#rail-toggle").onclick = () => (matchMedia("(max-width: 760px)").matches ? app.classList.toggle("rail-open") : app.classList.toggle("rail-hidden"));
$("#open-tab").hidden = !inPanel;
$("#open-tab").onclick = () => openNotebook();
if (inPanel) $("#home").href = "index.html?panel=1";

// ═══════════════════════════════════════════════════════ page: load & store ══
const ALLOWED = new Set(["P", "DIV", "BR", "B", "STRONG", "I", "EM", "U", "S", "STRIKE", "H1", "H2", "H3", "UL", "OL", "LI", "SPAN", "MARK", "BLOCKQUOTE", "SUB", "SUP", "A", "FONT"]);
const DROP = new Set(["SCRIPT", "STYLE", "IFRAME", "OBJECT", "EMBED", "LINK", "META", "SVG", "MATH", "FORM", "INPUT", "BUTTON", "TEXTAREA", "SELECT", "VIDEO", "AUDIO", "IMG", "CANVAS", "TEMPLATE"]);
const STYLE_OK = ["text-align", "color", "background-color", "font-weight", "font-style", "text-decoration-line"];

/** Allow-list sanitiser for page HTML (stored files and pasted content are both untrusted). */
function sanitize(html) {
  const doc = new DOMParser().parseFromString(`<body>${html}</body>`, "text/html");
  const clean = (node) => {
    for (const child of [...node.childNodes]) {
      if (child.nodeType === Node.COMMENT_NODE) { child.remove(); continue; }
      if (child.nodeType !== Node.ELEMENT_NODE) continue;
      const tex = child.getAttribute("data-tex");
      if (child.classList.contains("q-math") && tex != null) { // maths is re-rendered from its LaTeX, never trusted as markup
        const span = doc.createElement("span");
        span.className = "q-math";
        span.setAttribute("data-tex", tex);
        child.replaceWith(span);
        continue;
      }
      if (DROP.has(child.tagName.toUpperCase())) { child.remove(); continue; }
      clean(child);
      if (!ALLOWED.has(child.tagName)) { child.replaceWith(...child.childNodes); continue; }
      const keep = {};
      const style = STYLE_OK.map((p) => [p, child.style.getPropertyValue(p)]).filter(([, v]) => v && !/url|expression/i.test(v));
      if (child.tagName === "A" && /^(https?:|mailto:)/i.test(child.getAttribute("href") || "")) Object.assign(keep, { href: child.getAttribute("href"), target: "_blank", rel: "noopener noreferrer" });
      if (child.tagName === "FONT" && /^#?[\w]+$/.test(child.getAttribute("color") || "")) keep.color = child.getAttribute("color");
      for (const a of [...child.attributes]) child.removeAttribute(a.name);
      for (const [k, v] of Object.entries(keep)) child.setAttribute(k, v);
      for (const [p, v] of style) child.style.setProperty(p, v);
    }
  };
  clean(doc.body);
  return doc.body.innerHTML;
}

function renderMath(root = editor) {
  for (const el of root.querySelectorAll(".q-math")) {
    el.contentEditable = "false";
    el.title = "Double-click to edit";
    try { el.innerHTML = globalThis.temml.renderToString(el.dataset.tex || "", { throwOnError: false }); }
    catch { el.textContent = el.dataset.tex; }
    // tall formulas take a whole number of lines so the text below stays on the rules
    el.style.height = "";
    const gap = page.paper.line_gap;
    if (el.offsetHeight > gap) el.style.height = Math.ceil(el.offsetHeight / gap) * gap + "px";
  }
}

function serializeEditor() {
  const clone = editor.cloneNode(true);
  clone.querySelectorAll(".q-math").forEach((m) => { m.replaceChildren(); m.removeAttribute("style"); m.removeAttribute("title"); m.removeAttribute("contenteditable"); });
  return clone.innerHTML;
}

/** Copy what is on screen back into the model. */
function capturePage() {
  if (!page) return;
  page.html = serializeEditor();
  page.title = $("#page-title").value.trim() || "Untitled";
  page.updated = Date.now();
}

function showPage(p, capture = true) {
  if (capture) capturePage();
  page = p;
  selectItem(null);
  $("#page-title").value = p.title;
  editor.innerHTML = sanitize(p.html || "") || "<p><br></p>";
  undoStack.length = redoStack.length = 0;
  applyPaper().then(() => { renderMath(); renderItems(); layout(); checker?.setAiIssues([]); });
  stage.scrollTop = 0;
}

// ═════════════════════════════════════════════════════════════════════ paper ══
async function applyPaper() {
  const paper = page.paper;
  const m = await core("notebook.paper_metrics", { paper, page_height: H });
  sheet.dataset.kind = paper.kind;
  sheet.dataset.color = paper.color;
  sheet.style.setProperty("--gap", m.line_height + "px");
  sheet.style.setProperty("--fs", m.font_size + "px");
  sheet.style.setProperty("--rule", m.rule_offset + "px");
  sheet.style.setProperty("--pad", m.top_padding + "px");
  $("#paper-kind").value = paper.kind;
  $("#paper-gap").value = paper.line_gap;
  $("#paper-gap-out").textContent = paper.line_gap;
  $("#paper-color").value = paper.kind === "legal" ? "butter" : paper.color;
  $("#paper-color").disabled = paper.kind === "legal";
}
async function paperChanged(patch) {
  Object.assign(page.paper, patch);
  nb.paper = { ...page.paper }; // new pages and chapters follow the latest choice
  await applyPaper();
  renderMath();
  layout();
  dirty();
}
$("#paper-kind").onchange = (e) => paperChanged({ kind: e.target.value });
$("#paper-color").onchange = (e) => paperChanged({ color: e.target.value });
$("#paper-gap").oninput = (e) => paperChanged({ line_gap: Number(e.target.value) });

/** Size the ink canvas and item layer to the sheet, and work out the logical→screen scale. */
function layout() {
  scale = sheet.clientWidth / W;
  sheet.style.setProperty("--k", scale);
  const lowest = Math.max(H, ...page.items.map((i) => i.y + i.h + 40), ...page.strokes.map((s) => Math.max(...s.points.map((pt) => pt[1])) + 40));
  sheet.style.minHeight = lowest * scale + "px";
  const hgt = sheet.clientHeight;
  itemsEl.style.height = hgt / scale + "px";
  const dpr = devicePixelRatio || 1;
  canvas.style.height = hgt + "px";
  canvas.width = Math.round(sheet.clientWidth * dpr);
  canvas.height = Math.round(hgt * dpr);
  redraw();
}
new ResizeObserver(() => page && layout()).observe(sheet);

// ═══════════════════════════════════════════════════════════════════ typing ══
document.addEventListener("selectionchange", () => {
  const sel = getSelection();
  if (sel.rangeCount && editor.contains(sel.anchorNode)) savedRange = sel.getRangeAt(0).cloneRange();
});
function restoreCaret() {
  editor.focus();
  const sel = getSelection();
  sel.removeAllRanges();
  if (savedRange && editor.contains(savedRange.startContainer)) sel.addRange(savedRange);
  else { sel.selectAllChildren(editor); sel.collapseToEnd(); }
}
function insertHTML(html) { restoreCaret(); document.execCommand("insertHTML", false, html); dirty(); }
function insertText(text) { restoreCaret(); document.execCommand("insertText", false, text); dirty(); }
const esc = (s) => s.replace(/[&<>"]/g, (c) => ({ "&": "&amp;", "<": "&lt;", ">": "&gt;", '"': "&quot;" }[c]));
const textToHtml = (text) => text.split(/\n{2,}/).map((p) => `<p>${esc(p).replace(/\n/g, "<br>")}</p>`).join("");

editor.addEventListener("input", dirty);
$("#page-title").addEventListener("input", () => { page.title = $("#page-title").value; dirty(); $("#page-list li.on button.entry").textContent = page.title || "Untitled"; });
editor.addEventListener("paste", (e) => {
  const cd = e.clipboardData;
  const img = [...cd.files].find((f) => f.type.startsWith("image/"));
  e.preventDefault();
  if (img) return addImage(img);
  const html = cd.getData("text/html");
  if (html) document.execCommand("insertHTML", false, sanitize(html));
  else document.execCommand("insertText", false, cd.getData("text/plain"));
});
editor.addEventListener("drop", (e) => {
  const img = [...(e.dataTransfer?.files || [])].find((f) => f.type.startsWith("image/"));
  if (img) { e.preventDefault(); addImage(img, pointer(e)); }
});
editor.addEventListener("dblclick", (e) => { const m = e.target.closest?.(".q-math"); if (m) mathDialog(m); });

document.execCommand("styleWithCSS", false, true);
$$("#g-text [data-cmd]").forEach((b) => b.addEventListener("click", () => { restoreCaret(); document.execCommand(b.dataset.cmd); dirty(); }));
$("#f-block").onchange = (e) => { restoreCaret(); document.execCommand("formatBlock", false, e.target.value); e.target.value = "p"; dirty(); };
$("#f-color").oninput = (e) => { restoreCaret(); document.execCommand("foreColor", false, e.target.value); dirty(); };
$("#f-mark").onclick = () => {
  restoreCaret();
  const sel = getSelection();
  const marked = sel.anchorNode?.parentElement?.closest("[style*='background-color'], mark");
  document.execCommand("hiliteColor", false, marked ? "transparent" : "#f6e27a");
  dirty();
};

// ═══════════════════════════════════════════════════════════════════ modes ══
function setMode(m) {
  mode = m;
  app.dataset.mode = m;
  $$(".mode").forEach((b) => b.classList.toggle("on", b.dataset.mode === m));
  $("#g-draw").hidden = m !== "draw";
  $("#g-text").hidden = m !== "type";
  editor.contentEditable = m === "type" ? "true" : "false";
  if (m !== "move") selectItem(null);
}
$$(".mode").forEach((b) => (b.onclick = () => setMode(b.dataset.mode)));

// ═════════════════════════════════════════════════════════════════════ ink ══
const INK_COLORS = ["#2b3442", "#2f5fb3", "#c9523a", "#3f8a55", "#d6a11e", "#8a4fb0"];
const ink = { tool: "pen", color: INK_COLORS[0], width: 3, fingerDraws: true, current: null };
const undoStack = [], redoStack = [];

$("#swatches").append(...INK_COLORS.map((c, i) => h("button" + (i === 0 ? ".on" : ""), { style: { background: c }, title: c, "aria-label": `Ink colour ${i + 1}`, onclick: () => { pickColor(c); if (ink.tool === "eraser") pickTool("pen"); } })));
function pickColor(c) { ink.color = c; $$("#swatches button").forEach((b) => b.classList.toggle("on", b.title === c)); }
function pickTool(t) {
  // a highlighter in ink-black is useless, and a pen in highlighter-yellow is invisible: swap sensibly
  if (t === "highlighter" && ink.color === INK_COLORS[0]) pickColor(INK_COLORS[4]);
  if (t !== "highlighter" && t !== "eraser" && ink.tool === "highlighter" && ink.color === INK_COLORS[4]) pickColor(INK_COLORS[0]);
  ink.tool = t;
  $$(".tool").forEach((b) => b.classList.toggle("on", b.dataset.tool === t));
}
$$(".tool").forEach((b) => (b.onclick = () => pickTool(b.dataset.tool)));
$("#ink-width").oninput = (e) => (ink.width = Number(e.target.value));
$("#finger").onchange = (e) => (ink.fingerDraws = e.target.checked);

function pointer(e) {
  const r = sheet.getBoundingClientRect();
  return [(e.clientX - r.left) / scale, (e.clientY - r.top) / scale];
}

function drawStroke(s) {
  const pts = s.points;
  if (!pts.length) return;
  ctx.save();
  ctx.lineCap = ctx.lineJoin = "round";
  ctx.strokeStyle = ctx.fillStyle = s.color;
  if (s.tool === "highlighter") {
    ctx.globalAlpha = 0.33;
    if (page.paper.color !== "slate") ctx.globalCompositeOperation = "multiply";
    ctx.lineWidth = s.width * 5;
    ctx.beginPath();
    ctx.moveTo(pts[0][0], pts[0][1]);
    for (let i = 1; i < pts.length; i++) ctx.lineTo(pts[i][0], pts[i][1]);
    if (pts.length === 1) ctx.lineTo(pts[0][0] + 0.1, pts[0][1]);
    ctx.stroke();
  } else {
    if (s.tool === "pencil") ctx.globalAlpha = 0.68;
    const width = (p) => s.width * (s.tool === "pencil" ? 0.5 + p * 0.5 : 0.35 + p * 1.3);
    if (pts.length === 1) { ctx.beginPath(); ctx.arc(pts[0][0], pts[0][1], width(pts[0][2]) / 2, 0, 7); ctx.fill(); }
    // quadratic curves through midpoints: smooth lines whose width follows pressure
    for (let i = 1; i < pts.length; i++) {
      const a = pts[i - 1], b = pts[i], prev = pts[i - 2] || a;
      ctx.beginPath();
      ctx.lineWidth = width((a[2] + b[2]) / 2);
      ctx.moveTo((prev[0] + a[0]) / 2, (prev[1] + a[1]) / 2);
      ctx.quadraticCurveTo(a[0], a[1], (a[0] + b[0]) / 2, (a[1] + b[1]) / 2);
      ctx.stroke();
    }
  }
  ctx.restore();
}
function redraw() {
  const dpr = devicePixelRatio || 1;
  ctx.setTransform(1, 0, 0, 1, 0, 0);
  ctx.clearRect(0, 0, canvas.width, canvas.height);
  ctx.setTransform(scale * dpr, 0, 0, scale * dpr, 0, 0);
  page.strokes.forEach(drawStroke);
  if (ink.current) drawStroke(ink.current);
}
function snapshot() { undoStack.push(JSON.stringify(page.strokes)); if (undoStack.length > 40) undoStack.shift(); redoStack.length = 0; }
$("#ink-undo").onclick = () => { if (!undoStack.length) return; redoStack.push(JSON.stringify(page.strokes)); page.strokes = JSON.parse(undoStack.pop()); redraw(); dirty(); };
$("#ink-redo").onclick = () => { if (!redoStack.length) return; undoStack.push(JSON.stringify(page.strokes)); page.strokes = JSON.parse(redoStack.pop()); redraw(); dirty(); };

function erase(x, y) {
  const r = 12 / scale;
  const before = page.strokes.length;
  page.strokes = page.strokes.filter((s) => !s.points.some((p) => Math.hypot(p[0] - x, p[1] - y) < r + s.width));
  if (page.strokes.length !== before) redraw();
}

let panFrom = null;
canvas.addEventListener("pointerdown", (e) => {
  if (mode !== "draw" || (e.pointerType === "mouse" && e.button !== 0)) return;
  if (e.pointerType === "pen" && ink.fingerDraws && !ink.penSeen) {
    // first stylus contact: switch to palm rejection so a resting hand does not draw
    ink.penSeen = true; ink.fingerDraws = false; $("#finger").checked = false;
    toast("Stylus detected — fingers now scroll. Tick “Finger draws” to change that.");
  }
  if (e.pointerType === "touch" && !ink.fingerDraws) { panFrom = { y: e.clientY, x: e.clientX, top: stage.scrollTop, left: stage.scrollLeft }; return; }
  e.preventDefault();
  canvas.setPointerCapture(e.pointerId);
  snapshot();
  const [x, y] = pointer(e);
  if (ink.tool === "eraser") { ink.erasing = true; erase(x, y); return; }
  ink.current = { tool: ink.tool, color: ink.color, width: ink.width, points: [[x, y, e.pointerType === "pen" ? e.pressure || 0.5 : 0.5]] };
  redraw();
});
canvas.addEventListener("pointermove", (e) => {
  if (panFrom && e.pointerType === "touch") { stage.scrollTop = panFrom.top - (e.clientY - panFrom.y); stage.scrollLeft = panFrom.left - (e.clientX - panFrom.x); return; }
  if (ink.erasing) return erase(...pointer(e));
  if (!ink.current) return;
  for (const ev of e.getCoalescedEvents?.() ?? [e]) {
    const [x, y] = pointer(ev);
    const last = ink.current.points.at(-1);
    if (Math.hypot(x - last[0], y - last[1]) < 0.7) continue;
    ink.current.points.push([Math.round(x * 10) / 10, Math.round(y * 10) / 10, e.pointerType === "pen" ? Math.round((ev.pressure || 0.5) * 100) / 100 : 0.5]);
  }
  redraw();
});
const endStroke = () => {
  panFrom = null;
  if (ink.erasing) { ink.erasing = false; dirty(); return; }
  if (!ink.current) return;
  page.strokes.push(ink.current);
  ink.current = null;
  layout();
  dirty();
};
canvas.addEventListener("pointerup", endStroke);
canvas.addEventListener("pointercancel", endStroke);

// ═════════════════════════════════════ sticky notes, stickers and images ══
const STICKY_COLORS = ["#fbe58a", "#cfe8b4", "#fbd0b0", "#c5e2f2", "#f4c6dd"];
const STICKERS = ["⭐", "✅", "❗", "❓", "💡", "📌", "🔖", "❤️", "👍", "🔥", "🎯", "✏️", "📚", "🧠", "⏰", "📎", "🚀", "🌱", "☕", "🎉", "👀", "⚠️", "🏆", "🙂"];
const newId = () => "i" + Date.now().toString(36) + Math.random().toString(36).slice(2, 6);
function viewCentre(w, hgt) {
  const r = sheet.getBoundingClientRect(), s = stage.getBoundingClientRect();
  const x = (s.left + s.width / 2 - r.left) / scale - w / 2;
  const y = (s.top + s.height / 2 - r.top) / scale - hgt / 2;
  return [Math.max(8, Math.min(W - w - 8, x)), Math.max(8, y)];
}

function selectItem(el) {
  selectedItem?.classList.remove("selected");
  selectedItem = el;
  el?.classList.add("selected");
}

function renderItems() {
  itemsEl.replaceChildren(...page.items.map(itemElement));
}

function itemElement(it) {
  const el = h(`div.item.${it.kind}`, { style: { left: it.x + "px", top: it.y + "px", width: it.w + "px", height: it.h + "px", transform: `rotate(${it.rotation || 0}deg)` } });
  const place = () => Object.assign(el.style, { left: it.x + "px", top: it.y + "px", width: it.w + "px", height: it.h + "px" });
  let inner;
  if (it.kind === "sticky") {
    el.style.background = it.color || STICKY_COLORS[0];
    inner = h("div.body", { contentEditable: "plaintext-only", spellcheck: true });
    inner.textContent = it.text;
    inner.addEventListener("input", () => { it.text = inner.textContent; dirty(); });
  } else if (it.kind === "sticker") {
    inner = it.src ? h("img", { src: it.src, alt: "sticker" }) : h("span", {}, it.text);
    el.style.fontSize = it.h * 0.82 + "px";
  } else {
    inner = h("img", { src: it.src, alt: it.text || "image" });
  }
  const grip = h("div.grip", {}, h("span", {}, "⠿ drag"),
    h("span", {},
      it.kind === "sticky" ? h("button", { title: "Change colour", "aria-label": "Change colour", onclick: () => { it.color = STICKY_COLORS[(STICKY_COLORS.indexOf(it.color) + 1) % STICKY_COLORS.length]; el.style.background = it.color; dirty(); } }, "🎨") : null,
      h("button", { title: "Bring to front", "aria-label": "Bring to front", onclick: () => { page.items.splice(page.items.indexOf(it), 1); page.items.push(it); renderItems(); dirty(); } }, "⬆"),
      h("button", { title: "Delete", "aria-label": "Delete", onclick: () => { page.items.splice(page.items.indexOf(it), 1); el.remove(); selectedItem = null; dirty(); } }, "✕")));
  const size = h("div.size", { title: "Resize" });
  el.append(grip, inner, size);

  const drag = (handle, kind) => handle.addEventListener("pointerdown", (e) => {
    if (e.target.closest("button")) return;
    if (kind === "move" && handle === el && mode !== "move" && it.kind === "sticky" && e.target.closest(".body")) return; // typing in the note
    if (kind === "move" && handle === el && mode !== "move" && el !== selectedItem) { selectItem(el); return; }
    e.preventDefault(); e.stopPropagation();
    selectItem(el);
    handle.setPointerCapture(e.pointerId);
    const start = { px: e.clientX, py: e.clientY, x: it.x, y: it.y, w: it.w, h: it.h };
    const move = (ev) => {
      const dx = (ev.clientX - start.px) / scale, dy = (ev.clientY - start.py) / scale;
      if (kind === "move") { it.x = Math.round(Math.max(-it.w / 2, Math.min(W - it.w / 2, start.x + dx))); it.y = Math.round(Math.max(0, start.y + dy)); }
      else if (it.kind === "sticky") { it.w = Math.max(90, start.w + dx); it.h = Math.max(70, start.h + dy); }
      else { const f = Math.max(0.15, (start.w + dx) / start.w); it.w = Math.round(start.w * f); it.h = Math.round(start.h * f); if (it.kind === "sticker") el.style.fontSize = it.h * 0.82 + "px"; }
      place();
    };
    const up = () => { handle.removeEventListener("pointermove", move); handle.removeEventListener("pointerup", up); handle.removeEventListener("pointercancel", up); layout(); dirty(); };
    handle.addEventListener("pointermove", move);
    handle.addEventListener("pointerup", up);
    handle.addEventListener("pointercancel", up);
  });
  drag(grip, "move");
  drag(el, "move");
  drag(size, "size");
  return el;
}
document.addEventListener("pointerdown", (e) => { if (selectedItem && !e.target.closest(".item")) selectItem(null); });
document.addEventListener("keydown", (e) => {
  if ((e.key === "Delete" || e.key === "Backspace") && selectedItem && !e.target.closest("[contenteditable], input, textarea")) selectedItem.querySelector(".grip button:last-child").click();
});

function addItem(it) {
  if (it.x == null) {
    const n = page.items.length % 6; // cascade so new things never land exactly on top of each other
    const [cx, cy] = viewCentre(it.w, it.h);
    [it.x, it.y] = [Math.round(cx + n * 30), Math.round(cy + n * 30)];
  }
  page.items.push({ id: newId(), rotation: 0, color: "", text: "", src: "", ...it });
  renderItems();
  selectItem(itemsEl.lastElementChild);
  layout();
  dirty();
}
$("#in-sticky").onclick = () => { addItem({ kind: "sticky", w: 200, h: 170, color: STICKY_COLORS[page.items.length % STICKY_COLORS.length], rotation: [-2, 1.5, -1, 2][page.items.length % 4] }); itemsEl.lastElementChild.querySelector(".body").focus(); };
$("#in-sticker").onclick = async () => {
  const grid = h("div.grid-pick", {}, h("button", { title: "Quibble", onclick: () => pick({ src: "assets/quibble.svg" }) }, h("img", { src: "assets/quibble.svg", width: 30, height: 30, alt: "Quibble" })), STICKERS.map((s) => h("button", { onclick: () => pick({ text: s }) }, s)));
  const dlg = h("dialog.dialog", {}, h("h3", {}, "Stickers"), grid, h("div.row.end", {}, h("button", { onclick: () => dlg.close() }, "Close")));
  const pick = (what) => { addItem({ kind: "sticker", w: 72, h: 72, rotation: Math.round(Math.random() * 16 - 8), ...what }); dlg.close(); };
  dlg.addEventListener("close", () => dlg.remove());
  document.body.append(dlg);
  dlg.showModal();
};
$("#in-image").onclick = () => $("#image-file").click();
$("#image-file").onchange = (e) => { if (e.target.files[0]) addImage(e.target.files[0]); e.target.value = ""; };

/** Downscale big photos before embedding so notebooks stay small enough to sync. */
async function addImage(file, at) {
  try {
    const bmp = await createImageBitmap(file);
    const f = Math.min(1, 1400 / Math.max(bmp.width, bmp.height));
    const c = h("canvas", { width: Math.round(bmp.width * f), height: Math.round(bmp.height * f) });
    c.getContext("2d").drawImage(bmp, 0, 0, c.width, c.height);
    const keepPng = file.type === "image/png" && file.size < 400_000;
    const src = c.toDataURL(keepPng ? "image/png" : "image/jpeg", 0.85);
    const w = Math.min(420, c.width);
    addItem({ kind: "image", src, text: file.name, w, h: Math.round((w * c.height) / c.width), ...(at ? { x: at[0] - w / 2, y: at[1] } : {}) });
  } catch { toast("That image could not be read.", "error"); }
}

// ═════════════════════════════════════════════════════════ maths & symbols ══
function mathDialog(existing = null) {
  const tex = h("textarea", { rows: 3, value: existing?.dataset.tex || "", placeholder: "LaTeX, e.g.  \\frac{a}{b} = \\sqrt{x^2 + y^2}", "aria-label": "LaTeX" });
  const preview = h("div.math-preview");
  const render = () => { try { preview.innerHTML = globalThis.temml.renderToString(tex.value || "\\ldots", { throwOnError: true, displayMode: true }); preview.style.color = ""; } catch (e) { preview.textContent = String(e.message || e).slice(0, 140); preview.style.color = "var(--danger)"; } };
  tex.addEventListener("input", render);
  const quick = ["\\frac{a}{b}", "x^{2}", "x_{i}", "\\sqrt{x}", "\\sum_{i=1}^{n}", "\\int_{a}^{b}", "\\alpha", "\\pi", "\\leq", "\\neq", "\\infty", "\\vec{v}"];
  const dlg = h("dialog.dialog.wide", {}, h("h3", {}, existing ? "Edit maths" : "Insert maths"), tex,
    h("div.row", { style: { marginTop: ".5rem" } }, quick.map((q) => h("button.small", { onclick: () => { tex.setRangeText(q, tex.selectionStart, tex.selectionEnd, "end"); tex.focus(); render(); } }, h("code", {}, q)))),
    preview,
    h("div.row.end", {}, h("button", { onclick: () => dlg.close() }, "Cancel"), h("button.primary", { onclick: () => {
      const value = tex.value.trim();
      dlg.close(); // first: while a modal dialog is open the page behind it cannot take focus or edits
      if (!value) return;
      if (existing) { existing.dataset.tex = value; renderMath(); dirty(); }
      else { insertHTML(`<span class="q-math" data-tex="${esc(value)}">∑</span>&nbsp;`); renderMath(); } // (an empty span would be dropped by the browser)
    } }, existing ? "Update" : "Insert")));
  dlg.addEventListener("close", () => dlg.remove());
  document.body.append(dlg);
  dlg.showModal();
  render();
  tex.focus();
}
$("#in-math").onclick = () => mathDialog();

const SYMBOLS = "→ ← ↑ ↓ ↔ ⇒ ✓ ✗ • ° ± × ÷ ≠ ≤ ≥ ≈ ∞ π α β γ δ θ λ μ σ Σ Δ Ω √ ∫ ∂ ∈ ∩ ∪ ∅ € £ ¥ ¢ © ® ™ § ¶ † … — – “ ” ‘ ’ « » ½ ¼ ¾ ★ ☆ ♥ ☐ ☑ ♪".split(" ");
$("#in-symbol").onclick = () => {
  const dlg = h("dialog.dialog", {}, h("h3", {}, "Symbols"), h("div.grid-pick.symbols", {}, SYMBOLS.map((s) => h("button", { onclick: () => { dlg.close(); insertText(s); } }, s))), h("div.row.end", {}, h("button", { onclick: () => dlg.close() }, "Close")));
  dlg.addEventListener("close", () => dlg.remove());
  document.body.append(dlg);
  dlg.showModal();
};

// ═══════════════════════════════════════════════ checking & the assistant ══
let checkOn = settings.live_check !== false;
const scoreNote = debounce(async (text) => {
  if (!text.trim()) return ($("#a-score").textContent = "");
  const a = await core("analyze", { text, options: { no_suggestions: true } });
  $("#a-score").textContent = `This page: ${a.stats.words} words · score ${a.score} · mostly ${a.dominant_tone.toLowerCase()} · ${a.readability.label.split(" — ")[0].toLowerCase()} to read`;
}, 600);
const checker = attach(editor, { delay: 600, enabled: () => checkOn, onResults: ({ text }) => scoreNote(text) });
$("#check-toggle").classList.toggle("on", checkOn);
$("#check-toggle").onclick = (e) => { checkOn = !checkOn; e.currentTarget.classList.toggle("on", checkOn); e.currentTarget.setAttribute("aria-pressed", String(checkOn)); checker.refresh(); };

const tones = await core("tones");
$("#a-tone").append(...tones.map((t) => h("option", { value: t.id }, `${t.emoji} ${t.label}`)));
$("#assist-toggle").onclick = () => { $("#assistant").hidden = !$("#assistant").hidden; requestAnimationFrame(layout); };
function showResult(text) { $("#a-out").hidden = false; $("#a-text").textContent = text; }
$("#a-draft").onclick = busy($("#a-draft"), "Writing…", async () => {
  const prompt = $("#a-prompt").value.trim() || page.title;
  showResult((await ai("compose", { prompt, tone: "improve", length: "medium", sources: [] })).text);
});
$("#a-outline").onclick = busy($("#a-outline"), "…", async () => showResult((await ai("outline", { prompt: $("#a-prompt").value.trim() || page.title })).text));
$("#a-ideas").onclick = busy($("#a-ideas"), "Thinking…", async () => {
  const out = await ai("ideas", { topic: $("#a-prompt").value.trim() || page.title || nb.title, count: 5 });
  $("#a-out").hidden = false;
  $("#a-text").replaceChildren(...out.ideas.map((i) => h("button", { onclick: () => { $("#a-prompt").value = i.prompt; toast("Prompt filled in — press Draft"); } }, h("strong", {}, i.title), h("div.small", {}, i.prompt))));
});
$("#a-rewrite").onclick = busy($("#a-rewrite"), "…", async () => {
  const range = savedRange && !savedRange.collapsed ? savedRange.cloneRange() : null;
  if (!range) return toast("Select some text on the page first.", "error");
  const out = await ai("rewrite", { text: range.toString(), tone: $("#a-tone").value });
  savedRange = range;
  insertText(out.text);
  toast("Rewritten — Ctrl+Z brings the original back");
});
$("#a-deep").onclick = busy($("#a-deep"), "Reading closely…", async () => {
  const out = await ai("proofread", { text: extract(editor).text });
  await checker.setAiIssues(out.issues);
  toast(out.issues.length ? `Found ${out.issues.length} more — look for the underlines` : "Nothing else found");
});
$("#a-insert").onclick = () => insertHTML(textToHtml($("#a-text").textContent));
$("#a-copy").onclick = () => copyText($("#a-text").textContent);

// ═════════════════════════════════════════════════════════════════ start ══
if (!index.length) {
  const first = await core("notebook.new", { title: "My notebook", now: Date.now() });
  first.sections[0].pages[0].title = "Welcome";
  first.sections[0].pages[0].html = "<h1>Hello, I'm Quibble.</h1><p>This is your notebook. Type anywhere — the words sit on the lines.</p><p>Try the <b>Line gap</b> slider above and watch the text follow it. Switch to 🖊️ to draw, or add a 🗒️ sticky note.</p><p>I underline slips as you go: <i>this sentense has a mistake</i>. Click it to see the fix.</p>";
  index.push({ id: first.id, title: first.title, storage: "local", file_id: null, updated: first.updated });
  await kv.set("notebook:" + first.id, first);
  await saveIndex();
}
const last = await kv.get("notebook-last");
await open(params.get("id") || last?.id || index[0].id);
setMode("type");

// Text sent here from the Write tab, the side panel or the browser's right-click menu.
async function takeInbox() {
  const inbox = await kv.get("notebook-inbox");
  if (!inbox || Date.now() - inbox.at > 120000) return;
  await kv.delete("notebook-inbox");
  capturePage();
  const out = await core("notebook.add_page", { notebook: nb, section_id: sec.id, title: inbox.title || "From Quibble", now: Date.now() });
  out.notebook.sections.find((s) => s.id === sec.id).pages.at(-1).html = textToHtml(inbox.text);
  adopt(out.notebook, sec.id, out.id);
  toast("Added as a new page");
}
await takeInbox();
kv.onChange((key, value) => key === "notebook-inbox" && value && takeInbox());
