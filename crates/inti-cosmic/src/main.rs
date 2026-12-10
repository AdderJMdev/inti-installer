//! Frontend COSMIC (libcosmic) de Inti Installer.
//!
//! Hereda el tema y los estilos del escritorio COSMIC de System76.

use std::path::PathBuf;
use std::sync::mpsc;
use std::time::Duration;

use cosmic::iced::{Alignment, Length, Subscription};
use cosmic::prelude::*;
use cosmic::{widget, Element};

use inti_core::{Error, Installer, PackageInfo, ProgressEvent};

const APP_ID: &str = "io.inti.Installer";

/// Acciones que puede ejecutar el hilo de trabajo.
#[derive(Clone, Copy)]
enum WorkerAction {
    Install,
    FixDeps,
    Integrate,
}

/// Mensajes del hilo de trabajo hacia la app.
enum WorkerMsg {
    Event(ProgressEvent),
    Done(Result<(), Error>),
}

/// Fase de la interfaz.
#[derive(PartialEq)]
enum Phase {
    Idle,
    Working,
    Success,
    Error,
}

pub struct App {
    core: cosmic::Core,
    installer: Installer,
    info: Option<PackageInfo>,
    phase: Phase,
    status: String,
    progress: f32,
    log: String,
    error: Option<String>,
    can_fix: bool,
    worker_rx: Option<mpsc::Receiver<WorkerMsg>>,
}

#[derive(Debug, Clone)]
pub enum Message {
    Install,
    RunAppImage,
    Integrate,
    FixDeps,
    Accept,
    Poll,
}

impl cosmic::Application for App {
    type Executor = cosmic::executor::Default;
    type Flags = Option<PathBuf>;
    type Message = Message;

    const APP_ID: &'static str = APP_ID;

    fn core(&self) -> &cosmic::Core {
        &self.core
    }

    fn core_mut(&mut self) -> &mut cosmic::Core {
        &mut self.core
    }

    fn init(core: cosmic::Core, flags: Self::Flags) -> (Self, Task<cosmic::Action<Self::Message>>) {
        let installer = Installer::detect();
        let mut info = None;
        let mut error = None;

        if let Some(path) = flags {
            match installer.inspect(&path) {
                Ok(i) => info = Some(i),
                Err(e) => error = Some(e.to_string()),
            }
        }

        let mut app = App {
            core,
            installer,
            info,
            phase: if error.is_some() { Phase::Error } else { Phase::Idle },
            status: String::new(),
            progress: 0.0,
            log: String::new(),
            error,
            can_fix: false,
            worker_rx: None,
        };

        let task = if let Some(id) = app.core.main_window_id() {
            app.set_window_title("Inti Installer".into(), id)
        } else {
            Task::none()
        };
        (app, task)
    }

    fn view(&self) -> Element<'_, Self::Message> {
        let space = cosmic::theme::spacing().space_m;

        let mut column = widget::column::with_capacity(4).spacing(space);

        column.push(widget::text::title3("Inti Installer"));

        if let Some(info) = &self.info {
            column.push(widget::text::body(info_text(info)));
        } else if self.phase == Phase::Idle {
            column.push(widget::text::body(
                "Arrastra o abre un paquete (.deb, .rpm, .flatpak, .snap) o un .appimage.",
            ));
        }

        if self.phase == Phase::Working {
            column.push(widget::text::body(&self.status));
            column.push(
                widget::progress_bar::horizontal(self.progress)
                    .width(Length::Fill),
            );
            if !self.log.is_empty() {
                column.push(
                    widget::scrollable(widget::text::body(&self.log))
                        .height(Length::Fixed(150.0)),
                );
            }
        } else if self.phase == Phase::Error {
            if let Some(err) = &self.error {
                column.push(widget::text::body(err));
            }
        } else if self.phase == Phase::Success {
            column.push(widget::text::body("Operación completada correctamente."));
        }

        // Botones según el estado.
        let mut buttons = widget::row::with_capacity(3).spacing(space);
        match self.phase {
            Phase::Idle => {
                if let Some(info) = &self.info {
                    if info.kind.is_executable() {
                        buttons.push(
                            widget::button::text("Ejecutar").on_press(Message::RunAppImage),
                        );
                        buttons.push(
                            widget::button::text("Integrar al menú").on_press(Message::Integrate),
                        );
                    } else {
                        buttons.push(widget::button::text("Instalar").on_press(Message::Install));
                    }
                }
            }
            Phase::Error => {
                if self.can_fix {
                    buttons.push(
                        widget::button::text("Instalar dependencias").on_press(Message::FixDeps),
                    );
                }
                buttons.push(widget::button::text("Aceptar").on_press(Message::Accept));
            }
            Phase::Success => {
                buttons.push(widget::button::text("Aceptar").on_press(Message::Accept));
            }
            Phase::Working => {}
        }
        column.push(buttons);

