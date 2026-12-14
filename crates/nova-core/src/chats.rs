//! Conversaciones del chat guardadas en SQLite.

use rusqlite::{params, OptionalExtension};
use serde::Serialize;

use crate::db::{now, Database};
use crate::error::{NovaError, Result};
use crate::llm::{ChatMessage, ToolCall};

#[derive(Debug, Clone, Serialize, PartialEq)]
pub struct Conversation {
    pub id: i64,
    pub title: String,
    pub created_at: String,
    pub updated_at: String,
}

#[derive(Debug, Clone, Serialize, PartialEq)]
pub struct StoredMessage {
    pub id: i64,
    pub role: String,
    pub content: String,
    pub tool_calls: Vec<ToolCall>,
    pub tool_name: Option<String>,
    pub created_at: String,
}

impl StoredMessage {
    pub fn to_chat(&self) -> ChatMessage {
        ChatMessage {
            role: self.role.clone(),
            content: self.content.clone(),
            tool_calls: self.tool_calls.clone(),
            tool_name: self.tool_name.clone(),
        }
    }
}

/// Título corto a partir del primer mensaje.
pub fn title_from(text: &str) -> String {
    let clean = text.split_whitespace().collect::<Vec<_>>().join(" ");
    if clean.is_empty() {
        return "Conversación nueva".into();
    }
    const MAX: usize = 48;
    if clean.chars().count() <= MAX {
        return clean;
    }
    let cut: String = clean.chars().take(MAX).collect();
    let cut = cut.rsplit_once(' ').map(|(a, _)| a).unwrap_or(&cut);
    format!("{cut}…")
}

impl Database {
    pub fn create_conversation(&self, title: &str) -> Result<i64> {
        let conn = self.conn.lock().expect("bloqueo de la base de datos");
        let at = now();
        conn.execute(
            "INSERT INTO conversations (title, created_at, updated_at) VALUES (?1, ?2, ?2)",
            params![title, at],
        )?;
        Ok(conn.last_insert_rowid())
    }

    pub fn list_conversations(&self, limit: u32) -> Result<Vec<Conversation>> {
        let conn = self.conn.lock().expect("bloqueo de la base de datos");
        let mut stmt = conn.prepare(
            "SELECT c.id, c.title, c.created_at, c.updated_at FROM conversations c
             ORDER BY c.updated_at DESC,
                      (SELECT COALESCE(MAX(m.id), 0) FROM messages m WHERE m.conversation_id = c.id) DESC,
                      c.id DESC
             LIMIT ?1",
        )?;
        let rows = stmt.query_map([limit], |row| {
            Ok(Conversation {
                id: row.get(0)?,
                title: row.get(1)?,
                created_at: row.get(2)?,
                updated_at: row.get(3)?,
            })
        })?;
        Ok(rows.collect::<std::result::Result<_, _>>()?)
    }

    pub fn conversation_exists(&self, id: i64) -> Result<bool> {
        let conn = self.conn.lock().expect("bloqueo de la base de datos");
        Ok(conn
            .query_row(
                "SELECT 1 FROM conversations WHERE id = ?1",
                [id],
                |_| Ok(()),
            )
            .optional()?
            .is_some())
    }

    pub fn delete_conversation(&self, id: i64) -> Result<()> {
        let conn = self.conn.lock().expect("bloqueo de la base de datos");
        conn.execute("DELETE FROM conversations WHERE id = ?1", [id])?;
        Ok(())
    }

