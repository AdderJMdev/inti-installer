//! Controlador QObject que expone el núcleo a QML.
//!
//! Sigue el patrón de threading de cxx-qt 0.10: las firmas `#[qinvokable]` y
//! `#[qsignal]` se declaran dentro del bridge (`extern "RustQt"`), las
//! implementaciones van en un `impl qobject::Controller` **fuera** del bridge,
//! y el trabajo bloqueante corre en un `std::thread` cuyos resultados vuelven
//! al hilo de Qt con `qt_thread().queue(...)`.
//!
//! Los accesores de qproperties y `rust_mut()` toman `self: Pin<&mut Self>` por
//! valor, así que para llamarlos varias veces se hace re-borrow con
//! `self.as_mut()`.

use std::path::Path;
use std::pin::Pin;

use cxx_qt::{CxxQtType, Threading};
use cxx_qt_lib::QString;
use inti_core::{Error, FlatpakScope, Installer, PackageInfo, PackageKind, ProgressEvent};

#[cxx_qt::bridge]
pub mod qobject {
    unsafe extern "C++" {
        include!("cxx-qt-lib/qstring.h");
        type QString = cxx_qt_lib::QString;
    }

    extern "RustQt" {
        #[qobject]
        #[qml_element]
        #[qproperty(QString, info_text)]
        #[qproperty(f64, progress)]
        #[qproperty(QString, status)]
        #[qproperty(QString, log)]
        #[qproperty(bool, busy)]
        #[qproperty(bool, can_fix)]
        #[qproperty(bool, is_appimage)]
        #[qproperty(bool, done)]
        #[qproperty(QString, action_label)]
        #[qproperty(bool, is_flatpak)]
        type Controller = super::ControllerRust;

        /// Se emite al terminar una operación (éxito o error).
        #[qsignal]
        fn finished(self: Pin<&mut Controller>, success: bool, message: QString);

        /// Recibe un archivo (ruta) e inspecciona el paquete.
        #[qinvokable]
        fn open(self: Pin<&mut Controller>, path: QString);

        /// Instala el paquete (si es instalable).
        #[qinvokable]
        fn install(self: Pin<&mut Controller>);

        /// Instala el paquete en el alcance de usuario (flatpak --user).
        #[qinvokable]
        fn install_user(self: Pin<&mut Controller>);

        /// Instala el paquete en el alcance de sistema (flatpak --system).
        #[qinvokable]
        fn install_system(self: Pin<&mut Controller>);

        /// Ejecuta un AppImage.
        #[qinvokable]
        fn run_appimage(self: Pin<&mut Controller>);

        /// Integra un AppImage al menú de aplicaciones.
        #[qinvokable]
        fn integrate(self: Pin<&mut Controller>);

        /// Intenta reparar/instalar dependencias faltantes.
        #[qinvokable]
        fn fix_deps(self: Pin<&mut Controller>);
    }

    impl cxx_qt::Threading for Controller {}
}

#[derive(Clone, Copy)]
enum WorkerAction {
    Install,
    FixDeps,
    Integrate,
}

pub struct ControllerRust {
    // qproperties
    info_text: QString,
    progress: f64,
    status: QString,
    log: QString,
    busy: bool,
    can_fix: bool,
    is_appimage: bool,
    done: bool,
    action_label: QString,
    is_flatpak: bool,
    // estado interno
    installer: Installer,
    info: Option<PackageInfo>,
}

impl Default for ControllerRust {
    fn default() -> Self {
        Self {
            info_text: QString::from(""),
            progress: 0.0,
            status: QString::from(""),
            log: QString::from(""),
            busy: false,
            can_fix: false,
            is_appimage: false,
            done: false,
            action_label: QString::from("Instalar"),
            is_flatpak: false,
            installer: Installer::detect(),
            info: None,
        }
    }
}

impl qobject::Controller {
    pub fn open(mut self: Pin<&mut Self>, path: QString) {
        self.as_mut().set_done(false);
        self.as_mut().set_can_fix(false);
        let path_str = path.to_string();
        match self.rust().installer.inspect(Path::new(&path_str)) {
            Ok(info) => {
                let installed = self.rust().installer.installed_version(&info);
                let text = info_text(&info, installed.as_deref());
                self.as_mut().set_info_text(QString::from(text.as_str()));
                let is_appimage = info.kind.is_executable();
                self.as_mut().set_is_appimage(is_appimage);
                let is_flatpak =
                    matches!(info.kind, PackageKind::Flatpak | PackageKind::FlatpakRef);
                self.as_mut().set_is_flatpak(is_flatpak);
                if !is_appimage {
                    let action = self.rust().installer.detect_action(&info);
                    self.as_mut()
                        .set_action_label(QString::from(action.label()));
                }
                self.as_mut().rust_mut().info = Some(info);
                self.as_mut().set_status(QString::from(if is_appimage {
                    "AppImage: puedes ejecutarlo o integrarlo al menú."
                } else {
                    "Listo para instalar."
                }));
            }
            Err(e) => {
                let msg = e.to_string();
                self.as_mut().set_info_text(QString::from(msg.as_str()));
                self.as_mut()
                    .set_status(QString::from("No se pudo abrir el archivo."));
            }
        }
    }

