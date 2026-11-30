// overlay.js — the desktop pop-up for text selected in any application.
// Opened by Ctrl/⌘+Shift+Q (see apps/quibble-app/src-tauri/src/overlay.rs).
import { core } from "./platform.js";
import { getSettings, applyTheme, checkOptions, ai, h, $, toast, copyText } from "./common.js";

const tauri = globalThis.__TAURI__;
const invoke = (cmd, args) => tauri.core.invoke(cmd, args);
let original = "";
let showingOriginal = false;
let suggestion = "";
// Wayland: the other candidate (copied vs highlighted text) when Quibble had to guess.
let alt = null;

function showAlt() {
  $("#alt").style.display = alt ? "" : "none";
  if (alt) $("#alt").textContent = alt.kind === "clipboard" ? "Use copied text instead" : "Use highlighted text instead";
}
async function fetchAlt() {
  alt = tauri ? await invoke("overlay_alt").catch(() => null) : null;
  showAlt();
}

const settings = await getSettings();
applyTheme(settings);
const tones = await core("tones");
$("#tones").append(...tones.map((t) => {
  const b = h("button", {}, `${t.emoji} ${t.label}`);
  b.onclick = async () => {
    b.disabled = true;
    $("#sub").textContent = `Rewriting (${t.label.toLowerCase()})…`;
    try {
      suggestion = (await ai("rewrite", { text: original, tone: t.id })).text;
      show(suggestion);
      $("#sub").textContent = `${t.label} rewrite — edit it here if you like`;
    } catch (e) { $("#sub").textContent = e.message; }
    b.disabled = false;
  };
  return b;
}));

function show(text) { $("#text").textContent = text; showingOriginal = false; $("#original").textContent = "Show original"; }

async function load(text) {
  original = text || "";
  if (!original.trim()) {
    $("#title").textContent = "Nothing selected";
    $("#sub").textContent = "Select some text in any app, then press the shortcut again. If the app does not share its selection, copy the text first (Ctrl+C).";
    show("");
    return;
  }
  const s = await getSettings();
  const a = await core("analyze", { text: original, options: checkOptions(s) });
  suggestion = await core("apply_all", { text: original, issues: a.issues });
  const fixable = a.issues.filter((i) => i.replacements.length).length;
  $("#title").textContent = a.issues.length ? `${a.issues.length} suggestion${a.issues.length > 1 ? "s" : ""} · score ${a.score}` : `Looks good · score ${a.score}`;
  $("#sub").textContent = fixable ? `${fixable} fixed below — press Replace to use it` : `${a.stats.words} words · mostly ${a.dominant_tone.toLowerCase()}`;
  show(suggestion);
}

$("#replace").onclick = async () => {
  const pasted = await invoke("overlay_replace", { text: $("#text").textContent });
  if (pasted === false) {
    // Wayland: Quibble cannot type into other apps, so the text is on the clipboard instead.
    $("#title").textContent = "Copied";
    $("#sub").textContent = "Press Ctrl+V in your app to paste it over the selection.";
    setTimeout(() => invoke("overlay_close"), 2200);
  }
};
$("#copy").onclick = async () => {
  const text = $("#text").textContent;
  await copyText(text);
  if (tauri) invoke("overlay_copied", { text });
};
$("#alt").onclick = async () => {
  const next = alt;
  alt = { kind: next.kind === "clipboard" ? "selection" : "clipboard", text: original };
  showAlt();
  await load(next.text);
};
$("#close").onclick = () => invoke("overlay_close");
$("#original").onclick = () => {
  if (showingOriginal) return show(suggestion);
  suggestion = $("#text").textContent;
  $("#text").textContent = original;
  showingOriginal = true;
  $("#original").textContent = "Show suggestion";
};
addEventListener("keydown", (e) => {
  if (e.key === "Escape") invoke("overlay_close");
  if (e.key === "Enter" && (e.ctrlKey || e.metaKey)) $("#replace").click();
});

if (tauri) {
  tauri.event.listen("overlay-text", (e) => { fetchAlt(); load(e.payload); });
  fetchAlt();
  load(await invoke("overlay_text"));
} else {
  // opened in a plain browser for development
  load(new URLSearchParams(location.search).get("text") || "i think this are a example of teh overlay , in order to test it.");
  toast("Preview mode: Replace only works in the desktop app");
}
