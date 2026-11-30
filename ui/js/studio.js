// studio.js — the Write / Check / Ideas / Habits / Settings / Help surface.
// It is the desktop and mobile app's main window and the browser extension's side panel.
import { core, kv, host, isMobile, machine, saveFile, readFileBase64, fetchPage, openNotebook, onPageSelection, googleRedirectHint, today } from "./platform.js";
import { getSettings, saveSettings, applyTheme, checkOptions, ai, listModels, recordHabits, h, $, $$, toast, busy, copyText, debounce, slug } from "./common.js";
import { attach } from "./livecheck.js";
import * as drive from "./drive.js";

const settings = await getSettings();
applyTheme(settings);
const tones = await core("tones");
const inPanel = host === "extension" && new URLSearchParams(location.search).has("panel");

// ───────────────────────────────────────────────────────────── tabs ─────────
const TABS = ["write", "check", "ideas", "habits", "settings", "help"];
function showTab(name) {
  if (!TABS.includes(name)) name = "write";
  $$(".tabs button").forEach((b) => b.setAttribute("aria-selected", String(b.dataset.tab === name)));
  TABS.forEach((t) => ($("#tab-" + t).hidden = t !== name));
  history.replaceState(null, "", location.pathname + location.search + "#" + name);
  if (name === "habits") renderHabits();
  if (name === "help") renderHelp();
}
$$(".tabs button").forEach((b) => b.addEventListener("click", () => showTab(b.dataset.tab)));
$("#open-notebook").addEventListener("click", () => (inPanel ? (location.href = "notebook.html?panel=1") : openNotebook()));

// first-run nudge
$("#welcome").hidden = settings.onboarded || !!settings.ai.model;
$("#welcome-setup").onclick = () => { showTab("settings"); dismissWelcome(); };
$("#welcome-help").onclick = () => { showTab("help"); dismissWelcome(); };
$("#welcome-skip").onclick = dismissWelcome;
function dismissWelcome() { $("#welcome").hidden = true; saveSettings({ onboarded: true }); }

// ───────────────────────────────────────────────────────────── write ────────
const sources = []; // {name, text}
const versions = new Map(); // label → text
let currentVersion = "Draft";

for (const t of tones) $("#w-tone").append(h("option", { value: t.id }, t.id === "improve" ? "Natural" : t.label));

function renderSources() {
  $("#w-sources").replaceChildren(...sources.map((s, i) => h("span.chip", { title: `${s.text.length.toLocaleString()} characters` }, s.name, h("button", { "aria-label": `Remove ${s.name}`, onclick: () => { sources.splice(i, 1); renderSources(); } }, "✕"))));
}

async function importFile(file) {
  const out = await core("doc.extract", { name: file.name, base64: await readFileBase64(file) });
  if (out.warning) toast(out.warning);
  return out;
}

