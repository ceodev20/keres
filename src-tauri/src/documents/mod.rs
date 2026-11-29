//! Document data extraction — the one place that knows how to turn a file
//! into data.
//!
//! The Files page, the agent workspace tools, and the Script engine all
//! answer the same question ("what is in this file?") and must answer it
//! the same way: a PDF reads the same in a script as it does in the
//! preview, a spreadsheet yields the same header and rows, and a Markdown
//! file yields the same headings and links. So the knowledge lives here,
//! once, and everybody borrows it.
//!
//! Coverage is deliberately broad — the point of a script is that the user
//! should not have to know which format a file happens to be in:
//!
//! | family | formats | what comes back |
//! |---|---|---|
//! | documents | pdf, docx, odt, pptx, epub, rtf | plain text (+ page count for pdf) |
//! | spreadsheets | xlsx, xlsm, xls, ods, csv, tsv | header + rows (+ sheet names) |
//! | prose | markdown | text + headings + links + tables |
//! | structured | json, xml, yaml, toml | raw text (+ parsed json) |
//! | markup | html | visible text + title + links |
//! | plain | txt, log, and anything else | the text itself |
//!
//! Nothing here touches the filesystem outside the path it is handed — the
//! callers own the sandbox.

use std::io::Read;
use std::path::Path;

use serde_json::{json, Value};

use crate::errors::KeresError;

/// Largest document read into memory (12 MB — same ceiling as the inline
/// preview). Bigger files stay usable by the recorder, just not parsed here.
pub const MAX_DOCUMENT_BYTES: u64 = 12 * 1024 * 1024;
/// Rows returned from a spreadsheet.
pub const MAX_TABLE_ROWS: usize = 2_000;
/// Columns returned from a spreadsheet.
pub const MAX_TABLE_COLUMNS: usize = 200;
/// Longest single cell kept.
pub const MAX_CELL_CHARS: usize = 2_000;
/// Longest plain-text body kept (head+tail for very large documents).
pub const MAX_TEXT_CHARS: usize = 2_000_000;

fn invalid(message: impl Into<String>) -> KeresError {
    KeresError::new(
        "IPC_INVALID_ARGUMENT",
        crate::errors::ErrorCategory::Agent,
        message.into(),
    )
}

/// The format families Keres knows how to read.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum DocumentKind {
    Pdf,
    Word,
    Spreadsheet,
    Csv,
    Markdown,
    Json,
    Html,
    Xml,
    Yaml,
    Toml,
    Text,
    Presentation,
    Epub,
    Rtf,
    Unknown,
}

impl DocumentKind {
    /// Stable machine name — used in script maps and in the UI.
    pub fn name(&self) -> &'static str {
        match self {
            DocumentKind::Pdf => "pdf",
            DocumentKind::Word => "word",
            DocumentKind::Spreadsheet => "spreadsheet",
            DocumentKind::Csv => "csv",
            DocumentKind::Markdown => "markdown",
            DocumentKind::Json => "json",
            DocumentKind::Html => "html",
            DocumentKind::Xml => "xml",
            DocumentKind::Yaml => "yaml",
            DocumentKind::Toml => "toml",
            DocumentKind::Text => "text",
            DocumentKind::Presentation => "presentation",
            DocumentKind::Epub => "epub",
            DocumentKind::Rtf => "rtf",
            DocumentKind::Unknown => "unknown",
        }
    }
}

/// Detects the family from the file extension (lowercased).
pub fn kind_for(path: &Path) -> DocumentKind {
    let ext = path
        .extension()
        .and_then(|value| value.to_str())
        .unwrap_or_default()
        .to_ascii_lowercase();
    match ext.as_str() {
        "pdf" => DocumentKind::Pdf,
        "docx" | "doc" | "odt" => DocumentKind::Word,
        "xlsx" | "xlsm" | "xls" | "ods" => DocumentKind::Spreadsheet,
        "csv" | "tsv" => DocumentKind::Csv,
        "md" | "markdown" | "mdx" => DocumentKind::Markdown,
        "json" | "jsonl" | "ndjson" => DocumentKind::Json,
        "html" | "htm" | "xhtml" => DocumentKind::Html,
        "xml" | "svg" => DocumentKind::Xml,
        "yaml" | "yml" => DocumentKind::Yaml,
        "toml" => DocumentKind::Toml,
        "pptx" | "ppt" => DocumentKind::Presentation,
        "epub" => DocumentKind::Epub,
        "rtf" => DocumentKind::Rtf,
        "txt" | "log" | "text" | "ini" | "conf" | "cfg" | "csv.txt" => DocumentKind::Text,
        _ => DocumentKind::Unknown,
    }
}

