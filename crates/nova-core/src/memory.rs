//! Memoria de largo plazo: lo que el usuario pide que NOVA recuerde.
//!
//! Cada recuerdo es una frase corta con un tipo. La búsqueda combina palabras
//! (siempre funciona, sin modelo) con significado: si hay un modelo de
//! embeddings local en Ollama, cada recuerdo guarda su vector y se compara por
//! similitud de coseno. Nada sale del equipo.

use std::time::Duration;

use rusqlite::{params, Connection, OptionalExtension};
use serde::Serialize;
use serde_json::{json, Value};

use crate::actions::fold;
use crate::db::{now, Database};
use crate::error::{NovaError, Result};

pub const KINDS: &[&str] = &[
    "personal",
    "preferencia",
    "rutina",
    "proyecto",
    "estudio",
    "objetivo",
    "otro",
];

/// Modelo de embeddings por defecto: Qwen3-Embedding 0.6B (Apache 2.0, más de
/// 100 idiomas, unos 640 MB).
pub const DEFAULT_EMBED_MODEL: &str = "qwen3-embedding:0.6b";

const MAX_TEXT: usize = 500;
/// Con pocos recuerdos se le pasan todos al modelo y no hace falta buscar.
pub const ALWAYS_ALL_UNDER: usize = 12;

#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct Memory {
    pub id: i64,
    pub text: String,
    pub kind: String,
    /// Tiene vector para buscar por significado.
    pub indexed: bool,
    pub created_at: String,
    pub updated_at: String,
}

#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct Hit {
    pub memory: Memory,
    pub score: f32,
}

/// Convierte textos en vectores. En la app es Ollama; en las pruebas, uno falso.
pub trait Embedder: Send + Sync {
    fn model(&self) -> &str;
    fn embed(&self, texts: &[String]) -> Result<Vec<Vec<f32>>>;
}

/// Embeddings con Ollama (`/api/embed`). El modelo se descarga de la memoria
/// a los dos minutos sin uso.
pub struct OllamaEmbedder {
    base: String,
    model: String,
    agent: ureq::Agent,
}

impl OllamaEmbedder {
    pub fn new(base_url: &str, model: &str) -> Self {
        let agent = ureq::Agent::config_builder()
            .http_status_as_error(false)
            .timeout_connect(Some(Duration::from_secs(2)))
            .timeout_global(Some(Duration::from_secs(45)))
            .build()
            .into();
        Self {
            base: base_url.trim_end_matches('/').to_string(),
            model: model.to_string(),
            agent,
        }
    }
}

impl Embedder for OllamaEmbedder {
    fn model(&self) -> &str {
        &self.model
    }

    fn embed(&self, texts: &[String]) -> Result<Vec<Vec<f32>>> {
        if texts.is_empty() {
            return Ok(Vec::new());
        }
        let mut response = self
            .agent
            .post(format!("{}/api/embed", self.base))
            .send_json(json!({ "model": self.model, "input": texts, "keep_alive": "2m" }))
            .map_err(|_| NovaError::OllamaUnavailable)?;
        let status = response.status().as_u16();
        let body = response
            .body_mut()
            .read_to_string()
            .map_err(|e| NovaError::Llm(e.to_string()))?;
        if status != 200 {
            return Err(NovaError::Llm(format!(
                "Ollama no pudo crear embeddings ({status}): {}",
                body.chars().take(200).collect::<String>()
            )));
        }
        let value: Value =
            serde_json::from_str(&body).map_err(|e| NovaError::Llm(e.to_string()))?;
        parse_embeddings(&value, texts.len())
    }
}

pub fn parse_embeddings(value: &Value, expected: usize) -> Result<Vec<Vec<f32>>> {
    let list = value["embeddings"]
        .as_array()
        .ok_or_else(|| NovaError::Llm("respuesta de embeddings sin 'embeddings'".into()))?;
    let vectors: Vec<Vec<f32>> = list
        .iter()
        .map(|v| {
            v.as_array()
                .map(|n| {
                    n.iter()
                        .filter_map(Value::as_f64)
                        .map(|x| x as f32)
                        .collect()
                })
                .unwrap_or_default()
        })
        .collect();
    if vectors.len() != expected || vectors.iter().any(Vec::is_empty) {
        return Err(NovaError::Llm(
            "Ollama devolvió embeddings incompletos".into(),
        ));
    }
    Ok(vectors)
}

