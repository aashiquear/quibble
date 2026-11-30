// content.js — Quibble on the page.
//
// Watches the text box you are typing in, underlines slips, and offers fixes,
// tone rewrites and scores. Nothing is read until a box is focused; password
// and payment fields, code editors and blocked sites are never read.
//
// Underlines use the CSS Custom Highlight API, so the page's DOM is not modified:
//   • contenteditable (Gmail, Outlook, LinkedIn, most editors): ranges on the real text
//   • <textarea>/<input>: ranges on an invisible mirror laid exactly over the field
(() => {
  if (window.__quibbleLoaded) return;
  window.__quibbleLoaded = true;
  if (typeof Highlight === "undefined" || !CSS.highlights) return; // very old browser

  const KINDS = ["spelling", "grammar", "punctuation", "clarity", "style"];
  const BLOCKS = new Set(["P", "DIV", "LI", "H1", "H2", "H3", "H4", "BLOCKQUOTE", "PRE", "TR", "UL", "OL", "TD"]);
  const CANVAS_EDITORS = /(^|\.)docs\.google\.com$/; // text is painted on a canvas: nothing to underline
  const MAX_CHARS = 30000;

  let settings = { live_check: true, picky: false, dictionary: [], ignore_rules: [], blocked_sites: [], auto_deep_check: false, popup_opacity: 0.96, theme: "system", ai: {} };
  let field = null; // the element being checked
  let mirror = null; // {host, inner, node} for textarea/input
  let map = { text: "", segments: [] };
  let issues = [];
  let aiIssues = [];
  let analysis = null;
  let seq = 0;
  let deepFor = "";
  let tones = null;

  // ───────────────────────────────────────────────────────── messaging ───
  function send(msg) {
    return new Promise((resolve, reject) => {
      try {
        chrome.runtime.sendMessage(msg, (res) => {
          if (chrome.runtime.lastError) return reject(new Error("Quibble was updated — reload this page."));
          if (!res) return resolve(null);
          res.error !== undefined ? reject(new Error(res.error)) : resolve(res.ok);
        });
      } catch { reject(new Error("Quibble was updated — reload this page.")); }
    });
  }
  const core = (method, params) => send({ type: "core", method, params });
  const ai = (task, params) => send({ type: "ai", task, params });

  const blocked = () => (settings.blocked_sites || []).some((d) => d && (location.hostname === d || location.hostname.endsWith("." + d)));
  const options = () => ({ picky: !!settings.picky, dictionary: settings.dictionary || [], ignore_rules: settings.ignore_rules || [], no_suggestions: map.text.length > 6000 });

  // ─────────────────────────────────────────────────────── which fields ───
  const SENSITIVE = /pass|pwd|card|cvv|cvc|ssn|secur|otp|pin|iban|account.?n|routing|token|captcha/i;
  function editableRoot(el) {
    if (!el || el.nodeType !== 1) return null;
    if (el.closest(".monaco-editor, .CodeMirror, .cm-editor, .ace_editor, [data-quibble='off']")) return null;
    if (el.tagName === "TEXTAREA") return sensitive(el) ? null : el;
    if (el.tagName === "INPUT") {
      const type = (el.getAttribute("type") || "text").toLowerCase();
      if (!["text", "search"].includes(type) || sensitive(el)) return null;
      return el.offsetWidth >= 180 ? el : null; // skip tiny boxes: zip codes, quantities…
    }
    if (el.isContentEditable) {
      let root = el;
      while (root.parentElement?.isContentEditable) root = root.parentElement;
      return root;
    }
    return null;
  }
  function sensitive(el) {
    const ac = el.getAttribute("autocomplete") || "";
    return el.readOnly || el.disabled || el.getAttribute("spellcheck") === "false" && el.tagName !== "INPUT" || /cc-|password|one-time/.test(ac) || SENSITIVE.test(`${el.name} ${el.id} ${el.getAttribute("aria-label") || ""}`);
  }

  // ─────────────────────────────────────────────── text ↔ DOM positions ───
  function extract(root) {
    const segments = [];
    let text = "";
    const walk = (node) => {
      for (const child of node.childNodes) {
        if (child.nodeType === 3) {
          if (child.nodeValue) { segments.push({ node: child, start: text.length, end: text.length + child.nodeValue.length }); text += child.nodeValue; }
        } else if (child.nodeType === 1) {
          if (child.isContentEditable === false) { text += "⁠"; continue; }
          if (child.tagName === "BR") { text += "\n"; continue; }
          const block = BLOCKS.has(child.tagName);
          if (block && text && !text.endsWith("\n")) text += "\n";
          walk(child);
          if (block && text && !text.endsWith("\n")) text += "\n";
        }
      }
    };
    walk(root);
    return { text, segments };
  }
  function rangeFor(start, end) {
    let a = null, b = null;
    for (const s of map.segments) {
      if (!a && start >= s.start && start < s.end) a = [s.node, start - s.start];
      if (end > s.start && end <= s.end) { b = [s.node, end - s.start]; break; }
    }
    if (!a || !b) return null;
    const r = document.createRange();
    try { r.setStart(...a); r.setEnd(...b); } catch { return null; }
    return r;
  }
  const isPlain = () => field && (field.tagName === "TEXTAREA" || field.tagName === "INPUT");

  // ───────────────────────────────────────────── mirror for <textarea> ───
  const COPY = ["fontFamily", "fontSize", "fontWeight", "fontStyle", "fontVariant", "fontStretch", "lineHeight", "letterSpacing", "wordSpacing", "textTransform", "textIndent", "textAlign", "direction", "tabSize",
    "paddingTop", "paddingRight", "paddingBottom", "paddingLeft", "borderTopWidth", "borderRightWidth", "borderBottomWidth", "borderLeftWidth", "overflowWrap", "wordBreak"];
  function buildMirror() {
    const host = document.createElement("quibble-mirror");
    const inner = document.createElement("div");
    const node = document.createTextNode("");
    inner.append(node);
    host.append(inner);
    document.documentElement.append(host);
    mirror = { host, inner, node };
    placeMirror();
  }
  function placeMirror() {
    if (!mirror || !field) return;
    const cs = getComputedStyle(field), r = field.getBoundingClientRect();
    const hs = mirror.host.style, is = mirror.inner.style;
    hs.cssText = `position:fixed;left:${r.left}px;top:${r.top}px;width:${r.width}px;height:${r.height}px;overflow:hidden;pointer-events:none;z-index:2147483000;margin:0;color:transparent;background:none;border-style:solid;border-color:transparent;box-sizing:border-box;`;
    for (const p of COPY) hs[p] = cs[p];
    // wrap exactly like the field: its content box excludes any scrollbar
    const padX = parseFloat(cs.paddingLeft) + parseFloat(cs.paddingRight);
    is.cssText = `width:${field.clientWidth - padX}px;white-space:${field.tagName === "INPUT" ? "pre" : "pre-wrap"};transform:translate(${-field.scrollLeft}px,${-field.scrollTop}px);`;
  }
  function dropMirror() { mirror?.host.remove(); mirror = null; }

  // ───────────────────────────────────────────────────────── checking ───
  const names = KINDS.map((k) => `quibble-${k}`);
  function paint() {
    KINDS.forEach((k, i) => {
      const ranges = issues.filter((x) => x.kind === k).map((x) => rangeFor(x.start, x.end)).filter(Boolean);
      ranges.length ? CSS.highlights.set(names[i], new Highlight(...ranges)) : CSS.highlights.delete(names[i]);
    });
  }
  function clearPaint() { names.forEach((n) => CSS.highlights.delete(n)); }

  function readField() {
    if (isPlain()) {
      if (!mirror) buildMirror();
      mirror.node.nodeValue = field.value;
      placeMirror();
      map = { text: field.value, segments: [{ node: mirror.node, start: 0, end: field.value.length }] };
    } else {
      map = extract(field);
    }
  }

  let timer;
  function schedule(ms = 450) { clearTimeout(timer); timer = setTimeout(run, ms); }

  async function run() {
    if (!field || !field.isConnected) return detach();
    const mine = ++seq;
    readField();
    if (!settings.live_check || blocked() || !map.text.trim() || map.text.length > MAX_CHARS) {
      issues = []; analysis = null; paint(); updateBadge();
      return;
    }
    try {
      const local = await core("check", { text: map.text, options: options() });
      if (mine !== seq) return;
      aiIssues = aiIssues.map((x) => { const at = map.text.indexOf(x.text); return at < 0 ? null : { ...x, start: at, end: at + x.text.length }; }).filter(Boolean);
      issues = aiIssues.length ? await core("merge_issues", { local, ai: aiIssues }) : local;
      if (mine !== seq) return;
      paint();
      updateBadge();
      if (settings.auto_deep_check && settings.ai?.model) scheduleDeep();
    } catch (e) { updateBadge(e.message); }
  }

  let deepTimer;
  function scheduleDeep() {
    clearTimeout(deepTimer);
    deepTimer = setTimeout(() => {
      const text = map.text;
      if (text === deepFor || text.trim().split(/\s+/).length < 8) return;
      deepCheck(true);
    }, 2500);
  }
  async function deepCheck(quiet = false) {
    const text = map.text;
    if (!text.trim()) return;
    deepFor = text;
    try {
      if (!quiet) flash("Reading closely…");
      const out = await ai("proofread", { text });
      if (map.text !== text) return; // the writer moved on; these anchors are stale
      aiIssues = out.issues;
      await run();
      if (!quiet) flash(out.issues.length ? `Deep check found ${out.issues.length} more` : "Deep check found nothing else");
    } catch (e) { if (!quiet) flash(e.message, true); }
  }

  function attach(el) {
    if (el === field) return;
    detach();
    if (CANVAS_EDITORS.test(location.hostname)) return canvasHint();
    field = el;
    aiIssues = [];
    deepFor = "";
    field.addEventListener("input", onInput);
    field.addEventListener("scroll", placeMirror);
    field.addEventListener("click", onCaret);
    field.addEventListener("keyup", onKeyup);
    resizeWatch.observe(field);
    schedule(150);
  }
  function detach() {
    if (!field) return;
    const words = map.text.trim().split(/\s+/).length;
    if (words >= 20 && !blocked() && settings.live_check) send({ type: "habits", text: map.text }).catch(() => {});
    field.removeEventListener("input", onInput);
    field.removeEventListener("scroll", placeMirror);
    field.removeEventListener("click", onCaret);
    field.removeEventListener("keyup", onKeyup);
    resizeWatch.disconnect();
    field = null; issues = []; aiIssues = []; analysis = null;
    clearTimeout(timer); clearTimeout(deepTimer);
    clearPaint(); dropMirror(); hide(card); hide(panel); hide(bubble); hide(result); updateBadge();
  }
  const onInput = () => { hide(card); schedule(); };
  const onKeyup = (e) => { if (e.key.startsWith("Arrow")) onCaret(); };
  const resizeWatch = new ResizeObserver(() => { placeMirror(); placeBadge(); });

  document.addEventListener("focusin", (e) => {
    const target = e.composedPath?.()[0] || e.target;
    if (ui.host.contains(target) || target === ui.host) return;
    const root = editableRoot(target);
    if (root) attach(root);
  }, true);
  document.addEventListener("focusout", () => setTimeout(() => {
    const a = document.activeElement;
    if (field && a !== field && !field.contains(a) && a !== ui.host && !uiBusy()) detach();
  }, 250), true);
  addEventListener("scroll", () => { placeMirror(); placeBadge(); hide(card); hide(bubble); }, { capture: true, passive: true });
  addEventListener("resize", () => { placeMirror(); placeBadge(); });

  // ─────────────────────────────────────────────────────────── editing ───
  function selectRange(start, end) {
    field.focus();
    if (isPlain()) { field.setSelectionRange(start, end); return true; }
    const r = rangeFor(start, end);
    if (!r) return false;
    const sel = getSelection();
    sel.removeAllRanges();
    sel.addRange(r);
    return true;
  }
  /** Replace through the browser's own editing pipeline so undo and frameworks (React etc.) keep working. */
  function insert(text) {
    const ok = text === "" ? document.execCommand("delete") : document.execCommand("insertText", false, text);
    if (!ok && isPlain()) { field.setRangeText(text, field.selectionStart, field.selectionEnd, "end"); field.dispatchEvent(new InputEvent("input", { bubbles: true, inputType: "insertText", data: text })); }
  }
  function applyFix(issue, replacement) {
    if (selectRange(issue.start, issue.end)) insert(replacement);
    hide(card);
    schedule(60);
  }
  async function fixAll() {
    for (let pass = 0; pass < 3; pass++) {
      const list = issues.filter((x) => x.replacements.length && x.rule !== "filler" && x.rule !== "passive-voice").sort((a, b) => b.start - a.start);
      if (!list.length) break;
      let last = Infinity;
      for (const x of list) {
        if (x.end > last) continue;
        if (!isPlain()) readField();
        if (selectRange(x.start, x.end)) insert(x.replacements[0]);
        last = x.start;
      }
      await run();
    }
    flash("Fixed what I could — Ctrl+Z undoes it");
  }

  function caretOffset() {
    if (isPlain()) return field.selectionStart === field.selectionEnd ? field.selectionStart : -1;
    const sel = getSelection();
    if (!sel.rangeCount || !sel.isCollapsed) return -1;
    const seg = map.segments.find((s) => s.node === sel.anchorNode);
    return seg ? seg.start + sel.anchorOffset : -1;
  }
  function onCaret() {
    const at = caretOffset();
    const hit = at < 0 ? null : issues.find((x) => at >= x.start && at <= x.end);
    hit ? showCard(hit) : hide(card);
  }

  // ───────────────────────────────────────────────────────────── UI ───
  // Everything Quibble draws lives in one shadow root, isolated from the page's CSS.
  const ui = (() => {
    const host = document.createElement("quibble-ui");
    host.style.cssText = "all:initial;position:fixed;left:0;top:0;width:0;height:0;z-index:2147483646;";
    const root = host.attachShadow({ mode: "open" });
    root.innerHTML = `<style>
      :host{--bg:#fffef7;--bg2:#ecefd9;--text:#2e3829;--muted:#6c7662;--border:#d8dcc0;--primary:#6c8c57;--on:#fffef7;--accent:#d6b545;--soft:#f4eabb;--spell:#c9523a;--gram:#c2921a;--style:#4f8a5b;--danger:#bd5a3c;--op:.96}
      :host(.dark){--bg:#262d22;--bg2:#2f3829;--text:#e9ecd9;--muted:#a2ab93;--border:#3d4835;--primary:#9cba82;--on:#1c2119;--accent:#dfc462;--soft:#4a4526;--spell:#ef8a70;--gram:#e3bd4f;--style:#8fcf9a;--danger:#e08a6c}
      *{box-sizing:border-box;font-family:"Segoe UI",system-ui,-apple-system,Roboto,sans-serif}
      [hidden]{display:none!important}
      .pop{position:fixed;font-size:14px;line-height:1.45;color:var(--text);background:color-mix(in srgb,var(--bg) calc(var(--op)*100%),transparent);backdrop-filter:blur(10px);-webkit-backdrop-filter:blur(10px);border:1px solid var(--border);border-radius:14px;box-shadow:0 6px 24px rgb(40 50 30/.25);padding:11px 12px;width:min(320px,calc(100vw - 16px))}
      button{font:inherit;color:var(--text);background:var(--bg);border:1px solid var(--border);border-radius:999px;padding:5px 12px;cursor:pointer;min-height:30px}
      button:hover{border-color:var(--primary);background:var(--bg2)}
      button:focus-visible{outline:2px solid var(--accent);outline-offset:2px}
      button.p{background:var(--primary);border-color:var(--primary);color:var(--on);font-weight:600}
      button.fix{border-radius:10px;text-align:left;overflow-wrap:anywhere;max-width:100%}
      button.l{border:0;background:none;padding:2px 3px;min-height:0;color:var(--primary);text-decoration:underline;font-size:12.5px}
      .kind{font-size:11px;letter-spacing:.06em;text-transform:uppercase;font-weight:700}
      .kind.spelling{color:var(--spell)}.kind.grammar,.kind.punctuation{color:var(--gram)}.kind.clarity,.kind.style{color:var(--style)}
      .row{display:flex;gap:6px;flex-wrap:wrap;align-items:center}.mt{margin-top:8px}.muted{color:var(--muted);font-size:12.5px}
      #badge{position:fixed;width:28px;height:28px;border-radius:50%;border:2px solid var(--bg);padding:0;min-height:0;background:var(--primary);color:var(--on);font-size:12px;font-weight:700;display:grid;place-items:center;box-shadow:0 2px 8px rgb(0 0 0/.25);opacity:.92}
      #badge.bad{background:var(--spell);color:#fff}#badge.warn{background:var(--accent);color:#2e3829}#badge.err{background:var(--muted)}
      #bubble{position:fixed;padding:4px 11px;font-size:13px;box-shadow:0 3px 12px rgb(0 0 0/.22);background:var(--bg)}
      .ring{--v:0;width:46px;height:46px;border-radius:50%;flex:none;display:grid;place-items:center;font-weight:700;background:radial-gradient(closest-side,var(--bg) 76%,transparent 78%),conic-gradient(var(--primary) calc(var(--v)*1%),var(--bg2) 0)}
      .bar{display:grid;grid-template-columns:7.6em 1fr 2em;gap:6px;align-items:center;font-size:12.5px;margin-top:3px}
      .track{height:6px;border-radius:9px;background:var(--bg2);overflow:hidden}.fill{height:100%;background:linear-gradient(90deg,var(--primary),var(--accent))}
      .tones{display:grid;grid-template-columns:1fr 1fr;gap:5px}.tones button{border-radius:10px;text-align:left;padding:5px 9px}
      .out{white-space:pre-wrap;background:var(--bg2);border-radius:10px;padding:8px 10px;max-height:38vh;overflow:auto;margin:6px 0}
      #flash{position:fixed;left:50%;bottom:18px;transform:translateX(-50%);background:var(--text);color:var(--bg);border-radius:999px;padding:7px 16px;font-size:13.5px;box-shadow:0 4px 16px rgb(0 0 0/.3);max-width:90vw}
      #flash.err{background:var(--danger);color:#fff;border-radius:12px}
      img{width:18px;height:18px;border-radius:5px;vertical-align:-4px;margin-right:5px}
    </style>
    <button id="badge" hidden aria-label="Quibble suggestions"></button>
    <div id="card" class="pop" hidden role="dialog" aria-label="Quibble suggestion"></div>
    <div id="panel" class="pop" hidden role="dialog" aria-label="Quibble"></div>
    <button id="bubble" hidden>✨ Rewrite</button>
    <div id="result" class="pop" hidden role="dialog" aria-label="Quibble rewrite"></div>
    <div id="flash" hidden role="status"></div>`;
    document.documentElement.append(host);
    return { host, root };
  })();
  const $ = (id) => ui.root.getElementById(id);
  const badge = $("badge"), card = $("card"), panel = $("panel"), bubble = $("bubble"), result = $("result"), flashEl = $("flash");
  const hide = (el) => { el.hidden = true; };
  const uiBusy = () => !panel.hidden || !result.hidden || !card.hidden;
  const icon = () => `<img alt="" src="${chrome.runtime.getURL("icons/48.png")}">`;

  function el(tag, props = {}, ...kids) {
    const n = document.createElement(tag);
    for (const [k, v] of Object.entries(props)) k.startsWith("on") ? n.addEventListener(k.slice(2), v) : k === "class" ? (n.className = v) : (n[k] = v);
    n.append(...kids.filter((k) => k != null));
    return n;
  }
  function applyLook() {
    const dark = settings.theme === "dark" || (settings.theme !== "light" && matchMedia("(prefers-color-scheme: dark)").matches);
    ui.host.classList.toggle("dark", dark);
    ui.host.style.setProperty("--op", String(settings.popup_opacity ?? 0.96));
  }
  matchMedia("(prefers-color-scheme: dark)").addEventListener("change", applyLook);

  let flashTimer;
  function flash(text, error = false) {
    flashEl.textContent = text; flashEl.className = error ? "err" : ""; flashEl.hidden = false;
    clearTimeout(flashTimer); flashTimer = setTimeout(() => hide(flashEl), error ? 6000 : 2400);
  }
  function placeNear(pop, rect) {
    pop.hidden = false;
    const w = pop.offsetWidth, h = pop.offsetHeight;
    pop.style.left = Math.max(8, Math.min(rect.left, innerWidth - w - 8)) + "px";
    pop.style.top = (rect.bottom + h + 12 > innerHeight ? Math.max(8, rect.top - h - 8) : rect.bottom + 8) + "px";
  }
  // keep focus in the text box when our buttons are pressed
  ui.root.addEventListener("mousedown", (e) => { if (!e.target.closest("textarea,input")) e.preventDefault(); });

  // ── badge ──
  function placeBadge() {
    if (!field || badge.hidden) return;
    const r = field.getBoundingClientRect();
    if (r.bottom < 0 || r.top > innerHeight) { badge.style.visibility = "hidden"; return; }
    badge.style.visibility = "";
    badge.style.left = Math.min(innerWidth - 34, r.right - 34) + "px";
    badge.style.top = Math.min(innerHeight - 34, r.bottom - 34) + "px";
  }
  function updateBadge(error) {
    if (!field || !settings.live_check || blocked() || !map.text.trim()) return hide(badge);
    badge.hidden = false;
    const serious = issues.filter((x) => x.kind === "spelling" || x.kind === "grammar").length;
    badge.className = error ? "err" : serious ? "bad" : issues.length ? "warn" : "";
    badge.textContent = error ? "!" : issues.length ? String(issues.length) : "✓";
    badge.title = error || (issues.length ? `${issues.length} suggestion${issues.length > 1 ? "s" : ""} — click for more` : "Looks good — click for scores and tone");
    placeBadge();
  }
  badge.addEventListener("click", () => (panel.hidden ? showPanel() : hide(panel)));

  // ── suggestion card ──
  function showCard(issue) {
    const r = rangeFor(issue.start, issue.end);
    if (!r) return;
    card.replaceChildren(
      el("div", { class: "kind " + issue.kind }, (issue.source === "ai" ? "✨ " : "") + issue.kind),
      el("div", { style: "margin:2px 0 8px" }, issue.message),
      issue.replacements.length ? el("div", { class: "row" }, ...issue.replacements.map((rep) => el("button", { class: "p fix", onclick: () => applyFix(issue, rep) }, rep === "" ? "Remove it" : rep))) : null,
      el("div", { class: "row mt" },
        issue.kind === "spelling" ? el("button", { class: "l", onclick: () => saveSetting({ dictionary: [...new Set([...(settings.dictionary || []), issue.text.toLowerCase()])] }) }, "Add to dictionary") : null,
        issue.rule !== "spelling" && issue.rule !== "ai" ? el("button", { class: "l", onclick: () => saveSetting({ ignore_rules: [...new Set([...(settings.ignore_rules || []), issue.rule])] }) }, "Turn off this rule") : null,
        el("button", { class: "l", onclick: () => { aiIssues = aiIssues.filter((x) => x.text !== issue.text); issues = issues.filter((x) => x !== issue); paint(); updateBadge(); hide(card); } }, "Ignore")));
    placeNear(card, r.getBoundingClientRect());
  }
  function saveSetting(patch) {
    hide(card);
    chrome.storage.local.get("settings", (r) => chrome.storage.local.set({ settings: { ...(r.settings || {}), ...patch } }));
  }

  // ── badge panel: score, tone, actions ──
  async function showPanel() {
    hide(card);
    panel.replaceChildren(el("div", { class: "muted" }, "Scoring…"));
    placeNear(panel, badge.getBoundingClientRect());
    try {
      analysis = await core("analyze", { text: map.text, options: { ...options(), no_suggestions: true } });
      tones ??= await core("tones");
    } catch (e) { panel.replaceChildren(el("div", {}, e.message)); return; }
    const a = analysis;
    const head = el("div", { class: "row" });
    head.innerHTML = `<div class="ring" style="--v:${a.score}">${a.score}</div><div style="flex:1"><div>${icon()}<b>${issues.length ? issues.length + " suggestion" + (issues.length > 1 ? "s" : "") : "Looking good"}</b></div><div class="muted">${a.stats.words} words · ${a.readability.label.split(" — ")[0]}${a.ai.percent != null ? ` · AI-likeness ${a.ai.percent}%` : ""}</div></div>`;
    const bars = el("div", { class: "mt" }, ...a.tones.slice(0, 4).map((t) => { const b = el("div", { class: "bar" }); b.innerHTML = `<span>${t.emoji} ${t.label}</span><div class="track"><div class="fill" style="width:${t.score}%"></div></div><span class="muted">${t.score}</span>`; return b; }));
    panel.replaceChildren(head, bars,
      el("div", { class: "row mt" },
        el("button", { class: "p", onclick: () => { hide(panel); fixAll(); } }, "Fix all"),
        el("button", { onclick: () => { hide(panel); deepCheck(); } }, "✨ Deep check"),
        el("button", { onclick: () => { hide(panel); toneMenu(null); } }, "🎭 Rewrite all")),
      el("div", { class: "row mt" },
        el("button", { class: "l", onclick: () => { send({ type: "open-panel", handoff: { tab: "check", text: map.text } }); hide(panel); } }, "Open in side bar"),
        el("button", { class: "l", onclick: () => saveSetting({ blocked_sites: [...new Set([...(settings.blocked_sites || []), location.hostname])] }) }, "Never check this site")));
    placeNear(panel, badge.getBoundingClientRect());
  }

  // ── selection → rewrite bubble → tone menu → result ──
  let picked = null; // {start, end, text} for plain fields, or {range, text}
  function currentSelection() {
    if (!field) return null;
    if (isPlain()) {
      const { selectionStart: s, selectionEnd: e } = field;
      return e > s ? { start: s, end: e, text: field.value.slice(s, e) } : null;
    }
    const sel = getSelection();
    if (!sel.rangeCount || sel.isCollapsed || !field.contains(sel.anchorNode)) return null;
    return { range: sel.getRangeAt(0).cloneRange(), text: sel.toString() };
  }
  function selectionRect(p) {
    if (p.range) return p.range.getBoundingClientRect();
    readField();
    return rangeFor(p.start, p.end)?.getBoundingClientRect() || field.getBoundingClientRect();
  }
  function onSelectionSettled() {
    // tell the side panel (if open) what is selected anywhere on the page, so it can score it
    const any = String(getSelection()).trim() || (isPlain() && currentSelection()?.text) || "";
    if (any.split(/\s+/).length >= 3 && !blocked()) chrome.runtime.sendMessage({ type: "quibble:selection", text: any.slice(0, MAX_CHARS), host: location.hostname }, () => void chrome.runtime.lastError);
    const p = currentSelection();
    if (!p || p.text.trim().length < 3 || !settings.live_check || blocked()) return hide(bubble);
    picked = p;
    const r = selectionRect(p);
    bubble.hidden = false;
    bubble.style.left = Math.max(8, Math.min(r.right - 40, innerWidth - 110)) + "px";
    bubble.style.top = (r.bottom + 40 > innerHeight ? r.top - 36 : r.bottom + 6) + "px";
  }
  let selTimer;
  document.addEventListener("selectionchange", () => { clearTimeout(selTimer); selTimer = setTimeout(onSelectionSettled, 350); });
  document.addEventListener("mouseup", () => { clearTimeout(selTimer); selTimer = setTimeout(onSelectionSettled, 60); });
  bubble.addEventListener("click", () => toneMenu(picked));

  async function toneMenu(target) {
    hide(bubble);
    target ??= { whole: true, text: map.text };
    if (!target.text.trim()) return;
    try { tones ??= await core("tones"); } catch (e) { return flash(e.message, true); }
    const custom = el("input", { placeholder: "…or tell me how: “more upbeat, British spelling”", style: "width:100%;margin-top:8px;padding:6px 9px;border:1px solid var(--border);border-radius:9px;font:inherit;background:var(--bg);color:var(--text)" });
    custom.addEventListener("keydown", (e) => { e.stopPropagation(); if (e.key === "Enter" && custom.value.trim()) rewrite(target, { instruction: custom.value.trim(), label: "Custom" }); });
    result.replaceChildren(
      el("div", {}, el("b", {}, target.whole ? "Rewrite everything as…" : "Rewrite selection as…")),
      el("div", { class: "tones mt" }, ...tones.map((t) => el("button", { onclick: () => rewrite(target, { tone: t.id, label: t.label }) }, `${t.emoji} ${t.label}`))),
      custom);
    placeNear(result, target.whole ? badge.getBoundingClientRect() : selectionRect(target));
  }
  async function rewrite(target, how) {
    const anchor = result.getBoundingClientRect();
    result.replaceChildren(el("div", { class: "muted" }, `Rewriting (${how.label.toLowerCase()})…`));
    try {
      const out = await ai("rewrite", { text: target.text, tone: how.tone || "improve", instruction: how.instruction || "" });
      result.replaceChildren(
        el("div", { class: "kind style" }, how.label),
        el("div", { class: "out" }, out.text),
        el("div", { class: "row" },
          el("button", { class: "p", onclick: () => { replaceTarget(target, out.text); hide(result); } }, "Replace"),
          el("button", { onclick: () => { navigator.clipboard.writeText(out.text).then(() => flash("Copied")); } }, "Copy"),
          el("button", { onclick: () => toneMenu(target) }, "Other tones"),
          el("button", { class: "l", onclick: () => hide(result) }, "Cancel")));
    } catch (e) {
      result.replaceChildren(el("div", {}, e.message), el("div", { class: "row mt" }, el("button", { onclick: () => { send({ type: "open-panel" }); hide(result); } }, "Open Quibble settings"), el("button", { class: "l", onclick: () => hide(result) }, "Close")));
    }
    placeNear(result, { left: anchor.left, right: anchor.right, top: anchor.top, bottom: anchor.top - 8 });
  }
  function replaceTarget(target, text) {
    if (!field) return;
    field.focus();
    if (target.whole) { isPlain() ? field.select() : getSelection().selectAllChildren(field); }
    else if (target.range) { const s = getSelection(); s.removeAllRanges(); s.addRange(target.range); }
    else field.setSelectionRange(target.start, target.end);
    insert(text);
    schedule(60);
  }

  document.addEventListener("keydown", (e) => { if (e.key === "Escape") { hide(card); hide(panel); hide(result); hide(bubble); } }, true);
  document.addEventListener("mousedown", (e) => {
    if (e.target === ui.host) return;
    hide(panel); hide(result);
    if (!field?.contains(e.target)) hide(card);
  }, true);

  function canvasHint() {
    if (window.top !== window || sessionStorage.getItem("quibble-hint")) return;
    sessionStorage.setItem("quibble-hint", "1");
    flash("Quibble can't underline inside Google Docs (it draws text on a canvas). Copy text into the Quibble side bar to check it.", true);
  }

  // settings: load once, then follow changes made in the side bar
  chrome.storage.local.get("settings", (r) => { if (r?.settings) settings = { ...settings, ...r.settings }; applyLook(); });
  chrome.storage.onChanged.addListener((c, area) => {
    if (area === "local" && c.settings?.newValue) { settings = { ...settings, ...c.settings.newValue }; applyLook(); schedule(); }
  });

  // a box may already be focused when the script loads
  const first = editableRoot(document.activeElement);
  if (first) attach(first);
})();