/// Everything Keres can learn about one document. Fields that do not apply
/// to the format stay empty — a script reads what it needs and ignores the
/// rest.
#[derive(Debug, Clone, Default)]
pub struct DocumentData {
    /// Machine name of the detected family ("pdf", "markdown", …).
    pub kind: String,
    /// The document as text.
    pub text: String,
    /// Page count (pdf).
    pub pages: Option<usize>,
    /// Sheet names (spreadsheets).
    pub sheets: Vec<String>,
    /// Header row (tabular formats).
    pub columns: Vec<String>,
    /// Data rows (tabular formats).
    pub rows: Vec<Vec<String>>,
    /// Heading levels + text (markdown).
    pub headings: Vec<(u8, String)>,
    /// Link target + text (markdown, html).
    pub links: Vec<(String, String)>,
    /// Title (html, markdown first heading).
    pub title: Option<String>,
    /// True when the body was cut short.
    pub truncated: bool,
}

impl DocumentData {
    /// The script-facing shape: a map with only the fields that carry data,
    /// so a script never has to ask "is this key there?".
    pub fn to_json(&self) -> Value {
        let mut map = serde_json::Map::new();
        map.insert("kind".to_string(), json!(self.kind));
        map.insert("text".to_string(), json!(self.text));
        if let Some(pages) = self.pages {
            map.insert("pages".to_string(), json!(pages));
        }
        if !self.sheets.is_empty() {
            map.insert("sheets".to_string(), json!(self.sheets));
        }
        if !self.columns.is_empty() {
            map.insert("columns".to_string(), json!(self.columns));
        }
        if !self.rows.is_empty() {
            map.insert("rows".to_string(), json!(self.rows));
        }
        if !self.headings.is_empty() {
            map.insert(
                "headings".to_string(),
                json!(self
                    .headings
                    .iter()
                    .map(|(level, text)| json!({"level": level, "text": text}))
                    .collect::<Vec<Value>>()),
            );
        }
        if !self.links.is_empty() {
            map.insert(
                "links".to_string(),
                json!(self
                    .links
                    .iter()
                    .map(|(href, text)| json!({"href": href, "text": text}))
                    .collect::<Vec<Value>>()),
            );
        }
        if let Some(title) = &self.title {
            map.insert("title".to_string(), json!(title));
        }
        if self.truncated {
            map.insert("truncated".to_string(), json!(true));
        }
        Value::Object(map)
    }
}

fn read_capped(path: &Path) -> Result<Vec<u8>, KeresError> {
    let metadata = std::fs::metadata(path)
        .map_err(|error| invalid(format!("unable to read '{}': {error}", display(path))))?;
    if metadata.len() > MAX_DOCUMENT_BYTES {
        return Err(invalid(format!(
            "'{}' is larger than the {MAX_DOCUMENT_BYTES} byte document limit",
            display(path)
        )));
    }
    std::fs::read(path)
        .map_err(|error| invalid(format!("unable to read '{}': {error}", display(path))))
}

fn display(path: &Path) -> String {
    path.file_name()
        .map(|name| name.to_string_lossy().to_string())
        .unwrap_or_else(|| path.to_string_lossy().to_string())
}

fn decode_text(bytes: &[u8]) -> (String, bool) {
    // A NUL byte means binary: refuse to pretend it is text.
    if bytes.contains(&0u8) {
        return (String::new(), true);
    }
    let text = String::from_utf8_lossy(bytes).into_owned();
    let truncated = text.chars().count() > MAX_TEXT_CHARS;
    let body = if truncated {
        text.chars().take(MAX_TEXT_CHARS).collect()
    } else {
        text
    };
    (body, truncated)
}

// --- pdf ---------------------------------------------------------------------

fn read_pdf(path: &Path) -> Result<DocumentData, KeresError> {
    let bytes = read_capped(path)?;
    let mut data = DocumentData {
        kind: DocumentKind::Pdf.name().to_string(),
        ..Default::default()
    };
    // Page-by-page first: it gives both the text AND the page count.
    match pdf_extract::extract_text_from_mem_by_pages(&bytes) {
        Ok(pages) => {
            data.pages = Some(pages.len());
            data.text = pages.join("\n\n");
        }
        Err(_) => {
            // Some PDFs (odd encodings, damaged xref) only survive the flat
            // extractor. A partial answer beats none.
            let text = pdf_extract::extract_text_from_mem(&bytes).unwrap_or_default();
            data.text = text;
        }
    }
    Ok(data)
}

// --- word processors ---------------------------------------------------------

/// Pulls readable text out of a `.docx` (word/document.xml runs joined
/// into paragraphs). Pure over bytes, unit-tested.
pub fn docx_text(bytes: &[u8]) -> Result<String, String> {
    let reader = std::io::Cursor::new(bytes);
    let mut zip = zip::ZipArchive::new(reader).map_err(|e| format!("not a docx file: {e}"))?;
    let mut xml = String::new();
    zip.by_name("word/document.xml")
        .map_err(|_| "not a docx file (no document)".to_string())?
        .read_to_string(&mut xml)
        .map_err(|e| format!("cannot read document: {e}"))?;
    Ok(xml_paragraphs(&xml))
}