/// Por qué no se guarda algo: contraseñas, tarjetas y documentos no van a la memoria.
pub fn sensitive_reason(text: &str) -> Option<&'static str> {
    let folded = fold(text);
    const WORDS: &[(&str, &str)] = &[
        ("contrasena", "parece una contraseña"),
        ("password", "parece una contraseña"),
        ("clave de", "parece una clave"),
        ("mi clave", "parece una clave"),
        ("pin de", "parece un PIN"),
        ("mi pin", "parece un PIN"),
        ("cvv", "parece un código de tarjeta"),
        ("codigo de seguridad", "parece un código de seguridad"),
        ("token", "parece un token o clave de acceso"),
        ("api key", "parece una clave de API"),
        ("frase de recuperacion", "parece una frase de recuperación"),
        ("numero de cuenta", "parece un número de cuenta"),
        ("cedula", "parece un número de documento"),
        ("pasaporte", "parece un número de documento"),
    ];
    for (word, reason) in WORDS {
        if folded.contains(word) {
            return Some(reason);
        }
    }
    // Ocho o más dígitos seguidos (o separados por espacios): tarjeta, cuenta o
    // documento. Una fecha como 2003-05-14 no cuenta: el guion corta la serie.
    let mut run = 0;
    for c in text.chars() {
        if c.is_ascii_digit() {
            run += 1;
            if run >= 8 {
                return Some("tiene un número largo (tarjeta, cuenta o documento)");
            }
        } else if c != ' ' {
            run = 0;
        }
    }
    None
}

pub(crate) fn to_blob(v: &[f32]) -> Vec<u8> {
    v.iter().flat_map(|x| x.to_le_bytes()).collect()
}

pub(crate) fn from_blob(b: &[u8]) -> Vec<f32> {
    let (chunks, _) = b.as_chunks::<4>();
    chunks.iter().map(|c| f32::from_le_bytes(*c)).collect()
}

pub fn cosine(a: &[f32], b: &[f32]) -> f32 {
    if a.len() != b.len() || a.is_empty() {
        return 0.0;
    }
    let (mut dot, mut na, mut nb) = (0.0f32, 0.0f32, 0.0f32);
    for (x, y) in a.iter().zip(b) {
        dot += x * y;
        na += x * x;
        nb += y * y;
    }
    if na == 0.0 || nb == 0.0 {
        0.0
    } else {
        dot / (na.sqrt() * nb.sqrt())
    }
}

/// Palabras que no ayudan a buscar.
const STOP: &[&str] = &[
    "a",
    "al",
    "algo",
    "con",
    "de",
    "del",
    "el",
    "en",
    "es",
    "esta",
    "estoy",
    "la",
    "las",
    "lo",
    "los",
    "me",
    "mi",
    "mis",
    "que",
    "se",
    "sobre",
    "su",
    "tu",
    "un",
    "una",
    "y",
    "yo",
    "por",
    "para",
    "como",
    "cual",
    "cuales",
    "sabes",
    "recuerda",
    "recuerdas",
    "olvida",
    "dime",
];

fn words(text: &str) -> Vec<String> {
    fold(text)
        .split(|c: char| !c.is_alphanumeric())
        .filter(|w| w.len() > 1 && !STOP.contains(w))
        .map(|w| {
            // Raíz pobre pero útil en español: «guitarras» y «guitarra» coinciden.
            let w = w.trim_end_matches('s');
            w.chars().take(6).collect::<String>()
        })
        .collect()
}

/// Proporción de las palabras de la consulta que aparecen en el texto.
pub fn keyword_score(query: &str, text: &str) -> f32 {
    let q = words(query);
    if q.is_empty() {
        return 0.0;
    }
    let t = words(text);
    let found = q.iter().filter(|w| t.contains(w)).count();
    found as f32 / q.len() as f32
}

const COLUMNS: &str = "id, text, kind, embedding IS NOT NULL, created_at, updated_at";

fn row_memory(r: &rusqlite::Row) -> rusqlite::Result<Memory> {
    Ok(Memory {
        id: r.get(0)?,
        text: r.get(1)?,
        kind: r.get(2)?,
        indexed: r.get(3)?,
        created_at: r.get(4)?,
        updated_at: r.get(5)?,
    })
}

pub struct Memories<'a> {
    db: &'a Database,
}

