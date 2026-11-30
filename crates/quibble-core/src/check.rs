//! The local (no-AI) checker: spelling, a compact grammar rule set, punctuation,
//! clarity and style. It is instant and private; the AI "deep check" in `llm.rs`
//! layers on top of it for the things rules cannot see.

use crate::text::{capitalize, match_case, sentences, tokenize, TokKind, Token, Utf16Map};
use serde::{Deserialize, Serialize};
use std::collections::HashSet;
use std::sync::OnceLock;

static AFF: &str = include_str!("../dict/en.aff");
static DIC: &str = include_str!("../dict/en.dic");

fn dictionary() -> &'static spellbook::Dictionary {
    static DICT: OnceLock<spellbook::Dictionary> = OnceLock::new();
    DICT.get_or_init(|| spellbook::Dictionary::new(AFF, DIC).expect("bundled dictionary parses"))
}

/// Words the Hunspell list lacks but nobody wants underlined.
const EXTRA_WORDS: &[&str] = &[
    "ok",
    "okay",
    "email",
    "emails",
    "online",
    "offline",
    "app",
    "apps",
    "blog",
    "wifi",
    "internet",
    "website",
    "websites",
    "webpage",
    "login",
    "signup",
    "username",
    "smartphone",
    "hashtag",
    "emoji",
    "emojis",
    "selfie",
    "podcast",
    "livestream",
    "chatbot",
    "ai",
    "api",
    "apis",
    "url",
    "urls",
    "pdf",
    "pdfs",
    "github",
    "google",
    "ollama",
    "linkedin",
    "youtube",
    "facebook",
    "instagram",
    "whatsapp",
    "gmail",
    "outlook",
    "todo",
    "todos",
    "faq",
    "faqs",
    "admin",
    "config",
    "dropdown",
    "checkbox",
    "plugin",
    "plugins",
    "backend",
    "frontend",
    "dataset",
    "datasets",
    "onboarding",
    "workflow",
    "workflows",
    "roadmap",
    "timeline",
    "markdown",
    "screenshot",
    "screenshots",
    "inbox",
    "unsubscribe",
    "autosave",
    "quibble",
];

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct Issue {
    /// UTF-16 offsets into the checked text.
    pub start: usize,
    pub end: usize,
    /// spelling | grammar | punctuation | clarity | style
    pub kind: String,
    pub rule: String,
    pub message: String,
    pub replacements: Vec<String>,
    /// The flagged text, so UIs can show it and re-anchor after edits.
    pub text: String,
    /// "local" or "ai"
    pub source: String,
}

#[derive(Debug, Clone, Default, Deserialize)]
#[serde(default)]
pub struct CheckOptions {
    /// Adds style nit-picks: filler words, passive voice, long sentences.
    pub picky: bool,
    /// The user's personal dictionary.
    pub dictionary: Vec<String>,
    /// Rule ids the user switched off.
    pub ignore_rules: Vec<String>,
    /// Skip suggestion generation (faster for live typing on very long text).
    pub no_suggestions: bool,
}

struct Raw {
    start: usize,
    end: usize,
    kind: &'static str,
    rule: &'static str,
    message: String,
    replacements: Vec<String>,
}

struct W<'a> {
    lower: String,
    tok: Token<'a>,
    /// index into the token list
    ti: usize,
}

