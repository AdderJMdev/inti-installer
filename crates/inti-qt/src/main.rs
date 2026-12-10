//! Frontend Qt (cxx-qt + QML) de Inti Installer.
//!
//! Hereda el tema y los bordes de ventana de KDE/Plasma usando el estilo
//! `org.kde.desktop` (Breeze) cuando el módulo QML está instalado. En el resto
//! de escritorios usa el estilo por defecto de Qt.

pub mod controller;

use cxx_qt_lib::{QGuiApplication, QQmlApplicationEngine, QQuickStyle, QUrl};
use std::env;
use std::path::PathBuf;

fn main() {
    let mut app = QGuiApplication::new();
    let mut engine = QQmlApplicationEngine::new();

    // Asocia el ejecutable a su .desktop para integración con KDE.
    QGuiApplication::set_desktop_file_name(&"io.inti.Installer".into());

    // Solo pide Breeze si el módulo existe: forzarlo sin él hace que el engine
    // falle al cargar Main.qml (por ejemplo en GNOME o en un KDE mínimo).
    if env::var("QT_QUICK_CONTROLS_STYLE").is_err() && kde_style_available() {
        QQuickStyle::set_fallback_style(&"Fusion".into());
        QQuickStyle::set_style(&"org.kde.desktop".into());
    }

    if let Some(engine) = engine.as_mut() {
        engine.load(&QUrl::from("qrc:/qt/qml/io/inti/Installer/qml/Main.qml"));
    }

    if let Some(app) = app.as_mut() {
        app.exec();
    }
}

/// ¿Está instalado el módulo QML `org.kde.desktop` (estilo Breeze)?
fn kde_style_available() -> bool {
    qml_import_paths()
        .iter()
        .any(|dir| dir.join("org/kde/desktop/qmldir").is_file())
}

/// Rutas donde Qt 6 busca módulos QML, incluidas las de entorno.
fn qml_import_paths() -> Vec<PathBuf> {
    let mut paths: Vec<PathBuf> = ["QML_IMPORT_PATH", "QML2_IMPORT_PATH"]
        .iter()
        .filter_map(|var| env::var(var).ok())
        .flat_map(|value| env::split_paths(&value).collect::<Vec<_>>())
        .collect();

    for arch in [
        "x86_64-linux-gnu",
        "aarch64-linux-gnu",
        "i386-linux-gnu",
        "arm-linux-gnueabihf",
    ] {
        paths.push(PathBuf::from(format!("/usr/lib/{arch}/qt6/qml")));
    }
    paths.push(PathBuf::from("/usr/lib64/qt6/qml"));
    paths.push(PathBuf::from("/usr/lib/qt6/qml"));

    paths
}