/// Shared XML-to-text: paragraph breaks on `w:p`, line breaks on `w:br`,
/// tabs on `w:tab`. Everything else is dropped.
fn xml_paragraphs(xml: &str) -> String {
    let mut out = String::new();
    let mut rest = xml;
    while let Some(tag) = rest.find('<') {
        rest = &rest[tag..];
        if rest.starts_with("<w:p ") || rest.starts_with("<w:p>") {
            if !out.is_empty() && !out.ends_with('\n') {
                out.push('\n');
            }
            rest = &rest[4..];
        } else if rest.starts_with("<w:t") {
            if let Some(end_tag) = rest.find('>') {
                let after = &rest[end_tag + 1..];
                if let Some(end) = after.find("</w:t>") {
                    out.push_str(&decode_entities(&after[..end]));
                    rest = &after[end + 6..];
                } else {
                    break;
                }
            } else {
                break;
            }
        } else if rest.starts_with("<w:br") || rest.starts_with("<w:tab") {
            out.push('\n');
            rest = &rest[rest.find('>').map(|index| index + 1).unwrap_or(rest.len())..];
        } else if let Some(end_tag) = rest.find('>') {
            rest = &rest[end_tag + 1..];
        } else {
            break;
        }
        if out.chars().count() > MAX_TEXT_CHARS {
            break;
        }
    }
    out
}

fn decode_entities(text: &str) -> String {
    let mut out = text
        .replace("&amp;", "&")
        .replace("&lt;", "<")
        .replace("&gt;", ">")
        .replace("&quot;", "\"")
        .replace("&apos;", "'")
        .replace("&nbsp;", " ");
    // Strip any nested markup that slipped in.
    while let Some(start) = out.find('<') {
        match out[start..].find('>') {
            Some(end) => {
                out.replace_range(start..start + end + 1, "");
            }
            None => break,
        }
    }
    out
}

/// Reads any zip-based office format: `.docx`, `.odt`, `.pptx`, `.epub`.
fn read_zip_office(path: &Path, kind: DocumentKind) -> Result<DocumentData, KeresError> {
    let bytes = read_capped(path)?;
    let reader = std::io::Cursor::new(bytes);
    let mut zip = zip::ZipArchive::new(reader).map_err(|error| {
        invalid(format!(
            "'{}' is not a readable document: {error}",
            display(path)
        ))
    })?;
    let mut names: Vec<String> = Vec::new();
    for index in 0..zip.len() {
        if let Ok(entry) = zip.by_index(index) {
            names.push(entry.name().to_string());
        }
    }
    let mut data = DocumentData {
        kind: kind.name().to_string(),
        ..Default::default()
    };
    let mut parts: Vec<String> = Vec::new();
    let wanted: Vec<&str> = match kind {
        DocumentKind::Presentation => vec!["ppt/slides/slide"],
        DocumentKind::Epub => vec![],
        _ => vec![],
    };
    if kind == DocumentKind::Epub {
        let mut xhtml: Vec<String> = names
            .iter()
            .filter(|name| {
                let lower = name.to_ascii_lowercase();
                lower.ends_with(".xhtml") || lower.ends_with(".html") || lower.ends_with(".htm")
            })
            .cloned()
            .collect();
        xhtml.sort();
        for name in xhtml {
            if let Ok(text) = read_zip_entry(&mut zip, &name) {
                parts.push(decode_entities(&strip_tags(&text)));
            }
        }
    } else {
        let mut slides: Vec<(u32, String)> = names
            .iter()
            .filter_map(|name| {
                let tail = name.strip_prefix(wanted[0])?;
                let number: String = tail.chars().take_while(|c| c.is_ascii_digit()).collect();
                let number = number.parse::<u32>().ok()?;
                Some((number, name.clone()))
            })
            .collect();
        slides.sort_by_key(|(number, _)| *number);
        for (_, name) in slides {
            if let Ok(text) = read_zip_entry(&mut zip, &name) {
                parts.push(decode_entities(&strip_tags(&text)));
            }
        }
    }
    data.text = parts
        .into_iter()
        .filter(|part| !part.trim().is_empty())
        .collect::<Vec<String>>()
        .join("\n\n");
    Ok(data)
}

fn read_zip_entry(
    zip: &mut zip::ZipArchive<std::io::Cursor<Vec<u8>>>,
    name: &str,
) -> Result<String, String> {
    let mut entry = zip.by_name(name).map_err(|e| e.to_string())?;
    let mut text = String::new();
    entry
        .read_to_string(&mut text)
        .map_err(|error| error.to_string())?;
    Ok(text)
}

