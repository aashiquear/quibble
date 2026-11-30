//! File import: turn Word, PDF, Markdown, HTML and plain-text files into text the checker can read.

use serde::Serialize;
use std::io::Read;

#[derive(Debug, Serialize)]
pub struct Extracted {
    pub text: String,
    pub format: String,
    pub warning: Option<String>,
}

pub fn extract(name: &str, bytes: &[u8]) -> Result<Extracted, String> {
    let ext = name.rsplit('.').next().unwrap_or("").to_lowercase();
    let is_zip = bytes.starts_with(b"PK\x03\x04");
    let is_pdf = bytes.starts_with(b"%PDF");
    if ext == "docx" || (is_zip && ext != "odt") {
        return Ok(Extracted {
            text: docx_text(bytes)?,
            format: "docx".into(),
            warning: None,
        });
    }
    if ext == "pdf" || is_pdf {
        return pdf_text(bytes);
    }
    if ext == "doc" {
        return Err(
            "Old binary .doc files are not supported. Save the file as .docx and try again.".into(),
        );
    }
    let s = String::from_utf8_lossy(bytes).to_string();
    Ok(match ext.as_str() {
        "html" | "htm" => Extracted {
            text: html_to_text(&s),
            format: "html".into(),
            warning: None,
        },
        "md" | "markdown" => Extracted {
            text: s,
            format: "markdown".into(),
            warning: None,
        },
        _ => Extracted {
            text: s,
            format: "text".into(),
            warning: None,
        },
    })
}

#[cfg(feature = "pdf")]
fn pdf_text(bytes: &[u8]) -> Result<Extracted, String> {
    // pdf-extract can panic on malformed files; contain it.
    let owned = bytes.to_vec();
    let res = std::panic::catch_unwind(move || pdf_extract::extract_text_from_mem(&owned));
    let text = match res {
        Ok(Ok(t)) => t,
        Ok(Err(e)) => return Err(format!("Could not read this PDF: {e}")),
        Err(_) => return Err("Could not read this PDF (unsupported structure).".into()),
    };
    let text = tidy_pdf(&text);
    let warning = if text.trim().is_empty() {
        Some("No text layer found. Scanned PDFs need OCR first.".to_string())
    } else {
        Some(
            "PDF text loses its layout; expect odd line breaks around columns and tables."
                .to_string(),
        )
    };
    Ok(Extracted {
        text,
        format: "pdf".into(),
        warning,
    })
}

#[cfg(not(feature = "pdf"))]
fn pdf_text(_bytes: &[u8]) -> Result<Extracted, String> {
    Err("PDF import is not included in this build. Use the Quibble desktop app, or rebuild the WASM core with the `pdf` feature.".into())
}

/// Re-join lines that PDF extraction broke mid-sentence.
#[cfg_attr(not(feature = "pdf"), allow(dead_code))]
fn tidy_pdf(raw: &str) -> String {
    let mut out = String::new();
    for para in raw.split("\n\n") {
        let mut joined = String::new();
        for line in para.lines() {
            let line = line.trim();
            if line.is_empty() {
                continue;
            }
            if joined.ends_with('-')
                && line
                    .chars()
                    .next()
                    .map(|c| c.is_lowercase())
                    .unwrap_or(false)
            {
                joined.pop();
            } else if !joined.is_empty() {
                joined.push(' ');
            }
            joined.push_str(line);
        }
        if !joined.is_empty() {
            out.push_str(&joined);
            out.push_str("\n\n");
        }
    }
    out.trim_end().to_string()
}

fn docx_text(bytes: &[u8]) -> Result<String, String> {
    use quick_xml::events::Event;
    let mut archive = zip::ZipArchive::new(std::io::Cursor::new(bytes))
        .map_err(|_| "This does not look like a .docx file.".to_string())?;
    let mut xml = String::new();
    archive
        .by_name("word/document.xml")
        .map_err(|_| {
            "This .docx has no document body (is it a different Office format?).".to_string()
        })?
        .read_to_string(&mut xml)
        .map_err(|e| e.to_string())?;
    let mut reader = quick_xml::Reader::from_str(&xml);
    let mut out = String::new();
    let mut in_text = false;
    loop {
        match reader.read_event() {
            Ok(Event::Start(e)) => match e.name().as_ref() {
                b"w:t" => in_text = true,
                b"w:tab" => out.push('\t'),
                b"w:br" | b"w:cr" => out.push('\n'),
                _ => {}
            },
            Ok(Event::Empty(e)) => match e.name().as_ref() {
                b"w:tab" => out.push('\t'),
                b"w:br" | b"w:cr" => out.push('\n'),
                b"w:p" => out.push('\n'),
                _ => {}
            },
            Ok(Event::End(e)) => match e.name().as_ref() {
                b"w:t" => in_text = false,
                b"w:p" => out.push('\n'),
                b"w:tc" => out.push('\t'),
                _ => {}
            },
            Ok(Event::Text(t)) if in_text => {
                out.push_str(&t.unescape().map_err(|e| e.to_string())?)
            }
            Ok(Event::Eof) => break,
            Err(e) => return Err(format!("Could not read this .docx: {e}")),
            _ => {}
        }
    }
    Ok(out.trim_end().to_string())
}

