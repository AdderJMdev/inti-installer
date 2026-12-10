//! Launcher de Inti Installer.
//!
//! Determina el escritorio actual (`XDG_CURRENT_DESKTOP` / `XDG_SESSION_DESKTOP`)
//! y lanza el frontend nativo correspondiente (cosmic, qt o gtk), con respaldo a
//! cualquier frontend disponible. Si no hay ningún frontend gráfico, sugiere la
//! CLI.

use std::process::Command;

fn main() {
    let args: Vec<std::ffi::OsString> = std::env::args_os().skip(1).collect();

    let desktop = desktop_env();
    let preferred = if desktop.contains("cosmic") {
        "inti-cosmic"
    } else if desktop.contains("kde") || desktop.contains("plasma") || desktop.contains("lxqt") {
        "inti-qt"
    } else {
        // GNOME, XFCE, Cinnamon, MATE, Budgie, Pantheon, y otros GTK.
        "inti-gtk"
    };

    // Orden de intento: el preferido primero, luego el resto.
    let mut order = vec![preferred.to_string()];
    for name in ["inti-gtk", "inti-qt", "inti-cosmic"] {
        if name != preferred {
            order.push(name.to_string());
        }
    }

    for name in &order {
        if let Some(bin) = inti_core::process::which(name) {
            let status = Command::new(bin).args(&args).status();
            let code = match status {
                Ok(s) => s.code().unwrap_or(1),
                Err(_) => 1,
            };
            std::process::exit(code);
        }
    }

    eprintln!("Inti Installer: no se encontró ningún frontend gráfico instalado");
    eprintln!("(inti-gtk, inti-qt o inti-cosmic).");
    eprintln!("Puedes usar la CLI: inti-cli <archivo>");
    std::process::exit(127);
}

fn desktop_env() -> String {
    std::env::var("XDG_CURRENT_DESKTOP")
        .or_else(|_| std::env::var("XDG_SESSION_DESKTOP"))
        .unwrap_or_default()
        .to_ascii_lowercase()
}
