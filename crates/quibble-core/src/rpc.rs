//! One string-in, string-out entry point. The WASM build, the Tauri app and the
//! dev server all expose exactly this, so the UI talks to the core the same way everywhere.

use crate::{analyze, check, docs, habits, help, llm, models, notebook};
use base64::Engine;
use serde::de::DeserializeOwned;
use serde_json::{json, Value};

fn arg<T: DeserializeOwned + Default>(p: &Value, key: &str) -> Result<T, String> {
    match p.get(key) {
        None | Some(Value::Null) => Ok(T::default()),
        Some(v) => serde_json::from_value(v.clone()).map_err(|e| format!("bad “{key}”: {e}")),
    }
}

fn text(p: &Value) -> String {
    p.get("text")
        .and_then(|t| t.as_str())
        .unwrap_or("")
        .to_string()
}

fn num(p: &Value, key: &str) -> f64 {
    p.get(key).and_then(|t| t.as_f64()).unwrap_or(0.0)
}

fn st(p: &Value, key: &str) -> String {
    p.get(key)
        .and_then(|t| t.as_str())
        .unwrap_or("")
        .to_string()
}

fn to<T: serde::Serialize>(v: T) -> Result<Value, String> {
    serde_json::to_value(v).map_err(|e| e.to_string())
}

pub fn dispatch(method: &str, p: &Value) -> Result<Value, String> {
    match method {
        "version" => Ok(
            json!({ "name": "Quibble", "version": env!("CARGO_PKG_VERSION"), "pdf": cfg!(feature = "pdf") }),
        ),

        // --- checking and scores
        "check" => to(check::check(
            &text(p),
            &arg::<check::CheckOptions>(p, "options")?,
        )),
        "analyze" => to(analyze::analyze(
            &text(p),
            &arg::<check::CheckOptions>(p, "options")?,
        )),
        "suggest" => to(check::suggest(&st(p, "word"))),
        "apply" => Ok(json!(check::apply(
            &text(p),
            num(p, "start") as usize,
            num(p, "end") as usize,
            &st(p, "replacement")
        ))),
        "apply_all" => Ok(json!(check::apply_all(
            &text(p),
            &arg::<Vec<check::Issue>>(p, "issues")?
        ))),
        "merge_issues" => to(llm::merge_issues(arg(p, "local")?, arg(p, "ai")?)),

        // --- habits
        "habits.record" => {
            let h: habits::Habits = arg(p, "habits")?;
            let a = analyze::analyze(&text(p), &arg::<check::CheckOptions>(p, "options")?);
            to(habits::record(h, &a, &st(p, "date")))
        }
        "habits.summary" => to(habits::summary(
            &arg::<habits::Habits>(p, "habits")?,
            &arg::<Vec<String>>(p, "dates")?,
        )),

        // --- AI
        "tones" => to(llm::TONES),
        "llm.request" => to(llm::build_request(
            &arg::<llm::AiSettings>(p, "settings")?,
            &st(p, "task"),
            p.get("params").unwrap_or(&Value::Null),
        )?),
        "llm.parse" => llm::parse_reply(
            &arg::<llm::AiSettings>(p, "settings")?,
            &st(p, "task"),
            p.get("params").unwrap_or(&Value::Null),
            &st(p, "body"),
        ),
        "llm.models_request" => to(llm::models_request(&arg::<llm::AiSettings>(p, "settings")?)),
        "llm.parse_models" => to(llm::parse_models(
            &arg::<llm::AiSettings>(p, "settings")?,
            &st(p, "body"),
        )?),
        "models.catalog" => to(models::catalog()),
        "models.recommend" => to(models::recommend(&arg::<models::Machine>(p, "machine")?)),

        // --- files
        "doc.extract" => {
            let bytes = base64::engine::general_purpose::STANDARD
                .decode(st(p, "base64"))
                .map_err(|_| "The file could not be decoded.".to_string())?;
            to(docs::extract(&st(p, "name"), &bytes)?)
        }
        "html.to_text" => Ok(json!(docs::html_to_text(&st(p, "html")))),

        // --- notebook
        "notebook.new" => to(notebook::new_notebook(
            &st(p, "title"),
            p.get("paper")
                .and_then(|v| serde_json::from_value(v.clone()).ok()),
            num(p, "now"),
        )),
        "notebook.normalize" => to(notebook::normalize(arg(p, "notebook")?, num(p, "now"))),
        "notebook.add_section" => {
            let mut nb: notebook::Notebook = arg(p, "notebook")?;
            let id = notebook::add_section(&mut nb, &st(p, "title"), num(p, "now"));
            Ok(json!({ "notebook": nb, "id": id }))
        }
        "notebook.add_page" => {
            let mut nb: notebook::Notebook = arg(p, "notebook")?;
            let id = notebook::add_page(
                &mut nb,
                &st(p, "section_id"),
                &st(p, "title"),
                num(p, "now"),
            )?;
            Ok(json!({ "notebook": nb, "id": id }))
        }
        "notebook.paper_metrics" => to(notebook::paper_metrics(
            &arg::<notebook::Paper>(p, "paper")?,
            num(p, "page_height") as f32,
        )),
        "notebook.to_markdown" => Ok(json!(notebook::to_markdown(&arg(p, "notebook")?))),
        "notebook.search" => to(notebook::search(&arg(p, "notebook")?, &st(p, "query"))),

        "help" => Ok(help::topics()),
        other => Err(format!("unknown method “{other}”")),
    }
}

/// JSON in, JSON out: `{"ok": …}` or `{"error": "…"}`. Never panics on bad input.
pub fn call(method: &str, params_json: &str) -> String {
    let params: Value = if params_json.trim().is_empty() {
        Value::Null
    } else {
        serde_json::from_str(params_json).unwrap_or(Value::Null)
    };
    match dispatch(method, &params) {
        Ok(v) => json!({ "ok": v }).to_string(),
        Err(e) => json!({ "error": e }).to_string(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn rpc_round_trip() {
        let out: Value =
            serde_json::from_str(&call("check", r#"{"text":"I recieve it."}"#)).unwrap();
        assert_eq!(out["ok"][0]["text"], "recieve");
        let out: Value = serde_json::from_str(&call("nope", "")).unwrap();
        assert!(out["error"].as_str().unwrap().contains("unknown"));
        let out: Value = serde_json::from_str(&call("check", "not json")).unwrap();
        assert_eq!(out["ok"], json!([]));
        let nb: Value =
            serde_json::from_str(&call("notebook.new", r#"{"title":"A","now":5}"#)).unwrap();
        assert_eq!(
            nb["ok"]["sections"][0]["pages"][0]["paper"]["kind"],
            "ruled"
        );
    }
}