    pub fn add_message(&self, conversation_id: i64, message: &ChatMessage) -> Result<i64> {
        let tool_calls = if message.tool_calls.is_empty() {
            None
        } else {
            Some(
                serde_json::to_string(&message.tool_calls)
                    .map_err(|e| NovaError::Llm(e.to_string()))?,
            )
        };
        let conn = self.conn.lock().expect("bloqueo de la base de datos");
        let at = now();
        conn.execute(
            "INSERT INTO messages (conversation_id, role, content, tool_calls, tool_name, created_at)
             VALUES (?1, ?2, ?3, ?4, ?5, ?6)",
            params![
                conversation_id,
                message.role,
                message.content,
                tool_calls,
                message.tool_name,
                at
            ],
        )?;
        let id = conn.last_insert_rowid();
        conn.execute(
            "UPDATE conversations SET updated_at = ?1 WHERE id = ?2",
            params![at, conversation_id],
        )?;
        Ok(id)
    }

    /// Mensajes en orden. Con `limit`, solo los últimos.
    pub fn conversation_messages(
        &self,
        conversation_id: i64,
        limit: Option<u32>,
    ) -> Result<Vec<StoredMessage>> {
        let conn = self.conn.lock().expect("bloqueo de la base de datos");
        let mut stmt = conn.prepare(
            "SELECT id, role, content, tool_calls, tool_name, created_at FROM (
                SELECT * FROM messages WHERE conversation_id = ?1 ORDER BY id DESC LIMIT ?2
             ) ORDER BY id ASC",
        )?;
        let limit = limit.map(i64::from).unwrap_or(-1);
        let rows = stmt.query_map(params![conversation_id, limit], |row| {
            let calls: Option<String> = row.get(3)?;
            Ok(StoredMessage {
                id: row.get(0)?,
                role: row.get(1)?,
                content: row.get(2)?,
                tool_calls: calls
                    .and_then(|c| serde_json::from_str(&c).ok())
                    .unwrap_or_default(),
                tool_name: row.get(4)?,
                created_at: row.get(5)?,
            })
        })?;
        Ok(rows.collect::<std::result::Result<_, _>>()?)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::llm::FunctionCall;
    use serde_json::json;

    #[test]
    fn stores_and_reads_a_conversation() {
        let db = Database::open_in_memory().unwrap();
        let id = db.create_conversation("Prueba").unwrap();
        db.add_message(id, &ChatMessage::user("hola")).unwrap();
        let call = ToolCall {
            function: FunctionCall {
                name: "fecha_hora".into(),
                arguments: json!({}),
            },
        };
        db.add_message(id, &ChatMessage::assistant("", vec![call.clone()]))
            .unwrap();
        db.add_message(id, &ChatMessage::tool("fecha_hora", "lunes"))
            .unwrap();
        db.add_message(id, &ChatMessage::assistant("Hoy es lunes.", vec![]))
            .unwrap();

        let all = db.conversation_messages(id, None).unwrap();
        assert_eq!(all.len(), 4);
        assert_eq!(all[1].tool_calls, vec![call]);
        assert_eq!(all[2].tool_name.as_deref(), Some("fecha_hora"));

        let last = db.conversation_messages(id, Some(2)).unwrap();
        assert_eq!(last.len(), 2);
        assert_eq!(last[1].content, "Hoy es lunes.");
    }

    #[test]
    fn lists_recent_first_and_deletes_with_messages() {
        let db = Database::open_in_memory().unwrap();
        let a = db.create_conversation("A").unwrap();
        let b = db.create_conversation("B").unwrap();
        db.add_message(a, &ChatMessage::user("otra vez")).unwrap();
        let list = db.list_conversations(10).unwrap();
        assert_eq!(list[0].id, a);
        assert_eq!(list[1].id, b);

        db.delete_conversation(a).unwrap();
        assert!(!db.conversation_exists(a).unwrap());
        assert!(db.conversation_messages(a, None).unwrap().is_empty());
    }

    #[test]
    fn makes_short_titles() {
        assert_eq!(title_from("  hola   nova "), "hola nova");
        assert_eq!(title_from(""), "Conversación nueva");
        let long = title_from(
            "busca en descargas el pdf de la factura del celular que llegó la semana pasada",
        );
        assert!(long.ends_with('…'));
        assert!(long.chars().count() <= 49);
    }
}
