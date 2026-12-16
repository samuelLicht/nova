//! Búsqueda de archivos por lo que dicen: «el PDF donde hablé de redes».
//!
//! Los documentos de las carpetas permitidas se parten en trozos que se
//! guardan en la base local con su vector (Ollama, en el equipo). Un archivo
//! se vuelve a leer solo si cambió su fecha o su tamaño, y lo que ya no está
//! en esas carpetas se borra del índice. Nada sale del PC.

use std::collections::{HashMap, VecDeque};
use std::path::PathBuf;
use std::time::{Duration, Instant, UNIX_EPOCH};

use rusqlite::{params, Connection};

use crate::config::is_path_allowed;
use crate::db::{now, Database};
use crate::documents;
use crate::error::Result;
use crate::memory::{cosine, from_blob, keyword_score, to_blob, Embedder};
use crate::tools::{strip_accents, MAX_DEPTH, SKIP_DIRS};

/// Una fila de trozo: ruta, texto, vector y modelo del vector.
type ChunkRow = (String, String, Option<Vec<u8>>, Option<String>);

/// Tamaño de cada trozo, en caracteres.
const CHUNK: usize = 1200;
/// Solo el comienzo de los documentos largos: suele decir de qué tratan.
const MAX_CHUNKS: usize = 40;
/// Como mucho tantos documentos por carpeta permitida.
const MAX_FILES: usize = 3000;
/// Vectores por llamada a Ollama.
const BATCH: usize = 16;

#[derive(Debug, Clone, PartialEq)]
pub struct FileHit {
    pub path: PathBuf,
    pub score: f32,
    /// El trozo que más se parece, recortado.
    pub snippet: String,
}

/// Cuánto quedó por hacer tras una pasada.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct Progress {
    pub files: usize,
    /// Archivos nuevos o cambiados que no alcanzaron a leerse.
    pub pending: usize,
}

pub struct FileIndex<'a> {
    db: &'a Database,
}

struct Found {
    path: PathBuf,
    modified: i64,
    size: i64,
}

impl<'a> FileIndex<'a> {
    pub fn new(db: &'a Database) -> Self {
        Self { db }
    }

