//! Saca el texto de documentos para que NOVA los lea o los resuma: PDF,
//! Word (.docx), PowerPoint (.pptx) y archivos de texto o código.
//!
//! Todo se lee en el equipo; ningún archivo sale de tu PC.

use std::io::Read;
use std::path::Path;

use crate::error::{NovaError, Result};

/// Archivos más grandes que esto no se abren.
pub const MAX_BYTES: u64 = 50 * 1024 * 1024;

const TEXT_EXTENSIONS: &[&str] = &[
    "txt", "md", "markdown", "csv", "tsv", "json", "log", "xml", "yaml", "yml", "toml", "ini",
    "html", "htm", "py", "rs", "js", "ts", "tsx", "jsx", "java", "kt", "dart", "c", "h", "cpp",
    "hpp", "cs", "go", "php", "rb", "sql", "sh", "ps1", "bat", "css", "scss", "vue", "svelte",
];

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Document {
    pub name: String,
    /// «PDF», «Word», «PowerPoint» o «texto».
    pub kind: &'static str,
    pub text: String,
    /// Páginas o diapositivas, si se saben.
    pub pages: Option<usize>,
}

/// Lo que NOVA sabe leer, para decirlo cuando no puede.
pub const SUPPORTED: &str = "PDF, Word (.docx), PowerPoint (.pptx) y archivos de texto o código";

pub fn extension(path: &Path) -> String {
    path.extension()
        .map(|e| e.to_string_lossy().to_lowercase())
        .unwrap_or_default()
}

pub fn is_supported(path: &Path) -> bool {
    let ext = extension(path);
    matches!(ext.as_str(), "pdf" | "docx" | "pptx") || TEXT_EXTENSIONS.contains(&ext.as_str())
}

pub fn read(path: &Path) -> Result<Document> {
    let name = path
        .file_name()
        .map(|n| n.to_string_lossy().to_string())
        .unwrap_or_default();
    let size = std::fs::metadata(path)
        .map_err(|e| NovaError::Tool(format!("no pude abrir {name}: {e}")))?
        .len();
    if size > MAX_BYTES {
        return Err(NovaError::Tool(format!(
            "{name} pesa más de 50 MB; es demasiado grande para leerlo"
        )));
    }
    let bytes =
        std::fs::read(path).map_err(|e| NovaError::Tool(format!("no pude abrir {name}: {e}")))?;
    let ext = extension(path);
    let (kind, text, pages) = match ext.as_str() {
        "pdf" => {
            let (text, pages) = pdf_text(&bytes)?;
            ("PDF", text, Some(pages))
        }
        "docx" => ("Word", docx_text(&bytes)?, None),
        "pptx" => {
            let (text, slides) = pptx_text(&bytes)?;
            ("PowerPoint", text, Some(slides))
        }
        e if TEXT_EXTENSIONS.contains(&e) => {
            let text = decode(&bytes);
            let text = if e == "html" || e == "htm" {
                strip_tags(&text)
            } else {
                text
            };
            ("texto", text, None)
        }
        _ => {
            return Err(NovaError::Tool(format!(
                "no sé leer archivos .{ext}; leo {SUPPORTED}"
            )))
        }
    };
    let text = tidy(&text);
    if text.trim().is_empty() {
        let hint = if kind == "PDF" {
            " Puede ser un PDF escaneado (solo imágenes)."
        } else {
            ""
        };
        return Err(NovaError::Tool(format!(
            "{name} no tiene texto que leer.{hint}"
        )));
    }
    Ok(Document {
        name,
        kind,
        text,
        pages,
    })
}

