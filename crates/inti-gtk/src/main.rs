//! Frontend GTK4 + libadwaita de Inti Installer.
//!
//! Hereda el tema, modo oscuro, headerbar (CSD) y estilos de los escritorios
//! basados en GTK (GNOME, XFCE, Cinnamon, MATE, Budgie, Pantheon…).

use std::path::PathBuf;
use std::rc::Rc;

use adw::prelude::*;
use gtk::glib;
use gtk::prelude::*;

use inti_core::{Error, Installer, PackageInfo, ProgressEvent};

const APP_ID: &str = "io.inti.Installer";

/// Eventos que cruzan del hilo de trabajo al hilo principal de GTK.
enum UiEvent {
    Progress(ProgressEvent),
    Done(Result<(), Error>),
}

/// Widgets de la ventana principal, compartidos entre los callbacks.
struct Ui {
    window: adw::ApplicationWindow,
    info_label: gtk::Label,
    progress_bar: gtk::ProgressBar,
    status_label: gtk::Label,
    log_view: gtk::TextView,
    log_scroll: gtk::ScrolledWindow,
}

fn main() -> glib::ExitCode {
    let app = adw::Application::builder()
        .application_id(APP_ID)
        .flags(gtk::gio::ApplicationFlags::HANDLES_OPEN)
        .build();

    let ui = Rc::new(build_ui(&app));

    app.connect_activate({
        let ui = Rc::clone(&ui);
        move |_| ui.window.present()
    });

    app.connect_open({
        let ui = Rc::clone(&ui);
        move |_app, files, _hint| {
            if let Some(file) = files.first() {
                if let Some(path) = file.path() {
                    handle_file(Rc::clone(&ui), path);
                }
            }
        }
    });

    app.run()
}

fn build_ui(app: &adw::Application) -> Ui {
    let info_label = gtk::Label::builder()
        .wrap(true)
        .selectable(true)
        .xalign(0.0)
        .build();
    info_label.set_text(
        "Arrastra un paquete (.deb, .rpm, .flatpak, .snap) o un .appimage,\n\
         o ábrelo desde el explorador de archivos.",
    );

    let progress_bar = gtk::ProgressBar::builder()
        .show_text(true)
        .visible(false)
        .build();

    let status_label = gtk::Label::builder()
        .wrap(true)
        .xalign(0.0)
        .visible(false)
        .build();

    let log_view = gtk::TextView::builder()
        .editable(false)
        .cursor_visible(false)
        .monospace(true)
        .vexpand(true)
        .build();

    let log_scroll = gtk::ScrolledWindow::builder()
        .child(&log_view)
        .visible(false)
        .vexpand(true)
        .min_content_height(180)
        .build();

    let box_ = gtk::Box::new(gtk::Orientation::Vertical, 12);
    box_.set_margin_top(18);
    box_.set_margin_bottom(18);
    box_.set_margin_start(18);
    box_.set_margin_end(18);
    box_.append(&info_label);
    box_.append(&progress_bar);
    box_.append(&status_label);
    box_.append(&log_scroll);

    let window = adw::ApplicationWindow::builder()
        .application(app)
        .title("Inti Installer")
        .default_width(620)
        .default_height(440)
        .content(&box_)
        .build();

    Ui {
        window,
        info_label,
        progress_bar,
        status_label,
        log_view,
        log_scroll,
    }
}

/// Procesa un archivo: inspecciona y muestra la acción correspondiente.
fn handle_file(ui: Rc<Ui>, path: PathBuf) {
    let installer = Installer::detect();
    let info = match installer.inspect(&path) {
        Ok(info) => info,
        Err(e) => {
            show_error(&ui.window, "No se pudo abrir el archivo", &e.to_string());
            return;
        }
    };

    ui.info_label.set_markup(&info_text(&info));

    if info.kind.is_executable() {
        show_appimage_actions(ui, installer, info);
    } else {
        show_confirm_install(ui, installer, info);
    }
}

fn info_text(info: &PackageInfo) -> String {
    let mut s = String::new();
    s.push_str(&format!("<b>{}</b>\n", glib::markup_escape_text(&info.display_name)));
    s.push_str(&format!("Tipo: {}\n", info.kind.label()));
    if !info.version.is_empty() {
        s.push_str(&format!("Versión: {}\n", glib::markup_escape_text(&info.version)));
    }
    s.push_str(&format!("Tamaño: {}\n", info.size_human()));
    if !info.summary.is_empty() {
        s.push_str(&format!("{}\n", glib::markup_escape_text(&info.summary)));
    }
    s.push_str(&format!("Archivo: {}\n", glib::markup_escape_text(&info.file_name)));
    s
}

