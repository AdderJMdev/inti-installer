//! Frontend Qt (cxx-qt + QML) de Inti Installer.
//!
//! Hereda el tema y los bordes de ventana de los escritorios Qt (KDE/Plasma, LXQt)
//! mediante Qt Quick Controls con el estilo `org.kde.desktop` (Breeze) cuando está
//! disponible.

pub mod controller;

use cxx_qt_lib::{QGuiApplication, QQmlApplicationEngine, QQuickStyle, QUrl};
use std::env;

fn main() {
    let mut app = QGuiApplication::new();
    let mut engine = QQmlApplicationEngine::new();

    // Asocia el ejecutable a su .desktop para integración con KDE.
    QGuiApplication::set_desktop_file_name(&"io.inti.Installer".into());

    // Usa el estilo nativo de KDE (Breeze) si el usuario no eligió otro.
    if env::var("QT_QUICK_CONTROLS_STYLE").is_err() {
        QQuickStyle::set_style(&"org.kde.desktop".into());
    }

    if let Some(engine) = engine.as_mut() {
        engine.load(&QUrl::from("qrc:/qt/qml/io/inti/Installer/qml/Main.qml"));
    }

    if let Some(app) = app.as_mut() {
        app.exec();
    }
}