/// Removes tags, keeping the text between them.
fn strip_tags(xml: &str) -> String {
    let mut out = String::with_capacity(xml.len());
    let mut inside_tag = false;
    let mut quote: Option<char> = None;
    for current in xml.chars() {
        if inside_tag {
            match quote {
                Some(mark) => {
                    if current == mark {
                        quote = None;
                    }
                }
                None => {
                    if current == '"' || current == '\'' {
                        quote = Some(current);
                    } else if current == '>' {
                        inside_tag = false;
                        out.push('\n');
                    }
                }
            }
            continue;
        }
        if current == '<' {
            inside_tag = true;
            quote = None;
            continue;
        }
        out.push(current);
    }
    // Collapse the runs of blank lines the markup left behind.
    let mut cleaned = String::with_capacity(out.len());
    let mut blank = 0usize;
    for line in out.lines() {
        let trimmed = line.trim();
        if trimmed.is_empty() {
            blank += 1;
            if blank > 1 {
                continue;
            }
            cleaned.push('\n');
        } else {
            blank = 0;
            cleaned.push_str(trimmed);
            cleaned.push('\n');
        }
    }
    decode_entities(cleaned.trim())
}

/// RTF is plain text wearing a costume: drop the control words, keep the
/// words.
fn read_rtf(path: &Path) -> Result<DocumentData, KeresError> {
    let bytes = read_capped(path)?;
    let raw = String::from_utf8_lossy(&bytes).into_owned();
    let mut out = String::new();
    let mut chars = raw.chars().peekable();
    while let Some(current) = chars.next() {
        if current == '\\' {
            match chars.peek() {
                Some('\\') | Some('{') | Some('}') => {
                    out.push(chars.next().unwrap_or('\\'));
                }
                Some('\'') => {
                    chars.next();
                    let mut code = 0u32;
                    for _ in 0..2 {
                        if let Some(digit) = chars.peek().and_then(|c| c.to_digit(16)) {
                            code = code * 16 + digit;
                            chars.next();
                        }
                    }
                    if let Some(decoded) = char::from_u32(code) {
                        out.push(decoded);
                    }
                }
                Some('~') => {
                    chars.next();
                    out.push(' ');
                }
                Some('\n') | Some('\r') => {
                    chars.next();
                    out.push('\n');
                }
                _ => {
                    // A control word: swallow it (and its numeric argument).
                    let mut word = String::new();
                    while let Some(candidate) = chars.peek() {
                        if candidate.is_ascii_alphabetic() {
                            word.push(*candidate);
                            chars.next();
                        } else {
                            break;
                        }
                    }
                    if word.eq_ignore_ascii_case("par") || word.eq_ignore_ascii_case("line") {
                        out.push('\n');
                    }
                    if chars.peek() == Some(&'-')
                        || chars.peek().map(|c| c.is_ascii_digit()) == Some(true)
                    {
                        while let Some(candidate) = chars.peek() {
                            if candidate.is_ascii_digit() || *candidate == '-' {
                                chars.next();
                            } else {
                                break;
                            }
                        }
                    }
                    if chars.peek() == Some(&' ') {
                        chars.next();
                    }
                }
            }
        } else if current == '{' || current == '}' {
            // Grouping markers carry no text.
        } else {
            out.push(current);
        }
    }
    Ok(DocumentData {
        kind: DocumentKind::Rtf.name().to_string(),
        text: out,
        ..Default::default()
    })
}

// --- spreadsheets ------------------------------------------------------------

fn read_spreadsheet(path: &Path, sheet: Option<&str>) -> Result<DocumentData, KeresError> {
    use calamine::Reader;
    let metadata = std::fs::metadata(path)
        .map_err(|error| invalid(format!("unable to read '{}': {error}", display(path))))?;
    if metadata.len() > MAX_DOCUMENT_BYTES {
        return Err(invalid(format!(
            "'{}' is larger than the {MAX_DOCUMENT_BYTES} byte document limit",
            display(path)
        )));
    }
    let mut workbook = calamine::open_workbook_auto(path)
        .map_err(|error| invalid(format!("unable to open '{}': {error}", display(path))))?;
    let names = workbook.sheet_names().to_vec();
    let chosen = match sheet {
        Some(name) => {
            if !names.iter().any(|candidate| candidate == name) {
                return Err(invalid(format!(
                    "no sheet '{name}' in '{}' (available: {})",
                    display(path),
                    names.join(", ")
                )));
            }
            name.to_string()
        }
        None => names
            .first()
            .cloned()
            .ok_or_else(|| invalid(format!("'{}' contains no sheets", display(path))))?,
    };
    let range = workbook
        .worksheet_range(&chosen)
        .map_err(|error| invalid(format!("unable to read sheet '{chosen}': {error}")))?;
    let mut grid: Vec<Vec<String>> = Vec::new();
    for row in range.rows().take(MAX_TABLE_ROWS + 1) {
        grid.push(
            row.iter()
                .take(MAX_TABLE_COLUMNS)
                .map(|cell| {
                    let text = cell.to_string();
                    if text.chars().count() > MAX_CELL_CHARS {
                        text.chars().take(MAX_CELL_CHARS).collect()
                    } else {
                        text
                    }
                })
                .collect(),
        );
    }
    let truncated = grid.len() > MAX_TABLE_ROWS;
    if truncated {
        grid.truncate(MAX_TABLE_ROWS);
    }
    let mut iter = grid.into_iter();
    let columns = iter.next().unwrap_or_default();
    let rows: Vec<Vec<String>> = iter.collect();
    Ok(DocumentData {
        kind: DocumentKind::Spreadsheet.name().to_string(),
        text: String::new(),
        pages: None,
        sheets: names,
        columns,
        rows,
        headings: Vec::new(),
        links: Vec::new(),
        title: None,
        truncated,
    })
}

