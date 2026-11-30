# Third-party material bundled in this repository

| What | Where | Licence |
|---|---|---|
| English Hunspell dictionary (`dictionary-en`, from SCOWL) | `crates/quibble-core/dict/` | MIT and BSD — see `crates/quibble-core/dict/LICENSE-dictionary` |
| Temml (LaTeX → MathML) | `ui/vendor/temml.min.js`, `Temml-Local.css`, `Temml.woff2` | MIT — see `ui/vendor/LICENSE-temml` |

Rust crates are pulled from crates.io at build time; run `cargo tree` to list them.
Notable ones: `spellbook` (MPL-2.0, spell checking), `pdf-extract` (MIT), `zip` (MIT), `quick-xml` (MIT),
`tauri` (MIT/Apache-2.0), `enigo` (MIT), `arboard` (MIT/Apache-2.0).