    fn conn(&self) -> std::sync::MutexGuard<'_, Connection> {
        self.db.conn.lock().expect("bloqueo de la base de datos")
    }

    /// Lee lo nuevo o cambiado y calcula los vectores que falten, hasta que se
    /// acabe `budget`. Se puede llamar seguido: lo hecho no se repite.
    pub fn refresh(
        &self,
        roots: &[PathBuf],
        embedder: Option<&dyn Embedder>,
        budget: Duration,
    ) -> Result<Progress> {
        let started = Instant::now();
        let found = documents_in(roots);
        let known: HashMap<String, (i64, i64)> = {
            let conn = self.conn();
            let mut stmt = conn.prepare("SELECT path, modified, size FROM indexed_files")?;
            let rows = stmt.query_map([], |r| Ok((r.get(0)?, (r.get(1)?, r.get(2)?))))?;
            rows.collect::<std::result::Result<_, _>>()?
        };
        // Lo que ya no está, o quedó fuera de las carpetas, sale del índice.
        let present: std::collections::HashSet<String> = found
            .iter()
            .map(|f| f.path.to_string_lossy().to_string())
            .collect();
        {
            let conn = self.conn();
            for path in known.keys().filter(|p| !present.contains(*p)) {
                conn.execute("DELETE FROM indexed_files WHERE path = ?1", [path])?;
            }
        }
        let mut pending = 0;
        for file in &found {
            let key = file.path.to_string_lossy().to_string();
            if known.get(&key) == Some(&(file.modified, file.size)) {
                continue;
            }
            if started.elapsed() >= budget {
                pending += 1;
                continue;
            }
            self.store(&key, file)?;
        }
        if let Some(embedder) = embedder {
            while started.elapsed() < budget {
                match self.embed_missing(embedder) {
                    Ok(0) => break,
                    Ok(_) => {}
                    // Sin el modelo de vectores se busca por palabras.
                    Err(e) => {
                        log::debug!("no pude calcular vectores de archivos: {e}");
                        break;
                    }
                }
            }
        }
        Ok(Progress {
            files: found.len(),
            pending,
        })
    }

    fn store(&self, key: &str, file: &Found) -> Result<()> {
        let (pieces, error) = match documents::read(&file.path) {
            Ok(doc) => (
                documents::chunks(&doc.text, CHUNK)
                    .into_iter()
                    .map(|c| c.split_whitespace().collect::<Vec<_>>().join(" "))
                    .filter(|c| c.chars().count() >= 20)
                    .take(MAX_CHUNKS)
                    .collect::<Vec<_>>(),
                None,
            ),
            // Se anota para no reintentarlo hasta que cambie.
            Err(e) => (Vec::new(), Some(e.to_string())),
        };
        let mut conn = self.conn();
        let tx = conn.transaction()?;
        tx.execute("DELETE FROM indexed_files WHERE path = ?1", [key])?;
        tx.execute(
            "INSERT INTO indexed_files (path, modified, size, indexed_at, error)
             VALUES (?1, ?2, ?3, ?4, ?5)",
            params![key, file.modified, file.size, now(), error],
        )?;
        for (i, text) in pieces.iter().enumerate() {
            tx.execute(
                "INSERT INTO file_chunks (path, chunk, text) VALUES (?1, ?2, ?3)",
                params![key, i as i64, text],
            )?;
        }
        tx.commit()?;
        Ok(())
    }

    fn embed_missing(&self, embedder: &dyn Embedder) -> Result<usize> {
        let model = embedder.model();
        let pending: Vec<(i64, String)> = {
            let conn = self.conn();
            let mut stmt = conn.prepare(
                "SELECT id, text FROM file_chunks
                 WHERE embedding IS NULL OR embed_model IS NOT ?1 LIMIT ?2",
            )?;
            let rows =
                stmt.query_map(params![model, BATCH as i64], |r| Ok((r.get(0)?, r.get(1)?)))?;
            rows.collect::<std::result::Result<_, _>>()?
        };
        if pending.is_empty() {
            return Ok(0);
        }
        let texts: Vec<String> = pending.iter().map(|(_, t)| t.clone()).collect();
        let vectors = embedder.embed(&texts)?;
        let conn = self.conn();
        for ((id, _), v) in pending.iter().zip(&vectors) {
            conn.execute(
                "UPDATE file_chunks SET embedding = ?1, embed_model = ?2 WHERE id = ?3",
                params![to_blob(v), model, id],
            )?;
        }
        Ok(pending.len())
    }

    /// Los archivos que mejor responden a `query`, uno por archivo y solo
    /// dentro de `roots`.
    pub fn search(
        &self,
        query: &str,
        query_vector: Option<(&[f32], &str)>,
        roots: &[PathBuf],
        limit: usize,
    ) -> Result<Vec<FileHit>> {
        let rows: Vec<ChunkRow> = {
            let conn = self.conn();
            let mut stmt =
                conn.prepare("SELECT path, text, embedding, embed_model FROM file_chunks")?;
            let rows = stmt.query_map([], |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?, r.get(3)?)))?;
            rows.collect::<std::result::Result<_, _>>()?
        };
        let mut best: HashMap<String, (f32, String)> = HashMap::new();
        for (path, text, blob, model) in rows {
            let words = keyword_score(query, &text);
            let meaning = match (query_vector, blob, model) {
                (Some((qv, qm)), Some(b), Some(m)) if m == qm => cosine(qv, &from_blob(&b)),
                _ => 0.0,
            };
            // Igual que en la memoria: 0.45 de coseno es «no tiene que ver».
            let meaning = ((meaning - 0.45) / 0.55).max(0.0);
            let score = words.max(meaning);
            if score <= 0.0 {
                continue;
            }
            let entry = best.entry(path).or_insert((0.0, String::new()));
            if score > entry.0 {
                *entry = (score, text);
            }
        }
        let mut hits: Vec<FileHit> = best
            .into_iter()
            .map(|(path, (score, text))| FileHit {
                path: PathBuf::from(path),
                score,
                snippet: snippet(&text, query),
            })
            .filter(|h| is_path_allowed(&h.path, roots))
            .collect();
        hits.sort_by(|a, b| b.score.total_cmp(&a.score).then(a.path.cmp(&b.path)));
        hits.truncate(limit);
        Ok(hits)
    }

    /// Borra todo lo guardado.
    pub fn clear(&self) -> Result<()> {
        self.conn().execute("DELETE FROM indexed_files", [])?;
        Ok(())
    }
}

