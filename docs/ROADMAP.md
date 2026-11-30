# Roadmap and known limits

## First things to do after cloning

1. `scripts/build-extension.sh`, load it in Chrome and Edge, and walk through
   Gmail, Outlook web, LinkedIn, a GitHub comment box and a plain `<textarea>`.
   The content script was tested in a harness, not yet on live sites; expect to tune
   `editableRoot()` and the mirror for individual editors.
2. `cd apps/quibble-app && cargo tauri dev`. The Rust glue was written against
   Tauri 2.12 / enigo 0.3 / arboard 3 with API names checked against the crate
   sources, but it has not been through the compiler. Fix whatever it reports.
3. Run a real model through **Settings → Test connection**, then a deep check and a
   draft. Small models sometimes return malformed JSON for the deep check; the
   recommender's "everyday" pick is chosen to avoid that.
4. Create a Google OAuth client and try Drive save / open-on-another-device.

## Known limits

| Area | Limit | Way forward |
|---|---|---|
| Google Docs | Text is drawn on a canvas; there is no DOM text to underline | Use the side bar; longer term, a Docs add-on |
| Word Online / Microsoft 365 | Complex editor with its own spell-check layer; untested | Test and special-case, or an Office add-in |
| Other desktop apps, live | Only the selection shortcut works; no as-you-type underlines | Implement `TextWatcher` per OS (`watcher.rs` has the API map) |
| Wayland | Synthetic copy/paste may be blocked by the compositor | Portal-based input, or the accessibility route above |
| Side bar width | Browsers do not let an extension resize the side panel | The user drags it; the layout adapts; "Open in a tab" is one click |
| Mobile + Drive | OAuth loopback flow is not suitable on iOS/Android | Platform sign-in plugin with a mobile OAuth client |
| Mobile + local Ollama | A phone cannot reach the computer's `localhost` | LAN address or cloud model (see SETUP) |
| PDF in the extension | The PDF stack is unverified on WASM, so it is feature-gated off | Verify `pdf-extract` on wasm32 or switch to a WASM-first PDF parser |
| Language | English only | Bundle more Hunspell dictionaries; move rule tables to data files per language |
| Grammar depth | Rule-based checks catch common slips, not everything | The AI deep check covers the rest; add rules over time |
| AI-likeness | A heuristic, not a detector | Keep it labelled as such |
| Drive conflicts | Last save wins | Per-page merge using `updated` stamps |
| Ink on narrow screens | Ink is anchored to the page, typed text re-flows | Optional fixed-layout (zoomable) page mode |
| Streaming | AI replies arrive whole | Stream through the host and append |
| Browsers | Chrome and Edge (MV3, side panel, Highlight API) | Firefox: sidebar API + MV3 differences; Safari: separate packaging |

## Ideas

- Lasso selection, shapes and a ruler in the notebook
- Handwriting recognition and handwritten-maths → LaTeX
- Snippets / text expander and a style guide (preferred terms) per user
- Per-site tone goals ("LinkedIn: confident, concise")
- Weekly habits digest
- Plagiarism / citation finder through an optional search provider