/// (phrase, replacement, kind, rule, message). Empty replacement = "consider removing".
const PHRASES: &[(&str, &str, &str, &str, &str)] = &[
    // grammar confusions
    (
        "could of",
        "could have",
        "grammar",
        "could-of",
        "Use “have” after could, should and would.",
    ),
    (
        "should of",
        "should have",
        "grammar",
        "could-of",
        "Use “have” after could, should and would.",
    ),
    (
        "would of",
        "would have",
        "grammar",
        "could-of",
        "Use “have” after could, should and would.",
    ),
    (
        "must of",
        "must have",
        "grammar",
        "could-of",
        "Use “have” after must.",
    ),
    (
        "might of",
        "might have",
        "grammar",
        "could-of",
        "Use “have” after might.",
    ),
    ("alot", "a lot", "spelling", "alot", "“A lot” is two words."),
    (
        "your welcome",
        "you're welcome",
        "grammar",
        "your-youre",
        "“You're” (you are) fits here.",
    ),
    (
        "your right",
        "you're right",
        "grammar",
        "your-youre",
        "Did you mean “you're” (you are)?",
    ),
    (
        "your going",
        "you're going",
        "grammar",
        "your-youre",
        "“You're” (you are) fits here.",
    ),
    (
        "your doing",
        "you're doing",
        "grammar",
        "your-youre",
        "“You're” (you are) fits here.",
    ),
    (
        "their is",
        "there is",
        "grammar",
        "their-there",
        "Use “there” to say something exists.",
    ),
    (
        "their are",
        "there are",
        "grammar",
        "their-there",
        "Use “there” to say something exists.",
    ),
    (
        "their was",
        "there was",
        "grammar",
        "their-there",
        "Use “there” to say something exists.",
    ),
    (
        "there own",
        "their own",
        "grammar",
        "their-there",
        "Use “their” for possession.",
    ),
    (
        "its a",
        "it's a",
        "grammar",
        "its-its",
        "“It's” (it is) fits here.",
    ),
    (
        "its an",
        "it's an",
        "grammar",
        "its-its",
        "“It's” (it is) fits here.",
    ),
    (
        "its not",
        "it's not",
        "grammar",
        "its-its",
        "“It's” (it is) fits here.",
    ),
    (
        "its been",
        "it's been",
        "grammar",
        "its-its",
        "“It's” (it has) fits here.",
    ),
    (
        "to much",
        "too much",
        "grammar",
        "to-too",
        "Use “too” to mean “excessively”.",
    ),
    (
        "to many",
        "too many",
        "grammar",
        "to-too",
        "Use “too” to mean “excessively”.",
    ),
    (
        "me to",
        "me too",
        "grammar",
        "to-too",
        "Did you mean “me too”?",
    ),
    (
        "better then",
        "better than",
        "grammar",
        "then-than",
        "Use “than” for comparisons.",
    ),
    (
        "more then",
        "more than",
        "grammar",
        "then-than",
        "Use “than” for comparisons.",
    ),
    (
        "less then",
        "less than",
        "grammar",
        "then-than",
        "Use “than” for comparisons.",
    ),
    (
        "rather then",
        "rather than",
        "grammar",
        "then-than",
        "Use “than” for comparisons.",
    ),
    (
        "other then",
        "other than",
        "grammar",
        "then-than",
        "Use “than” for comparisons.",
    ),
    (
        "he don't",
        "he doesn't",
        "grammar",
        "agreement",
        "The verb should agree with a singular subject.",
    ),
    (
        "she don't",
        "she doesn't",
        "grammar",
        "agreement",
        "The verb should agree with a singular subject.",
    ),
    (
        "it don't",
        "it doesn't",
        "grammar",
        "agreement",
        "The verb should agree with a singular subject.",
    ),
    (
        "they was",
        "they were",
        "grammar",
        "agreement",
        "The verb should agree with a plural subject.",
    ),
    (
        "we was",
        "we were",
        "grammar",
        "agreement",
        "The verb should agree with a plural subject.",
    ),
    (
        "you was",
        "you were",
        "grammar",
        "agreement",
        "Use “were” with “you”.",
    ),
    (
        "i has",
        "I have",
        "grammar",
        "agreement",
        "Use “have” with “I”.",
    ),
    ("i is", "I am", "grammar", "agreement", "Use “am” with “I”."),
    (
        "he have",
        "he has",
        "grammar",
        "agreement",
        "Use “has” with a singular subject.",
    ),
    (
        "she have",
        "she has",
        "grammar",
        "agreement",
        "Use “has” with a singular subject.",
    ),
    (
        "for all intensive purposes",
        "for all intents and purposes",
        "grammar",
        "idiom",
        "The idiom is “for all intents and purposes”.",
    ),
    (
        "i could care less",
        "I couldn't care less",
        "grammar",
        "idiom",
        "The idiom is “couldn't care less”.",
    ),
    (
        "irregardless",
        "regardless",
        "grammar",
        "idiom",
        "“Regardless” is the standard word.",
    ),
    (
        "supposably",
        "supposedly",
        "grammar",
        "idiom",
        "“Supposedly” is the standard word.",
    ),
    (
        "try and",
        "try to",
        "style",
        "try-and",
        "“Try to” is preferred in careful writing.",
    ),
    // clarity: wordy phrases
    (
        "in order to",
        "to",
        "clarity",
        "wordy",
        "This phrase can be shorter.",
    ),
    (
        "due to the fact that",
        "because",
        "clarity",
        "wordy",
        "This phrase can be shorter.",
    ),
    (
        "in spite of the fact that",
        "although",
        "clarity",
        "wordy",
        "This phrase can be shorter.",
    ),
    (
        "at this point in time",
        "now",
        "clarity",
        "wordy",
        "This phrase can be shorter.",
    ),
    (
        "at the present time",
        "now",
        "clarity",
        "wordy",
        "This phrase can be shorter.",
    ),
    (
        "in the event that",
        "if",
        "clarity",
        "wordy",
        "This phrase can be shorter.",
    ),
    (
        "a large number of",
        "many",
        "clarity",
        "wordy",
        "This phrase can be shorter.",
    ),
    (
        "a majority of",
        "most",
        "clarity",
        "wordy",
        "This phrase can be shorter.",
    ),
    (
        "has the ability to",
        "can",
        "clarity",
        "wordy",
        "This phrase can be shorter.",
    ),
    (
        "is able to",
        "can",
        "clarity",
        "wordy",
        "This phrase can be shorter.",
    ),
    (
        "in the near future",
        "soon",
        "clarity",
        "wordy",
        "This phrase can be shorter.",
    ),
    (
        "with regard to",
        "about",
        "clarity",
        "wordy",
        "This phrase can be shorter.",
    ),
    (
        "with regards to",
        "about",
        "clarity",
        "wordy",
        "This phrase can be shorter.",
    ),
    (
        "in regards to",
        "about",
        "clarity",
        "wordy",
        "This phrase can be shorter.",
    ),
    (
        "for the purpose of",
        "to",
        "clarity",
        "wordy",
        "This phrase can be shorter.",
    ),
    (
        "each and every",
        "every",
        "clarity",
        "wordy",
        "This phrase can be shorter.",
    ),
    (
        "first and foremost",
        "first",
        "clarity",
        "wordy",
        "This phrase can be shorter.",
    ),
    (
        "the reason why is that",
        "because",
        "clarity",
        "wordy",
        "This phrase can be shorter.",
    ),
    (
        "on a daily basis",
        "daily",
        "clarity",
        "wordy",
        "This phrase can be shorter.",
    ),
    (
        "on a regular basis",
        "regularly",
        "clarity",
        "wordy",
        "This phrase can be shorter.",
    ),
    (
        "in close proximity to",
        "near",
        "clarity",
        "wordy",
        "This phrase can be shorter.",
    ),
    (
        "take into consideration",
        "consider",
        "clarity",
        "wordy",
        "This phrase can be shorter.",
    ),
    (
        "make a decision",
        "decide",
        "clarity",
        "wordy",
        "A single verb is stronger.",
    ),
    (
        "end result",
        "result",
        "clarity",
        "redundant",
        "“End” is redundant here.",
    ),
    (
        "past history",
        "history",
        "clarity",
        "redundant",
        "“Past” is redundant here.",
    ),
    (
        "free gift",
        "gift",
        "clarity",
        "redundant",
        "“Free” is redundant here.",
    ),
    (
        "advance planning",
        "planning",
        "clarity",
        "redundant",
        "“Advance” is redundant here.",
    ),
    (
        "completely finished",
        "finished",
        "clarity",
        "redundant",
        "“Completely” is redundant here.",
    ),
    (
        "very unique",
        "unique",
        "clarity",
        "redundant",
        "“Unique” does not need an intensifier.",
    ),
    // clichés
    (
        "at the end of the day",
        "ultimately",
        "style",
        "cliche",
        "This is a cliché; a plain word reads better.",
    ),
    (
        "think outside the box",
        "think creatively",
        "style",
        "cliche",
        "This is a cliché.",
    ),
    (
        "low hanging fruit",
        "easy wins",
        "style",
        "cliche",
        "This is a cliché.",
    ),
    (
        "touch base",
        "talk",
        "style",
        "cliche",
        "This is office jargon.",
    ),
    (
        "circle back",
        "follow up",
        "style",
        "cliche",
        "This is office jargon.",
    ),
];