impl<'a> Memories<'a> {
    pub fn new(db: &'a Database) -> Self {
        Self { db }
    }

    fn conn(&self) -> std::sync::MutexGuard<'_, Connection> {
        self.db.conn.lock().expect("bloqueo de la base de datos")
    }

    fn clean(text: &str, kind: &str) -> Result<(String, String)> {
        let text = text.split_whitespace().collect::<Vec<_>>().join(" ");
        if text.is_empty() {
            return Err(NovaError::Tool("no hay nada que recordar".into()));
        }
        if text.chars().count() > MAX_TEXT {
            return Err(NovaError::Tool(format!(
                "es muy largo para un recuerdo (máximo {MAX_TEXT} caracteres)"
            )));
        }
        if let Some(reason) = sensitive_reason(&text) {
            return Err(NovaError::Tool(format!(
                "no lo guardo porque {reason}; la memoria no guarda datos sensibles"
            )));
        }
        let kind = fold(kind).replace(' ', "_");
        let kind = if KINDS.contains(&kind.as_str()) {
            kind
        } else {
            "otro".to_string()
        };
        Ok((text, kind))
    }

    pub fn get(&self, id: i64) -> Result<Option<Memory>> {
        let conn = self.conn();
        Ok(conn
            .query_row(
                &format!("SELECT {COLUMNS} FROM memories WHERE id = ?1"),
                [id],
                row_memory,
            )
            .optional()?)
    }

    pub fn list(&self) -> Result<Vec<Memory>> {
        let conn = self.conn();
        let mut stmt = conn.prepare(&format!(
            "SELECT {COLUMNS} FROM memories ORDER BY updated_at DESC, id DESC"
        ))?;
        let rows = stmt.query_map([], row_memory)?;
        Ok(rows.collect::<std::result::Result<_, _>>()?)
    }

    pub fn count(&self) -> Result<usize> {
        let conn = self.conn();
        let n: i64 = conn.query_row("SELECT COUNT(*) FROM memories", [], |r| r.get(0))?;
        Ok(n as usize)
    }

    /// Guarda un recuerdo. Si ya hay uno igual (mismas palabras), lo devuelve sin duplicar.
    pub fn add(&self, text: &str, kind: &str) -> Result<(Memory, bool)> {
        let (text, kind) = Self::clean(text, kind)?;
        let same = fold(&text);
        if let Some(existing) = self.list()?.into_iter().find(|m| fold(&m.text) == same) {
            return Ok((existing, false));
        }
        let id = {
            let conn = self.conn();
            let at = now();
            conn.execute(
                "INSERT INTO memories (text, kind, created_at, updated_at) VALUES (?1, ?2, ?3, ?3)",
                params![text, kind, at],
            )?;
            conn.last_insert_rowid()
        };
        Ok((self.get(id)?.expect("recién creado"), true))
    }

    /// Cambia el texto o el tipo. El vector se borra para volver a calcularlo.
    pub fn update(&self, id: i64, text: &str, kind: &str) -> Result<Memory> {
        let (text, kind) = Self::clean(text, kind)?;
        let changed = {
            let conn = self.conn();
            conn.execute(
                "UPDATE memories SET text = ?1, kind = ?2, embedding = NULL, embed_model = NULL,
                 updated_at = ?3 WHERE id = ?4",
                params![text, kind, now(), id],
            )?
        };
        if changed == 0 {
            return Err(NovaError::Tool(format!("no existe el recuerdo {id}")));
        }
        Ok(self.get(id)?.expect("existe"))
    }

    pub fn delete(&self, id: i64) -> Result<Memory> {
        let memory = self
            .get(id)?
            .ok_or_else(|| NovaError::Tool(format!("no existe el recuerdo {id}")))?;
        self.conn()
            .execute("DELETE FROM memories WHERE id = ?1", [id])?;
        Ok(memory)
    }

    /// Recuerdos sin vector para `model` (o con el de otro modelo), los más nuevos primero.
    pub fn unindexed(&self, model: &str, limit: usize) -> Result<Vec<(i64, String)>> {
        let conn = self.conn();
        let mut stmt = conn.prepare(
            "SELECT id, text FROM memories
             WHERE embedding IS NULL OR embed_model IS NOT ?1
             ORDER BY id DESC LIMIT ?2",
        )?;
        let rows = stmt.query_map(params![model, limit as i64], |r| Ok((r.get(0)?, r.get(1)?)))?;
        Ok(rows.collect::<std::result::Result<_, _>>()?)
    }

    pub fn set_embedding(&self, id: i64, vector: &[f32], model: &str) -> Result<()> {
        self.conn().execute(
            "UPDATE memories SET embedding = ?1, embed_model = ?2 WHERE id = ?3",
            params![to_blob(vector), model, id],
        )?;
        Ok(())
    }

    /// Calcula los vectores que faltan. Devuelve cuántos guardó.
    pub fn index_missing(&self, embedder: &dyn Embedder, batch: usize) -> Result<usize> {
        let pending = self.unindexed(embedder.model(), batch)?;
        if pending.is_empty() {
            return Ok(0);
        }
        let texts: Vec<String> = pending.iter().map(|(_, t)| t.clone()).collect();
        let vectors = embedder.embed(&texts)?;
        for ((id, _), v) in pending.iter().zip(&vectors) {
            self.set_embedding(*id, v, embedder.model())?;
        }
        Ok(pending.len())
    }

    /// Busca por palabras y, si hay vector de la consulta, por significado.
    /// `query_vector` debe venir del mismo modelo que `model`.
    pub fn search(
        &self,
        query: &str,
        query_vector: Option<(&[f32], &str)>,
        limit: usize,
    ) -> Result<Vec<Hit>> {
        let rows: Vec<(Memory, Option<Vec<u8>>, Option<String>)> = {
            let conn = self.conn();
            let mut stmt = conn.prepare(&format!(
                "SELECT {COLUMNS}, embedding, embed_model FROM memories"
            ))?;
            let rows = stmt.query_map([], |r| Ok((row_memory(r)?, r.get(6)?, r.get(7)?)))?;
            rows.collect::<std::result::Result<_, _>>()?
        };
        let mut hits: Vec<Hit> = rows
            .into_iter()
            .map(|(memory, blob, model)| {
                let words = keyword_score(query, &memory.text);
                let meaning = match (query_vector, blob, model) {
                    (Some((qv, qm)), Some(b), Some(m)) if m == qm => cosine(qv, &from_blob(&b)),
                    _ => 0.0,
                };
                // La similitud de coseno de estos modelos rara vez baja de 0.3 aunque
                // no tengan nada que ver: se reescala para que 0.45 sea el umbral.
                let meaning = ((meaning - 0.45) / 0.55).max(0.0);
                Hit {
                    memory,
                    score: words.max(meaning),
                }
            })
            .filter(|h| h.score > 0.0)
            .collect();
        hits.sort_by(|a, b| b.score.total_cmp(&a.score));
        hits.truncate(limit);
        Ok(hits)
    }

    /// Lo que se le pasa al modelo en cada turno: todo si hay pocos recuerdos,
    /// o los más parecidos al mensaje si hay muchos.
    pub fn context_for(
        &self,
        message: &str,
        embedder: Option<&dyn Embedder>,
        limit: usize,
    ) -> Result<Vec<Memory>> {
        let all = self.list()?;
        if all.len() <= ALWAYS_ALL_UNDER.max(limit) {
            return Ok(all);
        }
        let vector = embedder.and_then(|e| {
            e.embed(&[message.to_string()])
                .ok()
                .and_then(|mut v| v.pop())
                .map(|v| (v, e.model().to_string()))
        });
        let hits = self.search(
            message,
            vector.as_ref().map(|(v, m)| (v.as_slice(), m.as_str())),
            limit,
        )?;
        // Lo personal (nombre, cómo le gusta que le hablen) va siempre: hasta 3.
        let mut chosen: Vec<Memory> = all
            .iter()
            .filter(|m| m.kind == "personal")
            .take(3)
            .cloned()
            .collect();
        for hit in hits {
            if chosen.len() >= limit {
                break;
            }
            if !chosen.iter().any(|c| c.id == hit.memory.id) {
                chosen.push(hit.memory);
            }
        }
        Ok(chosen)
    }

    /// Recuerdos que coinciden con un texto o un número, para «olvida…».
    pub fn matching(&self, reference: &str) -> Result<Vec<Memory>> {
        if let Ok(id) = reference.trim().trim_start_matches('#').parse::<i64>() {
            return Ok(self.get(id)?.into_iter().collect());
        }
        let mut hits = self.search(reference, None, 20)?;
        // Si una coincide mucho mejor que el resto, es esa.
        if let Some(best) = hits.first().map(|h| h.score) {
            hits.retain(|h| h.score >= best - 0.01 && h.score >= 0.5);
        }
        Ok(hits.into_iter().map(|h| h.memory).collect())
    }

    /// Todo en JSON, sin vectores, para exportar.
    pub fn export(&self) -> Result<Value> {
        let list = self.list()?;
        Ok(json!({
            "app": "NOVA",
            "exported_at": now(),
            "memories": list.iter().map(|m| json!({
                "text": m.text,
                "kind": m.kind,
                "created_at": m.created_at,
            })).collect::<Vec<_>>(),
        }))
    }

    /// Importa un archivo exportado. Devuelve cuántos recuerdos nuevos entraron.
    pub fn import(&self, data: &Value) -> Result<usize> {
        let list = data["memories"]
            .as_array()
            .ok_or_else(|| NovaError::Tool("el archivo no tiene recuerdos de NOVA".into()))?;
        let mut added = 0;
        for item in list.iter().take(5000) {
            let text = item["text"].as_str().unwrap_or_default();
            let kind = item["kind"].as_str().unwrap_or("otro");
            if let Ok((_, true)) = self.add(text, kind) {
                added += 1;
            }
        }
        Ok(added)
    }
}

