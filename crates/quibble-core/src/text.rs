//! Tokenising, sentence splitting and offset mapping.
//!
//! Everything inside the core works on UTF-8 byte offsets. Results that leave the
//! core are converted to UTF-16 code-unit offsets, because every UI that consumes
//! them (browser, WebView) indexes strings that way.

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum TokKind {
    Word,
    /// Numbers, URLs, e-mail addresses, code-ish things: never spell-checked.
    Other,
    Punct,
    Space,
}

#[derive(Debug, Clone, Copy)]
pub struct Token<'a> {
    pub text: &'a str,
    pub start: usize,
    pub end: usize,
    pub kind: TokKind,
}

fn is_apostrophe(c: char) -> bool {
    c == '\'' || c == '\u{2019}'
}

fn looks_technical(chunk: &str) -> bool {
    let c = chunk
        .trim_matches(|ch: char| matches!(ch, ',' | '.' | ';' | ':' | '!' | '?' | ')' | '(' | '"'));
    if c.contains("://") || c.starts_with("www.") {
        return true;
    }
    if c.contains('@') && c.contains('.') {
        return true;
    }
    if c.starts_with('#') || c.starts_with('@') {
        return c.len() > 1;
    }
    // file paths, snake_case, dotted.identifiers, things with digits inside words
    if c.contains('_') || c.contains('/') && c.len() > 2 || c.contains('\\') {
        return true;
    }
    let has_digit = c.chars().any(|ch| ch.is_ascii_digit());
    let has_alpha = c.chars().any(|ch| ch.is_alphabetic());
    if has_digit && has_alpha {
        return true;
    }
    // domain-like: letters.letters with no space, e.g. example.com
    if let Some(i) = c.find('.') {
        let (a, b) = (&c[..i], &c[i + 1..]);
        if !a.is_empty()
            && b.len() >= 2
            && b.chars().all(|ch| ch.is_ascii_lowercase() || ch == '.')
            && a.chars().all(|ch| ch.is_alphanumeric() || ch == '-')
        {
            return true;
        }
    }
    false
}

pub fn tokenize(text: &str) -> Vec<Token<'_>> {
    let mut out = Vec::new();
    let bytes_len = text.len();
    let mut i = 0;
    let mut at_chunk_start = true;
    while i < bytes_len {
        let c = text[i..].chars().next().unwrap();
        if c.is_whitespace() {
            let start = i;
            while i < bytes_len {
                let ch = text[i..].chars().next().unwrap();
                if !ch.is_whitespace() {
                    break;
                }
                i += ch.len_utf8();
            }
            out.push(Token {
                text: &text[start..i],
                start,
                end: i,
                kind: TokKind::Space,
            });
            at_chunk_start = true;
            continue;
        }
        if at_chunk_start {
            at_chunk_start = false;
            let end = text[i..]
                .find(char::is_whitespace)
                .map(|n| i + n)
                .unwrap_or(bytes_len);
            let chunk = &text[i..end];
            if looks_technical(chunk) {
                // keep trailing sentence punctuation as its own token
                let trimmed = chunk.trim_end_matches(|ch: char| {
                    matches!(ch, ',' | '.' | ';' | ':' | '!' | '?' | ')' | '"')
                });
                let tend = i + trimmed.len().max(1).min(chunk.len());
                out.push(Token {
                    text: &text[i..tend],
                    start: i,
                    end: tend,
                    kind: TokKind::Other,
                });
                i = tend;
                continue;
            }
        }
        if c.is_alphabetic() {
            let start = i;
            i += c.len_utf8();
            while i < bytes_len {
                let ch = text[i..].chars().next().unwrap();
                if ch.is_alphabetic() {
                    i += ch.len_utf8();
                } else if is_apostrophe(ch) {
                    let next = text[i + ch.len_utf8()..].chars().next();
                    if next.map(|n| n.is_alphabetic()).unwrap_or(false) {
                        i += ch.len_utf8();
                    } else {
                        break;
                    }
                } else {
                    break;
                }
            }
            out.push(Token {
                text: &text[start..i],
                start,
                end: i,
                kind: TokKind::Word,
            });
        } else if c.is_numeric() {
            let start = i;
            while i < bytes_len {
                let ch = text[i..].chars().next().unwrap();
                if ch.is_alphanumeric()
                    || ((ch == '.' || ch == ',' || ch == ':')
                        && text[i + 1..]
                            .chars()
                            .next()
                            .map(|n| n.is_numeric())
                            .unwrap_or(false))
                {
                    i += ch.len_utf8();
                } else {
                    break;
                }
            }
            out.push(Token {
                text: &text[start..i],
                start,
                end: i,
                kind: TokKind::Other,
            });
        } else {
            let start = i;
            i += c.len_utf8();
            out.push(Token {
                text: &text[start..i],
                start,
                end: i,
                kind: TokKind::Punct,
            });
        }
    }
    out
}

const ABBREVIATIONS: &[&str] = &[
    "mr", "mrs", "ms", "dr", "prof", "sr", "jr", "st", "vs", "etc", "e.g", "i.e", "eg", "ie",
    "fig", "no", "inc", "ltd", "co", "approx", "dept", "est", "jan", "feb", "mar", "apr", "jun",
    "jul", "aug", "sep", "sept", "oct", "nov", "dec", "u.s", "u.k", "a.m", "p.m", "al", "cf", "ed",
    "vol",
];

