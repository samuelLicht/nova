//! Núcleo de NOVA, independiente de la interfaz.
//!
//! Todo lo que se puede probar sin ventana vive aquí: configuración,
//! base de datos, diagnóstico de hardware y el arranque del motor local.

pub mod actions;
pub mod agenda;
pub mod agent;
pub mod assist;
pub mod briefing;
pub mod calls;
pub mod chats;
pub mod config;
pub mod db;
pub mod diagnostics;
pub mod documents;
pub mod engine;
pub mod error;
pub mod file_index;
pub mod gaming;
pub mod google;
pub mod intent;
pub mod llm;
pub mod memory;
mod pc_tools;
pub mod persona;
pub mod presence;
pub mod proactive;
pub mod recurrence;
pub mod routines;
pub mod screen;
pub mod secrets;
mod smart_tools;
pub mod spotify;
pub mod tools;
pub mod voice_link;
pub mod volume;
pub mod when;
pub mod winsys;

pub use error::{NovaError, Result};