const FILLERS: &[&str] = &[
    "very",
    "really",
    "basically",
    "actually",
    "literally",
    "honestly",
    "totally",
    "simply",
    "quite",
    "somewhat",
];

const BE_VERBS: &[&str] = &["is", "are", "was", "were", "be", "been", "being", "am"];
const IRREGULAR_PARTICIPLES: &[&str] = &[
    "done",
    "made",
    "given",
    "taken",
    "seen",
    "known",
    "written",
    "built",
    "found",
    "sent",
    "told",
    "held",
    "kept",
    "left",
    "lost",
    "paid",
    "sold",
    "shown",
    "thought",
    "bought",
    "brought",
    "caught",
    "chosen",
    "broken",
    "driven",
    "eaten",
    "forgotten",
    "hidden",
    "spoken",
    "stolen",
    "thrown",
    "worn",
    "run",
    "set",
    "put",
    "read",
    "led",
    "met",
    "won",
    "understood",
    "begun",
    "drawn",
    "grown",
];
/// "-ed" words that are adjectives far more often than passives.
const NOT_PASSIVE: &[&str] = &[
    "interested",
    "excited",
    "tired",
    "bored",
    "pleased",
    "worried",
    "concerned",
    "supposed",
    "used",
    "married",
    "based",
    "located",
    "related",
    "involved",
    "needed",
    "red",
    "bed",
    "hundred",
    "indeed",
    "sacred",
    "naked",
    "wicked",
    "delighted",
    "thrilled",
    "surprised",
    "confused",
    "scared",
    "prepared",
    "committed",
    "dedicated",
    "convinced",
    "qualified",
    "experienced",
    "advanced",
    "limited",
    "satisfied",
];