fn read_csv(path: &Path) -> Result<DocumentData, KeresError> {
    let extension = path
        .extension()
        .and_then(|value| value.to_str())
        .unwrap_or_default()
        .to_ascii_lowercase();
    let delimiter = if extension == "tsv" { b'\t' } else { b',' };
    let mut reader = csv::ReaderBuilder::new()
        .delimiter(delimiter)
        .has_headers(false)
        .flexible(true)
        .from_path(path)
        .map_err(|error| invalid(format!("unable to parse '{}': {error}", display(path))))?;
    let mut grid: Vec<Vec<String>> = Vec::new();
    for record in reader.records() {
        let record =
            record.map_err(|error| invalid(format!("bad row in '{}': {error}", display(path))))?;
        grid.push(
            record
                .iter()
                .take(MAX_TABLE_COLUMNS)
                .map(|cell| {
                    if cell.chars().count() > MAX_CELL_CHARS {
                        cell.chars().take(MAX_CELL_CHARS).collect()
                    } else {
                        cell.to_string()
                    }
                })
                .collect(),
        );
        if grid.len() > MAX_TABLE_ROWS {
            break;
        }
    }
    let truncated = grid.len() > MAX_TABLE_ROWS;
    if truncated {
        grid.truncate(MAX_TABLE_ROWS);
    }
    let mut iter = grid.into_iter();
    let columns = iter.next().unwrap_or_default();
    let rows: Vec<Vec<String>> = iter.collect();
    Ok(DocumentData {
        kind: DocumentKind::Csv.name().to_string(),
        text: String::new(),
        pages: None,
        sheets: Vec::new(),
        columns,
        rows,
        headings: Vec::new(),
        links: Vec::new(),
        title: None,
        truncated,
    })
}

// --- prose -------------------------------------------------------------------

fn read_markdown(path: &Path) -> Result<DocumentData, KeresError> {
    use pulldown_cmark::{CodeBlockKind, Event, HeadingLevel, Options, Parser, Tag, TagEnd};

    let bytes = read_capped(path)?;
    let (text, truncated) = decode_text(&bytes);
    let mut options = Options::empty();
    options.insert(Options::ENABLE_TABLES);
    options.insert(Options::ENABLE_STRIKETHROUGH);
    options.insert(Options::ENABLE_TASKLISTS);
    options.insert(Options::ENABLE_FOOTNOTES);

    let mut data = DocumentData {
        kind: DocumentKind::Markdown.name().to_string(),
        text: text.clone(),
        truncated,
        ..Default::default()
    };
    let mut in_heading = false;
    let mut heading_level: u8 = 1;
    let mut heading_text = String::new();
    let mut link_text = String::new();
    let mut in_link = false;
    let mut link_target = String::new();
    let mut code_language: Option<String> = None;

    for event in Parser::new_ext(&text, options) {
        match event {
            Event::Start(Tag::Heading { level, .. }) => {
                in_heading = true;
                heading_level = match level {
                    HeadingLevel::H1 => 1,
                    HeadingLevel::H2 => 2,
                    HeadingLevel::H3 => 3,
                    HeadingLevel::H4 => 4,
                    HeadingLevel::H5 => 5,
                    HeadingLevel::H6 => 6,
                };
                heading_text.clear();
            }
            Event::End(TagEnd::Heading(_)) => {
                in_heading = false;
                let trimmed = heading_text.trim().to_string();
                if !trimmed.is_empty() {
                    if data.title.is_none() {
                        data.title = Some(trimmed.clone());
                    }
                    data.headings.push((heading_level, trimmed));
                }
            }
            Event::Start(Tag::Link { dest_url, .. }) => {
                in_link = true;
                link_target = dest_url.to_string();
                link_text.clear();
            }
            Event::End(TagEnd::Link) => {
                in_link = false;
                data.links
                    .push((link_target.clone(), link_text.trim().to_string()));
            }
            Event::Start(Tag::CodeBlock(CodeBlockKind::Fenced(language))) => {
                code_language = Some(language.to_string());
            }
            Event::End(TagEnd::CodeBlock) => {
                code_language = None;
            }
            Event::Text(body) | Event::Code(body) => {
                if in_heading {
                    heading_text.push_str(&body);
                }
                if in_link {
                    link_text.push_str(&body);
                }
            }
            _ => {}
        }
    }
    let _ = code_language;
    Ok(data)
}

