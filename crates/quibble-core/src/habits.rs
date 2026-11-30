//! Writing habits: a small rolling record of how the user writes, kept on the
//! device. The core only transforms the record; each platform stores it.

use crate::analyze::Analysis;
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;

#[derive(Serialize, Deserialize, Debug, Clone, Default)]
#[serde(default)]
pub struct Day {
    pub words: usize,
    pub sessions: usize,
    pub issues: usize,
    pub score_sum: usize,
}

#[derive(Serialize, Deserialize, Debug, Clone, Default)]
#[serde(default)]
pub struct Habits {
    pub version: u32,
    /// ISO date (YYYY-MM-DD) → totals. Trimmed to the last 60 days.
    pub days: BTreeMap<String, Day>,
    pub total_words: usize,
    pub total_sessions: usize,
    pub issue_kinds: BTreeMap<String, usize>,
    pub rules: BTreeMap<String, usize>,
    /// Words the user misspells most.
    pub misspellings: BTreeMap<String, usize>,
    pub tones: BTreeMap<String, usize>,
    pub accepted: usize,
    pub dismissed: usize,
}

/// Record one finished check ("session"). `date` is supplied by the platform so the core stays clock-free.
pub fn record(mut h: Habits, a: &Analysis, date: &str) -> Habits {
    h.version = 1;
    let d = h.days.entry(date.to_string()).or_default();
    d.words += a.stats.words;
    d.sessions += 1;
    d.issues += a.issues.len();
    d.score_sum += a.score as usize;
    h.total_words += a.stats.words;
    h.total_sessions += 1;
    for i in &a.issues {
        *h.issue_kinds.entry(i.kind.clone()).or_default() += 1;
        *h.rules.entry(i.rule.clone()).or_default() += 1;
        if i.kind == "spelling" {
            *h.misspellings.entry(i.text.to_lowercase()).or_default() += 1;
        }
    }
    if a.stats.words >= 12 {
        *h.tones.entry(a.dominant_tone.clone()).or_default() += 1;
    }
    while h.days.len() > 60 {
        let first = h.days.keys().next().cloned().unwrap();
        h.days.remove(&first);
    }
    if h.misspellings.len() > 200 {
        let mut v: Vec<(String, usize)> = h.misspellings.into_iter().collect();
        v.sort_by_key(|x| std::cmp::Reverse(x.1));
        v.truncate(100);
        h.misspellings = v.into_iter().collect();
    }
    h
}

#[derive(Serialize, Debug)]
pub struct Summary {
    pub total_words: usize,
    pub total_sessions: usize,
    pub streak_days: usize,
    pub avg_score: u32,
    pub issues_per_100_words: f64,
    pub top_kinds: Vec<(String, usize)>,
    pub top_rules: Vec<(String, String, usize)>,
    pub top_misspellings: Vec<(String, usize)>,
    pub usual_tones: Vec<(String, usize)>,
    pub last_days: Vec<(String, usize, u32)>,
    pub tips: Vec<String>,
}

fn rule_name(rule: &str) -> &str {
    match rule {
        "spelling" => "Spelling",
        "repeated-word" => "Repeated words",
        "a-an" => "A / an",
        "could-of" => "“Could of” for “could have”",
        "your-youre" => "Your / you're",
        "their-there" => "Their / there",
        "its-its" => "Its / it's",
        "to-too" => "To / too",
        "then-than" => "Then / than",
        "agreement" => "Subject–verb agreement",
        "capital-i" => "Lowercase “i”",
        "sentence-capital" => "Sentence capitals",
        "double-space" => "Extra spaces",
        "space-before-punct" | "space-after-punct" => "Spacing around punctuation",
        "double-punct" => "Doubled punctuation",
        "wordy" => "Wordy phrases",
        "redundant" => "Redundant words",
        "filler" => "Filler words",
        "passive-voice" => "Passive voice",
        "long-sentence" => "Long sentences",
        "cliche" => "Clichés and jargon",
        "ai" => "AI deep-check findings",
        other => other,
    }
}

fn tip_for(rule: &str) -> Option<&'static str> {
    Some(match rule {
        "spelling" => "Add names and jargon you use often to your personal dictionary so real typos stand out.",
        "wordy" | "redundant" => "You reach for long phrases. After drafting, hunt for “in order to”, “due to the fact that” and friends.",
        "filler" => "Try deleting “very”, “really” and “just” — the sentence usually gets stronger.",
        "passive-voice" => "Lots of passive voice. Ask “who did it?” and put them at the front of the sentence.",
        "long-sentence" => "Your sentences run long. One idea per sentence is a good default.",
        "its-its" => "Quick test: if “it is” fits, write “it's”. Otherwise “its”.",
        "your-youre" => "Quick test: if “you are” fits, write “you're”.",
        "then-than" => "“Than” compares; “then” is about time.",
        "double-space" | "space-before-punct" | "space-after-punct" => "Spacing slips are common when typing fast — the Fix all button clears them in one go.",
        "sentence-capital" | "capital-i" => "Capitals are slipping. They matter more in e-mail than in chat.",
        _ => return None,
    })
}

/// `today` and `dates_back` (today first, then yesterday, …) come from the platform.
pub fn summary(h: &Habits, dates_back: &[String]) -> Summary {
    let mut streak = 0;
    for (i, d) in dates_back.iter().enumerate() {
        if h.days.get(d).map(|x| x.sessions > 0).unwrap_or(false) {
            streak += 1;
        } else if i > 0 {
            break;
        }
        // a missing "today" does not break yesterday's streak
    }
    let (score_sum, sessions, issues, words) = h.days.values().fold((0, 0, 0, 0), |a, d| {
        (
            a.0 + d.score_sum,
            a.1 + d.sessions,
            a.2 + d.issues,
            a.3 + d.words,
        )
    });
    let sorted = |m: &BTreeMap<String, usize>, n: usize| {
        let mut v: Vec<(String, usize)> = m.iter().map(|(k, v)| (k.clone(), *v)).collect();
        v.sort_by(|a, b| b.1.cmp(&a.1).then(a.0.cmp(&b.0)));
        v.truncate(n);
        v
    };
    let top_rules_raw = sorted(&h.rules, 5);
    let tips = top_rules_raw
        .iter()
        .filter_map(|(r, _)| tip_for(r))
        .map(String::from)
        .take(3)
        .collect();
    Summary {
        total_words: h.total_words,
        total_sessions: h.total_sessions,
        streak_days: streak,
        avg_score: score_sum.checked_div(sessions).unwrap_or(0) as u32,
        issues_per_100_words: if words == 0 {
            0.0
        } else {
            (issues as f64 / words as f64 * 1000.0).round() / 10.0
        },
        top_kinds: sorted(&h.issue_kinds, 5),
        top_rules: top_rules_raw
            .into_iter()
            .map(|(r, c)| (r.clone(), rule_name(&r).to_string(), c))
            .collect(),
        top_misspellings: sorted(&h.misspellings, 8),
        usual_tones: sorted(&h.tones, 3),
        last_days: dates_back
            .iter()
            .take(14)
            .rev()
            .map(|d| {
                h.days
                    .get(d)
                    .map(|x| {
                        (
                            d.clone(),
                            x.words,
                            x.score_sum.checked_div(x.sessions).unwrap_or(0) as u32,
                        )
                    })
                    .unwrap_or((d.clone(), 0, 0))
            })
            .collect(),
        tips,
    }
}
