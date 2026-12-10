use cxx_qt_build::{CxxQtBuilder, QmlModule};

fn main() {
    CxxQtBuilder::new_qml_module(
        QmlModule::new("io.inti.Installer").qml_files(["qml/Main.qml"]),
    )
    .files(["src/controller.rs"])
    .build();
}