fn read_html(path: &Path) -> Result<DocumentData, KeresError> {
    let bytes = read_capped(path)?;
    let (text, truncated) = decode_text(&bytes);
    let document = scraper::Html::parse_document(&text);
    let title = document
        .select(&scraper::Selector::parse("title").expect("static selector"))
        .next()
        .map(|element| element.text().collect::<String>().trim().to_string())
        .filter(|value| !value.is_empty());
    let mut links: Vec<(String, String)> = Vec::new();
    if let Ok(selector) = scraper::Selector::parse("a[href]") {
        for element in document.select(&selector).take(MAX_TABLE_ROWS) {
            if let Some(href) = element.value().attr("href") {
                links.push((
                    href.to_string(),
                    element.text().collect::<String>().trim().to_string(),
                ));
            }
        }
    }
    Ok(DocumentData {
        kind: DocumentKind::Html.name().to_string(),
        text,
        pages: None,
        sheets: Vec::new(),
        columns: Vec::new(),
        rows: Vec::new(),
        headings: Vec::new(),
        links,
        title,
        truncated,
    })
}

// --- entry point -------------------------------------------------------------

/// Reads one document into data. Unknown extensions fall back to plain
/// text (which is what most "unknown" files are), and binary content is
/// refused honestly rather than returned as mojibake.
pub fn read_document(path: &Path, sheet: Option<&str>) -> Result<DocumentData, KeresError> {
    let kind = kind_for(path);
    if !path.exists() {
        return Err(invalid(format!("'{}' does not exist", display(path))));
    }
    match kind {
        DocumentKind::Pdf => read_pdf(path),
        DocumentKind::Word => {
            let extension = path
                .extension()
                .and_then(|value| value.to_str())
                .unwrap_or_default()
                .to_ascii_lowercase();
            if extension == "docx" {
                let bytes = read_capped(path)?;
                let text = docx_text(&bytes).map_err(invalid)?;
                Ok(DocumentData {
                    kind: DocumentKind::Word.name().to_string(),
                    text,
                    ..Default::default()
                })
            } else {
                read_zip_office(path, DocumentKind::Word)
            }
        }
        DocumentKind::Spreadsheet => read_spreadsheet(path, sheet),
        DocumentKind::Csv => read_csv(path),
        DocumentKind::Markdown => read_markdown(path),
        DocumentKind::Json => {
            let bytes = read_capped(path)?;
            let (text, truncated) = decode_text(&bytes);
            let title = serde_json::from_str::<Value>(&text).ok().and_then(|value| {
                value
                    .get("title")
                    .and_then(|title| title.as_str().map(str::to_string))
            });
            Ok(DocumentData {
                kind: DocumentKind::Json.name().to_string(),
                text,
                pages: None,
                sheets: Vec::new(),
                columns: Vec::new(),
                rows: Vec::new(),
                headings: Vec::new(),
                links: Vec::new(),
                title,
                truncated,
            })
        }
        DocumentKind::Html => read_html(path),
        DocumentKind::Presentation => read_zip_office(path, DocumentKind::Presentation),
        DocumentKind::Epub => read_zip_office(path, DocumentKind::Epub),
        DocumentKind::Rtf => read_rtf(path),
        DocumentKind::Text
        | DocumentKind::Xml
        | DocumentKind::Yaml
        | DocumentKind::Toml
        | DocumentKind::Unknown => {
            let bytes = read_capped(path)?;
            let (text, truncated) = decode_text(&bytes);
            if text.is_empty() && truncated {
                return Err(invalid(format!(
                    "'{}' is binary — Keres reads text documents only",
                    display(path)
                )));
            }
            Ok(DocumentData {
                kind: kind.name().to_string(),
                text,
                pages: None,
                sheets: Vec::new(),
                columns: Vec::new(),
                rows: Vec::new(),
                headings: Vec::new(),
                links: Vec::new(),
                title: None,
                truncated,
            })
        }
    }
}

/// Reads a document as a JSON value (for `json` files), so a script can
/// work with the structure instead of the text.
pub fn read_json(path: &Path) -> Result<Value, KeresError> {
    let bytes = read_capped(path)?;
    let text = String::from_utf8_lossy(&bytes).into_owned();
    serde_json::from_str(&text)
        .map_err(|error| invalid(format!("'{}' is not valid JSON: {error}", display(path))))
}