fn show_confirm_install(ui: Rc<Ui>, installer: Installer, info: PackageInfo) {
    let dialog = adw::MessageDialog::builder()
        .transient_for(&ui.window)
        .heading("¿Instalar este paquete?")
        .body(&format!(
            "Se instalará {} en el sistema.\n\nSe te pedirá autenticación de administrador.",
            info.display_name
        ))
        .build();
    dialog.add_response("cancel", "Cancelar");
    dialog.add_response("install", "Instalar");
    dialog.set_response_appearance("install", adw::ResponseAppearance::Suggested);
    dialog.set_default_response("install");
    dialog.set_close_response("cancel");

    dialog.connect_response(None, move |dialog, response| {
        dialog.destroy();
        if response != "install" {
            return;
        }
        match installer.plan(&info) {
            Ok(plan) => start_install(ui, installer, info, plan),
            Err(e) => show_error(&ui.window, "No se puede instalar", &e.to_string()),
        }
    });
    dialog.present();
}

fn show_appimage_actions(ui: Rc<Ui>, installer: Installer, info: PackageInfo) {
    let dialog = adw::MessageDialog::builder()
        .transient_for(&ui.window)
        .heading("Este archivo es un AppImage")
        .body("Un AppImage no se instala: se ejecuta directamente. También puedes integrarlo al menú de aplicaciones.")
        .build();
    dialog.add_response("cancel", "Cancelar");
    dialog.add_response("integrate", "Integrar al menú");
    dialog.add_response("run", "Ejecutar");
    dialog.set_response_appearance("run", adw::ResponseAppearance::Suggested);
    dialog.set_default_response("run");
    dialog.set_close_response("cancel");

    dialog.connect_response(None, move |dialog, response| {
        dialog.destroy();
        match response {
            "run" => match installer.run_appimage(&info) {
                Ok(()) => show_success(&ui.window, "AppImage lanzado"),
                Err(e) => show_error(&ui.window, "No se pudo ejecutar", &e.to_string()),
            },
            "integrate" => start_integrate(ui, installer, info),
            _ => {}
        }
    });
    dialog.present();
}

/// Ejecuta la instalación en un hilo de fondo y muestra el progreso.
fn start_install(ui: Rc<Ui>, installer: Installer, info: PackageInfo, plan: inti_core::Plan) {
    reset_progress(&ui, "Instalando…");
    let (sender, receiver) = glib::MainContext::channel::<UiEvent>(glib::Priority::DEFAULT);

    {
        let tx = sender.clone();
        let installer = installer.clone();
        let plan = plan.clone();
        std::thread::spawn(move || {
            let mut on_event = |e: ProgressEvent| {
                let _ = tx.send(UiEvent::Progress(e));
            };
            let result = installer.install(&plan, &mut on_event);
            let _ = tx.send(UiEvent::Done(result));
        });
    }

    receiver.attach(None, move |event| match event {
        UiEvent::Progress(e) => {
            apply_progress(&ui, e);
            glib::ControlFlow::Continue
        }
        UiEvent::Done(result) => {
            on_install_done(ui, installer, info, result);
            glib::ControlFlow::Break
        }
    });
}

fn start_integrate(ui: Rc<Ui>, installer: Installer, info: PackageInfo) {
    reset_progress(&ui, "Integrando al menú…");
    let (sender, receiver) = glib::MainContext::channel::<UiEvent>(glib::Priority::DEFAULT);

    {
        let tx = sender.clone();
        let installer = installer.clone();
        let info = info.clone();
        std::thread::spawn(move || {
            let mut on_event = |e: ProgressEvent| {
                let _ = tx.send(UiEvent::Progress(e));
            };
            let result = installer.integrate_appimage(&info, &mut on_event);
            let _ = tx.send(UiEvent::Done(result));
        });
    }

    receiver.attach(None, move |event| match event {
        UiEvent::Progress(e) => {
            apply_progress(&ui, e);
            glib::ControlFlow::Continue
        }
        UiEvent::Done(result) => {
            match result {
                Ok(()) => show_success(&ui.window, "AppImage integrado al menú"),
                Err(e) => show_error(&ui.window, "No se pudo integrar", &e.to_string()),
            }
            glib::ControlFlow::Break
        }
    });
}

