use thiserror::Error;

#[derive(Debug, Error)]
pub enum NovaError {
    #[error("error de archivo: {0}")]
    Io(#[from] std::io::Error),
    #[error("error de base de datos: {0}")]
    Db(#[from] rusqlite::Error),
    #[error("configuración no válida: {0}")]
    Config(String),
    #[error("lectura del sistema: {0}")]
    System(String),
    #[error("motor local: {0}")]
    Engine(String),
}

pub type Result<T> = std::result::Result<T, NovaError>;

impl serde::Serialize for NovaError {
    fn serialize<S: serde::Serializer>(&self, s: S) -> std::result::Result<S::Ok, S::Error> {
        s.serialize_str(&self.to_string())
    }
}