const AN_EXCEPTIONS: &[&str] = &[
    "hour",
    "hours",
    "honest",
    "honestly",
    "honor",
    "honour",
    "honorable",
    "honourable",
    "heir",
    "heirs",
    "hourly",
    "honorary",
];
const A_EXCEPTIONS_PREFIX: &[&str] = &[
    "uni", "use", "usa", "usu", "uti", "ubi", "uk", "eu", "one", "once", "uran", "urin", "uter",
    "ukr", "ufo", "uri", "ewe", "unanim", "ukulele",
];

fn starts_with_vowel_sound(word_lower: &str) -> Option<bool> {
    let first = word_lower.chars().next()?;
    if !first.is_ascii_alphabetic() {
        return None;
    }
    if AN_EXCEPTIONS.contains(&word_lower) {
        return Some(true);
    }
    if matches!(first, 'a' | 'e' | 'i' | 'o' | 'u') {
        if A_EXCEPTIONS_PREFIX
            .iter()
            .any(|p| word_lower.starts_with(p))
            && !word_lower.starts_with("unin")
            && !word_lower.starts_with("unim")
            && !word_lower.starts_with("unid")
        {
            return Some(false);
        }
        return Some(true);
    }
    Some(false)
}

fn only_space_between(tokens: &[Token], a: usize, b: usize) -> bool {
    // tokens a and b (indices) must be separated by exactly one inline-space token
    b == a + 2 && tokens[a + 1].kind == TokKind::Space && !tokens[a + 1].text.contains('\n')
}

fn is_all_caps(s: &str) -> bool {
    let letters: Vec<char> = s.chars().filter(|c| c.is_alphabetic()).collect();
    letters.len() > 1 && letters.iter().all(|c| c.is_uppercase())
}

fn has_inner_capital(s: &str) -> bool {
    s.chars().skip(1).any(|c| c.is_uppercase())
}

fn spelled_ok(word: &str, user: &HashSet<String>) -> bool {
    let dict = dictionary();
    let plain: String = word.replace('\u{2019}', "'");
    let lower = plain.to_lowercase();
    if user.contains(&lower) || EXTRA_WORDS.contains(&lower.as_str()) {
        return true;
    }
    if dict.check(&plain) || dict.check(&lower) {
        return true;
    }
    // possessives and common contractions the dictionary may not carry
    for suffix in ["'s", "'ll", "'d", "'ve", "'re", "n't"] {
        if let Some(stem) = lower.strip_suffix(suffix) {
            let stem_orig = &plain[..stem.len()];
            if stem.is_empty()
                || dict.check(stem_orig)
                || dict.check(stem)
                || user.contains(stem)
                || EXTRA_WORDS.contains(&stem)
            {
                return true;
            }
        }
    }
    if let Some(stem) = lower.strip_suffix("s'") {
        if dict.check(&format!("{stem}s")) {
            return true;
        }
    }
    false
}

