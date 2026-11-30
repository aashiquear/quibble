//! The whole WASM surface is one function. See `quibble_core::rpc` for the methods.

use wasm_bindgen::prelude::*;

/// `call("check", "{\"text\":\"…\"}")` → `{"ok": …}` or `{"error": "…"}`.
#[wasm_bindgen]
pub fn call(method: &str, params_json: &str) -> String {
    quibble_core::call(method, params_json)
}
