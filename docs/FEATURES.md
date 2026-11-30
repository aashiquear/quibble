# Features, and where they came from

Before building, the popular tools were surveyed (November 2026) to see what people
expect from a grammar checker, a writing assistant and a notebook. This is the
resulting checklist.

✅ built and exercised · 🧪 built, not yet run on a real device · 🗺 on the roadmap

## Grammar and spell checking

What the category leaders offer: real-time spelling, grammar and punctuation flags
with click-to-fix; tone detection; one-click rewrites; a personal dictionary; clarity
and conciseness suggestions; weekly writing statistics; AI-text detection; plagiarism
checking; brand/style guides; many languages.

| Feature | Quibble |
|---|---|
| Underlines while typing, click for a fix card | ✅ |
| Spelling with suggestions, personal dictionary | ✅ |
| Grammar, punctuation, wordiness, redundancy, clichés | ✅ rule-based, English |
| Picky mode (filler, passive voice, long sentences) | ✅ |
| Turn individual rules off; never-check site list | ✅ |
| Fix all (multi-pass, undoable) | ✅ |
| AI deep check through your own model | ✅ logic · 🧪 against a live model |
| Overall score, issue counts by kind | ✅ |
| Tone detection (8 tones) | ✅ heuristic |
| Readability, sentence rhythm, vocabulary, reading time | ✅ |
| AI-likeness percentage | ✅ heuristic — see note below |
| Writing habits and streaks | ✅ |
| Works in text areas, inputs, contenteditable editors | ✅ harness · 🧪 real sites |
| Skips passwords, payment fields, code editors | ✅ |
| Google Docs / Word Online in-page underlines | 🗺 canvas editors; use the side bar |
| Plagiarism check | 🗺 needs a web index; out of scope for a local tool |
| Languages other than English | 🗺 drop in other Hunspell dictionaries + rule tables |

### About the AI-likeness number

It is computed locally from style signals: how uniform sentence lengths are, stock
phrases that language models overuse, contraction rate, em-dash and triplet-list
frequency, and the presence of typos. It needs at least 60 words. Commercial
detectors are known to mislabel human writing, and this heuristic is simpler than
those. Use it as a prompt to re-read a stiff paragraph — never as evidence about who
wrote something. The UI repeats this next to the number.

## Writing assistance

| Feature | Quibble |
|---|---|
| Rewrite selection in a tone (12 presets + free-form instruction) | ✅ |
| Draft from a prompt, with format / tone / length | ✅ logic · 🧪 live model |
| Ground a draft in uploaded files (docx, pdf, md, txt, html) | ✅ (PDF in the app; opt-in in the extension) |
| Ground a draft in a web page | ✅ |
| Outline first | ✅ |
| Idea / writing-prompt generator (with offline fallback) | ✅ |
| Re-voice a draft with tone chips, keep versions side by side | ✅ |
| Copy · Save to device · Save to Google Drive · Send to notebook | ✅ · ✅ · 🧪 · ✅ |
| Local model (Ollama), Ollama cloud, OpenAI-compatible, Anthropic | ✅ request/response shapes tested |
| Model recommender by RAM / GPU memory | ✅ |
| Streaming output | 🗺 |
| Citations / source finder | 🗺 |

## Notebook

What note apps offer: a notebook → section → page hierarchy; ruled, squared, dotted
and specialist paper templates in several colours; pen, pencil, highlighter, eraser
and lasso; pressure-sensitive stylus input; sticky notes and stickers; images; tags;
search; handwriting and maths conversion; cloud sync.

| Feature | Quibble |
|---|---|
| Notebooks → chapters → pages; rename, reorder, delete | ✅ |
| Paper: ruled, graph, dotted, Cornell, legal pad, blank; 5 colours | ✅ |
| Text sits on the rules; changing the gap re-flows it | ✅ measured in tests |
| Rich text: headings, bold/italic/underline/strike, lists, alignment, colour, highlight, quote | ✅ |
| Free drawing: pen, pencil, highlighter, eraser, colours, width, undo/redo | ✅ mouse · 🧪 stylus/touch hardware |
| Stylus pressure, palm rejection ("Finger draws" toggle) | 🧪 |
| Sticky notes (5 colours), stickers, images — drag, resize, restack | ✅ |
| Paste or drop images | ✅ |
| Maths (LaTeX → MathML via Temml), symbol palette | ✅ |
| Live spelling/grammar + AI assistant inside the notebook | ✅ |
| Search within a notebook | ✅ |
| Export Markdown / notebook file; import | ✅ |
| Autosave to device or Google Drive; open from Drive on another device | ✅ device · 🧪 Drive |
| Opens in the side bar, a tab, a desktop window, on phones | ✅ web · 🧪 others |
| Lasso select, shapes, ruler | 🗺 |
| Handwriting → text, handwritten maths → LaTeX | 🗺 |
| Audio recording, tags, page templates gallery | 🗺 |
| Real-time collaboration | 🗺 |

## Sources consulted

- Grammarly feature overview — <https://www.grammarly.com/features>
- Grammarly's AI features in 2026 — <https://autogpt.net/what-are-grammarlys-ai-features/>
- Grammarly redesign and AI detector — <https://techcrunch.com/2025/08/18/grammarly-gets-a-design-overhaul-multiple-ai-features>
- QuillBot vs LanguageTool — <https://quillbot.com/blog/quillbot-tools/quillbot-vs-languagetool/>
- LanguageTool alternatives comparison table — <https://quillbot.com/blog/?p=79238>
- OneNote vs Notability — <https://clickup.com/blog/onenote-vs-notability/>
- Goodnotes vs Notability (paper templates) — <https://thesweetsetup.com/articles/goodnotes-vs-notability-a-comparison-of-the-best-note-taking-apps/>
- Goodnotes vs Notability tool table — <https://paperlike.com/blogs/paperlikers-insights/app-review-goodnotes-vs-notability>
- Ollama models by hardware (Nov 2026) — <https://localaimaster.com/blog/best-ollama-models>
- Local models for writing by memory tier — <https://www.promptquorum.com/local-llms/best-local-llms-for-creative-writing>