$("#w-add-file").onclick = () => $("#w-file").click();
$("#w-file").onchange = async (e) => {
  for (const f of e.target.files) {
    try {
      const out = await importFile(f);
      if (out.text.trim()) sources.push({ name: f.name, text: out.text });
      else toast(`${f.name} has no readable text.`, "error");
    } catch (err) { toast(`${f.name}: ${err.message}`, "error"); }
  }
  e.target.value = "";
  renderSources();
};
$("#w-url").addEventListener("keydown", async (e) => {
  if (e.key !== "Enter") return;
  e.preventDefault();
  let url = e.target.value.trim();
  if (!url) return;
  if (!/^https?:\/\//i.test(url)) url = "https://" + url;
  e.target.disabled = true;
  try {
    const text = await core("html.to_text", { html: await fetchPage(url) });
    if (text.length < 80) throw new Error("That page had almost no readable text (it may need a login or JavaScript).");
    sources.push({ name: new URL(url).hostname, text });
    e.target.value = "";
    renderSources();
  } catch (err) { toast(err.message, "error"); }
  e.target.disabled = false;
});

/** Remember any edits to the version on screen, then store and show a new one. */
function addVersion(label, text) {
  if (versions.has(currentVersion)) versions.set(currentVersion, $("#w-output").value);
  versions.set(label, text);
  showVersion(label, false);
}
function showVersion(label, keepEdits = true) {
  if (keepEdits && versions.has(currentVersion)) versions.set(currentVersion, $("#w-output").value);
  currentVersion = label;
  $("#w-output").value = versions.get(label) ?? "";
  $("#w-result").hidden = false;
  $("#w-versions").replaceChildren(...[...versions.keys()].map((k) => h("button" + (k === label ? ".on" : ""), { role: "tab", "aria-selected": String(k === label), onclick: () => showVersion(k) }, k)));
}

function composeParams() {
  return { prompt: $("#w-prompt").value.trim(), tone: $("#w-tone").value, length: $("#w-length").value, kind: $("#w-kind").value, sources };
}
$("#w-draft").onclick = busy($("#w-draft"), "Writing…", async () => {
  const p = composeParams();
  if (!p.prompt && !sources.length) return toast("Tell me what to write first.", "error");
  if (!p.prompt) p.prompt = "Write a clear summary of the sources.";
  const out = await ai("compose", p);
  versions.clear();
  addVersion("Draft", out.text);
});
$("#w-outline").onclick = busy($("#w-outline"), "Outlining…", async () => {
  const prompt = $("#w-prompt").value.trim();
  if (!prompt) return toast("Tell me what to write first.", "error");
  addVersion("Outline", (await ai("outline", { prompt })).text);
});
$("#w-tones").append(...tones.filter((t) => t.id !== "improve").map((t) => {
  const b = h("button", {}, `${t.emoji} ${t.label}`);
  b.onclick = busy(b, "…", async () => {
    // re-voicing the tone already on screen starts again from the draft, not from itself
    const base = currentVersion === t.label ? versions.get("Draft") ?? $("#w-output").value : $("#w-output").value;
    addVersion(t.label, (await ai("rewrite", { text: base, tone: t.id })).text);
  });
  return b;
}));

const draftTitle = () => slug($("#w-prompt").value.split(/\s+/).slice(0, 6).join(" ")) || "draft";
$("#w-copy").onclick = () => copyText($("#w-output").value);
$("#w-save").onclick = async () => { const name = await saveFile(draftTitle() + ".md", $("#w-output").value); if (name) toast(`Saved ${String(name).split(/[\\/]/).pop()}`); };
$("#w-drive").onclick = busy($("#w-drive"), "Saving…", async () => {
  const f = await drive.save({ name: draftTitle().replace(/-/g, " "), content: $("#w-output").value, mime: "text/markdown", asGoogleDoc: true });
  toast("Saved to Google Drive → Quibble folder");
  if (f.webViewLink && !isMobile) $("#w-drive").after(h("a.small", { href: f.webViewLink, target: "_blank", rel: "noopener" }, "Open the doc"));
});
$("#w-to-notebook").onclick = () => sendToNotebook($("#w-output").value, $("#w-prompt").value);
$("#w-check").onclick = () => { setCheckText($("#w-output").value); showTab("check"); };

async function sendToNotebook(text, title = "") {
  await kv.set("notebook-inbox", { text, title: title.slice(0, 60), at: Date.now() });
  inPanel ? (location.href = "notebook.html?panel=1") : openNotebook();
}

// ───────────────────────────────────────────────────────────── check ────────
const editor = $("#c-editor");
let lastAnalysis = null;
let recorded = "";

$("#c-rewrite").append(h("option", { value: "" }, "🎭 Rewrite as…"), ...tones.map((t) => h("option", { value: t.id }, `${t.emoji} ${t.label}`)));

const analyze = debounce(async (text, issues) => {
  const s = await getSettings();
  const a = await core("analyze", { text, options: checkOptions(s) });
  a.issues = issues; // includes AI findings and respects "Ignore"
  lastAnalysis = a;
  renderScores(a);
}, 250);

const checker = attach(editor, { enabled: () => true, onResults: ({ text, issues }) => analyze(text, issues) });

function setCheckText(text) {
  editor.textContent = text;
  checker.setAiIssues([]);
}

// Count a session towards writing habits once the writer pauses on a real piece of text.
const noteHabits = debounce(() => {
  const text = checker.text();
  if (text.trim().split(/\s+/).length >= 20 && text !== recorded) { recorded = text; recordHabits(text); }
}, 8000);
editor.addEventListener("input", noteHabits);

const KIND_LABEL = { spelling: "Spelling", grammar: "Grammar", punctuation: "Punctuation", clarity: "Clarity", style: "Style" };

function renderScores(a) {
  const empty = a.stats.words === 0;
  $("#c-ring").style.setProperty("--v", empty ? 0 : a.score);
  $("#c-score").textContent = empty ? "–" : a.score;
  const n = a.issues.length;
  $("#c-verdict").replaceChildren(h("strong", {}, empty ? "Nothing to check yet" : n === 0 ? "Spotless. Well done." : n === 1 ? "One small thing" : `${n} suggestions`), empty ? "" : h("div.muted.small", {}, `Mostly ${a.dominant_tone.toLowerCase()} in tone`));
  const counts = {};
  a.issues.forEach((i) => (counts[i.kind] = (counts[i.kind] || 0) + 1));
  $("#c-counts").replaceChildren(...Object.entries(counts).map(([k, v]) => h("span", {}, h("i.dot", { style: { background: `var(--u-${k})` } }), `${v} ${KIND_LABEL[k].toLowerCase()}`)));

  $("#c-issues-card").hidden = n === 0;
  $("#c-issues").replaceChildren(...a.issues.slice(0, 40).map((i) => h("button.issue." + i.kind, { onclick: () => checker.showIssue(i) },
    i.replacements[0] !== undefined && i.replacements[0] !== "" ? [h("span.was", {}, i.text.trim() || "␣"), " → ", h("strong", {}, i.replacements[0])] : h("strong", {}, i.text.length > 60 ? i.text.slice(0, 60) + "…" : i.text),
    h("div.muted.small", {}, i.message))), n > 40 ? h("p.muted.small", {}, `…and ${n - 40} more`) : "");

  $("#c-tones").replaceChildren(...(empty ? [h("p.muted", {}, "Tone appears once there is some text.")] : a.tones.map((t) => h("div.bar", {}, h("span", {}, `${t.emoji} ${t.label}`), h("div.track", {}, h("div.fill", { style: { width: t.score + "%" } })), h("span.num", {}, t.score)))));
  $("#c-read").replaceChildren(empty ? h("p.muted", {}, "—") : h("div", {}, h("strong", {}, a.readability.label), h("dl.kv", {}, h("dt", {}, "Flesch reading ease"), h("dd", {}, a.readability.flesch), h("dt", {}, "Grade level"), h("dd", {}, a.readability.grade), h("dt", {}, "Sentence rhythm"), h("dd", {}, a.vocabulary.sentence_variety.split(" — ")[0]))));
  const aiBox = a.ai.percent == null
    ? h("p.muted", {}, a.ai.verdict + ".")
    : h("div", {}, h("div.bars", {}, h("div.bar", {}, h("span", {}, h("strong", {}, a.ai.percent + "%")), h("div.track", {}, h("div.fill", { style: { width: a.ai.percent + "%" } })), h("span.num", {}, ""))), h("div", {}, a.ai.verdict), a.ai.signals.length ? h("ul.small.muted", { style: { paddingLeft: "1.1rem", margin: ".3rem 0" } }, a.ai.signals.map((s) => h("li", {}, s))) : "");
  $("#c-ai").replaceChildren(aiBox, h("p.muted.small", {}, a.ai.disclaimer));
  const mins = (s) => (s < 60 ? `${s} sec` : `${Math.round(s / 60)} min`);
  $("#c-stats").replaceChildren(h("dl.kv", {},
    h("dt", {}, "Words"), h("dd", {}, a.stats.words.toLocaleString()),
    h("dt", {}, "Characters"), h("dd", {}, a.stats.characters.toLocaleString()),
    h("dt", {}, "Sentences"), h("dd", {}, a.stats.sentences),
    h("dt", {}, "Reading time"), h("dd", {}, mins(a.stats.reading_seconds)),
    h("dt", {}, "Speaking time"), h("dd", {}, mins(a.stats.speaking_seconds)),
    h("dt", {}, "Unique words"), h("dd", {}, a.vocabulary.unique_words)),
    a.vocabulary.most_used.length ? h("p.small.muted", {}, "Repeated most: " + a.vocabulary.most_used.map(([w, c]) => `${w} ×${c}`).join(", ")) : "");
}

$("#c-open").onclick = () => $("#c-file").click();
$("#c-file").onchange = async (e) => {
  const f = e.target.files[0];
  e.target.value = "";
  if (!f) return;
  try {
    const out = await importFile(f);
    setCheckText(out.text);
    $("#c-file-note").textContent = `${f.name} · converted from ${out.format}` + (out.warning ? ` · ${out.warning}` : "");
  } catch (err) { toast(err.message, "error"); }
};
$("#c-fix-all").onclick = async () => { const n = checker.issues().filter((i) => i.replacements.length).length; await checker.fixAll(); toast(n ? "Fixed what I could — Ctrl+Z undoes the changes one at a time" : "Nothing to fix automatically"); };
$("#c-deep").onclick = busy($("#c-deep"), "Reading closely…", async () => {
  const text = checker.text();
  if (!text.trim()) return toast("There is no text to check.", "error");
  const out = await ai("proofread", { text });
  await checker.setAiIssues(out.issues);
  toast(out.issues.length ? `The deep check found ${out.issues.length} more` : "The deep check found nothing else");
});
$("#c-rewrite").onchange = async (e) => {
  const tone = e.target.value;
  e.target.value = "";
  if (!tone) return;
  const sel = getSelection();
  const selected = sel.rangeCount && editor.contains(sel.anchorNode) && !sel.isCollapsed ? sel.toString() : "";
  const text = selected || checker.text();
  if (!text.trim()) return toast("There is no text to rewrite.", "error");
  const range = selected ? sel.getRangeAt(0).cloneRange() : null;
  e.target.disabled = true;
  try {
    const out = await ai("rewrite", { text, tone });
    editor.focus();
    const s = getSelection();
    s.removeAllRanges();
    if (range) s.addRange(range); else s.selectAllChildren(editor);
    document.execCommand("insertText", false, out.text);
    checker.refresh();
    toast("Rewritten — Ctrl+Z brings the original back");
  } catch (err) { toast(err.message, "error"); }
  e.target.disabled = false;
};
$("#c-copy").onclick = () => copyText(checker.text());
$("#c-save").onclick = () => saveFile("checked-text.md", checker.text());
$("#c-clear").onclick = () => { setCheckText(""); $("#c-file-note").textContent = ""; $("#c-selection").hidden = true; };

// Side panel: score whatever the user selects on the web page.
onPageSelection((msg) => {
  if (!msg.text?.trim()) return;
  const box = $("#c-selection");
  box.hidden = false;
  box.replaceChildren(h("strong", {}, "Selected on the page"), ` — ${msg.text.trim().split(/\s+/).length} words from ${msg.host || "this tab"}. Scores are below.`);
  setCheckText(msg.text);
  if ($("#tab-write").hidden === false && !$("#w-prompt").value) showTab("check");
});

// Text handed over from elsewhere (extension pop-up, context menu, another window).
async function takeHandoff() {
  const hand = await kv.get("handoff");
  if (!hand || Date.now() - hand.at > 60000) return;
  await kv.delete("handoff");
  if (hand.tab === "write") { $("#w-prompt").value = hand.text; showTab("write"); }
  else { setCheckText(hand.text); showTab("check"); }
}
kv.onChange((key, value) => key === "handoff" && value && takeHandoff());

// ───────────────────────────────────────────────────────────── ideas ────────
const OFFLINE_IDEAS = [
  ["The beginner's mistake", "Write about the first thing you got wrong about {t}, and what it taught you.", "Honest failure is more useful to readers than expertise."],
  ["A letter to past me", "Write a letter to yourself on the day before you started with {t}.", "Second person makes advice feel personal."],
  ["The unpopular opinion", "What does everyone believe about {t} that you think is wrong? Argue it.", "Disagreement gives a piece its spine."],
  ["One object, whole story", "Pick a single object connected to {t} and tell its story from start to finish.", "Small and concrete beats big and vague."],
  ["Explain it to a child", "Explain {t} to a curious ten-year-old in under 200 words.", "Forces you to find the real core."],
  ["A day in the life", "Describe one ordinary day shaped by {t}, hour by hour.", "Routine reveals what summaries hide."],
  ["The numbers piece", "Find three numbers about {t} and build a paragraph around each.", "Figures give the reader something to hold."],
  ["What I'd tell a friend", "A friend asks whether they should get into {t}. Write your reply.", "A real audience fixes tone problems."],
  ["Before and after", "Describe life before {t} and after it. What changed that you didn't expect?", "Contrast is the simplest structure there is."],
  ["The how-to with a twist", "Write a how-to guide for {t} — as a list of things NOT to do.", "Inversion makes familiar advice fresh."],
];

function renderIdeas(ideas, note = "") {
  $("#i-list").replaceChildren(...(note ? [h("p.muted", { style: { gridColumn: "1/-1" } }, note)] : []), ...ideas.map((i) => h("div.card", {}, h("h3", {}, i.title), h("p", {}, i.prompt), i.angle ? h("p.muted.small", {}, i.angle) : "",
    h("div.row", {}, h("button.primary", { onclick: () => { $("#w-prompt").value = i.prompt; showTab("write"); $("#w-prompt").focus(); } }, "Draft this"), h("button", { onclick: () => sendToNotebook(`${i.title}\n\n${i.prompt}`, i.title) }, "To notebook"), h("button.icon", { title: "Copy", "aria-label": "Copy", onclick: () => copyText(i.prompt) }, "⧉")))));
}
$("#i-go").onclick = busy($("#i-go"), "Thinking…", async () => {
  const topic = $("#i-topic").value.trim() || "something I care about";
  const s = await getSettings();
  const offline = () => OFFLINE_IDEAS.sort(() => Math.random() - 0.5).slice(0, 6).map(([title, prompt, angle]) => ({ title, prompt: prompt.replaceAll("{t}", topic), angle }));
  if (!s.ai.model) return renderIdeas(offline(), "From Quibble's own drawer of prompts. Connect an AI model in Settings for ideas tailored to your topic.");
  try { renderIdeas((await ai("ideas", { topic, kind: $("#i-kind").value, count: 6 })).ideas); }
  catch (e) { renderIdeas(offline(), `The AI model did not answer (${e.message}) — here are some from the drawer instead.`); }
});
$("#i-topic").addEventListener("keydown", (e) => e.key === "Enter" && $("#i-go").click());

// ───────────────────────────────────────────────────────────── habits ───────
async function renderHabits() {
  const habits = (await kv.get("habits")) || {};
  const s = await core("habits.summary", { habits, dates: Array.from({ length: 60 }, (_, i) => today(i)) });
  const body = $("#h-body");
  if (!s.total_sessions) return body.replaceChildren(h("div.card", {}, h("h2", {}, "Your writing habits"), h("p.muted", {}, "Nothing recorded yet. Check a few pieces of writing and Quibble will show your streak, your most common slips and tips to fix them. All of it stays on this device.")));
  const max = Math.max(1, ...s.last_days.map((d) => d[1]));
  body.replaceChildren(
    h("div.stat-grid", {},
      h("div.stat", {}, h("b", {}, s.streak_days), s.streak_days === 1 ? "day streak" : "day streak"),
      h("div.stat", {}, h("b", {}, s.total_words.toLocaleString()), "words checked"),
      h("div.stat", {}, h("b", {}, s.avg_score), "average score"),
      h("div.stat", {}, h("b", {}, s.issues_per_100_words), "slips per 100 words")),
    h("div.card", {}, h("h3", {}, "Last two weeks"), h("div.spark", { role: "img", "aria-label": "Words checked per day over the last 14 days" }, s.last_days.map(([d, w]) => h("i" + (w ? "" : ".empty"), { title: `${d}: ${w} words`, style: { height: Math.max(4, (w / max) * 100) + "%" } }))), h("p.muted.small", {}, s.usual_tones.length ? "You usually sound: " + s.usual_tones.map((t) => t[0].toLowerCase()).join(", ") : "")),
    h("div.card", {}, h("h3", {}, "What trips you up"), h("div.bars", {}, s.top_rules.map(([, name, c]) => h("div.bar", { style: { gridTemplateColumns: "1fr 5em 2.4em" } }, h("span", {}, name), h("div.track", {}, h("div.fill", { style: { width: (c / s.top_rules[0][2]) * 100 + "%" } })), h("span.num", {}, c)))),
      s.top_misspellings.length ? h("p", {}, h("strong", {}, "Words you often misspell: "), s.top_misspellings.map(([w, c]) => `${w} (${c})`).join(", ")) : ""),
    s.tips.length ? h("div.card", {}, h("h3", {}, "The librarian suggests"), h("ul", { style: { paddingLeft: "1.1rem" } }, s.tips.map((t) => h("li", {}, t)))) : "",
    h("div.row", {}, h("button", { onclick: async () => { await kv.delete("habits"); renderHabits(); toast("Habit history cleared"); } }, "Clear my history"))
  );
}

// ───────────────────────────────────────────────────────────── settings ─────
const BASE_HINT = { ollama: "http://localhost:11434  (leave blank for this)", openai: "https://api.openai.com/v1  (or your provider's base URL)", anthropic: "https://api.anthropic.com  (leave blank for this)" };

function fillSettings(s) {
  $("#s-provider").value = s.ai.provider;
  $("#s-base").value = s.ai.base_url;
  $("#s-base").placeholder = BASE_HINT[s.ai.provider];
  $("#s-key").value = s.ai.api_key;
  $("#s-key-wrap").querySelector("label").textContent = s.ai.provider === "ollama" ? "API key (only for Ollama cloud at https://ollama.com — leave blank for local)" : "API key";
  $("#s-model").value = s.ai.model;
  $("#s-ram").value = s.machine.ram_gb || "";
  $("#s-vram").value = s.machine.vram_gb || "";
  $("#s-cloud").checked = s.machine.prefer_cloud;
  $("#s-live").checked = s.live_check;
  $("#s-picky").checked = s.picky;
  $("#s-autodeep").checked = s.auto_deep_check;
  $("#s-dict").value = (s.dictionary || []).join("\n");
  $("#s-blocked").value = (s.blocked_sites || []).join("\n");
  $("#s-blocked-wrap").hidden = host !== "extension";
  $("#s-theme").value = s.theme;
  $("#s-opacity").value = s.popup_opacity;
  $("#s-opacity-val").textContent = `— ${Math.round((1 - s.popup_opacity) * 100)}% see-through`;
  $("#s-gid").value = s.google_client_id;
  $("#s-gsecret").value = s.google_client_secret;
  $("#s-gsecret-wrap").hidden = host !== "tauri";
  $("#s-ghint").textContent = host === "extension" ? `Create a “Web application” OAuth client and add this redirect URI: ${googleRedirectHint}` : host === "tauri" ? "Create a “Desktop app” OAuth client. Step-by-step: docs/SETUP.md." : "Drive sign-in works in the extension and the desktop app.";
  $("#s-gstatus").textContent = s.drive_token?.access_token ? "Connected ✓" : "";
  $("#s-gconnect").textContent = s.drive_token?.access_token ? "Disconnect" : "Connect Google Drive";
  $("#s-rules").replaceChildren(...(s.ignore_rules?.length ? [h("label", {}, "Rules you turned off"), h("div.row", {}, s.ignore_rules.map((r) => h("span.chip", {}, r, h("button", { "aria-label": `Turn ${r} back on`, onclick: async () => fillSettings(await saveSettings({ ignore_rules: s.ignore_rules.filter((x) => x !== r) })) }, "✕"))))] : []));
}
fillSettings(settings);

const lines = (v) => [...new Set(v.split("\n").map((x) => x.trim().toLowerCase()).filter(Boolean))];
const persist = debounce(async () => {
  const s = await getSettings();
  fillSettings(await saveSettings({
    ai: { ...s.ai, provider: $("#s-provider").value, base_url: $("#s-base").value.trim(), api_key: $("#s-key").value.trim(), model: $("#s-model").value.trim() },
    machine: { ram_gb: Number($("#s-ram").value) || 0, vram_gb: Number($("#s-vram").value) || 0, prefer_cloud: $("#s-cloud").checked },
    live_check: $("#s-live").checked, picky: $("#s-picky").checked, auto_deep_check: $("#s-autodeep").checked,
    dictionary: lines($("#s-dict").value), blocked_sites: lines($("#s-blocked").value),
    theme: $("#s-theme").value, popup_opacity: Number($("#s-opacity").value),
    google_client_id: $("#s-gid").value.trim(), google_client_secret: $("#s-gsecret").value.trim(),
  }));
  checker.refresh();
}, 400);
$$("#tab-settings input, #tab-settings select, #tab-settings textarea").forEach((el) => el.addEventListener(el.type === "checkbox" || el.tagName === "SELECT" || el.type === "range" ? "change" : "input", persist));
$("#s-opacity").addEventListener("input", (e) => { document.documentElement.style.setProperty("--popup-opacity", e.target.value); $("#s-opacity-val").textContent = `— ${Math.round((1 - e.target.value) * 100)}% see-through`; });
$("#s-provider").addEventListener("change", () => { $("#s-base").value = ""; $("#s-model").value = ""; $("#s-models").replaceChildren(); });

$("#s-refresh").onclick = busy($("#s-refresh"), "Asking…", async () => {
  await persist.flush();
  const names = await listModels();
  $("#s-models").replaceChildren(...names.map((n) => h("option", { value: n })));
  $("#s-status").textContent = names.length ? `Available: ${names.slice(0, 12).join(", ")}${names.length > 12 ? "…" : ""}` : "The server is reachable but has no models yet. Use “Recommend a model” below.";
  return names;
});
$("#s-test").onclick = busy($("#s-test"), "Testing…", async () => {
  await persist.flush();
  const t0 = performance.now();
  const out = await ai("ping", {});
  $("#s-status").textContent = `✓ ${(await getSettings()).ai.model} answered “${out.text.slice(0, 40)}” in ${((performance.now() - t0) / 1000).toFixed(1)} s`;
  toast("AI is connected");
});

$("#s-recommend").onclick = busy($("#s-recommend"), "Looking…", async () => {
  await persist.flush();
  let s = await getSettings();
  if (!s.machine.ram_gb) {
    const m = await machine();
    if (m.ram_gb) { s = await saveSettings({ machine: { ...s.machine, ram_gb: m.ram_gb } }); $("#s-ram").value = m.ram_gb; if (m.approximate) toast("Browsers hide exact memory — correct the RAM field if it is wrong."); }
  }
  let installed = [];
  if (s.ai.provider === "ollama") { try { installed = await listModels(); } catch { /* Ollama not running yet: recommend anyway */ } }
  const r = await core("models.recommend", { machine: { ...s.machine, installed } });
  const pickCard = (title, p) => p && h("div.reco", {}, h("strong", {}, `${title}: ${p.model.label}`), p.installed ? h("span.chip", { style: { marginLeft: ".5em" } }, "installed ✓") : "",
    h("div.muted.small", {}, `${p.reason} ${p.model.notes}${p.model.download_gb ? ` Download: about ${p.model.download_gb} GB.` : ""}`),
    h("div", {}, h("code", {}, p.command)),
    h("div.row", {}, h("button", { onclick: () => copyText(p.command) }, "Copy command"), h("button.primary", { onclick: async () => { const cur = await getSettings(); fillSettings(await saveSettings({ ai: { ...cur.ai, provider: "ollama", base_url: "", model: p.model.tag } })); toast(`Model set to ${p.model.tag}`); } }, "Use this model")));
  const order = s.machine.prefer_cloud ? [["Cloud", r.cloud], ["Everyday", r.everyday], ["For drafting", r.drafting]] : [["Everyday", r.everyday], ["For drafting", r.drafting], ["Cloud option", r.cloud]];
  $("#s-reco").replaceChildren(h("p", {}, r.summary), ...order.map(([t, p]) => pickCard(t, p)).filter(Boolean),
    r.also_fits.length ? h("p.muted.small", {}, "Also fits: " + r.also_fits.map((m) => m.tag).join(", ")) : "",
    h("p.muted.small", {}, `Model list last updated ${r.catalog_updated}. New models appear often — check ollama.com/library.`));
});

$("#s-gconnect").onclick = busy($("#s-gconnect"), "Waiting for Google…", async () => {
  await persist.flush();
  if (await drive.isConnected()) await drive.disconnect(); else { await drive.connect(); toast("Google Drive connected"); }
  fillSettings(await getSettings());
});

core("version").then((v) => ($("#s-about").textContent = `Quibble ${v.version} · running as ${host === "tauri" ? (isMobile ? "mobile app" : "desktop app") : host === "extension" ? "browser extension" : "local web preview"} · PDF import ${v.pdf ? "available" : "not in this build"} · open source, MIT licence.`));

// ───────────────────────────────────────────────────────────── help ─────────
let helpDone = false;
async function renderHelp() {
  if (helpDone) return;
  helpDone = true;
  const topics = await core("help");
  const code = (text) => text.split(/(`[^`]+`)/).map((part) => (part.startsWith("`") ? h("code", {}, part.slice(1, -1)) : part));
  $("#help-body").replaceChildren(...topics.map((t, i) => h("details.help", { open: i === 0 }, h("summary", {}, `${t.icon} ${t.title}`), h("ol", {}, t.steps.map((s) => h("li", {}, code(s)))))));
}

// ───────────────────────────────────────────────────────────── start ────────
const wanted = new URLSearchParams(location.search).get("tab") || location.hash.slice(1);
showTab(wanted || (inPanel ? "check" : "write"));
takeHandoff();
