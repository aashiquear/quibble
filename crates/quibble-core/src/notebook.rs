//! The notebook file format (notebook → sections/chapters → pages) shared by
//! every Quibble surface, plus the page-geometry maths that keeps typed text
//! sitting on the ruled lines.

use crate::docs::html_to_text;
use serde::{Deserialize, Serialize};
use std::sync::atomic::{AtomicU32, Ordering};

pub const FORMAT_VERSION: u32 = 1;
pub const MIN_GAP: f32 = 18.0;
pub const MAX_GAP: f32 = 64.0;

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(default)]
pub struct Paper {
    /// ruled | graph | dotted | blank | cornell | legal
    pub kind: String,
    /// Distance between rules (or grid lines) in CSS px. Text line-height follows it.
    pub line_gap: f32,
    /// cream | white | sage | butter | slate
    pub color: String,
    pub margin_line: bool,
}

impl Default for Paper {
    fn default() -> Self {
        Paper {
            kind: "ruled".into(),
            line_gap: 30.0,
            color: "cream".into(),
            margin_line: true,
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize, Default, PartialEq)]
#[serde(default)]
pub struct Stroke {
    /// pen | pencil | highlighter
    pub tool: String,
    pub color: String,
    pub width: f32,
    /// [x, y, pressure] in page coordinates.
    pub points: Vec<[f32; 3]>,
}

#[derive(Debug, Clone, Serialize, Deserialize, Default, PartialEq)]
#[serde(default)]
pub struct Item {
    pub id: String,
    /// sticky | sticker | image
    pub kind: String,
    pub x: f32,
    pub y: f32,
    pub w: f32,
    pub h: f32,
    pub rotation: f32,
    pub color: String,
    /// Sticky text, or the sticker glyph.
    pub text: String,
    /// Image data URL.
    pub src: String,
}

#[derive(Debug, Clone, Serialize, Deserialize, Default, PartialEq)]
#[serde(default)]
pub struct Page {
    pub id: String,
    pub title: String,
    pub paper: Paper,
    /// Rich text as sanitised HTML.
    pub html: String,
    pub strokes: Vec<Stroke>,
    pub items: Vec<Item>,
    pub updated: f64,
}

#[derive(Debug, Clone, Serialize, Deserialize, Default, PartialEq)]
#[serde(default)]
pub struct Section {
    pub id: String,
    pub title: String,
    pub color: String,
    pub pages: Vec<Page>,
}

#[derive(Debug, Clone, Serialize, Deserialize, Default, PartialEq)]
#[serde(default)]
pub struct Notebook {
    pub format: String,
    pub version: u32,
    pub id: String,
    pub title: String,
    pub color: String,
    pub paper: Paper,
    pub sections: Vec<Section>,
    pub created: f64,
    pub updated: f64,
}

static COUNTER: AtomicU32 = AtomicU32::new(0);

/// Ids are derived from the caller's clock so the core needs neither a clock nor randomness (WASM-friendly).
fn new_id(prefix: &str, now: f64) -> String {
    let n = COUNTER.fetch_add(1, Ordering::Relaxed);
    format!("{prefix}{:x}{:x}", now as u64, n)
}

const SECTION_COLORS: &[&str] = &[
    "#8fae7e", "#d9b84a", "#c98d5b", "#7fa6a0", "#b08bb5", "#c97b7b",
];

pub fn new_page(title: &str, paper: &Paper, now: f64) -> Page {
    Page {
        id: new_id("p", now),
        title: title.to_string(),
        paper: paper.clone(),
        updated: now,
        ..Default::default()
    }
}

pub fn new_notebook(title: &str, paper: Option<Paper>, now: f64) -> Notebook {
    let paper = paper.unwrap_or_default();
    let mut nb = Notebook {
        format: "quibble-notebook".into(),
        version: FORMAT_VERSION,
        id: new_id("n", now),
        title: if title.trim().is_empty() {
            "Untitled notebook".into()
        } else {
            title.trim().to_string()
        },
        color: "#8fae7e".into(),
        paper,
        created: now,
        updated: now,
        ..Default::default()
    };
    add_section(&mut nb, "Chapter 1", now);
    nb
}

pub fn add_section(nb: &mut Notebook, title: &str, now: f64) -> String {
    let color = SECTION_COLORS[nb.sections.len() % SECTION_COLORS.len()].to_string();
    let page = new_page("Page 1", &nb.paper, now);
    let id = new_id("s", now);
    nb.sections.push(Section {
        id: id.clone(),
        title: title.to_string(),
        color,
        pages: vec![page],
    });
    nb.updated = now;
    id
}

pub fn add_page(
    nb: &mut Notebook,
    section_id: &str,
    title: &str,
    now: f64,
) -> Result<String, String> {
    let paper = nb.paper.clone();
    let sec = nb
        .sections
        .iter_mut()
        .find(|s| s.id == section_id)
        .ok_or("No such chapter")?;
    let t = if title.is_empty() {
        format!("Page {}", sec.pages.len() + 1)
    } else {
        title.to_string()
    };
    // new pages inherit the paper of the last page in the chapter
    let paper = sec.pages.last().map(|p| p.paper.clone()).unwrap_or(paper);
    let page = new_page(&t, &paper, now);
    let id = page.id.clone();
    sec.pages.push(page);
    nb.updated = now;
    Ok(id)
}

/// Repair anything a newer/older/hand-edited file might get wrong.
pub fn normalize(mut nb: Notebook, now: f64) -> Notebook {
    nb.format = "quibble-notebook".into();
    nb.version = FORMAT_VERSION;
    if nb.id.is_empty() {
        nb.id = new_id("n", now);
    }
    if nb.title.trim().is_empty() {
        nb.title = "Untitled notebook".into();
    }
    let fix_paper = |p: &mut Paper| {
        if !matches!(
            p.kind.as_str(),
            "ruled" | "graph" | "dotted" | "blank" | "cornell" | "legal"
        ) {
            p.kind = "ruled".into();
        }
        if !p.line_gap.is_finite() {
            p.line_gap = 30.0;
        }
        p.line_gap = p.line_gap.clamp(MIN_GAP, MAX_GAP);
        if p.color.is_empty() {
            p.color = "cream".into();
        }
    };
    fix_paper(&mut nb.paper);
    if nb.sections.is_empty() {
        add_section(&mut nb, "Chapter 1", now);
    }
    let default_paper = nb.paper.clone();
    for (si, s) in nb.sections.iter_mut().enumerate() {
        if s.id.is_empty() {
            s.id = new_id("s", now);
        }
        if s.color.is_empty() {
            s.color = SECTION_COLORS[si % SECTION_COLORS.len()].into();
        }
        if s.pages.is_empty() {
            s.pages.push(new_page("Page 1", &default_paper, now));
        }
        for p in s.pages.iter_mut() {
            if p.id.is_empty() {
                p.id = new_id("p", now);
            }
            fix_paper(&mut p.paper);
            p.strokes.retain(|st| !st.points.is_empty());
            for it in p.items.iter_mut() {
                if it.id.is_empty() {
                    it.id = new_id("i", now);
                }
            }
        }
    }
    nb
}

#[derive(Debug, Serialize, PartialEq)]
pub struct PaperMetrics {
    pub line_height: f32,
    pub font_size: f32,
    /// Where the first rule is drawn, measured from the top of the writing area.
    pub rule_offset: f32,
    /// Padding above the first text line so the title band stays clear.
    pub top_padding: f32,
    pub lines_per_page: u32,
}

/// The one place that ties text to the rules: line-height *is* the rule gap, and the
/// rule is drawn just under the text baseline. Change the gap and everything follows.
pub fn paper_metrics(paper: &Paper, page_height: f32) -> PaperMetrics {
    let gap = paper.line_gap.clamp(MIN_GAP, MAX_GAP);
    let font = (gap * 0.6).round().clamp(11.0, 34.0);
    // With line-height = gap the glyph box is centred in the line box; a typical
    // baseline sits ≈0.33em below that centre. Draw the rule a touch lower.
    let rule_offset = (gap * 0.5 + font * 0.46).round();
    let top_padding = gap * 2.0;
    PaperMetrics {
        line_height: gap,
        font_size: font,
        rule_offset,
        top_padding,
        lines_per_page: ((page_height - top_padding) / gap).floor().max(1.0) as u32,
    }
}

pub fn to_markdown(nb: &Notebook) -> String {
    let mut out = format!("# {}\n", nb.title);
    for s in &nb.sections {
        out.push_str(&format!("\n## {}\n", s.title));
        for p in &s.pages {
            out.push_str(&format!("\n### {}\n\n", p.title));
            let text = html_to_text(&p.html);
            if !text.trim().is_empty() {
                out.push_str(text.trim());
                out.push('\n');
            }
            for it in p
                .items
                .iter()
                .filter(|i| i.kind == "sticky" && !i.text.trim().is_empty())
            {
                out.push_str(&format!(
                    "\n> 📌 {}\n",
                    html_to_text(&it.text).trim().replace('\n', "\n> ")
                ));
            }
        }
    }
    out
}

#[derive(Debug, Serialize)]
pub struct Hit {
    pub section_id: String,
    pub page_id: String,
    pub section: String,
    pub page: String,
    pub snippet: String,
}

pub fn search(nb: &Notebook, query: &str) -> Vec<Hit> {
    let q = query.trim().to_lowercase();
    let mut hits = Vec::new();
    if q.is_empty() {
        return hits;
    }
    for s in &nb.sections {
        for p in &s.pages {
            let mut hay = format!("{}\n{}", p.title, html_to_text(&p.html));
            for it in &p.items {
                hay.push('\n');
                hay.push_str(&html_to_text(&it.text));
            }
            let lower = hay.to_lowercase();
            if let Some(pos) = lower.find(&q) {
                // lowercase can change byte lengths; fall back to the start if the offset is off a boundary
                let mut a = pos.saturating_sub(40).min(hay.len());
                while a > 0 && !hay.is_char_boundary(a) {
                    a -= 1;
                }
                let mut b = (pos + q.len() + 60).min(hay.len());
                while b < hay.len() && !hay.is_char_boundary(b) {
                    b += 1;
                }
                hits.push(Hit {
                    section_id: s.id.clone(),
                    page_id: p.id.clone(),
                    section: s.title.clone(),
                    page: p.title.clone(),
                    snippet: hay[a..b].replace('\n', " ").trim().to_string(),
                });
            }
        }
    }
    hits
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn new_notebook_is_usable_and_round_trips() {
        let mut nb = new_notebook("Ideas", None, 1000.0);
        assert_eq!(nb.sections.len(), 1);
        let sid = add_section(&mut nb, "Chapter 2", 1001.0);
        let pid = add_page(&mut nb, &sid, "", 1002.0).unwrap();
        assert_eq!(nb.sections[1].pages.len(), 2);
        assert_eq!(nb.sections[1].pages[1].id, pid);
        let json = serde_json::to_string(&nb).unwrap();
        let back: Notebook = serde_json::from_str(&json).unwrap();
        assert_eq!(nb, back);
    }

    #[test]
    fn normalize_repairs_partial_files() {
        let nb: Notebook = serde_json::from_str(r#"{"title":"","paper":{"kind":"weird","line_gap":3},"sections":[{"title":"A","pages":[]}]}"#).unwrap();
        let nb = normalize(nb, 5.0);
        assert_eq!(nb.paper.kind, "ruled");
        assert_eq!(nb.paper.line_gap, MIN_GAP);
        assert_eq!(nb.sections[0].pages.len(), 1);
        assert!(!nb.sections[0].pages[0].id.is_empty());
    }

    #[test]
    fn text_follows_the_rule_gap() {
        let narrow = paper_metrics(
            &Paper {
                line_gap: 24.0,
                ..Default::default()
            },
            1000.0,
        );
        let wide = paper_metrics(
            &Paper {
                line_gap: 40.0,
                ..Default::default()
            },
            1000.0,
        );
        assert_eq!(narrow.line_height, 24.0);
        assert_eq!(wide.line_height, 40.0);
        assert!(wide.font_size > narrow.font_size);
        assert!(narrow.lines_per_page > wide.lines_per_page);
        assert!(wide.rule_offset < wide.line_height && wide.rule_offset > wide.line_height / 2.0);
    }

    #[test]
    fn markdown_and_search() {
        let mut nb = new_notebook("Trip", None, 1.0);
        nb.sections[0].pages[0].html =
            "<p>Pack the <b>blue</b> tent &amp; stove</p><p>Café stop</p>".into();
        let md = to_markdown(&nb);
        assert!(md.contains("Pack the blue tent & stove"), "{md}");
        let hits = search(&nb, "café");
        assert_eq!(hits.len(), 1);
        assert!(search(&nb, "kayak").is_empty());
    }
}