/// UTF-8, UTF-16 con BOM o, si no, Windows-1252 (archivos viejos de Windows).
fn decode(bytes: &[u8]) -> String {
    if let Some(rest) = bytes.strip_prefix(&[0xEF, 0xBB, 0xBF]) {
        return String::from_utf8_lossy(rest).into_owned();
    }
    if let Some(rest) = bytes.strip_prefix(&[0xFF, 0xFE]) {
        let units: Vec<u16> = rest
            .as_chunks::<2>()
            .0
            .iter()
            .map(|c| u16::from_le_bytes(*c))
            .collect();
        return String::from_utf16_lossy(&units);
    }
    match std::str::from_utf8(bytes) {
        Ok(s) => s.to_string(),
        Err(_) => bytes.iter().map(|&b| b as char).collect(),
    }
}

/// Quita espacios repetidos y deja como mucho una línea en blanco seguida.
fn tidy(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    let mut blank = 0;
    for line in text.lines() {
        let line = line.split_whitespace().collect::<Vec<_>>().join(" ");
        if line.is_empty() {
            blank += 1;
            if blank > 1 {
                continue;
            }
        } else {
            blank = 0;
        }
        out.push_str(&line);
        out.push('\n');
    }
    out.trim().to_string()
}

fn pdf_text(bytes: &[u8]) -> Result<(String, usize)> {
    let data = bytes.to_vec();
    // La librería puede entrar en pánico con PDFs raros: no debe tumbar NOVA.
    let result = std::panic::catch_unwind(move || pdf_extract::extract_text_from_mem(&data));
    let text = match result {
        Ok(Ok(text)) => text,
        Ok(Err(e)) => {
            return Err(NovaError::Tool(format!(
                "no pude leer el PDF ({e}); puede estar protegido o dañado"
            )))
        }
        Err(_) => {
            return Err(NovaError::Tool(
                "no pude leer el PDF; puede estar protegido o dañado".into(),
            ))
        }
    };
    // Cada página termina con un salto de página.
    let pages = text.matches('\u{c}').count().max(1);
    Ok((text.replace('\u{c}', "\n\n"), pages))
}

fn zip_entry(archive: &mut zip::ZipArchive<std::io::Cursor<&[u8]>>, name: &str) -> Result<String> {
    let mut file = archive
        .by_name(name)
        .map_err(|_| NovaError::Tool("el archivo está dañado o no es de Office".into()))?;
    if file.size() > MAX_BYTES * 4 {
        return Err(NovaError::Tool("el documento es demasiado grande".into()));
    }
    let mut xml = String::new();
    file.read_to_string(&mut xml)
        .map_err(|_| NovaError::Tool("el archivo está dañado".into()))?;
    Ok(xml)
}

fn open_zip(bytes: &[u8]) -> Result<zip::ZipArchive<std::io::Cursor<&[u8]>>> {
    zip::ZipArchive::new(std::io::Cursor::new(bytes))
        .map_err(|_| NovaError::Tool("el archivo está dañado o no es de Office".into()))
}

fn docx_text(bytes: &[u8]) -> Result<String> {
    let mut archive = open_zip(bytes)?;
    let xml = zip_entry(&mut archive, "word/document.xml")?;
    Ok(xml_text(&xml, "w:t", "w:p"))
}

fn pptx_text(bytes: &[u8]) -> Result<(String, usize)> {
    let mut archive = open_zip(bytes)?;
    let mut slides: Vec<(u32, String)> = archive
        .file_names()
        .filter_map(|n| {
            let n = n.ok()?;
            let number = n
                .strip_prefix("ppt/slides/slide")?
                .strip_suffix(".xml")?
                .parse()
                .ok()?;
            Some((number, n.to_string()))
        })
        .collect();
    slides.sort();
    let mut text = String::new();
    for (i, (_, name)) in slides.iter().enumerate() {
        let xml = zip_entry(&mut archive, name)?;
        text.push_str(&format!("Diapositiva {}:\n", i + 1));
        text.push_str(&xml_text(&xml, "a:t", "a:p"));
        text.push_str("\n\n");
    }
    Ok((text, slides.len()))
}

