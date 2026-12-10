//! Modelo de eventos de progreso que el núcleo emite hacia la GUI.

/// Evento de progreso. La GUI lo traduce a una barra de progreso y un log.
#[derive(Debug, Clone, PartialEq)]
pub enum ProgressEvent {
    /// Comienza un paso (con su etiqueta descriptiva).
    Started(String),
    /// Línea de salida del proceso (para el log).
    Message(String),
    /// Progreso porcentual (0.0..=100.0), si el backend lo reporta.
    Percent(f64),
    /// Resultado final de la operación.
    Finished { success: bool, message: String },
}
