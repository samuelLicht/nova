//! Núcleo de NOVA, independiente de la interfaz.
//!
//! Todo lo que se puede probar sin ventana vive aquí: configuración,
//! base de datos, diagnóstico de hardware y el arranque del motor local.

pub mod agent;
pub mod chats;
pub mod config;
pub mod db;
pub mod diagnostics;
pub mod engine;
pub mod error;
pub mod intent;
pub mod llm;
pub mod persona;
pub mod tools;
pub mod voice_link;
pub mod volume;

pub use error::{NovaError, Result};