/// El texto dentro de las etiquetas `text_tag`, con un salto de línea al
/// cerrar cada `para_tag`. Suficiente para Word y PowerPoint.
fn xml_text(xml: &str, text_tag: &str, para_tag: &str) -> String {
    let mut out = String::new();
    let mut rest = xml;
    let mut inside = false;
    while let Some(start) = rest.find('<') {
        if inside {
            out.push_str(&unescape(&rest[..start]));
        }
        let Some(end) = rest[start..].find('>') else {
            break;
        };
        let tag = &rest[start + 1..start + end];
        let name = tag
            .trim_start_matches('/')
            .split(|c: char| c.is_whitespace() || c == '/')
            .next()
            .unwrap_or("");
        let closing = tag.starts_with('/');
        let empty = tag.ends_with('/');
        if name == text_tag {
            inside = !closing && !empty;
        } else if closing && name == para_tag {
            out.push('\n');
        } else if name == "w:tab" {
            out.push('\t');
        } else if name == "w:br" || name == "a:br" {
            out.push('\n');
        }
        rest = &rest[start + end + 1..];
    }
    out
}

fn unescape(text: &str) -> String {
    if !text.contains('&') {
        return text.to_string();
    }
    let mut out = String::with_capacity(text.len());
    let mut rest = text;
    while let Some(amp) = rest.find('&') {
        out.push_str(&rest[..amp]);
        let after = &rest[amp..];
        let Some(semi) = after.find(';').filter(|&s| s <= 10) else {
            out.push('&');
            rest = &after[1..];
            continue;
        };
        let entity = &after[1..semi];
        let ch = match entity {
            "amp" => Some('&'),
            "lt" => Some('<'),
            "gt" => Some('>'),
            "quot" => Some('"'),
            "apos" => Some('\''),
            "nbsp" => Some(' '),
            e if e.starts_with("#x") => u32::from_str_radix(&e[2..], 16)
                .ok()
                .and_then(char::from_u32),
            e if e.starts_with('#') => e[1..].parse().ok().and_then(char::from_u32),
            _ => None,
        };
        match ch {
            Some(c) => {
                out.push(c);
                rest = &after[semi + 1..];
            }
            None => {
                out.push('&');
                rest = &after[1..];
            }
        }
    }
    out.push_str(rest);
    out
}

/// Quita las etiquetas de una página HTML, sin scripts ni estilos.
fn strip_tags(html: &str) -> String {
    let mut out = String::with_capacity(html.len() / 2);
    let lower = html.to_lowercase();
    let mut i = 0;
    while i < html.len() {
        if html.as_bytes()[i] == b'<' {
            let skip_to = ["script", "style"].iter().find_map(|t| {
                lower[i + 1..]
                    .starts_with(t)
                    .then(|| lower[i..].find(&format!("</{t}")).map(|p| i + p))
                    .flatten()
            });
            let from = skip_to.unwrap_or(i);
            match html[from..].find('>') {
                Some(end) => {
                    let tag = &lower[i + 1..(from + end).min(lower.len())];
                    if ["p", "br", "div", "li", "h1", "h2", "h3", "tr"]
                        .iter()
                        .any(|t| tag.starts_with(t) || tag.starts_with(&format!("/{t}")))
                    {
                        out.push('\n');
                    }
                    i = from + end + 1;
                }
                None => break,
            }
        } else {
            let next = html[i..].find('<').map(|p| i + p).unwrap_or(html.len());
            out.push_str(&unescape(&html[i..next]));
            i = next;
        }
    }
    out
}

