//! Scores shown in the side bar: overall quality, readability, tone mix,
//! vocabulary, and an "AI-likeness" estimate. All heuristics, all local.

use crate::check::{check, CheckOptions, Issue};
use crate::text::{sentences, syllables, tokenize, TokKind};
use serde::Serialize;
use std::collections::{HashMap, HashSet};

#[derive(Serialize, Debug, Clone)]
pub struct Stats {
    pub words: usize,
    pub characters: usize,
    pub sentences: usize,
    pub paragraphs: usize,
    pub reading_seconds: usize,
    pub speaking_seconds: usize,
    pub avg_sentence_words: f64,
    pub avg_word_length: f64,
}

#[derive(Serialize, Debug, Clone)]
pub struct Readability {
    /// Flesch reading ease, 0–100 (higher is easier).
    pub flesch: f64,
    /// Flesch–Kincaid grade level.
    pub grade: f64,
    pub label: String,
}

#[derive(Serialize, Debug, Clone)]
pub struct ToneScore {
    pub id: String,
    pub label: String,
    pub emoji: String,
    /// 0–100
    pub score: u32,
}

#[derive(Serialize, Debug, Clone)]
pub struct AiLikeness {
    /// None when there is too little text to say anything.
    pub percent: Option<u32>,
    pub verdict: String,
    pub signals: Vec<String>,
    pub disclaimer: String,
}

#[derive(Serialize, Debug, Clone)]
pub struct Vocabulary {
    pub unique_words: usize,
    /// unique / total, 0–1
    pub variety: f64,
    pub long_words: usize,
    pub most_used: Vec<(String, usize)>,
    pub sentence_variety: String,
}

#[derive(Serialize, Debug, Clone)]
pub struct Analysis {
    pub score: u32,
    pub counts: HashMap<String, usize>,
    pub stats: Stats,
    pub readability: Readability,
    pub tones: Vec<ToneScore>,
    pub dominant_tone: String,
    pub ai: AiLikeness,
    pub vocabulary: Vocabulary,
    pub issues: Vec<Issue>,
}

const STOPWORDS: &[&str] = &[
    "the", "a", "an", "and", "or", "but", "of", "to", "in", "on", "at", "for", "with", "by",
    "from", "is", "are", "was", "were", "be", "been", "it", "its", "this", "that", "these",
    "those", "as", "i", "you", "he", "she", "we", "they", "my", "your", "our", "their", "me",
    "him", "her", "us", "them", "not", "no", "so", "if", "then", "than", "have", "has", "had",
    "do", "does", "did", "will", "would", "can", "could", "should", "there", "here", "what",
    "which", "who", "when", "where", "how", "all", "about", "up", "out", "just", "also", "more",
    "very", "am", "it's", "i'm", "don't",
];

const CONTRACTION_MARK: &[&str] = &["n't", "'re", "'ve", "'ll", "'d", "'m", "'s"];
const FORMAL: &[&str] = &[
    "therefore",
    "furthermore",
    "moreover",
    "regarding",
    "consequently",
    "accordingly",
    "pursuant",
    "hereby",
    "sincerely",
    "kindly",
    "respectfully",
    "nevertheless",
    "thus",
    "hence",
    "whereas",
    "shall",
    "request",
    "inform",
    "advise",
    "appreciate",
    "attached",
    "enclosed",
    "per",
    "dear",
    "regards",
];
const CASUAL: &[&str] = &[
    "hey", "hi", "yeah", "yep", "nope", "gonna", "wanna", "gotta", "kinda", "sorta", "lol", "btw",
    "ok", "okay", "cool", "awesome", "stuff", "guys", "thanks", "cheers", "yup", "nah", "super",
    "pretty", "totally", "haha", "omg", "tbh", "fyi",
];
const HEDGES: &[&str] = &[
    "maybe",
    "perhaps",
    "possibly",
    "might",
    "somewhat",
    "probably",
    "guess",
    "sorry",
    "hopefully",
    "seems",
    "apparently",
    "sort",
    "kind",
    "just",
    "afraid",
    "unsure",
];
const CONFIDENT: &[&str] = &[
    "will",
    "definitely",
    "certainly",
    "clearly",
    "must",
    "always",
    "never",
    "absolutely",
    "confident",
    "sure",
    "proven",
    "guarantee",
    "know",
    "ensure",
    "can",
];
const FRIENDLY: &[&str] = &[
    "thanks",
    "thank",
    "please",
    "appreciate",
    "glad",
    "happy",
    "love",
    "great",
    "wonderful",
    "welcome",
    "hope",
    "enjoy",
    "excited",
    "congrats",
    "congratulations",
    "cheers",
    "kind",
    "lovely",
    "pleasure",
    "delighted",
];
const ACADEMIC: &[&str] = &[
    "hypothesis",
    "analysis",
    "data",
    "results",
    "method",
    "methods",
    "methodology",
    "study",
    "studies",
    "research",
    "evidence",
    "significant",
    "theory",
    "framework",
    "literature",
    "findings",
    "experiment",
    "conclusion",
    "abstract",
    "et",
    "al",
    "figure",
    "table",
    "respectively",
    "furthermore",
    "demonstrate",
    "demonstrates",
    "indicate",
    "indicates",
    "observed",
    "proposed",
    "approach",
];
const PERSUASIVE: &[&str] = &[
    "should",
    "must",
    "need",
    "imagine",
    "because",
    "best",
    "proven",
    "now",
    "today",
    "free",
    "guarantee",
    "why",
    "you",
    "your",
    "join",
    "discover",
    "act",
    "essential",
    "important",
    "urgent",
    "opportunity",
    "benefit",
    "benefits",
    "results",
];
const EMPATHETIC: &[&str] = &[
    "understand",
    "sorry",
    "feel",
    "feeling",
    "difficult",
    "hard",
    "support",
    "here",
    "care",
    "hear",
    "appreciate",
    "tough",
    "together",
    "help",
    "frustrating",
    "apologize",
    "apologise",
    "concern",
    "concerns",
];

