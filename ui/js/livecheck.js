// livecheck.js — underline issues inside a contenteditable element and offer fixes.
//
// Underlines are painted with the CSS Custom Highlight API, so the document's
// DOM is never touched: no wrapper spans, no fights with the editor's own undo.
import { core, kv } from "./platform.js";
import { getSettings, saveSettings, checkOptions, debounce, h } from "./common.js";

const BLOCKS = new Set(["P", "DIV", "LI", "H1", "H2", "H3", "H4", "BLOCKQUOTE", "PRE", "TR", "UL", "OL"]);
const KINDS = ["spelling", "grammar", "punctuation", "clarity", "style"];
const supportsHighlights = typeof Highlight !== "undefined" && !!CSS.highlights;

/**
 * Flatten an element into plain text plus a map back to its text nodes.
 * Block boundaries and <br> become "\n" so sentences do not run together.
 */
export function extract(root) {
  const segments = [];
  let text = "";
  const walk = (node) => {
    for (const child of node.childNodes) {
      if (child.nodeType === Node.TEXT_NODE) {
        if (child.nodeValue) {
          segments.push({ node: child, start: text.length, end: text.length + child.nodeValue.length });
          text += child.nodeValue;
        }
      } else if (child.nodeType === Node.ELEMENT_NODE) {
        if (child.isContentEditable === false || child.classList.contains("q-math")) {
          text += "⁠"; // keep a placeholder so neighbours do not fuse into one word
          continue;
        }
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

export function rangeFor(map, start, end) {
  const range = document.createRange();
  let a = null, b = null;
  for (const s of map.segments) {
    if (!a && start >= s.start && start < s.end) a = [s.node, start - s.start];
    if (end > s.start && end <= s.end) { b = [s.node, end - s.start]; break; }
  }
  if (!a || !b) return null;
  try { range.setStart(...a); range.setEnd(...b); } catch { return null; }
  return range;
}

let instanceCount = 0;

/**
 * Attach live checking to a contenteditable element.
 * Returns { refresh(), setAiIssues(list), issues(), text(), fixAll(), destroy() }.
 */
export function attach(root, { onResults = () => {}, delay = 500, enabled = () => true } = {}) {
  const id = ++instanceCount;
  let map = { text: "", segments: [] };
  let local = [];
  let aiIssues = [];
  let merged = [];
  let card = null;
  let seq = 0;

  const names = KINDS.map((k) => `quibble-${k}-${id}`);
  if (supportsHighlights) {
    const style = document.createElement("style");
    style.textContent = KINDS.map((k, i) => `::highlight(${names[i]}){text-decoration:underline wavy var(--u-${k});text-decoration-thickness:1.5px;text-underline-offset:3px;background:color-mix(in srgb,var(--u-${k}) 9%,transparent)}`).join("");
    document.head.append(style);
  }

  function paint() {
    if (!supportsHighlights) return;
    KINDS.forEach((k, i) => {
      const ranges = merged.filter((x) => x.kind === k).map((x) => rangeFor(map, x.start, x.end)).filter(Boolean);
      if (ranges.length) CSS.highlights.set(names[i], new Highlight(...ranges));
      else CSS.highlights.delete(names[i]);
    });
  }

  async function run() {
    const mine = ++seq;
    map = extract(root);
    if (!enabled() || !map.text.trim()) {
      local = []; merged = []; paint(); onResults({ text: map.text, issues: [] });
      return;
    }
    const s = await getSettings();
    const found = await core("check", { text: map.text, options: checkOptions(s) });
    if (mine !== seq) return; // a newer run superseded this one
    local = found;
    // AI issues are anchored by their quoted text; drop any whose quote has been edited away.
    aiIssues = aiIssues.map((x) => { const at = map.text.indexOf(x.text); return at < 0 ? null : { ...x, start: at, end: at + x.text.length }; }).filter(Boolean);
    merged = aiIssues.length ? await core("merge_issues", { local, ai: aiIssues }) : local;
    paint();
    onResults({ text: map.text, issues: merged });
  }

  const schedule = debounce(run, delay);

  function closeCard() { card?.remove(); card = null; }

  function caretOffset() {
    const sel = getSelection();
    if (!sel.rangeCount || !root.contains(sel.anchorNode)) return -1;
    const seg = map.segments.find((s) => s.node === sel.anchorNode);
    return seg ? seg.start + sel.anchorOffset : -1;
  }

  async function replace(issue, replacement) {
    const range = rangeFor(map, issue.start, issue.end);
    if (!range) return;
    root.focus();
    const sel = getSelection();
    sel.removeAllRanges();
    sel.addRange(range);
    // insertText keeps the browser's undo stack intact (Ctrl+Z restores the original)
    if (replacement === "") document.execCommand("delete");
    else document.execCommand("insertText", false, replacement);
    closeCard();
    schedule.flush();
  }

  function showCard(issue) {
    closeCard();
    const range = rangeFor(map, issue.start, issue.end);
    if (!range) return;
    const rect = range.getBoundingClientRect();
    const fixes = issue.replacements.map((r) => h("button.fix", { onclick: () => replace(issue, r) }, r === "" ? "Remove it" : r));
    card = h("div.q-card", { role: "dialog", "aria-label": "Suggestion" },
      h("div.q-card-kind." + issue.kind, {}, issue.source === "ai" ? "✨ " : "", issue.kind),
      h("div.q-card-msg", {}, issue.message),
      fixes.length ? h("div.q-card-fixes", {}, fixes) : null,
      h("div.q-card-actions", {},
        issue.kind === "spelling" ? h("button.link", { onclick: async () => {
          const s = await getSettings();
          await saveSettings({ dictionary: [...new Set([...(s.dictionary || []), issue.text.toLowerCase()])] });
          closeCard(); schedule.flush();
        } }, "Add to dictionary") : null,
        issue.rule !== "spelling" && issue.rule !== "ai" ? h("button.link", { title: "Stop showing this kind of suggestion", onclick: async () => {
          const s = await getSettings();
          await saveSettings({ ignore_rules: [...new Set([...(s.ignore_rules || []), issue.rule])] });
          closeCard(); schedule.flush();
        } }, "Turn off this rule") : null,
        h("button.link", { onclick: () => { aiIssues = aiIssues.filter((x) => x !== issue); merged = merged.filter((x) => x !== issue); paint(); closeCard(); onResults({ text: map.text, issues: merged }); } }, "Ignore"))
    );
    document.body.append(card);
    const w = card.offsetWidth, hh = card.offsetHeight;
    const left = Math.max(8, Math.min(rect.left, innerWidth - w - 8));
    const top = rect.bottom + hh + 12 > innerHeight ? Math.max(8, rect.top - hh - 8) : rect.bottom + 8;
    card.style.left = left + "px";
    card.style.top = top + "px";
  }

  function onClick() {
    const at = caretOffset();
    const sel = getSelection();
    if (at < 0 || !sel.isCollapsed) return closeCard();
    const hit = merged.find((x) => at >= x.start && at <= x.end);
    hit ? showCard(hit) : closeCard();
  }

  const onInput = () => { closeCard(); schedule(); };
  const onDocDown = (e) => { if (card && !card.contains(e.target) && !root.contains(e.target)) closeCard(); };
  const onKey = (e) => { if (e.key === "Escape") closeCard(); };
  root.addEventListener("input", onInput);
  root.addEventListener("click", onClick);
  document.addEventListener("pointerdown", onDocDown);
  document.addEventListener("keydown", onKey);
  root.spellcheck = false; // ours replaces the browser's
  kv.onChange((key) => key === "settings" && schedule());
  schedule.flush();

  return {
    refresh: () => schedule.flush(),
    issues: () => merged,
    text: () => extract(root).text,
    setAiIssues(list) { aiIssues = list || []; return schedule.flush(); },
    showIssue(issue) { rangeFor(map, issue.start, issue.end)?.startContainer.parentElement?.scrollIntoView({ block: "center", behavior: "smooth" }); showCard(issue); },
    /** Apply every first suggestion, last to first so earlier offsets stay valid. One undo step each. */
    async fixAll() {
      // A fix can reveal another slip ("teh the" → "the the"), so take up to three passes.
      for (let pass = 0; pass < 3; pass++) {
        if (!this.fixPass()) break;
        await schedule.flush();
      }
    },
    fixPass() {
      const list = merged.filter((x) => x.replacements.length && x.rule !== "filler" && x.rule !== "passive-voice").sort((a, b) => b.start - a.start);
      let lastStart = Infinity;
      for (const issue of list) {
        if (issue.end > lastStart) continue;
        const range = rangeFor(map, issue.start, issue.end);
        if (!range) continue;
        const sel = getSelection();
        root.focus(); sel.removeAllRanges(); sel.addRange(range);
        document.execCommand("insertText", false, issue.replacements[0]);
        lastStart = issue.start;
        map = extract(root); // offsets before this point are unchanged, nodes may not be
      }
      return lastStart !== Infinity;
    },
    destroy() {
      root.removeEventListener("input", onInput);
      root.removeEventListener("click", onClick);
      document.removeEventListener("pointerdown", onDocDown);
      document.removeEventListener("keydown", onKey);
      names.forEach((n) => supportsHighlights && CSS.highlights.delete(n));
      closeCard();
    },
  };
}
