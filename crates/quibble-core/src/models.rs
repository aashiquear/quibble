//! Which Ollama model should this machine run? Data lives in `data/models.json`
//! so it can be refreshed without touching code.

use serde::{Deserialize, Serialize};

static CATALOG: &str = include_str!("../data/models.json");

#[derive(Debug, Clone, Deserialize, Serialize)]
pub struct Model {
    pub tag: String,
    pub label: String,
    /// "local" or "cloud"
    #[serde(rename = "where")]
    pub location: String,
    pub download_gb: f32,
    pub min_ram_gb: f32,
    pub min_vram_gb: f32,
    pub quality: u8,
    pub speed: u8,
    pub notes: String,
}

#[derive(Debug, Clone, Deserialize, Serialize)]
pub struct Catalog {
    pub updated: String,
    pub note: String,
    pub models: Vec<Model>,
}

pub fn catalog() -> Catalog {
    serde_json::from_str(CATALOG).expect("bundled model catalog parses")
}

#[derive(Debug, Default, Deserialize)]
#[serde(default)]
pub struct Machine {
    pub ram_gb: f32,
    /// Dedicated GPU memory; 0 if unknown or integrated. Apple-silicon Macs: leave 0, RAM is what counts.
    pub vram_gb: f32,
    pub prefer_cloud: bool,
    /// Tags already pulled (`ollama list`), so we can prefer what is on disk.
    pub installed: Vec<String>,
}

#[derive(Debug, Serialize)]
pub struct Pick {
    pub model: Model,
    pub reason: String,
    pub command: String,
    pub installed: bool,
}

#[derive(Debug, Serialize)]
pub struct Recommendation {
    pub summary: String,
    /// Fast model for as-you-type deep checks and tone rewrites.
    pub everyday: Option<Pick>,
    /// Strongest model that fits, for first drafts and long documents.
    pub drafting: Option<Pick>,
    pub cloud: Option<Pick>,
    pub also_fits: Vec<Model>,
    pub catalog_updated: String,
    pub catalog_note: String,
}

fn fits(m: &Model, mc: &Machine) -> bool {
    m.location == "local"
        && ((mc.ram_gb > 0.0 && m.min_ram_gb <= mc.ram_gb)
            || (mc.vram_gb > 0.0 && m.min_vram_gb <= mc.vram_gb))
}

fn pick(m: &Model, reason: String, mc: &Machine) -> Pick {
    let base = m.tag.split(':').next().unwrap_or("");
    let installed = mc.installed.iter().any(|i| {
        i == &m.tag
            || (i.split(':').next() == Some(base)
                && i.ends_with(m.tag.split(':').nth(1).unwrap_or("latest")))
    });
    let command = if m.location == "cloud" {
        format!("ollama signin && ollama run {}", m.tag)
    } else {
        format!("ollama pull {}", m.tag)
    };
    Pick {
        model: m.clone(),
        reason,
        command,
        installed,
    }
}

pub fn recommend(mc: &Machine) -> Recommendation {
    let cat = catalog();
    let local: Vec<&Model> = cat.models.iter().filter(|m| fits(m, mc)).collect();
    let cloud_model = cat
        .models
        .iter()
        .filter(|m| m.location == "cloud")
        .max_by_key(|m| m.quality);

    // everyday: best quality among reasonably fast models, ties to the faster one
    let everyday = local
        .iter()
        .filter(|m| m.speed >= 3)
        .max_by_key(|m| (m.quality, m.speed))
        .or_else(|| local.iter().max_by_key(|m| (m.speed, m.quality)))
        .copied();
    let drafting = local.iter().max_by_key(|m| (m.quality, m.speed)).copied();

    let mem = if mc.vram_gb > 0.0 {
        format!("{:.0} GB RAM and a {:.0} GB GPU", mc.ram_gb, mc.vram_gb)
    } else {
        format!("{:.0} GB RAM", mc.ram_gb)
    };
    let summary = match (&everyday, mc.prefer_cloud) {
        (_, true) => "You prefer cloud: use an Ollama cloud model. Nothing to download, but your text is sent to Ollama's servers.".to_string(),
        (Some(e), false) => format!("With {mem}, {} is the best everyday fit. Everything stays on your machine.", e.label),
        (None, false) if mc.ram_gb <= 0.0 => "Tell Quibble how much memory this machine has to get a local pick. Until then, a cloud model is the safe choice.".to_string(),
        (None, false) => format!("With {mem}, local models will struggle. An Ollama cloud model is the better choice here."),
    };
    let everyday_tag = everyday.map(|m| m.tag.clone());
    let drafting_tag = drafting.map(|m| m.tag.clone());
    Recommendation {
        summary,
        everyday: everyday.map(|m| pick(m, "Quick enough to check while you type and rewrite a paragraph in a few seconds.".into(), mc)),
        drafting: drafting.filter(|d| Some(&d.tag) != everyday_tag.as_ref()).map(|m| pick(m, "The strongest writer your memory allows. Slower, so use it for first drafts and whole documents.".into(), mc)),
        cloud: cloud_model.map(|m| pick(m, "No download and no GPU needed. Requires an Ollama account.".into(), mc)),
        also_fits: local.iter().filter(|m| Some(&m.tag) != everyday_tag.as_ref() && Some(&m.tag) != drafting_tag.as_ref()).map(|m| (*m).clone()).collect(),
        catalog_updated: cat.updated,
        catalog_note: cat.note,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn picks_scale_with_memory() {
        let small = recommend(&Machine {
            ram_gb: 8.0,
            ..Default::default()
        });
        assert_eq!(small.everyday.unwrap().model.tag, "llama3.2:3b");
        let mid = recommend(&Machine {
            ram_gb: 16.0,
            ..Default::default()
        });
        assert_eq!(mid.everyday.as_ref().unwrap().model.tag, "gemma4:12b");
        assert!(
            mid.drafting.is_none(),
            "everyday already is the strongest fit"
        );
        let big = recommend(&Machine {
            ram_gb: 32.0,
            vram_gb: 24.0,
            installed: vec!["gemma4:31b".into()],
            ..Default::default()
        });
        assert_eq!(big.everyday.unwrap().model.tag, "gemma4:12b");
        let d = big.drafting.unwrap();
        assert!(
            d.model.quality >= 4 && (d.model.tag == "gemma4:31b" || d.model.tag == "qwen3.8:27b")
        );
        let none = recommend(&Machine::default());
        assert!(none.everyday.is_none() && none.cloud.is_some());
    }
}