/// Parte el texto en trozos de unos `size` caracteres, cortando en saltos de
/// línea cuando se puede.
pub fn chunks(text: &str, size: usize) -> Vec<String> {
    let mut out = Vec::new();
    let mut current = String::new();
    for line in text.lines() {
        if current.chars().count() + line.chars().count() > size && !current.is_empty() {
            out.push(std::mem::take(&mut current));
        }
        if line.chars().count() > size {
            let chars: Vec<char> = line.chars().collect();
            for piece in chars.chunks(size) {
                out.push(piece.iter().collect());
            }
            continue;
        }
        current.push_str(line);
        current.push('\n');
    }
    if !current.trim().is_empty() {
        out.push(current);
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::io::Write;

    fn office(entries: &[(&str, &str)]) -> Vec<u8> {
        let mut buf = std::io::Cursor::new(Vec::new());
        {
            let mut zip = zip::ZipWriter::new(&mut buf);
            let options = zip::write::SimpleFileOptions::default()
                .compression_method(zip::CompressionMethod::Deflated);
            for (name, body) in entries {
                zip.start_file(*name, options).unwrap();
                zip.write_all(body.as_bytes()).unwrap();
            }
            zip.finish().unwrap();
        }
        buf.into_inner()
    }

    #[test]
    fn reads_word_paragraphs_and_entities() {
        let xml = r#"<w:document><w:body><w:p><w:r><w:t>Hola</w:t></w:r><w:r><w:t xml:space="preserve"> Sam &amp; NOVA</w:t></w:r></w:p><w:p><w:r><w:t>Segunda</w:t></w:r></w:p></w:body></w:document>"#;
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("carta.docx");
        std::fs::write(&path, office(&[("word/document.xml", xml)])).unwrap();
        let doc = read(&path).unwrap();
        assert_eq!(doc.kind, "Word");
        assert_eq!(doc.text, "Hola Sam & NOVA\nSegunda");
    }

    #[test]
    fn reads_slides_in_order() {
        let slide = |t: &str| format!("<p:sld><a:p><a:r><a:t>{t}</a:t></a:r></a:p></p:sld>");
        let (s1, s2, s10) = (slide("Uno"), slide("Dos"), slide("Diez"));
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("clase.pptx");
        std::fs::write(
            &path,
            office(&[
                ("ppt/slides/slide10.xml", &s10),
                ("ppt/slides/slide2.xml", &s2),
                ("ppt/slides/slide1.xml", &s1),
            ]),
        )
        .unwrap();
        let doc = read(&path).unwrap();
        assert_eq!(doc.pages, Some(3));
        let uno = doc.text.find("Uno").unwrap();
        let dos = doc.text.find("Dos").unwrap();
        let diez = doc.text.find("Diez").unwrap();
        assert!(uno < dos && dos < diez);
    }

    #[test]
    fn reads_text_in_old_encodings() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("notas.txt");
        std::fs::write(&path, [b'a', b'c', b'c', b'i', 0xF3, b'n']).unwrap();
        assert_eq!(read(&path).unwrap().text, "acción");
        let html = dir.path().join("p.html");
        std::fs::write(
            &html,
            "<html><style>x{}</style><body><p>Hola</p><script>mal()</script><p>mundo &lt;3</p></body></html>",
        )
        .unwrap();
        assert_eq!(read(&html).unwrap().text, "Hola\n\nmundo <3");
    }

    #[test]
    fn refuses_unknown_and_empty_files() {
        let dir = tempfile::tempdir().unwrap();
        let exe = dir.path().join("juego.exe");
        std::fs::write(&exe, b"MZ").unwrap();
        assert!(read(&exe).unwrap_err().to_string().contains("no sé leer"));
        let empty = dir.path().join("vacio.txt");
        std::fs::write(&empty, "   \n").unwrap();
        assert!(read(&empty).is_err());
        let bad = dir.path().join("roto.pdf");
        std::fs::write(&bad, b"no es un pdf").unwrap();
        assert!(read(&bad).is_err());
    }

    #[test]
    fn splits_long_text() {
        let text = "linea\n".repeat(100);
        let parts = chunks(&text, 60);
        assert!(parts.len() > 5);
        assert!(parts.iter().all(|p| p.chars().count() <= 60));
        assert_eq!(chunks(&"x".repeat(250), 100).len(), 3);
    }
}