/// Los documentos que NOVA sabe leer dentro de las carpetas, sin ocultos,
/// enlaces ni carpetas de dependencias.
fn documents_in(roots: &[PathBuf]) -> Vec<Found> {
    let mut out = Vec::new();
    for root in roots {
        let mut count = 0;
        let mut queue: VecDeque<(PathBuf, usize)> = VecDeque::from([(root.clone(), 0)]);
        while let Some((dir, depth)) = queue.pop_front() {
            let Ok(entries) = std::fs::read_dir(&dir) else {
                continue;
            };
            for entry in entries.flatten() {
                let name = entry.file_name().to_string_lossy().to_string();
                if name.starts_with('.') || name.starts_with("~$") {
                    continue;
                }
                let Ok(kind) = entry.file_type() else {
                    continue;
                };
                if kind.is_symlink() {
                    continue;
                }
                let path = entry.path();
                if kind.is_dir() {
                    let lower = strip_accents(&name.to_lowercase());
                    if depth + 1 < MAX_DEPTH && !SKIP_DIRS.contains(&lower.as_str()) {
                        queue.push_back((path, depth + 1));
                    }
                    continue;
                }
                if !documents::is_supported(&path) {
                    continue;
                }
                let Ok(meta) = entry.metadata() else {
                    continue;
                };
                if meta.len() == 0 || meta.len() > documents::MAX_BYTES {
                    continue;
                }
                let modified = meta
                    .modified()
                    .ok()
                    .and_then(|t| t.duration_since(UNIX_EPOCH).ok())
                    .map(|d| d.as_secs() as i64)
                    .unwrap_or(0);
                out.push(Found {
                    path,
                    modified,
                    size: meta.len() as i64,
                });
                count += 1;
                if count >= MAX_FILES {
                    break;
                }
            }
            if count >= MAX_FILES {
                break;
            }
        }
    }
    out
}

/// Unos 240 caracteres alrededor de la primera palabra de la consulta que
/// aparezca, o el comienzo del trozo.
fn snippet(text: &str, query: &str) -> String {
    const WIDTH: usize = 240;
    let chars: Vec<char> = text.chars().collect();
    let folded: Vec<char> = strip_accents(&text.to_lowercase()).chars().collect();
    let start = if folded.len() == chars.len() {
        let haystack: String = folded.iter().collect();
        strip_accents(&query.to_lowercase())
            .split(|c: char| !c.is_alphanumeric())
            .filter(|w| w.chars().count() > 3)
            .find_map(|w| haystack.find(w))
            .map(|byte| haystack[..byte].chars().count())
            .map(|at| at.saturating_sub(60))
            .unwrap_or(0)
    } else {
        0
    };
    let end = (start + WIDTH).min(chars.len());
    let mut out: String = chars[start..end].iter().collect();
    if start > 0 {
        out = format!("…{}", out.trim_start());
    }
    if end < chars.len() {
        out = format!("{}…", out.trim_end());
    }
    out
}