    pub fn install(self: Pin<&mut Self>) {
        self.start_worker(WorkerAction::Install, FlatpakScope::System);
    }

    pub fn install_user(self: Pin<&mut Self>) {
        self.start_worker(WorkerAction::Install, FlatpakScope::User);
    }

    pub fn install_system(self: Pin<&mut Self>) {
        self.start_worker(WorkerAction::Install, FlatpakScope::System);
    }

    pub fn run_appimage(self: Pin<&mut Self>) {
        let info = match self.rust().info.clone() {
            Some(i) => i,
            None => return,
        };
        match self.rust().installer.run_appimage(&info) {
            Ok(()) => self.finished(true, QString::from("AppImage lanzado.")),
            Err(e) => {
                let msg = e.to_string();
                self.finished(false, QString::from(msg.as_str()));
            }
        }
    }

    pub fn integrate(self: Pin<&mut Self>) {
        self.start_worker(WorkerAction::Integrate, FlatpakScope::System);
    }

    pub fn fix_deps(self: Pin<&mut Self>) {
        self.start_worker(WorkerAction::FixDeps, FlatpakScope::System);
    }

    fn start_worker(mut self: Pin<&mut Self>, action: WorkerAction, scope: FlatpakScope) {
        let installer = self.rust().installer.clone();
        let info = match self.rust().info.clone() {
            Some(i) => i,
            None => return,
        };
        let qt_thread = self.qt_thread();

        self.as_mut().set_busy(true);
        self.as_mut().set_can_fix(false);
        self.as_mut().set_done(false);
        self.as_mut().set_progress(0.0);
        self.as_mut().set_log(QString::from(""));

        std::thread::spawn(move || {
            let qt = qt_thread.clone();
            let mut on_event = move |e: ProgressEvent| {
                let qt = qt.clone();
                let _ = qt.queue(move |mut obj: Pin<&mut qobject::Controller>| {
                    obj.as_mut().apply_progress(&e);
                });
            };

            let result = match action {
                WorkerAction::Install => match installer.plan_with_scope(&info, scope) {
                    Ok(plan) => installer.install(&plan, &mut on_event),
                    Err(e) => Err(e),
                },
                WorkerAction::FixDeps => installer.fix_dependencies(&info, &mut on_event),
                WorkerAction::Integrate => installer.integrate_appimage(&info, &mut on_event),
            };

            let _ = qt_thread.queue(move |mut obj: Pin<&mut qobject::Controller>| {
                obj.as_mut().set_busy(false);
                match result {
                    Ok(()) => {
                        obj.as_mut().set_progress(100.0);
                        obj.as_mut().set_done(true);
                        obj.as_mut()
                            .finished(true, QString::from("Operación completada."));
                    }
                    Err(Error::CommandFailed { message, .. }) => {
                        obj.as_mut().set_can_fix(true);
                        obj.as_mut().finished(
                            false,
                            QString::from(
                                format!("{message}\n\nPuede que falten dependencias.").as_str(),
                            ),
                        );
                    }
                    Err(e) => {
                        let msg = e.to_string();
                        obj.as_mut().finished(false, QString::from(msg.as_str()));
                    }
                }
            });
        });
    }

    fn apply_progress(mut self: Pin<&mut Self>, event: &ProgressEvent) {
        match event {
            ProgressEvent::Started(label) => {
                self.as_mut().set_status(QString::from(label.as_str()));
                let mut log = self.log().to_string();
                log.push_str("— ");
                log.push_str(label.as_str());
                log.push('\n');
                self.as_mut().set_log(QString::from(log.as_str()));
            }
            ProgressEvent::Message(line) => {
                let mut log = self.log().to_string();
                log.push_str(line.as_str());
                log.push('\n');
                self.as_mut().set_log(QString::from(log.as_str()));
            }
            ProgressEvent::Percent(p) => {
                self.as_mut().set_progress(*p);
                self.as_mut().set_status(QString::from(format!("{p:.0}%").as_str()));
            }
            ProgressEvent::Finished {
                success: false,
                message,
            } => {
                let mut log = self.log().to_string();
                log.push_str(message.as_str());
                log.push('\n');
                self.as_mut().set_log(QString::from(log.as_str()));
            }
            ProgressEvent::Finished { .. } => {}
        }
    }
}

fn info_text(info: &PackageInfo, installed: Option<&str>) -> String {
    let mut s = format!("Nombre: {}\nTipo: {}\n", info.display_name, info.kind.label());
    if !info.version.is_empty() {
        s.push_str(&format!("Versión: {}\n", info.version));
    }
    if let Some(inst) = installed {
        s.push_str(&format!("Instalada: {inst}\n"));
    }
    s.push_str(&format!("Tamaño: {}\n", info.size_human()));
    if !info.summary.is_empty() {
        s.push_str(&format!("{}\n", info.summary));
    }
    s.push_str(&format!("Archivo: {}", info.file_name));
    s
}