/// Spelling suggestions for a single word (used by "more suggestions" UIs).
pub fn suggest(word: &str) -> Vec<String> {
    let mut out = Vec::new();
    dictionary().suggest(word, &mut out);
    out.truncate(6);
    out
}

pub fn check(text: &str, opts: &CheckOptions) -> Vec<Issue> {
    let tokens = tokenize(text);
    let user: HashSet<String> = opts.dictionary.iter().map(|w| w.to_lowercase()).collect();
    let mut raw: Vec<Raw> = Vec::new();

    let words: Vec<W> = tokens
        .iter()
        .enumerate()
        .filter(|(_, t)| t.kind == TokKind::Word)
        .map(|(ti, t)| W {
            lower: t.text.replace('\u{2019}', "'").to_lowercase(),
            tok: *t,
            ti,
        })
        .collect();

    // --- spelling ---------------------------------------------------------------
    let mut suggestions_done = 0;
    for w in &words {
        let t = w.tok.text;
        if t.chars().count() < 2 || is_all_caps(t) || has_inner_capital(t) {
            continue;
        }
        if spelled_ok(t, &user) {
            continue;
        }
        // hyphen compounds arrive as separate words, so nothing more to split here
        let mut reps = Vec::new();
        if !opts.no_suggestions && suggestions_done < 60 {
            suggestions_done += 1;
            dictionary().suggest(&t.replace('\u{2019}', "'"), &mut reps);
            reps.truncate(4);
        }
        raw.push(Raw {
            start: w.tok.start,
            end: w.tok.end,
            kind: "spelling",
            rule: "spelling",
            message: format!("“{t}” is not in the dictionary."),
            replacements: reps,
        });
    }

    // --- word-pair rules --------------------------------------------------------
    for pair in words.windows(2) {
        let (a, b) = (&pair[0], &pair[1]);
        if !only_space_between(&tokens, a.ti, b.ti) {
            continue;
        }
        // repeated word
        if a.lower == b.lower
            && a.lower.len() > 1
            && !matches!(
                a.lower.as_str(),
                "that" | "had" | "bye" | "no" | "so" | "very" | "ha" | "blah" | "knock" | "there"
            )
        {
            raw.push(Raw {
                start: a.tok.start,
                end: b.tok.end,
                kind: "grammar",
                rule: "repeated-word",
                message: format!("“{}” is repeated.", a.tok.text),
                replacements: vec![a.tok.text.to_string()],
            });
        }
        // a / an
        if (a.lower == "a" || a.lower == "an")
            && !is_all_caps(b.tok.text)
            && b.tok.text.chars().count() > 1
        {
            if let Some(vowel) = starts_with_vowel_sound(&b.lower) {
                if vowel && a.lower == "a" {
                    raw.push(Raw {
                        start: a.tok.start,
                        end: a.tok.end,
                        kind: "grammar",
                        rule: "a-an",
                        message: format!("Use “an” before “{}”.", b.tok.text),
                        replacements: vec![match_case(a.tok.text, "an")],
                    });
                } else if !vowel && a.lower == "an" {
                    raw.push(Raw {
                        start: a.tok.start,
                        end: a.tok.end,
                        kind: "grammar",
                        rule: "a-an",
                        message: format!("Use “a” before “{}”.", b.tok.text),
                        replacements: vec![match_case(a.tok.text, "a")],
                    });
                }
            }
        }
        // passive voice (picky)
        if opts.picky && BE_VERBS.contains(&a.lower.as_str()) {
            let cand = &b.lower;
            let passive =
                (cand.ends_with("ed") && cand.len() > 4 && !NOT_PASSIVE.contains(&cand.as_str()))
                    || IRREGULAR_PARTICIPLES.contains(&cand.as_str());
            if passive {
                raw.push(Raw {
                    start: a.tok.start,
                    end: b.tok.end,
                    kind: "style",
                    rule: "passive-voice",
                    message:
                        "Passive voice. If the doer matters, name them and use an active verb."
                            .into(),
                    replacements: vec![],
                });
            }
        }
    }

    // --- lone lowercase "i" -----------------------------------------------------
    for w in &words {
        if w.tok.text == "i" || w.tok.text.starts_with("i'") || w.tok.text.starts_with("i\u{2019}")
        {
            let prev_ok = w.tok.start == 0
                || text[..w.tok.start]
                    .chars()
                    .next_back()
                    .map(|c| c.is_whitespace() || c == '"' || c == '(')
                    .unwrap_or(true);
            let next = text[w.tok.end..].chars().next();
            if prev_ok && next != Some('.') && next != Some(')') {
                raw.push(Raw {
                    start: w.tok.start,
                    end: w.tok.end,
                    kind: "grammar",
                    rule: "capital-i",
                    message: "The pronoun “I” is always capitalised.".into(),
                    replacements: vec![capitalize(w.tok.text)],
                });
            }
        }
    }

    // --- phrase rules -----------------------------------------------------------
    for (phrase, replacement, kind, rule, message) in PHRASES {
        let parts: Vec<&str> = phrase.split(' ').collect();
        if words.len() < parts.len() {
            continue;
        }
        'outer: for i in 0..=words.len() - parts.len() {
            for (k, p) in parts.iter().enumerate() {
                if words[i + k].lower != *p {
                    continue 'outer;
                }
                if k > 0 && !only_space_between(&tokens, words[i + k - 1].ti, words[i + k].ti) {
                    continue 'outer;
                }
            }
            let (s, e) = (words[i].tok.start, words[i + parts.len() - 1].tok.end);
            // "its a" inside "its a-b"? fine. Avoid "try and" → only when followed by a verb-ish word (any word).
            let rep = if replacement.starts_with("I ") || *replacement == "I" {
                replacement.to_string()
            } else {
                match_case(&text[s..e], replacement)
            };
            raw.push(Raw {
                start: s,
                end: e,
                kind,
                rule,
                message: message.to_string(),
                replacements: vec![rep],
            });
        }
    }

    // --- filler words (picky) ---------------------------------------------------
    if opts.picky {
        for w in &words {
            if FILLERS.contains(&w.lower.as_str()) {
                // suggest deleting the word and the space after it
                let mut end = w.tok.end;
                if text[end..].starts_with(' ') {
                    end += 1;
                }
                raw.push(Raw {
                    start: w.tok.start,
                    end,
                    kind: "style",
                    rule: "filler",
                    message: format!(
                        "“{}” rarely adds meaning. Try the sentence without it.",
                        w.tok.text
                    ),
                    replacements: vec![String::new()],
                });
            }
        }
    }

    // --- spacing & punctuation --------------------------------------------------
    for (i, t) in tokens.iter().enumerate() {
        match t.kind {
            TokKind::Space => {
                let inline = !t.text.contains('\n') && !t.text.contains('\t');
                let at_edge = i == 0 || i + 1 == tokens.len();
                if inline
                    && t.text.chars().count() > 1
                    && !at_edge
                    && !tokens[i - 1].text.ends_with('\n')
                {
                    raw.push(Raw {
                        start: t.start,
                        end: t.end,
                        kind: "punctuation",
                        rule: "double-space",
                        message: "Extra space.".into(),
                        replacements: vec![" ".into()],
                    });
                }
                // space before , . ; : ! ?
                if inline && i + 1 < tokens.len() && i > 0 {
                    let next = &tokens[i + 1];
                    if next.kind == TokKind::Punct
                        && matches!(next.text, "," | "." | ";" | "!" | "?")
                        && tokens[i - 1].kind != TokKind::Punct
                    {
                        // allow " ..." ellipsis and ". " list markers
                        let after = tokens.get(i + 2).map(|x| x.text).unwrap_or("");
                        if !(next.text == "." && after == ".") {
                            raw.push(Raw {
                                start: t.start,
                                end: next.end,
                                kind: "punctuation",
                                rule: "space-before-punct",
                                message: format!("Remove the space before “{}”.", next.text),
                                replacements: vec![next.text.to_string()],
                            });
                        }
                    }
                }
            }
            TokKind::Punct => {
                // missing space after , ; ! ? when a word follows
                if matches!(t.text, "," | ";" | "!" | "?")
                    && i + 1 < tokens.len()
                    && tokens[i + 1].kind == TokKind::Word
                    && i > 0
                    && tokens[i - 1].kind == TokKind::Word
                {
                    let next = &tokens[i + 1];
                    raw.push(Raw {
                        start: t.start,
                        end: next.end,
                        kind: "punctuation",
                        rule: "space-after-punct",
                        message: format!("Add a space after “{}”.", t.text),
                        replacements: vec![format!("{} {}", t.text, next.text)],
                    });
                }
                // doubled , ; : or exactly two dots
                if i + 1 < tokens.len()
                    && tokens[i + 1].kind == TokKind::Punct
                    && tokens[i + 1].text == t.text
                {
                    let dotdot = t.text == "."
                        && !(tokens.get(i + 2).map(|x| x.text == ".").unwrap_or(false)
                            || (i > 0 && tokens[i - 1].text == "."));
                    if matches!(t.text, "," | ";" | ":") || dotdot {
                        raw.push(Raw {
                            start: t.start,
                            end: tokens[i + 1].end,
                            kind: "punctuation",
                            rule: "double-punct",
                            message: "Doubled punctuation.".into(),
                            replacements: vec![t.text.to_string()],
                        });
                    }
                }
            }
            _ => {}
        }
    }

    // --- sentence-level ---------------------------------------------------------
    let sents = sentences(text);
    for (idx, (s, e)) in sents.iter().enumerate() {
        let sent = &text[*s..*e];
        // capital at sentence start (only after a real terminator, or at the very start of a multi-word text)
        let prev_char = text[..*s].trim_end().chars().next_back();
        let after_terminator = matches!(prev_char, Some('.') | Some('!') | Some('?'));
        if let Some(first) = sent.chars().next() {
            if first.is_lowercase()
                && (after_terminator
                    || (idx == 0 && *s == 0 && sent.split_whitespace().count() > 3))
            {
                let wend = sent
                    .find(|c: char| !(c.is_alphabetic() || c == '\'' || c == '\u{2019}'))
                    .unwrap_or(sent.len());
                let word = &sent[..wend];
                let technical = tokens
                    .iter()
                    .any(|t| t.start == *s && t.kind == TokKind::Other);
                if !word.is_empty() && !has_inner_capital(word) && !technical {
                    raw.push(Raw {
                        start: *s,
                        end: *s + wend,
                        kind: "grammar",
                        rule: "sentence-capital",
                        message: "Sentences start with a capital letter.".into(),
                        replacements: vec![capitalize(word)],
                    });
                }
            }
        }
        let wc = sent.split_whitespace().count();
        if opts.picky && wc > 35 {
            raw.push(Raw {
                start: *s,
                end: *e,
                kind: "clarity",
                rule: "long-sentence",
                message: format!("This sentence has {wc} words. Consider splitting it."),
                replacements: vec![],
            });
        }
    }

    finish(text, raw, opts)
}