#[cfg(test)]
pub(crate) mod tests {
    use super::*;

    /// Mil recuerdos con vectores del tamaño real (1024) se buscan rápido.
    #[test]
    fn search_stays_fast_with_many_memories() {
        let db = Database::open_in_memory().unwrap();
        let memories = Memories::new(&db);
        {
            let conn = memories.conn();
            for i in 0..1000 {
                conn.execute(
                    "INSERT INTO memories (text, kind, created_at, updated_at) VALUES (?1, 'otro', '2026-12-15T00:00:00Z', '2026-12-15T00:00:00Z')",
                    params![format!("Dato número {i} sobre el tema {}", i % 37)],
                )
                .unwrap();
            }
        }
        for (id, _) in memories.unindexed("m", 2000).unwrap() {
            let v: Vec<f32> = (0..1024)
                .map(|k| ((id as usize * 31 + k) % 97) as f32 / 97.0)
                .collect();
            memories.set_embedding(id, &v, "m").unwrap();
        }
        let query: Vec<f32> = (0..1024).map(|k| (k % 97) as f32 / 97.0).collect();
        let started = std::time::Instant::now();
        let hits = memories.search("tema 12", Some((&query, "m")), 8).unwrap();
        let took = started.elapsed();
        assert_eq!(hits.len(), 8);
        // Generoso para la CI en modo debug; en el PC de Samuel tarda milisegundos.
        assert!(took < std::time::Duration::from_secs(3), "tardó {took:?}");
    }