fn decode_entities(s: &str) -> String {
    let mut out = String::with_capacity(s.len());
    let mut rest = s;
    while let Some(i) = rest.find('&') {
        out.push_str(&rest[..i]);
        rest = &rest[i..];
        let end = rest[..rest.len().min(12)].find(';');
        let Some(end) = end else {
            out.push('&');
            rest = &rest[1..];
            continue;
        };
        let ent = &rest[1..end];
        let rep = match ent {
            "amp" => Some('&'),
            "lt" => Some('<'),
            "gt" => Some('>'),
            "quot" => Some('"'),
            "apos" | "#39" => Some('\''),
            "nbsp" => Some(' '),
            "mdash" => Some('\u{2014}'),
            "ndash" => Some('\u{2013}'),
            "hellip" => Some('\u{2026}'),
            "rsquo" => Some('\u{2019}'),
            "lsquo" => Some('\u{2018}'),
            "rdquo" => Some('\u{201D}'),
            "ldquo" => Some('\u{201C}'),
            _ => ent
                .strip_prefix("#x")
                .or_else(|| ent.strip_prefix("#X"))
                .and_then(|h| u32::from_str_radix(h, 16).ok())
                .or_else(|| ent.strip_prefix('#').and_then(|d| d.parse().ok()))
                .and_then(char::from_u32),
        };
        match rep {
            Some(c) => {
                out.push(c);
                rest = &rest[end + 1..];
            }
            None => {
                out.push('&');
                rest = &rest[1..];
            }
        }
    }
    out.push_str(rest);
    out
}

/// Readable text from HTML: drops scripts/styles/navigation, turns block tags into line breaks.
pub fn html_to_text(html: &str) -> String {
    const SKIP: &[&str] = &[
        "script", "style", "noscript", "svg", "head", "nav", "footer", "iframe", "template",
        "form", "button", "select",
    ];
    const BLOCK: &[&str] = &[
        "p",
        "div",
        "br",
        "li",
        "tr",
        "h1",
        "h2",
        "h3",
        "h4",
        "h5",
        "h6",
        "section",
        "article",
        "blockquote",
        "pre",
        "ul",
        "ol",
        "table",
        "header",
        "main",
        "aside",
        "figure",
        "hr",
        "dd",
        "dt",
    ];
    let mut out = String::new();
    let mut i = 0;
    let lower = html.to_ascii_lowercase();
    let mut skip_until: Option<String> = None;
    while i < html.len() {
        let Some(lt) = html[i..].find('<') else {
            if skip_until.is_none() {
                out.push_str(&decode_entities(&html[i..]));
            }
            break;
        };
        if skip_until.is_none() {
            out.push_str(&decode_entities(&html[i..i + lt]));
        }
        let tag_start = i + lt;
        if html[tag_start..].starts_with("<!--") {
            i = html[tag_start..]
                .find("-->")
                .map(|e| tag_start + e + 3)
                .unwrap_or(html.len());
            continue;
        }
        let Some(gt) = html[tag_start..].find('>') else {
            break;
        };
        let tag_end = tag_start + gt;
        let inner = &lower[tag_start + 1..tag_end];
        let closing = inner.starts_with('/');
        let name: String = inner
            .trim_start_matches('/')
            .chars()
            .take_while(|c| c.is_ascii_alphanumeric())
            .collect();
        i = tag_end + 1;
        if let Some(until) = &skip_until {
            if closing && &name == until {
                skip_until = None;
            }
            continue;
        }
        if !closing && SKIP.contains(&name.as_str()) && !inner.ends_with('/') {
            skip_until = Some(name);
            continue;
        }
        if BLOCK.contains(&name.as_str()) && !out.ends_with('\n') {
            out.push('\n');
        }
        if name == "li" && !closing {
            out.push_str("• ");
        }
    }
    // collapse whitespace: runs of spaces → one, 3+ newlines → 2
    let mut tidy = String::with_capacity(out.len());
    for line in out.lines() {
        let l = line.split_whitespace().collect::<Vec<_>>().join(" ");
        if l.is_empty() {
            if !tidy.ends_with("\n\n") && !tidy.is_empty() {
                tidy.push('\n');
            }
        } else {
            tidy.push_str(&l);
            tidy.push('\n');
        }
    }
    tidy.trim().to_string()
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::io::Write;

    fn make_docx(body: &str) -> Vec<u8> {
        let mut buf = std::io::Cursor::new(Vec::new());
        {
            let mut z = zip::ZipWriter::new(&mut buf);
            z.start_file(
                "word/document.xml",
                zip::write::SimpleFileOptions::default(),
            )
            .unwrap();
            z.write_all(body.as_bytes()).unwrap();
            z.finish().unwrap();
        }
        buf.into_inner()
    }

    #[test]
    fn reads_docx_paragraphs() {
        let xml = r#"<?xml version="1.0"?><w:document xmlns:w="x"><w:body><w:p><w:r><w:t>Hello </w:t></w:r><w:r><w:t>world &amp; all</w:t></w:r></w:p><w:p><w:r><w:t>Second</w:t><w:br/><w:t>line</w:t></w:r></w:p></w:body></w:document>"#;
        let e = extract("letter.docx", &make_docx(xml)).unwrap();
        assert_eq!(e.text, "Hello world & all\nSecond\nline");
        assert_eq!(e.format, "docx");
    }

    #[test]
    fn html_becomes_readable_text() {
        let html = "<html><head><title>x</title><style>p{}</style></head><body><nav>Menu</nav><h1>Title</h1><p>One&nbsp;two <b>three</b>.</p><script>alert(1)</script><ul><li>a</li><li>b</li></ul></body></html>";
        assert_eq!(html_to_text(html), "Title\nOne two three.\n• a\n• b");
    }

    #[test]
    fn plain_formats_pass_through() {
        assert_eq!(extract("a.md", b"# Hi").unwrap().format, "markdown");
        assert_eq!(
            extract("a.txt", "caf\u{e9}".as_bytes()).unwrap().text,
            "caf\u{e9}"
        );
        assert!(extract("old.doc", b"\xD0\xCF\x11\xE0").is_err());
    }
}