fn finish(text: &str, mut raw: Vec<Raw>, opts: &CheckOptions) -> Vec<Issue> {
    raw.retain(|r| !opts.ignore_rules.iter().any(|x| x == r.rule));
    // Priority when ranges overlap: grammar/spelling beat style; shorter beats the whole-sentence notes.
    let rank = |k: &str| match k {
        "grammar" => 0,
        "spelling" => 1,
        "punctuation" => 2,
        "clarity" => 3,
        _ => 4,
    };
    raw.sort_by(|a, b| {
        a.start
            .cmp(&b.start)
            .then(rank(a.kind).cmp(&rank(b.kind)))
            .then((a.end - a.start).cmp(&(b.end - b.start)))
    });
    let mut kept: Vec<Raw> = Vec::new();
    for r in raw {
        let whole_sentence = r.rule == "long-sentence";
        if let Some(last) = kept.iter().rev().find(|k| k.rule != "long-sentence") {
            if !whole_sentence && r.start < last.end {
                if rank(r.kind) < rank(last.kind) {
                    // replace the weaker one
                    let pos = kept
                        .iter()
                        .rposition(|k| k.rule != "long-sentence")
                        .unwrap();
                    kept[pos] = r;
                }
                continue;
            }
        }
        kept.push(r);
    }
    let map = Utf16Map::new(text);
    kept.into_iter()
        .map(|r| Issue {
            start: map.at(r.start),
            end: map.at(r.end),
            kind: r.kind.to_string(),
            rule: r.rule.to_string(),
            message: r.message,
            replacements: r.replacements,
            text: text[r.start..r.end].to_string(),
            source: "local".into(),
        })
        .collect()
}