fn on_install_done(ui: Rc<Ui>, installer: Installer, info: PackageInfo, result: Result<(), Error>) {
    match result {
        Ok(()) => {
            ui.progress_bar.set_fraction(1.0);
            ui.status_label.set_text("Instalación completada.");
            show_success(&ui.window, "Instalación completada");
        }
        Err(Error::CommandFailed { code, message, .. }) => {
            ui.status_label.set_text(&format!("Falló (código {code})"));
            show_fix_deps(ui, installer, info, message);
        }
        Err(e) => {
            ui.status_label.set_text("Falló");
            show_error(&ui.window, "Error durante la instalación", &e.to_string());
        }
    }
}

fn show_fix_deps(ui: Rc<Ui>, installer: Installer, info: PackageInfo, message: String) {
    let dialog = adw::MessageDialog::builder()
        .transient_for(&ui.window)
        .heading("Puede que falten dependencias")
        .body(&format!(
            "La instalación terminó con un error:\n{}\n\n¿Quieres intentar reparar e instalar las dependencias faltantes?",
            message
        ))
        .build();
    dialog.add_response("no", "No");
    dialog.add_response("fix", "Instalar dependencias");
    dialog.set_response_appearance("fix", adw::ResponseAppearance::Suggested);
    dialog.set_default_response("fix");
    dialog.set_close_response("no");

    dialog.connect_response(None, move |dialog, response| {
        dialog.destroy();
        if response != "fix" {
            return;
        }
        reset_progress(&ui, "Reparando dependencias…");
        let (sender, receiver) = glib::MainContext::channel::<UiEvent>(glib::Priority::DEFAULT);
        {
            let tx = sender.clone();
            let installer = installer.clone();
            let info = info.clone();
            std::thread::spawn(move || {
                let mut on_event = |e: ProgressEvent| {
                    let _ = tx.send(UiEvent::Progress(e));
                };
                let result = installer.fix_dependencies(&info, &mut on_event);
                let _ = tx.send(UiEvent::Done(result));
            });
        }
        receiver.attach(None, move |event| match event {
            UiEvent::Progress(e) => {
                apply_progress(&ui, e);
                glib::ControlFlow::Continue
            }
            UiEvent::Done(result) => {
                match result {
                    Ok(()) => show_success(&ui.window, "Dependencias instaladas"),
                    Err(e) => show_error(&ui.window, "No se pudieron reparar las dependencias", &e.to_string()),
                }
                glib::ControlFlow::Break
            }
        });
    });
    dialog.present();
}

fn reset_progress(ui: &Ui, status: &str) {
    ui.progress_bar.set_visible(true);
    ui.progress_bar.set_fraction(0.0);
    ui.status_label.set_visible(true);
    ui.status_label.set_text(status);
    ui.log_scroll.set_visible(true);
    ui.log_view.buffer().set_text("");
}

fn apply_progress(ui: &Ui, event: ProgressEvent) {
    match event {
        ProgressEvent::Started(label) => {
            ui.status_label.set_text(&label);
            append_log(ui, &format!("— {label}"));
        }
        ProgressEvent::Message(line) => append_log(ui, &line),
        ProgressEvent::Percent(p) => {
            ui.progress_bar.set_fraction(p / 100.0);
            ui.status_label.set_text(&format!("{p:.0}%"));
        }
        ProgressEvent::Finished { success, message } => {
            if !success {
                append_log(ui, &message);
            }
        }
    }
}

fn append_log(ui: &Ui, line: &str) {
    let buffer = ui.log_view.buffer();
    let mut end = buffer.end_iter();
    buffer.insert(&mut end, &format!("{line}\n"));
    let mark = buffer.create_mark(None, &buffer.end_iter(), false);
    ui.log_view.scroll_to_mark(&mark, 0.0, false, 0.0, 0.0);
}

fn show_error(window: &adw::ApplicationWindow, heading: &str, body: &str) {
    let dialog = adw::MessageDialog::builder()
        .transient_for(window)
        .heading(heading)
        .body(body)
        .build();
    dialog.add_response("ok", "Aceptar");
    dialog.set_close_response("ok");
    dialog.connect_response(None, |dialog, _| dialog.destroy());
    dialog.present();
}

fn show_success(window: &adw::ApplicationWindow, message: &str) {
    let dialog = adw::MessageDialog::builder()
        .transient_for(window)
        .heading(message)
        .build();
    dialog.add_response("ok", "Aceptar");
    dialog.set_close_response("ok");
    dialog.connect_response(None, |dialog, _| dialog.destroy());
    dialog.present();
}