/// Byte ranges of sentences (trimmed of surrounding whitespace).
pub fn sentences(text: &str) -> Vec<(usize, usize)> {
    let mut out = Vec::new();
    let mut start = 0usize;
    let chars: Vec<(usize, char)> = text.char_indices().collect();
    let n = chars.len();
    let mut k = 0;
    let push = |out: &mut Vec<(usize, usize)>, s: usize, e: usize| {
        let seg = &text[s..e];
        let lead = seg.len() - seg.trim_start().len();
        let trimmed = seg.trim();
        if !trimmed.is_empty() {
            out.push((s + lead, s + lead + trimmed.len()));
        }
    };
    while k < n {
        let (i, c) = chars[k];
        let mut boundary = None;
        if c == '\n' {
            boundary = Some(i + 1);
        } else if c == '.' || c == '!' || c == '?' || c == '\u{2026}' {
            // swallow runs of terminators and closing quotes/brackets
            let mut j = k + 1;
            while j < n
                && matches!(
                    chars[j].1,
                    '.' | '!' | '?' | '"' | '\'' | ')' | '\u{201D}' | '\u{2019}' | ']'
                )
            {
                j += 1;
            }
            let end = if j < n { chars[j].0 } else { text.len() };
            let followed_by_space = j >= n || chars[j].1.is_whitespace();
            let mut ok = followed_by_space;
            if ok && c == '.' {
                // abbreviation check: the word right before the dot
                let before = &text[start..i];
                let last = before
                    .rsplit(|ch: char| ch.is_whitespace() || ch == '(')
                    .next()
                    .unwrap_or("")
                    .to_lowercase();
                if ABBREVIATIONS.contains(&last.as_str())
                    || (last.chars().count() == 1
                        && last.chars().all(|ch| ch.is_alphabetic())
                        && last != "i"
                        && last != "a")
                {
                    ok = false;
                }
                // next visible char lowercase => probably not a boundary
                let mut m = j;
                while m < n && chars[m].1.is_whitespace() && chars[m].1 != '\n' {
                    m += 1;
                }
                if ok
                    && m < n
                    && chars[m].1.is_lowercase()
                    && ABBREVIATIONS.iter().any(|a| last.ends_with(a))
                {
                    ok = false;
                }
            }
            if ok {
                boundary = Some(end);
                k = j.saturating_sub(1);
            }
        }
        if let Some(b) = boundary {
            push(&mut out, start, b);
            start = b;
        }
        k += 1;
    }
    if start < text.len() {
        push(&mut out, start, text.len());
    }
    out
}

/// Maps UTF-8 byte offsets to UTF-16 code-unit offsets.
pub struct Utf16Map {
    map: Vec<u32>,
}

impl Utf16Map {
    pub fn new(text: &str) -> Self {
        let mut map = vec![0u32; text.len() + 1];
        let mut u16pos = 0u32;
        for (i, c) in text.char_indices() {
            for b in 0..c.len_utf8() {
                map[i + b] = u16pos;
            }
            u16pos += c.len_utf16() as u32;
        }
        map[text.len()] = u16pos;
        Utf16Map { map }
    }
    pub fn at(&self, byte: usize) -> usize {
        self.map[byte.min(self.map.len() - 1)] as usize
    }
}

/// Convert a UTF-16 offset back to a byte offset (clamped to a char boundary).
pub fn utf16_to_byte(text: &str, utf16: usize) -> usize {
    let mut u = 0usize;
    for (i, c) in text.char_indices() {
        if u >= utf16 {
            return i;
        }
        u += c.len_utf16();
    }
    text.len()
}

/// Rough English syllable count, good enough for readability formulas.
pub fn syllables(word: &str) -> usize {
    let w: Vec<char> = word
        .to_lowercase()
        .chars()
        .filter(|c| c.is_alphabetic())
        .collect();
    if w.is_empty() {
        return 0;
    }
    let is_vowel = |c: char| matches!(c, 'a' | 'e' | 'i' | 'o' | 'u' | 'y');
    let mut count = 0;
    let mut prev = false;
    for &c in &w {
        let v = is_vowel(c);
        if v && !prev {
            count += 1;
        }
        prev = v;
    }
    let n = w.len();
    if n > 2
        && w[n - 1] == 'e'
        && !is_vowel(w[n - 2])
        && !(w[n - 2] == 'l' && n > 3 && !is_vowel(w[n - 3]))
    {
        count -= 1;
    }
    if n > 3
        && w[n - 2] == 'e'
        && w[n - 1] == 'd'
        && !matches!(w[n - 3], 't' | 'd')
        && !is_vowel(w[n - 3])
    {
        count -= 1;
    }
    count.max(1) as usize
}

pub fn capitalize(s: &str) -> String {
    let mut c = s.chars();
    match c.next() {
        Some(f) => f.to_uppercase().collect::<String>() + c.as_str(),
        None => String::new(),
    }
}

/// Carry the capitalisation of `original` over to `replacement`.
pub fn match_case(original: &str, replacement: &str) -> String {
    let first_upper = original
        .chars()
        .next()
        .map(|c| c.is_uppercase())
        .unwrap_or(false);
    if first_upper {
        capitalize(replacement)
    } else {
        replacement.to_string()
    }
}
