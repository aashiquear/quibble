# Architecture

## One core, three ways to reach it

```
                         ┌────────────────────────────────────────────┐
                         │  quibble-core  (pure Rust, no I/O, no clock) │
                         │  check · analyze · llm · models · notebook   │
                         │  docs · habits · help ·  rpc::call(m, json)  │
                         └───────────────┬────────────────────────────┘
              ┌──────────────────────────┼───────────────────────────┐
     WebAssembly (quibble-wasm)   Tauri command `core_call`     HTTP POST /rpc
              │                          │                           │
   ┌──────────┴──────────┐    ┌──────────┴───────────┐    ┌──────────┴─────────┐
   │ Chrome/Edge extension│    │ Desktop + iOS/Android │    │ quibble-server     │
   │  background.js       │    │  apps/quibble-app     │    │ (preview / dev)    │
   │  content.js          │    │  + overlay pop-up     │    │                    │
   └──────────┬──────────┘    └──────────┬───────────┘    └──────────┬─────────┘
              └──────────────────────────┴───────────────────────────┘
                              ui/  (shared interface)
                    index.html · notebook.html · overlay.html
```

`ui/js/platform.js` is the only file that knows which host it is in. It exposes:

| Function | Extension | App (Tauri) | Web preview |
|---|---|---|---|
| `core(method, params)` | WASM in the page | `invoke("core_call")` | `fetch("/rpc")` (or WASM if built) |
| `http(request)` | `fetch` (host permissions bypass CORS) | `invoke("http_fetch")` → Rust | `fetch("/http")` → Rust |
| `kv.get/set/delete` | `chrome.storage.local` | JSON files in the app data folder | IndexedDB |
| `googleSignIn()` | `chrome.identity.launchWebAuthFlow` | loopback + PKCE in Rust | unavailable |
| `saveFile()` | download | native save dialog | download |

## Why the core does no I/O

`llm.rs` *builds* an HTTP request (`{url, method, headers, body}`) and *parses* a
response body; it never opens a socket. Whoever hosts the core performs the request.
That gives one set of prompts and one parser for Ollama, OpenAI-compatible and
Anthropic APIs on every platform, lets the core compile to `wasm32-unknown-unknown`
without feature flags for networking, and makes the AI layer unit-testable with
plain strings. The same idea applies to time and randomness: callers pass `now` and
`date`, so the core is deterministic.

## The RPC surface

Everything is `call(method: &str, params_json: &str) -> String`, returning
`{"ok": …}` or `{"error": "…"}`. Methods (see `crates/quibble-core/src/rpc.rs`):

```
check  analyze  suggest  apply  apply_all  merge_issues
habits.record  habits.summary
tones  llm.request  llm.parse  llm.models_request  llm.parse_models
models.catalog  models.recommend
doc.extract  html.to_text
notebook.new  notebook.normalize  notebook.add_section  notebook.add_page
notebook.paper_metrics  notebook.to_markdown  notebook.search
help  version
```

Offsets crossing this boundary are **UTF-16 code units**, because every consumer is
JavaScript. Inside the core they are UTF-8 bytes (`text::Utf16Map` converts).

## Checking pipeline

1. `text::tokenize` — words, spaces, punctuation; URLs, e-mails, `snake_case`, paths
   and anything with digits become `Other` tokens that are never spell-checked.
2. `check::check` — spelling via `spellbook` (a pure-Rust Hunspell implementation) with
   the bundled en-US dictionary plus the user's words; word-pair rules (repeated word,
   a/an, passive voice); phrase table (confusions, wordy phrases, clichés); spacing and
   punctuation; sentence-level rules. Overlaps are resolved by priority
   (grammar > spelling > punctuation > clarity > style).
3. Optional **AI deep check** — `llm::build_request("proofread")` asks the model for
   JSON `{issues:[{quote, replacement, kind, explanation}]}`. `parse_proofread` finds
   each `quote` in the text to get offsets (models are bad at counting characters, good
   at quoting). `merge_issues` lets AI findings replace overlapping local ones.

## Underlines without touching the page

Both the extension and the app UI paint underlines with the **CSS Custom Highlight
API**: ranges are registered under names like `quibble-spelling`, and
`::highlight(quibble-spelling)` styles them. No wrapper `<span>`s are inserted, so
rich-text editors (Gmail, Outlook, LinkedIn…) do not see their DOM change and undo
stacks stay intact.

`<textarea>` and `<input>` cannot hold ranges, so `content.js` lays an invisible
mirror element exactly over the field (same font, padding, wrap width and scroll
offset) and registers the ranges on the mirror's text node. The text is transparent;
only the underline shows.

Replacements go through `document.execCommand("insertText")`, the browser's own
editing pipeline: frameworks see ordinary input events and `Ctrl+Z` works.

## Ruled paper

`notebook::paper_metrics(paper)` is the single source of truth:

```
line_height = line_gap
font_size   = round(0.6 × line_gap)
rule_offset = round(0.5 × line_gap + 0.46 × font_size)   # just under the baseline
top_padding = 2 × line_gap
```

`notebook.css` sets `line-height: var(--gap)` on every block, gives headings a
line-height of exactly `2 × gap`, removes all block margins, and draws the rules as a
repeating gradient offset by `rule_offset`. Changing the gap re-flows the text and the
rules together. `tests/e2e/notebook.py` measures real baselines against rule positions
at several gaps.

Ink and floating items (stickies, stickers, images) live in a fixed 816-px-wide
logical page and are scaled to the screen; typed text re-flows at a readable size.
On a narrow screen, therefore, ink keeps its place on the *page* rather than following
particular words.

## Notebook storage

```
kv "notebooks"        → [{id, title, storage: "local"|"drive", file_id, updated}]
kv "notebook:<id>"    → the notebook JSON (always kept, even for Drive notebooks)
Drive  Quibble/<title>.quibble.json   (when storage = "drive")
```

Autosave is debounced 1.5 s and flushed on page hide. Opening a Drive notebook loads
both copies and keeps whichever has the later `updated` stamp.

## Extension specifics

- **Service worker** (`background.js`, ES module): hosts the WASM core for content
  scripts, makes AI calls, owns context menus, shortcuts and the side panel.
- **Ollama and CORS**: Ollama answers 403 to `chrome-extension://` origins. A dynamic
  `declarativeNetRequest` rule rewrites the `Origin` header on requests *initiated by
  this extension* to the Ollama server.
- **Side panel** is `ui/index.html?panel=1`; the notebook is the same panel navigated
  to `ui/notebook.html?panel=1`, or a full tab.
- **Permissions**: `<all_urls>` (to check text boxes anywhere and to fetch pages you
  give it as sources), `storage`, `unlimitedStorage`, `sidePanel`, `contextMenus`,
  `identity` (Google sign-in), `declarativeNetRequestWithHostAccess`.

## Desktop specifics

`overlay.rs` implements the system-wide pop-up through the clipboard (copy → analyse →
paste), which works in every application without per-app integration and restores the
user's clipboard afterwards. `watcher.rs` defines the `TextWatcher` trait that a
per-OS accessibility backend would implement for live underlining inside other apps.