/// Apply one replacement to a text, using the issue's UTF-16 offsets.
pub fn apply(text: &str, start16: usize, end16: usize, replacement: &str) -> String {
    let s = crate::text::utf16_to_byte(text, start16);
    let e = crate::text::utf16_to_byte(text, end16);
    format!("{}{}{}", &text[..s], replacement, &text[e..])
}

/// Apply every issue's first replacement (the "fix all" button). Style notes without a replacement are skipped.
pub fn apply_all(text: &str, issues: &[Issue]) -> String {
    let mut sorted: Vec<&Issue> = issues
        .iter()
        .filter(|i| !i.replacements.is_empty() && i.rule != "filler")
        .collect();
    sorted.sort_by_key(|i| std::cmp::Reverse(i.start));
    let mut out = text.to_string();
    let mut last_start = usize::MAX;
    for i in sorted {
        if i.end > last_start {
            continue;
        }
        out = apply(&out, i.start, i.end, &i.replacements[0]);
        last_start = i.start;
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    fn rules(text: &str, picky: bool) -> Vec<(String, String, Vec<String>)> {
        check(
            text,
            &CheckOptions {
                picky,
                ..Default::default()
            },
        )
        .into_iter()
        .map(|i| (i.rule, i.text, i.replacements))
        .collect()
    }
    fn has(text: &str, rule: &str) -> bool {
        rules(text, true).iter().any(|r| r.0 == rule)
    }

    #[test]
    fn clean_text_is_clean() {
        let t = "The quick brown fox jumps over the lazy dog. It's a lovely day, isn't it? I'll email you at sam@example.com or see https://example.com/page.";
        assert_eq!(rules(t, false), vec![]);
    }

    #[test]
    fn spelling() {
        let r = rules("I definately recieve teh mail.", false);
        let words: Vec<&str> = r.iter().map(|x| x.1.as_str()).collect();
        assert_eq!(words, vec!["definately", "recieve", "teh"]);
        assert!(r[0].2.contains(&"definitely".to_string()));
        assert!(r[1].2.contains(&"receive".to_string()));
    }

    #[test]
    fn personal_dictionary() {
        let o = CheckOptions {
            dictionary: vec!["Aashique".into()],
            ..Default::default()
        };
        assert!(check("Aashique wrote this.", &o).is_empty());
    }

    #[test]
    fn grammar_rules() {
        assert!(has("I saw the the dog.", "repeated-word"));
        assert!(has("She ate a apple.", "a-an"));
        assert!(has("It took an year.", "a-an"));
        assert!(!has("It took an hour at a university.", "a-an"));
        assert!(has("You should of called.", "could-of"));
        assert!(has("Yesterday i went home.", "capital-i"));
        assert!(has("This is fine. this is not.", "sentence-capital"));
        assert!(has("He don't know.", "agreement"));
        assert!(has("This is better then that.", "then-than"));
    }

    #[test]
    fn punctuation_rules() {
        assert!(has("Hello  world.", "double-space"));
        assert!(has("Hello , world.", "space-before-punct"));
        assert!(has("Hello,world.", "space-after-punct"));
        assert!(has("Wait,, what?", "double-punct"));
        assert!(!has("Well... maybe.", "double-punct"));
    }

    #[test]
    fn style_rules_only_when_picky() {
        let t = "In order to win, the ball was thrown really hard.";
        assert!(has(t, "wordy"));
        assert!(has(t, "passive-voice"));
        assert!(has(t, "filler"));
        assert!(!rules(t, false)
            .iter()
            .any(|r| r.0 == "filler" || r.0 == "passive-voice"));
    }

    #[test]
    fn offsets_are_utf16() {
        let t = "😀 I recieve mail.";
        let i = &check(t, &CheckOptions::default())[0];
        let u: Vec<u16> = t.encode_utf16().collect();
        assert_eq!(String::from_utf16(&u[i.start..i.end]).unwrap(), "recieve");
    }

    #[test]
    fn fix_all() {
        let t = "i think you should of seen teh the dog , really.";
        let fixed = apply_all(t, &check(t, &CheckOptions::default()));
        assert!(fixed.starts_with("I think you should have seen"), "{fixed}");
        assert!(fixed.contains("dog, really"), "{fixed}");
    }
}