/// Simple, dependency-light PDF report writer used by Script steps.
///
/// The built-in Courier font keeps the output deterministic and avoids
/// shipping a font asset. Values outside WinAnsi are transliterated (the
/// Naira sign becomes `NGN`) rather than silently corrupted; a Unicode-font
/// PDF writer is a separate feature.
pub fn write_pdf(path: &Path, title: Option<&str>, lines: &[String]) -> Result<String, KeresError> {
    use lopdf::content::{Content, Operation};
    use lopdf::{dictionary, Document, Object, Stream};

    const PAGE_WIDTH: i64 = 595;
    const PAGE_HEIGHT: i64 = 842;
    const MARGIN: i64 = 50;
    const LEADING: i64 = 12;
    const BODY_SIZE: i64 = 10;
    const WRAP_CHARS: usize = 80;
    const LINES_PER_PAGE: usize = 60;

    if lines.len() > 10_000 {
        return Err(invalid("PDF report has too many lines (max 10,000)"));
    }
    let mut logical: Vec<String> = Vec::new();
    if let Some(title) = title.map(str::trim).filter(|value| !value.is_empty()) {
        logical.push(format!("== {} ==", sanitize_pdf_text(title)));
        logical.push(String::new());
    }
    for line in lines {
        for raw in line.split('\n') {
            if raw.trim().is_empty() {
                logical.push(String::new());
                continue;
            }
            logical.extend(wrap_pdf_line(&sanitize_pdf_text(raw), WRAP_CHARS));
        }
    }
    if logical.is_empty() {
        logical.push(String::new());
    }

    let mut doc = Document::with_version("1.5");
    let pages_id = doc.new_object_id();
    let font_id = doc.add_object(dictionary! {
        "Type" => "Font",
        "Subtype" => "Type1",
        "BaseFont" => "Courier",
    });
    let resources_id = doc.add_object(dictionary! {
        "Font" => dictionary! { "F1" => font_id },
    });

    let mut page_ids: Vec<Object> = Vec::new();
    let pages: Vec<&[String]> = logical.chunks(LINES_PER_PAGE).collect();
    for chunk in pages {
        let mut operations = vec![
            Operation::new("BT", vec![]),
            Operation::new("Tf", vec!["F1".into(), BODY_SIZE.into()]),
            Operation::new("TL", vec![LEADING.into()]),
            Operation::new("Td", vec![MARGIN.into(), (PAGE_HEIGHT - MARGIN).into()]),
        ];
        for (index, line) in chunk.iter().enumerate() {
            if index > 0 {
                operations.push(Operation::new("T*", vec![]));
            }
            operations.push(Operation::new(
                "Tj",
                vec![Object::string_literal(line.as_str())],
            ));
        }
        operations.push(Operation::new("ET", vec![]));
        let content = Content { operations };
        let content_id = doc.add_object(Stream::new(
            dictionary! {},
            content
                .encode()
                .map_err(|error| invalid(format!("unable to encode the PDF: {error}")))?,
        ));
        let page_id = doc.add_object(dictionary! {
            "Type" => "Page",
            "Parent" => pages_id,
            "Contents" => content_id,
            "Resources" => resources_id,
            "MediaBox" => vec![0.into(), 0.into(), PAGE_WIDTH.into(), PAGE_HEIGHT.into()],
        });
        page_ids.push(page_id.into());
    }
    let page_count = page_ids.len();
    doc.objects.insert(
        pages_id,
        Object::Dictionary(dictionary! {
            "Type" => "Pages",
            "Kids" => page_ids,
            "Count" => page_count as i64,
            "Resources" => resources_id,
            "MediaBox" => vec![0.into(), 0.into(), PAGE_WIDTH.into(), PAGE_HEIGHT.into()],
        }),
    );
    let catalog_id = doc.add_object(dictionary! {
        "Type" => "Catalog",
        "Pages" => pages_id,
    });
    doc.trailer.set("Root", catalog_id);
    doc.compress();
    if let Some(parent) = path.parent() {
        std::fs::create_dir_all(parent)
            .map_err(|error| invalid(format!("unable to create the PDF folder: {error}")))?;
    }
    doc.save(path)
        .map_err(|error| invalid(format!("unable to write the PDF: {error}")))?;
    Ok(format!("wrote {page_count} page(s) to the PDF"))
}

/// WinAnsi-safe text: transliterate the common report characters and replace
/// anything else the built-in Courier font cannot represent.
fn sanitize_pdf_text(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    for ch in text.chars() {
        match ch {
            '₦' => out.push_str("NGN "),
            '\u{2013}' | '\u{2014}' => out.push('-'),
            '\u{2018}' | '\u{2019}' => out.push('\''),
            '\u{201c}' | '\u{201d}' => out.push('"'),
            '\u{2026}' => out.push_str("..."),
            '\u{2022}' => out.push('-'),
            '\t' => out.push_str("    "),
            ch if ch.is_ascii() => out.push(ch),
            _ => out.push('?'),
        }
    }
    out
}