    /// Embeddings falsos: un eje por tema, para probar sin Ollama.
    pub struct FakeEmbedder;

    impl Embedder for FakeEmbedder {
        fn model(&self) -> &str {
            "falso"
        }
        fn embed(&self, texts: &[String]) -> Result<Vec<Vec<f32>>> {
            const TOPICS: &[&[&str]] = &[
                &["guitarra", "musica", "rock", "cancion", "tocar"],
                &["gimnasio", "pesas", "entrenar", "ejercicio"],
                &["ingles", "idioma", "estudiar", "clase"],
            ];
            Ok(texts
                .iter()
                .map(|t| {
                    let f = fold(t);
                    let mut v: Vec<f32> = TOPICS
                        .iter()
                        .map(|words| words.iter().filter(|w| f.contains(*w)).count() as f32)
                        .collect();
                    v.push(0.05);
                    v
                })
                .collect())
        }
    }

    fn db() -> Database {
        Database::open_in_memory().unwrap()
    }

    #[test]
    fn adds_lists_updates_and_deletes() {
        let db = db();
        let m = Memories::new(&db);
        let (a, new) = m
            .add("Estoy aprendiendo guitarra eléctrica", "estudio")
            .unwrap();
        assert!(new);
        let (b, new) = m
            .add("  estoy aprendiendo   GUITARRA eléctrica ", "otro")
            .unwrap();
        assert!(!new);
        assert_eq!(a.id, b.id);
        let u = m.update(a.id, "Toco guitarra eléctrica", "rara").unwrap();
        assert_eq!(u.kind, "otro");
        assert_eq!(m.count().unwrap(), 1);
        m.delete(a.id).unwrap();
        assert!(m.list().unwrap().is_empty());
    }

