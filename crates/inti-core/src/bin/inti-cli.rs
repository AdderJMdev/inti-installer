//! CLI de Inti Installer: instala/ejecuta un paquete desde la terminal.
//!
//! Útil también para probar el núcleo sin entorno gráfico.

use std::io::{self, BufRead, Write};
use std::path::PathBuf;

use inti_core::{Error, Installer, ProgressEvent};

fn main() {
    let mut assume_yes = false;
    let mut path: Option<PathBuf> = None;

    for arg in std::env::args().skip(1) {
        match arg.as_str() {
            "-y" | "--yes" | "--assume-yes" => assume_yes = true,
            "-h" | "--help" => {
                print_help();
                return;
            }
            _ if !arg.starts_with('-') => path = Some(PathBuf::from(arg)),
            _ => {
                eprintln!("argumento desconocido: {arg}");
                print_help();
                std::process::exit(2);
            }
        }
    }

    let path = match path {
        Some(p) => p,
        None => {
            print_help();
            std::process::exit(2);
        }
    };

    if let Err(e) = run(path, assume_yes) {
        eprintln!("error: {e}");
        std::process::exit(1);
    }
}

fn run(path: PathBuf, assume_yes: bool) -> inti_core::Result<()> {
    let installer = Installer::detect();
    let info = installer.inspect(&path)?;

    println!("== Inti Installer ==");
    println!("  Archivo   : {}", info.file_name);
    println!("  Tipo      : {}", info.kind.label());
    println!("  Nombre    : {}", info.display_name);
    if !info.version.is_empty() {
        println!("  Versión   : {}", info.version);
    }
    if !info.kind.is_executable() {
        if let Some(installed) = installer.installed_version(&info) {
            println!("  Instalada : {installed}");
        }
        println!("  Acción    : {}", installer.detect_action(&info).label());
    }
    println!("  Tamaño    : {}", info.size_human());
    if !info.summary.is_empty() {
        println!("  Resumen   : {}", info.summary);
    }
    println!("  Distro    : {} ({})", installer.distro().name, installer.distro().family.label());
    println!();

    if info.kind.is_executable() {
        println!("Acciones para AppImage:");
        println!("  1) Ejecutar");
        println!("  2) Integrar al menú de aplicaciones");
        print!("Elige [1/2]: ");
        let _ = io::stdout().flush();
        let choice = read_line()?;
        match choice.trim() {
            "2" => {
                confirm("¿Integrar al menú?", assume_yes)?;
                let mut events = |event| handle_progress(event);
                installer.integrate_appimage(&info, &mut events)?;
                println!("Integrado al menú correctamente.");
            }
            _ => {
                confirm("¿Ejecutar el AppImage?", assume_yes)?;
                installer.run_appimage(&info)?;
                println!("AppImage lanzado.");
            }
        }
        return Ok(());
    }

    let plan = installer.plan(&info)?;
    println!("Se ejecutará: {}", plan.summary);
    confirm("¿Continuar?", assume_yes)?;

    let mut events = |event| handle_progress(event);
    match installer.install(&plan, &mut events) {
        Ok(()) => {
            println!("✅ Instalación completada.");
        }
        Err(Error::CommandFailed { .. }) => {
            eprintln!("⚠️  La instalación falló; puede que falten dependencias.");
            confirm("¿Intentar reparar/instalar las dependencias faltantes?", assume_yes)?;
            let mut events = |event| handle_progress(event);
            installer.fix_dependencies(&info, &mut events)?;
            println!("✅ Reparación completada.");
        }
        Err(e) => return Err(e),
    }
    Ok(())
}

fn confirm(prompt: &str, assume_yes: bool) -> inti_core::Result<()> {
    if assume_yes {
        return Ok(());
    }
    print!("{prompt} [s/N]: ");
    let _ = io::stdout().flush();
    let line = read_line()?;
    if matches!(line.trim().to_ascii_lowercase().as_str(), "s" | "si" | "sí" | "y" | "yes") {
        Ok(())
    } else {
        Err(Error::Other("cancelado por el usuario".into()))
    }
}

fn read_line() -> inti_core::Result<String> {
    let mut line = String::new();
    io::stdin().lock().read_line(&mut line)?;
    Ok(line)
}

fn handle_progress(event: ProgressEvent) {
    match event {
        ProgressEvent::Started(label) => println!("\n▸ {label}"),
        ProgressEvent::Percent(p) => {
            let filled = (p / 2.0) as usize;
            let bar = format!("{:\u{2588}<filled$}", "", filled = filled);
            let bar = if bar.is_empty() { String::new() } else { bar };
            print!("\r  [{bar:<50}] {p:>5.1}%");
            let _ = io::stdout().flush();
        }
        ProgressEvent::Message(m) => println!("    {m}"),
        ProgressEvent::Finished { success, message } => {
            println!("\n{}: {message}", if success { "✅" } else { "❌" });
        }
    }
}

fn print_help() {
    println!("Inti Installer — asistente de instalación de paquetes");
    println!();
    println!("Uso: inti-cli [opciones] <archivo>");
    println!();
    println!("Opciones:");
    println!("  -y, --yes      Asumir sí a todas las confirmaciones");
    println!("  -h, --help     Mostrar esta ayuda");
    println!();
    println!("Formatos: .deb, .rpm, .flatpak, .flatpakref, .snap, .appimage");
}