/// Wraps a single logical line at a word boundary, splitting only words that
/// are themselves longer than the page width.
fn wrap_pdf_line(text: &str, width: usize) -> Vec<String> {
    if text.len() <= width {
        return vec![text.to_string()];
    }
    let mut lines = Vec::new();
    let mut current = String::new();
    for word in text.split_whitespace() {
        if current.is_empty() {
            current.push_str(word);
        } else if current.len() + 1 + word.len() <= width {
            current.push(' ');
            current.push_str(word);
        } else {
            lines.push(current);
            current = word.to_string();
        }
        while current.len() > width {
            let split = current
                .char_indices()
                .nth(width)
                .map(|(index, _)| index)
                .unwrap_or(current.len());
            lines.push(current[..split].to_string());
            current = current[split..].to_string();
        }
    }
    if !current.is_empty() {
        lines.push(current);
    }
    lines
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::path::PathBuf;

    /// A per-test directory: tests run in parallel, so a shared directory
    /// means one test wipes another's fixture mid-run.
    fn temp_dir(name: &str) -> PathBuf {
        let dir = std::env::temp_dir().join(format!("keres-documents-test-{name}"));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).expect("temp dir");
        dir
    }

    #[test]
    fn kinds_follow_the_extension() {
        assert_eq!(kind_for(Path::new("a.pdf")), DocumentKind::Pdf);
        assert_eq!(kind_for(Path::new("a.XLSX")), DocumentKind::Spreadsheet);
        assert_eq!(kind_for(Path::new("a.md")), DocumentKind::Markdown);
        assert_eq!(kind_for(Path::new("a.docx")), DocumentKind::Word);
        assert_eq!(kind_for(Path::new("a.unknown")), DocumentKind::Unknown);
    }

    #[test]
    fn markdown_yields_headings_links_and_text() {
        let dir = temp_dir("markdown");
        let path = dir.join("note.md");
        std::fs::write(
            &path,
            "# Title\n\nSome text with a [link](https://example.test/page).\n\n## Section\n\nMore.\n",
        )
        .expect("write");
        let data = read_document(&path, None).expect("read");
        assert_eq!(data.kind, "markdown");
        assert_eq!(data.title.as_deref(), Some("Title"));
        assert!(data
            .headings
            .iter()
            .any(|(level, text)| *level == 2 && text == "Section"));
        assert!(data
            .links
            .iter()
            .any(|(href, _)| href == "https://example.test/page"));
        assert!(data.text.contains("Some text"));
    }

    #[test]
    fn csv_yields_header_and_rows() {
        let dir = temp_dir("csv");
        let path = dir.join("table.csv");
        std::fs::write(&path, "name,price\nwidget,10\n").expect("write");
        let data = read_document(&path, None).expect("read");
        assert_eq!(data.kind, "csv");
        assert_eq!(data.columns, vec!["name".to_string(), "price".to_string()]);
        assert_eq!(data.rows.len(), 1);
        assert_eq!(data.rows[0][0], "widget");
    }

    #[test]
    fn plain_text_is_returned_as_is() {
        let dir = temp_dir("text");
        let path = dir.join("note.txt");
        std::fs::write(&path, "hello").expect("write");
        let data = read_document(&path, None).expect("read");
        assert_eq!(data.text, "hello");
        assert_eq!(data.kind, "text");
    }

    #[test]
    fn binary_files_are_refused_honestly() {
        let dir = temp_dir("binary");
        let path = dir.join("blob.bin");
        std::fs::write(&path, [0u8, 1, 2, 3]).expect("write");
        let error = read_document(&path, None).expect_err("binary");
        assert!(error.message.contains("binary"));
    }

    #[test]
    fn json_documents_parse_too() {
        let dir = temp_dir("json");
        let path = dir.join("data.json");
        std::fs::write(&path, r#"{"a":1,"b":"two"}"#).expect("write");
        let value = read_json(&path).expect("json");
        assert_eq!(value.get("a").and_then(Value::as_i64), Some(1));
    }

    #[test]
    fn pdf_report_writes_readable_text_and_transliterates_naira() {
        let dir = temp_dir("pdf-write");
        let path = dir.join("report.pdf");
        let lines = vec![
            "1. Xiaomi Redmi 15C".to_string(),
            "NGN 174,499 | 4.1 stars | 797 reviews".to_string(),
            "Why: strong reviews and a lower price.".to_string(),
        ];
        write_pdf(&path, Some("Best 3 phones"), &lines).expect("write pdf");
        let bytes = std::fs::read(&path).expect("pdf bytes");
        assert!(bytes.starts_with(b"%PDF"));
        let text = pdf_extract::extract_text_from_mem(&bytes).expect("read pdf text");
        assert!(text.contains("Best 3 phones"), "{text}");
        assert!(text.contains("NGN 174,499"), "{text}");
        assert!(text.contains("Xiaomi Redmi 15C"), "{text}");
        assert!(!text.contains('₦'), "{text}");
    }
}