    #[test]
    fn refuses_sensitive_data() {
        let db = db();
        let m = Memories::new(&db);
        assert!(m
            .add("Mi contraseña del correo es gato123", "otro")
            .is_err());
        assert!(m.add("Mi tarjeta es 4111 1111 1111 1111", "otro").is_err());
        assert!(m.add("Tengo 3 clases los lunes", "estudio").is_ok());
        assert!(m.add("Nací en 2003", "personal").is_ok());
        assert!(m.add("Mi cumpleaños es el 2003-05-14", "personal").is_ok());
    }

    #[test]
    fn keyword_search_finds_plurals_and_accents() {
        assert!(keyword_score("guitarras", "Estoy aprendiendo guitarra") > 0.9);
        assert!(keyword_score("inglés", "Prefiero estudiar ingles por la tarde") > 0.9);
        assert_eq!(keyword_score("¿qué sabes sobre mí?", "lo que sea"), 0.0);
    }

    #[test]
    fn semantic_search_uses_vectors() {
        let db = db();
        let m = Memories::new(&db);
        m.add("Estoy aprendiendo guitarra eléctrica", "estudio")
            .unwrap();
        m.add("Voy al gimnasio de lunes a viernes", "rutina")
            .unwrap();
        m.add("Prefiero estudiar inglés por las tardes", "preferencia")
            .unwrap();
        let e = FakeEmbedder;
        assert_eq!(m.index_missing(&e, 10).unwrap(), 3);
        assert_eq!(m.index_missing(&e, 10).unwrap(), 0);
        // «música» no aparece en ningún recuerdo, pero el vector lo acerca a la guitarra.
        let q = e
            .embed(&["¿qué música toco?".into()])
            .unwrap()
            .pop()
            .unwrap();
        let hits = m
            .search("¿qué música toco?", Some((&q, "falso")), 3)
            .unwrap();
        assert!(hits[0].memory.text.contains("guitarra"));
        // Con el vector de otro modelo no se compara.
        let hits = m.search("música", Some((&q, "otro")), 3).unwrap();
        assert!(hits.is_empty());
    }

    #[test]
    fn context_includes_everything_when_small() {
        let db = db();
        let m = Memories::new(&db);
        for i in 0..5 {
            m.add(&format!("recuerdo número {i}"), "otro").unwrap();
        }
        assert_eq!(m.context_for("hola", None, 8).unwrap().len(), 5);
        for i in 5..30 {
            m.add(&format!("dato suelto {i} sobre pesas"), "otro")
                .unwrap();
        }
        m.add("Me llamo Samuel y me dicen Sam", "personal").unwrap();
        let ctx = m.context_for("¿cuándo entreno pesas?", None, 8).unwrap();
        assert_eq!(ctx.len(), 8);
        assert!(ctx.iter().any(|c| c.kind == "personal"));
    }

    #[test]
    fn matching_finds_what_to_forget() {
        let db = db();
        let m = Memories::new(&db);
        let (h, _) = m
            .add("Mi horario de clases es de 7 a 12", "estudio")
            .unwrap();
        m.add("Me gusta el rock", "preferencia").unwrap();
        let found = m.matching("mi horario").unwrap();
        assert_eq!(found.len(), 1);
        assert_eq!(found[0].id, h.id);
        assert_eq!(m.matching(&format!("#{}", h.id)).unwrap().len(), 1);
    }

    #[test]
    fn exports_and_imports() {
        let db = db();
        let m = Memories::new(&db);
        m.add("Me gusta el rock", "preferencia").unwrap();
        let data = m.export().unwrap();
        let other = Database::open_in_memory().unwrap();
        let o = Memories::new(&other);
        assert_eq!(o.import(&data).unwrap(), 1);
        assert_eq!(o.import(&data).unwrap(), 0);
    }

    #[test]
    fn parses_ollama_embeddings() {
        let v = serde_json::json!({ "embeddings": [[0.1, 0.2], [0.3, 0.4]] });
        assert_eq!(parse_embeddings(&v, 2).unwrap().len(), 2);
        assert!(parse_embeddings(&v, 3).is_err());
        assert!((cosine(&[1.0, 0.0], &[1.0, 0.0]) - 1.0).abs() < 1e-6);
    }
}