/// Phrases over-represented in current LLM prose. Weighted by how telling they are.
const AI_PHRASES: &[(&str, f64)] = &[
    ("delve", 2.0),
    ("tapestry", 2.0),
    ("it's important to note", 2.0),
    ("it is important to note", 2.0),
    ("it's worth noting", 1.5),
    ("in today's fast-paced", 2.5),
    ("in today's digital", 2.0),
    ("ever-evolving", 2.0),
    ("ever-changing", 1.2),
    ("testament to", 1.8),
    ("navigate the", 1.0),
    ("navigating the", 1.2),
    ("landscape", 0.8),
    ("realm", 1.2),
    ("underscore", 1.2),
    ("leverage", 0.7),
    ("foster", 0.8),
    ("seamless", 0.9),
    ("robust", 0.6),
    ("crucial", 0.7),
    ("pivotal", 1.0),
    ("multifaceted", 1.5),
    ("in conclusion", 1.0),
    ("in summary", 0.8),
    ("moreover", 0.7),
    ("furthermore", 0.7),
    ("additionally", 0.6),
    ("not only", 0.5),
    ("plays a crucial role", 2.0),
    ("a wide range of", 0.8),
    ("unlock the", 1.2),
    ("embark on", 1.5),
    ("i hope this helps", 2.0),
    ("as an ai", 4.0),
    ("rich history", 1.0),
    ("stands as a", 1.5),
    ("serves as a", 0.8),
    ("elevate", 0.8),
    ("holistic", 1.0),
    ("game-changer", 1.2),
];

fn sigmoid_score(x: f64) -> u32 {
    // x around 0 => 50; saturates softly
    (100.0 / (1.0 + (-x).exp())).round().clamp(0.0, 100.0) as u32
}