/// Para el texto que se le pasa al modelo: ruta y fragmento.
pub fn describe(hits: &[FileHit]) -> String {
    hits.iter()
        .map(|h| format!("{}\n  «{}»", h.path.display(), h.snippet))
        .collect::<Vec<_>>()
        .join("\n")
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::memory::tests::FakeEmbedder;
    use std::path::Path;

    fn write(dir: &Path, name: &str, text: &str) -> PathBuf {
        let path = dir.join(name);
        std::fs::write(&path, text).unwrap();
        path
    }

    #[test]
    fn finds_files_by_what_they_say() {
        let dir = tempfile::tempdir().unwrap();
        let root = dir.path().to_path_buf();
        let redes = write(
            &root,
            "parcial.md",
            "Apuntes del parcial de redes: modelo OSI, direcciones IP y subredes.",
        );
        write(
            &root,
            "receta.txt",
            "Arepas con queso: harina, agua, sal y queso campesino rallado.",
        );
        std::fs::create_dir(root.join("node_modules")).unwrap();
        write(
            &root.join("node_modules"),
            "ruido.md",
            "Más sobre redes y subredes que no debería salir.",
        );
        write(&root, ".oculto.md", "redes escondidas en un archivo oculto");

        let db = Database::open_in_memory().unwrap();
        let index = FileIndex::new(&db);
        let roots = vec![root.clone()];
        let progress = index
            .refresh(&roots, Some(&FakeEmbedder), Duration::from_secs(30))
            .unwrap();
        assert_eq!(
            progress,
            Progress {
                files: 2,
                pending: 0
            }
        );

        let hits = index.search("redes", None, &roots, 5).unwrap();
        assert_eq!(hits.len(), 1);
        assert_eq!(hits[0].path, redes);
        assert!(hits[0].snippet.contains("redes"));
        assert!(index
            .search("motores de avión", None, &roots, 5)
            .unwrap()
            .is_empty());

        // Fuera de las carpetas no se muestra, aunque esté en el índice.
        let other = vec![root.join("otra")];
        assert!(index.search("redes", None, &other, 5).unwrap().is_empty());
    }

    #[test]
    fn rereads_only_what_changed_and_forgets_what_is_gone() {
        let dir = tempfile::tempdir().unwrap();
        let root = dir.path().to_path_buf();
        let notes = write(
            &root,
            "notas.txt",
            "Tema de hoy: bases de datos relacionales.",
        );
        let gone = write(
            &root,
            "viejo.txt",
            "Un archivo que luego se borra del todo.",
        );
        let db = Database::open_in_memory().unwrap();
        let index = FileIndex::new(&db);
        let roots = vec![root.clone()];
        index
            .refresh(&roots, None, Duration::from_secs(30))
            .unwrap();

        std::fs::write(
            &notes,
            "Tema de hoy: sistemas operativos y procesos del kernel.",
        )
        .unwrap();
        std::fs::remove_file(&gone).unwrap();
        // Para que cambie aunque el sistema guarde la fecha en segundos.
        db.conn
            .lock()
            .unwrap()
            .execute("UPDATE indexed_files SET modified = 0", [])
            .unwrap();
        index
            .refresh(&roots, None, Duration::from_secs(30))
            .unwrap();
        assert!(index
            .search("relacionales", None, &roots, 5)
            .unwrap()
            .is_empty());
        assert_eq!(index.search("kernel", None, &roots, 5).unwrap().len(), 1);
        assert!(index.search("borra", None, &roots, 5).unwrap().is_empty());

        // Sin tiempo no lee nada y dice cuánto falta.
        index.clear().unwrap();
        let progress = index.refresh(&roots, None, Duration::ZERO).unwrap();
        assert_eq!(progress.pending, 1);
    }

    #[test]
    fn snippets_start_near_the_match() {
        let text = format!(
            "{} aquí hablamos de subredes y máscaras",
            "relleno ".repeat(60)
        );
        let cut = snippet(&text, "máscaras");
        assert!(cut.starts_with('…'));
        assert!(cut.contains("máscaras"));
        assert_eq!(snippet("corto", "nada"), "corto");
    }
}
