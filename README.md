<p align="center"><img src="assets/quibble.svg" width="140" alt="Quibble, a cheerful old librarian with a pencil in her bun"></p>

<h1 align="center">Quibble</h1>
<p align="center"><em>Your slightly fussy writing librarian.</em><br>
Spelling, grammar, tone, drafting and notebooks — everywhere you type, with <strong>your own AI</strong>.</p>

---

Quibble is an open-source writing assistant built around one Rust core that runs in
five places:

| Where | What you get |
|---|---|
| **Chrome / Edge extension** | Underlines as you type on any site, click-to-fix cards, tone rewrites on selected text, a side bar for drafting, scores and the notebook |
| **Desktop app** (Windows · macOS · Linux) | Write, Check (Word / PDF / Markdown files), Ideas, Habits, Notebook — plus a system-wide pop-up for text selected in *any* app |
| **Phone and tablet app** (iOS · Android) | The same Write / Check / Ideas / Habits / Notebook screens, touch and stylus ready |
| **Notebook** (all of the above) | Chapters and pages, ruled/graph/dotted paper where text sits on the lines, drawing, sticky notes, stickers, images, maths |
| **Local preview** | `cargo run -p quibble-server` and open a browser — nothing to install |

The AI is whatever you point it at: **Ollama on your own machine** (nothing leaves it),
Ollama cloud, any OpenAI-compatible API, or the Anthropic API. Spelling, grammar
rules, scores and habit tracking need no AI at all and never leave the device.

## Try it in two minutes

```bash
git clone https://github.com/YOUR_USERNAME/quibble && cd quibble
cargo run -p quibble-server        # → http://127.0.0.1:4777
```

Open the address, go to **Check**, type something wrong. Then **Settings → Recommend a
model** to connect Ollama. The notebook is the 📓 button.

## Build the real things

| Target | Command | Output |
|---|---|---|
| Tests | `cargo test --workspace` | — |
| Browser extension | `scripts/build-extension.sh` | `dist/extension` → *Load unpacked* in `chrome://extensions` or `edge://extensions` |
| Desktop app | `cd apps/quibble-app && cargo tauri dev` (or `build`) | installer in `src-tauri/target/release/bundle` |
| Android | `cd apps/quibble-app && cargo tauri android init && cargo tauri android dev` | APK / AAB |
| iOS (needs a Mac) | `cd apps/quibble-app && cargo tauri ios init && cargo tauri ios dev` | Xcode project |

Prerequisites and troubleshooting: **[docs/SETUP.md](docs/SETUP.md)**.

## What it does

**Checks as you type** — spelling (Hunspell dictionary), about 80 grammar, punctuation and
clarity rules, optional *Picky mode* (filler words, passive voice, long sentences),
personal dictionary, per-rule off switch, *Fix all*, and an **AI deep check** that asks
your model for a careful proofread and anchors its findings back into your text.

**Rewrites in a tone** — select text, pick Formal, Friendly, Confident, Diplomatic,
Shorter, Simpler, Academic… or type your own instruction. Nothing changes until you
press *Replace*; `Ctrl+Z` brings the original back.

**Drafts from a prompt** — describe what you need, attach Word/PDF/Markdown/text files
or paste a web address, and get a first draft grounded in them. Then: *Copy*, *Save to
device*, *Save to Google Drive* (as an editable Google Doc), *Send to notebook*, or
re-voice it with the tone chips.

**Scores** — overall quality, eight tone bars (formal, casual, confident, friendly,
academic, persuasive, empathetic, direct), Flesch readability and grade level,
sentence rhythm, vocabulary variety, reading and speaking time, and an **AI-likeness
estimate** (clearly labelled as a rough stylistic guess — see the note in
[docs/FEATURES.md](docs/FEATURES.md)).

**Writing habits** — streak, words checked, average score, the slips you make most,
words you keep misspelling, and tips. Stored on the device only.

**Notebooks** — notebook → chapters → pages. Ruled, graph, dotted, Cornell, legal-pad
or blank paper in five colours. *Line-height is the rule gap*, so text always sits on
the lines and re-flows when you drag the gap slider. Pen, pencil, highlighter and
eraser with mouse, finger or pressure-sensitive stylus (with palm rejection). Sticky
notes, stickers, images you can drag and resize, LaTeX maths, a symbol palette, search,
Markdown export, live spell/grammar underlines and the AI assistant. Pick *This device*
or *Google Drive* once per notebook; after that it autosaves, and Drive notebooks open
on every device signed in to the same Google account.

**Ollama model recommender** — tell it your memory and it suggests a fast "everyday"
model and a stronger "drafting" model, with the exact `ollama pull` line.

**Looks** — quiet greens and library-lamp yellows, light/dark that follows the system
(or pin one), and an adjustable see-through pop-up.

## How it is put together

```
crates/quibble-core     pure Rust, no I/O: checker, scores, prompts, notebook model, file import
crates/quibble-wasm     the core as WebAssembly (extension + web)
crates/quibble-native   native I/O: HTTP, disk store, Google sign-in, memory detection
crates/quibble-server   tiny local server for preview and development
ui/                     the shared interface (plain ES modules, no build step, no framework)
extension/              Chrome/Edge MV3: content script, service worker, manifest
apps/quibble-app/       Tauri 2 shell for desktop + iOS + Android, and the system-wide pop-up
```

Every surface calls the same `core(method, json)` function; only *how* that call
travels differs (WebAssembly, a Tauri command, or HTTP). Details and diagrams:
**[docs/ARCHITECTURE.md](docs/ARCHITECTURE.md)**.

## Status — read this before you rely on it

This is a v0.1 framework. What has and has not been exercised:

| Part | State |
|---|---|
| Rust core, native helpers, dev server | ✅ compiles; 31 unit tests pass (`cargo test --workspace`) |
| Shared UI (Write/Check/Ideas/Habits/Settings/Help, Notebook) | ✅ driven end-to-end in headless Chrome against the dev server (`tests/e2e`) |
| Extension content script (underlines, cards, rewrite bubble, privacy skips) | ✅ tested in a harness page with stubbed `chrome.*` APIs |
| Extension as a packaged MV3 extension (service worker, side panel, WASM) | 🧪 written, **not yet loaded in a real browser** — the WASM target was unavailable where this was authored |
| Tauri desktop app and system-wide pop-up | 🧪 written against Tauri 2 APIs (names checked against the crate sources), **not yet compiled** — needs WebKitGTK/WebView2 |
| iOS / Android | 🧪 same shell; requires `tauri ios/android init` on your machine |
| AI calls | ✅ request/response shapes unit-tested for all three providers; 🧪 not run against a live model here |
| Google Drive | 🧪 written; needs your own OAuth client ID to try |

Known limits are listed in **[docs/ROADMAP.md](docs/ROADMAP.md)** — the big ones: Google
Docs draws on a canvas so in-page underlines don't work there (use the side bar);
live underlining *inside other desktop apps* is scaffolded but not implemented (the
selection shortcut is what works today); English only.

## Privacy

- No account, no telemetry, no Quibble server.
- Local checks never leave the device. AI features send the text you act on to the
  model **you** configured, and nowhere else.
- Password and payment fields, code editors and sites on your block list are never read.
- Google Drive uses your own OAuth client and the narrow `drive.file` scope (Quibble
  sees only files it created).

## Licence

MIT. Bundled third-party material is listed in [THIRD_PARTY.md](THIRD_PARTY.md).
"Quibble" is a working name — check it is free before publishing to a store.
