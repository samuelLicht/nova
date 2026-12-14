//! Núcleo de NOVA, independiente de la interfaz.
//!
//! Todo lo que se puede probar sin ventana vive aquí: configuración,
//! base de datos, diagnóstico de hardware y el arranque del motor local.

pub mod config;
pub mod db;
pub mod diagnostics;
pub mod engine;
pub mod error;

pub use error::{NovaError, Result};