        widget::container(column)
            .width(Length::Fill)
            .height(Length::Fill)
            .padding(space)
            .align_x(Alignment::Center)
            .into()
    }

    fn subscription(&self) -> Subscription<Self::Message> {
        let mut subscriptions = Vec::new();
        if self.phase == Phase::Working {
            subscriptions.push(
                cosmic::iced::time::every(Duration::from_millis(100)).map(|_| Message::Poll),
            );
        }
        Subscription::batch(subscriptions)
    }

    fn update(&mut self, message: Self::Message) -> Task<cosmic::Action<Self::Message>> {
        match message {
            Message::Install => {
                self.start_worker(WorkerAction::Install);
                self.status = "Instalando…".into();
            }
            Message::FixDeps => {
                self.start_worker(WorkerAction::FixDeps);
                self.status = "Reparando dependencias…".into();
            }
            Message::Integrate => {
                self.start_worker(WorkerAction::Integrate);
                self.status = "Integrando al menú…".into();
            }
            Message::RunAppImage => {
                if let Some(info) = &self.info {
                    match self.installer.run_appimage(info) {
                        Ok(()) => {
                            self.phase = Phase::Success;
                            self.status = "AppImage lanzado.".into();
                        }
                        Err(e) => self.set_error(e.to_string(), false),
                    }
                }
            }
            Message::Poll => self.drain_worker(),
            Message::Accept => {
                self.phase = Phase::Idle;
                self.error = None;
                self.can_fix = false;
                self.log.clear();
                self.progress = 0.0;
                self.status.clear();
            }
        }
        Task::none()
    }
}

impl App {
    fn set_error(&mut self, message: String, can_fix: bool) {
        self.phase = Phase::Error;
        self.error = Some(message);
        self.can_fix = can_fix;
        self.worker_rx = None;
    }

    fn start_worker(&mut self, action: WorkerAction) {
        let installer = self.installer.clone();
        let info = match self.info.clone() {
            Some(i) => i,
            None => return,
        };
        let (tx, rx) = mpsc::channel();
        self.worker_rx = Some(rx);
        self.phase = Phase::Working;
        self.progress = 0.0;
        self.log.clear();

        std::thread::spawn(move || {
            let mut on_event = |e: ProgressEvent| {
                let _ = tx.send(WorkerMsg::Event(e));
            };
            let result = match action {
                WorkerAction::Install => {
                    match installer.plan(&info) {
                        Ok(plan) => installer.install(&plan, &mut on_event),
                        Err(e) => Err(e),
                    }
                }
                WorkerAction::FixDeps => installer.fix_dependencies(&info, &mut on_event),
                WorkerAction::Integrate => installer.integrate_appimage(&info, &mut on_event),
            };
            let _ = tx.send(WorkerMsg::Done(result));
        });
    }

    fn drain_worker(&mut self) {
        let mut result = None;
        if let Some(rx) = &self.worker_rx {
            for msg in rx.try_iter() {
                match msg {
                    WorkerMsg::Event(e) => self.apply_progress(e),
                    WorkerMsg::Done(r) => result = Some(r),
                }
            }
        }
        if let Some(r) = result {
            self.worker_rx = None;
            match r {
                Ok(()) => {
                    self.phase = Phase::Success;
                    self.progress = 100.0;
                }
                Err(Error::CommandFailed { message, .. }) => {
                    self.set_error(
                        format!("La instalación falló: {message}\n\nPuede que falten dependencias."),
                        true,
                    );
                }
                Err(e) => self.set_error(e.to_string(), false),
            }
        }
    }

    fn apply_progress(&mut self, event: ProgressEvent) {
        match event {
            ProgressEvent::Started(label) => {
                self.status = label.clone();
                self.log.push_str(&format!("— {label}\n"));
            }
            ProgressEvent::Message(line) => self.log.push_str(&format!("{line}\n")),
            ProgressEvent::Percent(p) => {
                self.progress = p as f32;
                self.status = format!("{p:.0}%");
            }
            ProgressEvent::Finished { success, message } => {
                if !success {
                    self.log.push_str(&format!("{message}\n"));
                }
            }
        }
    }
}

fn info_text(info: &PackageInfo) -> String {
    let mut s = format!("Nombre: {}\nTipo: {}\n", info.display_name, info.kind.label());
    if !info.version.is_empty() {
        s.push_str(&format!("Versión: {}\n", info.version));
    }
    s.push_str(&format!("Tamaño: {}\n", info.size_human()));
    if !info.summary.is_empty() {
        s.push_str(&format!("{}\n", info.summary));
    }
    s.push_str(&format!("Archivo: {}", info.file_name));
    s
}

fn main() -> cosmic::iced::Result {
    let flags = std::env::args().nth(1).map(PathBuf::from);
    let settings = cosmic::app::Settings::default();
    cosmic::app::run::<App>(settings, flags)
}