pub fn analyze(text: &str, opts: &CheckOptions) -> Analysis {
    let tokens = tokenize(text);
    let words: Vec<String> = tokens
        .iter()
        .filter(|t| t.kind == TokKind::Word)
        .map(|t| t.text.replace('\u{2019}', "'").to_lowercase())
        .collect();
    let n = words.len();
    let nf = n.max(1) as f64;
    let sents = sentences(text);
    let sent_lens: Vec<usize> = sents
        .iter()
        .map(|(s, e)| text[*s..*e].split_whitespace().count())
        .filter(|c| *c > 0)
        .collect();
    let ns = sent_lens.len().max(1) as f64;
    let paragraphs = text.split("\n").filter(|p| !p.trim().is_empty()).count();
    let syl: usize = words.iter().map(|w| syllables(w)).sum();
    let letters: usize = words
        .iter()
        .map(|w| w.chars().filter(|c| c.is_alphabetic()).count())
        .sum();

    let avg_sentence = if sent_lens.is_empty() {
        0.0
    } else {
        n as f64 / ns
    };
    let stats = Stats {
        words: n,
        characters: text.chars().count(),
        sentences: sent_lens.len(),
        paragraphs,
        reading_seconds: (n as f64 / 238.0 * 60.0).round() as usize,
        speaking_seconds: (n as f64 / 150.0 * 60.0).round() as usize,
        avg_sentence_words: (avg_sentence * 10.0).round() / 10.0,
        avg_word_length: (letters as f64 / nf * 10.0).round() / 10.0,
    };

    // --- readability
    let (flesch, grade) = if n == 0 {
        (0.0, 0.0)
    } else {
        let asl = n as f64 / ns;
        let asw = syl as f64 / nf;
        (
            (206.835 - 1.015 * asl - 84.6 * asw).clamp(0.0, 100.0),
            (0.39 * asl + 11.8 * asw - 15.59).max(0.0),
        )
    };
    let label = match flesch as u32 {
        _ if n == 0 => "—",
        90..=100 => "Very easy — a 10-year-old follows it",
        70..=89 => "Easy — conversational",
        60..=69 => "Plain English",
        50..=59 => "Fairly hard — high-school level",
        30..=49 => "Hard — college level",
        _ => "Very hard — specialist reading",
    };
    let readability = Readability {
        flesch: flesch.round(),
        grade: (grade * 10.0).round() / 10.0,
        label: label.to_string(),
    };

    // --- tone
    let rate = |list: &[&str]| {
        words.iter().filter(|w| list.contains(&w.as_str())).count() as f64 / nf * 100.0
    };
    let contractions = words
        .iter()
        .filter(|w| CONTRACTION_MARK.iter().any(|m| w.ends_with(m)) && w.contains('\''))
        .count() as f64
        / nf
        * 100.0;
    let exclaims = text.matches('!').count() as f64 / ns;
    let questions = text.matches('?').count() as f64 / ns;
    let first_person = words
        .iter()
        .filter(|w| {
            matches!(
                w.as_str(),
                "i" | "i'm" | "i've" | "i'll" | "my" | "me" | "we" | "our"
            )
        })
        .count() as f64
        / nf
        * 100.0;
    let second_person = words
        .iter()
        .filter(|w| matches!(w.as_str(), "you" | "your" | "you're" | "you'll"))
        .count() as f64
        / nf
        * 100.0;
    let awl = stats.avg_word_length;
    let emoji = text.chars().filter(|c| (*c as u32) >= 0x1F300).count() as f64;
    let has_citation = text.contains("et al")
        || text.contains("(19")
        || text.contains("(20")
        || text.contains("[1]");

    let formal = (awl - 4.6) * 1.4 + rate(FORMAL) * 0.5
        - contractions * 0.45
        - rate(CASUAL) * 0.6
        - exclaims * 1.5
        - emoji
        + (avg_sentence - 16.0) * 0.05;
    let casual = contractions * 0.45 + rate(CASUAL) * 0.7 + exclaims * 1.2 + emoji
        - (awl - 4.4) * 1.2
        - rate(FORMAL) * 0.4
        - 0.6;
    let confident = rate(CONFIDENT) * 0.35 - rate(HEDGES) * 0.55 - questions * 1.0 + 0.2;
    let friendly = rate(FRIENDLY) * 0.5 + exclaims * 0.9 + second_person * 0.1 + emoji * 0.8 - 0.9;
    let academic = rate(ACADEMIC) * 0.45 + (awl - 4.9) * 1.5 + if has_citation { 1.5 } else { 0.0 }
        - contractions * 0.5
        - first_person * 0.1
        - exclaims * 2.0
        - 0.8;
    let persuasive =
        rate(PERSUASIVE) * 0.22 + second_person * 0.15 + exclaims * 0.5 + questions * 0.4 - 1.6;
    let empathetic = rate(EMPATHETIC) * 0.5 + first_person * 0.05 + second_person * 0.1 - 1.3;
    let direct = (14.0 - avg_sentence) * 0.12
        - rate(HEDGES) * 0.3
        - crate::check::check(
            text,
            &CheckOptions {
                picky: true,
                no_suggestions: true,
                ..Default::default()
            },
        )
        .iter()
        .filter(|i| i.rule == "wordy" || i.rule == "filler")
        .count() as f64
            / nf
            * 30.0
        + 0.3;

    // Per-100-word rates swing wildly on a single sentence, so pull short texts towards the middle.
    let confidence = nf / (nf + 12.0);
    let mk = |id: &str, label: &str, emoji: &str, x: f64| ToneScore {
        id: id.into(),
        label: label.into(),
        emoji: emoji.into(),
        score: if n < 3 {
            0
        } else {
            sigmoid_score(x * confidence)
        },
    };
    let mut tones = vec![
        mk("formal", "Formal", "🎩", formal),
        mk("casual", "Casual", "👋", casual),
        mk("confident", "Confident", "💪", confident),
        mk("friendly", "Friendly", "😊", friendly),
        mk("academic", "Academic", "🎓", academic),
        mk("persuasive", "Persuasive", "📣", persuasive),
        mk("empathetic", "Empathetic", "🤝", empathetic),
        mk("direct", "Direct", "🎯", direct),
    ];
    let dominant_tone = tones
        .iter()
        .max_by_key(|t| t.score)
        .map(|t| t.label.clone())
        .unwrap_or_default();
    tones.sort_by_key(|t| std::cmp::Reverse(t.score));

    // --- vocabulary
    let mut freq: HashMap<&str, usize> = HashMap::new();
    for w in &words {
        *freq.entry(w.as_str()).or_default() += 1;
    }
    let unique: HashSet<&str> = words.iter().map(|w| w.as_str()).collect();
    let mut most_used: Vec<(String, usize)> = freq
        .iter()
        .filter(|(w, c)| **c > 1 && w.len() > 3 && !STOPWORDS.contains(*w))
        .map(|(w, c)| (w.to_string(), *c))
        .collect();
    most_used.sort_by(|a, b| b.1.cmp(&a.1).then(a.0.cmp(&b.0)));
    most_used.truncate(6);
    let mean = sent_lens.iter().sum::<usize>() as f64 / ns;
    let var = sent_lens
        .iter()
        .map(|l| (*l as f64 - mean).powi(2))
        .sum::<f64>()
        / ns;
    let cv = if mean > 0.0 { var.sqrt() / mean } else { 0.0 };
    let sentence_variety = if sent_lens.len() < 3 {
        "Too short to judge"
    } else if cv < 0.25 {
        "Monotone — sentences are all about the same length"
    } else if cv < 0.5 {
        "Moderate — mix in a few short or long sentences"
    } else {
        "Lively — good mix of lengths"
    };
    // root-TTR is steadier across lengths than plain TTR
    let variety = if n == 0 {
        0.0
    } else {
        (unique.len() as f64 / nf.sqrt() / 10.0).min(1.0)
    };
    let vocabulary = Vocabulary {
        unique_words: unique.len(),
        variety: (variety * 100.0).round() / 100.0,
        long_words: words.iter().filter(|w| syllables(w) >= 3).count(),
        most_used,
        sentence_variety: sentence_variety.to_string(),
    };

    // --- issues and overall score
    let issues = check(text, opts);
    let mut counts: HashMap<String, usize> = HashMap::new();
    for i in &issues {
        *counts.entry(i.kind.clone()).or_default() += 1;
    }
    let weight = |k: &str| match k {
        "spelling" | "grammar" => 5.0,
        "punctuation" => 3.0,
        "clarity" => 2.0,
        _ => 1.0,
    };
    // Exponential decay in weighted issues per word: one typo in 100 words ≈ 90, and it never hits zero.
    let density: f64 = issues.iter().map(|i| weight(&i.kind)).sum::<f64>() / nf.max(30.0);
    let score = if n == 0 {
        0
    } else {
        (100.0 * (-2.0 * density).exp()).clamp(1.0, 100.0).round() as u32
    };

    // --- AI-likeness
    let ai = ai_likeness(
        text,
        &words,
        &sent_lens,
        cv,
        contractions,
        counts.get("spelling").copied().unwrap_or(0),
    );

    Analysis {
        score,
        counts,
        stats,
        readability,
        tones,
        dominant_tone,
        ai,
        vocabulary,
        issues,
    }
}

