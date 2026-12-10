//! Tipos de error del núcleo.

/// Resultado genérico usado en todo el núcleo.
pub type Result<T> = std::result::Result<T, Error>;

#[derive(Debug, thiserror::Error)]
pub enum Error {
    #[error("el archivo no existe: {0}")]
    NotFound(String),

    #[error("no se pudo determinar el formato del archivo: {0}")]
    UnsupportedKind(String),

    #[error("el formato {0} no está soportado en esta distribución ({1})")]
    UnsupportedOnDistro(&'static str, String),

    #[error("no se encontró la herramienta requerida '{0}'. Instálala para poder usar este formato.")]
    MissingTool(String),

    #[error("el comando '{program}' terminó con código {code}: {message}")]
    CommandFailed {
        program: String,
        code: i32,
        message: String,
    },

    #[error("faltan dependencias: {0}")]
    MissingDependencies(String),

    #[error("{0}")]
    Other(String),

    #[error("error de entrada/salida: {0}")]
    Io(#[from] std::io::Error),
}
