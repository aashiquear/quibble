# Setting up Quibble

## 1. Tools you need

| For | Install |
|---|---|
| Everything | [Rust](https://rustup.rs) (stable) |
| Browser extension | `rustup target add wasm32-unknown-unknown` and `cargo install wasm-pack` |
| Desktop app | `cargo install tauri-cli --version "^2"` plus your OS's WebView packages (below) |
| Android | Android Studio, SDK + NDK, then `rustup target add aarch64-linux-android armv7-linux-androideabi i686-linux-android x86_64-linux-android` |
| iOS | A Mac with Xcode, then `rustup target add aarch64-apple-ios aarch64-apple-ios-sim` |
| End-to-end tests (optional) | Python 3, `pip install playwright`, Chrome |

**Linux desktop packages** (Debian/Ubuntu names):

```bash
sudo apt install libwebkit2gtk-4.1-dev build-essential curl wget file libxdo-dev \
                 libssl-dev libayatana-appindicator3-dev librsvg2-dev
```

Windows needs the WebView2 runtime (already present on Windows 11) and the MSVC build
tools. macOS needs the Xcode command-line tools.

## 2. Try it without installing anything

```bash
cargo run -p quibble-server            # http://127.0.0.1:4777
cargo run -p quibble-server -- --port 5000 --ui ui
```

The server listens on loopback only and refuses cross-origin requests.

## 3. Browser extension (Chrome and Edge)

```bash
scripts/build-extension.sh             # Windows: scripts\build-extension.ps1
```

Then open `chrome://extensions` (or `edge://extensions`), switch on **Developer mode**,
press **Load unpacked** and choose `dist/extension`. Click the librarian icon to open
the side bar. `Alt+Shift+Q` opens it from the keyboard.

- The notebook opens inside the side bar (drag the bar's edge to widen it — browsers do
  not let an extension set the width) or in a full tab via **Open in a tab ↗**.
- PDF import in the extension is off by default. To try it:
  `QUIBBLE_WASM_FEATURES=pdf scripts/build-extension.sh`.

## 4. Desktop app

```bash
cd apps/quibble-app
cargo tauri dev        # run
cargo tauri build      # make an installer
```

**System-wide pop-up:** select text in any application and press **Ctrl+Shift+Q**
(**⌘+Shift+Q** on macOS), or use the tray icon → *Check selected text*.

- macOS asks for *Accessibility* permission the first time (System Settings → Privacy &
  Security → Accessibility) because Quibble sends copy/paste keystrokes.
- Linux/Wayland: Quibble cannot send keystrokes to other apps, so it reads whatever text
  is highlighted. Some apps do not share their highlighted text; in those, press Ctrl+C
  first and then the shortcut. If Quibble picks the wrong one, the pop-up has a
  **Use copied text instead** / **Use highlighted text instead** link. **Replace** puts
  the corrected text on the clipboard and you paste it with Ctrl+V.

## 5. Phone and tablet

```bash
cd apps/quibble-app
cargo tauri android init && cargo tauri android dev
cargo tauri ios init && cargo tauri ios dev          # on a Mac
```

A phone cannot reach an Ollama running on `localhost` of your computer. Either:

- use a cloud model (Settings → AI), or
- start Ollama on the computer with `OLLAMA_HOST=0.0.0.0` and set the server address in
  Quibble to `http://<computer's LAN IP>:11434`. Only do this on a network you trust.

## 6. Connect an AI model

### Ollama on this computer (private)

1. Install from <https://ollama.com>.
2. Quibble → **Settings → Recommend a model**. Copy the `ollama pull …` line into a terminal.
3. Press **Use this model**, then **Test connection**.

**Extension and "403":** Ollama rejects browser-extension origins by default. Quibble
rewrites the `Origin` header on its own requests so this normally just works. If you
still see 403 (for example with a remote Ollama behind a proxy), allow the extension
explicitly and restart Ollama:

```bash
# macOS
launchctl setenv OLLAMA_ORIGINS "chrome-extension://*"
# Linux (systemd): add under [Service] via `systemctl edit ollama`
Environment="OLLAMA_ORIGINS=chrome-extension://*"
# Windows: add a user environment variable OLLAMA_ORIGINS = chrome-extension://*
```

### Ollama cloud

Run `ollama signin`, then pick a cloud model — its tag contains `cloud` (the recommender
lists one; <https://ollama.com/search?c=cloud> has the current set). It runs through your local Ollama app, so no other setting changes.
To call Ollama's hosted API directly instead, set the server address to
`https://ollama.com` and paste an Ollama API key.

### Any other cloud API

**Settings → AI → Provider**

| Provider | Server address | Notes |
|---|---|---|
| OpenAI-compatible | `https://api.openai.com/v1`, `https://openrouter.ai/api/v1`, `http://localhost:1234/v1` (LM Studio)… | key + exact model name |
| Anthropic | leave blank | key + model name |

Keys are stored on the device (`chrome.storage.local` / the app's data folder) and are
sent only to the address you entered.

### Refreshing the model list

The recommender reads `crates/quibble-core/data/models.json`. Models change monthly —
edit that file and rebuild, no code changes needed.

## 7. Google Drive

Quibble has no server, so it uses **your own** OAuth client. One-time, about five minutes:

1. <https://console.cloud.google.com> → create a project → **APIs & Services → Library**
   → enable **Google Drive API**.
2. **OAuth consent screen** → External → add yourself as a test user. Scope:
   `…/auth/drive.file`.
3. **Credentials → Create credentials → OAuth client ID**:
   - **Extension:** type *Web application*. Add the redirect URI shown in Quibble →
     Settings → Google Drive (it looks like `https://<extension-id>.chromiumapp.org/`).
   - **Desktop app:** type *Desktop app*. Copy both the client ID and the client secret.
4. Paste into Quibble → **Settings → Google Drive** → **Connect**.

Notebooks are saved as `<name>.quibble.json` in a `Quibble` folder; drafts are saved as
Google Docs. On another device, open the notebook menu (⋯) → **Open from Google Drive…**.

Two devices editing the same notebook at once: the last save wins. Quibble keeps a
local copy and prefers whichever copy was edited most recently when you open it.

Sign-in on iOS/Android is not wired up yet (see the roadmap).

## 8. Tests

```bash
cargo test --workspace                 # core + native
python3 tests/e2e/studio.py            # UI, needs the dev server running
python3 tests/e2e/notebook.py
python3 tests/e2e/extension_content.py
```