fn ai_likeness(
    text: &str,
    words: &[String],
    sent_lens: &[usize],
    cv: f64,
    contraction_rate: f64,
    typos: usize,
) -> AiLikeness {
    let disclaimer = "A rough stylistic estimate, not proof. AI detectors are unreliable and regularly flag human writing — never use this to accuse anyone.".to_string();
    let n = words.len();
    if n < 60 || sent_lens.len() < 4 {
        return AiLikeness {
            percent: None,
            verdict: "Needs at least 60 words and 4 sentences".into(),
            signals: vec![],
            disclaimer,
        };
    }
    let lower = text.replace('\u{2019}', "'").to_lowercase();
    let mut x = -1.2; // prior leans human
    let mut signals = Vec::new();

    let mut phrase_weight = 0.0;
    let mut hits = Vec::new();
    for (p, w) in AI_PHRASES {
        let c = lower.matches(p).count();
        if c > 0 {
            phrase_weight += w * c as f64;
            hits.push(*p);
        }
    }
    let per100 = phrase_weight / n as f64 * 100.0;
    x += per100 * 1.1;
    if !hits.is_empty() {
        hits.truncate(4);
        signals.push(format!(
            "Stock phrases common in AI text: {}",
            hits.join(", ")
        ));
    }
    if cv < 0.3 {
        x += 0.9;
        signals.push("Very even sentence lengths (low “burstiness”)".into());
    } else if cv > 0.6 {
        x -= 0.8;
        signals.push("Sentence lengths vary a lot, as human writing usually does".into());
    }
    if contraction_rate < 0.3 && n > 120 {
        x += 0.4;
        signals.push("Almost no contractions".into());
    } else if contraction_rate > 2.0 {
        x -= 0.4;
    }
    let dashes = text.matches('\u{2014}').count() as f64 / n as f64 * 100.0;
    if dashes > 0.8 {
        x += 0.5;
        signals.push("Frequent em dashes".into());
    }
    // "X, Y, and Z" triplets
    let triplets = lower.matches(", and ").count() as f64 / sent_lens.len() as f64;
    if triplets > 0.35 {
        x += 0.5;
        signals.push("Many three-part lists".into());
    }
    if typos > 0 {
        x -= 0.5 * (typos.min(4) as f64);
        signals.push("Contains typos, which models rarely produce".into());
    }
    let percent = sigmoid_score(x).clamp(2, 97);
    let verdict = match percent {
        0..=29 => "Reads as human-written",
        30..=59 => "Mixed signals",
        _ => "Has several AI-like patterns",
    };
    AiLikeness {
        percent: Some(percent),
        verdict: verdict.into(),
        signals,
        disclaimer,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn empty_text() {
        let a = analyze("", &CheckOptions::default());
        assert_eq!(a.stats.words, 0);
        assert_eq!(a.score, 0);
        assert!(a.ai.percent.is_none());
    }

    #[test]
    fn tone_separates_formal_and_casual() {
        let formal = "Dear Dr. Alvarez, I am writing regarding the attached proposal. Furthermore, we respectfully request your assessment of the methodology before the committee convenes.";
        let casual = "Hey! Thanks so much, that's awesome. I'm gonna grab lunch, wanna come? It'll be super fun!";
        let score = |t: &str, id: &str| {
            analyze(t, &CheckOptions::default())
                .tones
                .iter()
                .find(|x| x.id == id)
                .unwrap()
                .score
        };
        assert!(score(formal, "formal") > score(casual, "formal") + 30);
        assert!(score(casual, "casual") > score(formal, "casual") + 30);
        assert!(score(casual, "friendly") > score(formal, "friendly"));
    }

    #[test]
    fn readability_orders_easy_before_hard() {
        let easy = analyze(
            "The cat sat on the mat. The dog ran to the park. We had fun in the sun.",
            &CheckOptions::default(),
        );
        let hard = analyze("Notwithstanding considerable institutional heterogeneity, contemporary epistemological frameworks necessitate interdisciplinary methodological triangulation.", &CheckOptions::default());
        assert!(easy.readability.flesch > hard.readability.flesch + 40.0);
    }

    #[test]
    fn ai_likeness_moves_in_the_right_direction() {
        let aiish = "In today's fast-paced world, it is important to note that technology plays a crucial role in our lives. Moreover, it serves as a testament to human innovation and creativity. Furthermore, we must delve into the rich tapestry of digital transformation and growth. Additionally, organizations should leverage robust solutions to navigate the ever-evolving landscape. In conclusion, embracing change is pivotal for success, resilience, and prosperity.";
        let human = "So I got to the store late. Closed, obviously. Why does that always happen when I actually need something? Anyway, I drove across town to the other one, the tiny place next to the laundromat where the owner's dog sleeps in the doorway and you have to step over him, and they didn't have it either. I gave up. We ate cereal for dinner and honestly it wasn't that bad, though my sister says I'm not allowed to plan meals anymore. Fair.";
        let a = analyze(aiish, &CheckOptions::default()).ai.percent.unwrap();
        let h = analyze(human, &CheckOptions::default()).ai.percent.unwrap();
        assert!(a > 60, "ai-ish scored {a}");
        assert!(h < 30, "human scored {h}");
    }
}
