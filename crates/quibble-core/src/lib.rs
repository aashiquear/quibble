//! # quibble-core
//!
//! The shared brain of Quibble. Pure Rust, no I/O, no clock, no threads — so the
//! same code runs natively (desktop, iOS, Android) and as WebAssembly (browser
//! extension, web UI).
//!
//! * [`check`] — spelling (Hunspell dictionary via `spellbook`) and rule-based grammar/style
//! * [`analyze`] — overall score, readability, tone mix, vocabulary, AI-likeness estimate
//! * [`llm`] — prompts, request building and reply parsing for Ollama / OpenAI-compatible / Anthropic
//! * [`models`] — Ollama model recommender
//! * [`notebook`] — notebook file format and ruled-paper geometry
//! * [`docs`] — Word / PDF / Markdown / HTML import
//! * [`habits`] — on-device writing-habit statistics
//! * [`rpc`] — the single `call(method, json)` entry point every host exposes

pub mod analyze;
pub mod check;
pub mod docs;
pub mod habits;
pub mod help;
pub mod llm;
pub mod models;
pub mod notebook;
pub mod rpc;
pub mod text;

pub use rpc::call;
