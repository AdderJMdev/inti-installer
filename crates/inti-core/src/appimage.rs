//! Ejecución e integración al menú de aplicaciones de los AppImage.

use std::fs;
use std::path::{Path, PathBuf};
use std::process::Command;

use crate::error::{Error, Result};
use crate::package::PackageInfo;
use crate::progress::ProgressEvent;

/// Marca un archivo como ejecutable (equivalente a `chmod +x`).
fn ensure_executable(path: &Path) -> Result<()> {
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        let mut perms = fs::metadata(path)?.permissions();
        let mode = perms.mode();
        if mode & 0o111 == 0 {
            perms.set_mode(mode | 0o111);
            fs::set_permissions(path, perms)?;
        }
    }
    Ok(())
}

/// Ejecuta un AppImage. Lo marca ejecutable y lo lanza en segundo plano.
pub fn run_appimage(info: &PackageInfo) -> Result<()> {
    let path = &info.path;
    if !path.exists() {
        return Err(Error::NotFound(path.display().to_string()));
    }
    ensure_executable(path)?;

    // Primer intento directo (requiere FUSE). Si falla, reintenta extrayendo y
    // ejecutando (APPIMAGE_EXTRACT_AND_RUN=1), que funciona sin FUSE.
    let mut cmd = Command::new(path);
    let attempt = cmd.spawn();
    match attempt {
        Ok(_) => Ok(()),
        Err(e) => {
            let mut cmd = Command::new(path);
            cmd.env("APPIMAGE_EXTRACT_AND_RUN", "1");
            cmd.spawn().map(|_| ()).map_err(|e2| {
                Error::Other(format!(
                    "no se pudo ejecutar el AppImage: {e} (fallback: {e2})"
                ))
            })
        }
    }
}

/// Extrae el `.desktop` y los iconos de un AppImage a un directorio temporal y
/// devuelve el contenido del desktop entry, si existe.
fn extract_squashfs(appimage: &Path, dest: &Path) -> Result<PathBuf> {
    fs::create_dir_all(dest)?;
    let status = Command::new(appimage)
        .arg("--appimage-extract")
        .current_dir(dest)
        .stdout(std::process::Stdio::null())
        .stderr(std::process::Stdio::null())
        .status()
        .map_err(|e| Error::Other(format!("no se pudo extraer el AppImage: {e}")))?;
    if !status.success() {
        return Err(Error::Other("la extracción del AppImage falló".into()));
    }
    let root = dest.join("squashfs-root");
    Ok(root)
}

/// Parsea un archivo `.desktop` (INI sencillo) devolviendo las claves.
fn parse_desktop(content: &str) -> std::collections::HashMap<String, String> {
    let mut map = std::collections::HashMap::new();
    let mut in_desktop_entry = false;
    for line in content.lines() {
        let line = line.trim();
        if line.starts_with('[') {
            in_desktop_entry = line.eq_ignore_ascii_case("[Desktop Entry]");
            continue;
        }
        if !in_desktop_entry || line.is_empty() || line.starts_with('#') {
            continue;
        }
        if let Some((key, value)) = line.split_once('=') {
            map.insert(key.trim().to_string(), value.trim().to_string());
        }
    }
    map
}

/// Extrae y lee el desktop entry del AppImage, devolviendo
/// `(name, version, summary)`.
pub fn desktop_metadata(appimage: &str) -> Option<(String, String, String)> {
    let path = Path::new(appimage);
    let tmp = std::env::temp_dir().join(format!(
        "inti-appimage-meta-{}-{}",
        std::process::id(),
        path.file_name()?.to_string_lossy()
    ));
    let root = extract_squashfs(path, &tmp).ok()?;
    let desktop = find_first_desktop(&root)?;
    let content = fs::read_to_string(desktop).ok()?;
    let map = parse_desktop(&content);
    let name = map.get("Name").cloned().unwrap_or_default();
    let version = map
        .get("X-AppImage-Version")
        .or_else(|| map.get("Version"))
        .cloned()
        .unwrap_or_default();
    let summary = map.get("Comment").cloned().unwrap_or_default();
    let _ = fs::remove_dir_all(&tmp);
    Some((name, version, summary))
}

fn find_first_desktop(root: &Path) -> Option<PathBuf> {
    walk_dir(root)?.into_iter().find(|p| {
        p.extension().and_then(|e| e.to_str()).map(|e| e == "desktop").unwrap_or(false)
    })
}

fn walk_dir(dir: &Path) -> Option<Vec<PathBuf>> {
    let mut out = Vec::new();
    let mut stack = vec![dir.to_path_buf()];
    while let Some(d) = stack.pop() {
        let entries = fs::read_dir(&d).ok()?;
        for entry in entries.flatten() {
            let p = entry.path();
            if p.is_dir() {
                stack.push(p);
            } else {
                out.push(p);
            }
        }
    }
    Some(out)
}

/// Integra un AppImage al menú de aplicaciones del usuario (sin root):
/// extrae desktop entry e iconos y los copia a los directorios XDG del usuario.
pub fn integrate_appimage(
    info: &PackageInfo,
    on_event: &mut dyn FnMut(ProgressEvent),
) -> Result<()> {
    let path = &info.path;
    ensure_executable(path)?;

    on_event(ProgressEvent::Started("Extrayendo metadatos del AppImage".into()));
    let tmp = std::env::temp_dir().join(format!(
        "inti-appimage-int-{}-{}",
        std::process::id(),
        info.file_name
    ));
    let root = extract_squashfs(path, &tmp)?;

    let desktop_src = find_first_desktop(&root)
        .ok_or_else(|| Error::Other("el AppImage no contiene un desktop entry".into()))?;
    let content = fs::read_to_string(&desktop_src)?;
    let map = parse_desktop(&content);

    let name = map
        .get("Name")
        .cloned()
        .unwrap_or_else(|| info.display_name.clone());
    let comment = map.get("Comment").cloned().unwrap_or_default();
    let exec = path
        .canonicalize()
        .unwrap_or_else(|_| path.clone())
        .display()
        .to_string();
    let categories = map.get("Categories").cloned().unwrap_or_default();

    // Copia el icono (primero que coincida con Icon= o cualquier png/svg).
    let icon_src = map
        .get("Icon")
        .and_then(|icon| find_icon(&root, icon))
        .or_else(|| find_any_icon(&root));
    let mut icon_path = String::new();
    if let Some(src) = icon_src {
        on_event(ProgressEvent::Message(format!("Icono encontrado: {}", src.display())));
        let dest = install_icon(&src, &name)?;
        icon_path = dest.display().to_string();
    }

    on_event(ProgressEvent::Message("Escribiendo el acceso al menú".into()));
    let apps_dir = user_data_home().join("applications");
    fs::create_dir_all(&apps_dir)?;
    let slug = slugify(&name);
    let desktop_path = apps_dir.join(format!("inti-appimage-{slug}.desktop"));
    let icon_line = if icon_path.is_empty() {
        String::new()
    } else {
        format!("Icon={icon_path}\n")
    };
    let desktop_content = format!(
        "[Desktop Entry]\n\
         Type=Application\n\
         Name={name}\n\
         Comment={comment}\n\
         Exec=\"{exec}\" %U\n\
         {icon_line}\
         Terminal=false\n\
         Categories={categories}\n\
         X-Inti-Installer=true\n"
    );
    fs::write(&desktop_path, desktop_content)?;

    // Actualiza la base de datos de desktop entries.
    on_event(ProgressEvent::Message("Actualizando la base de datos de aplicaciones".into()));
    let _ = Command::new("update-desktop-database")
        .arg(&apps_dir)
        .status();

    let _ = fs::remove_dir_all(&tmp);
    Ok(())
}

fn find_icon(root: &Path, icon_name: &str) -> Option<PathBuf> {
    let files = walk_dir(root)?;
    let base = Path::new(icon_name)
        .file_stem()
        .map(|s| s.to_string_lossy().into_owned())
        .unwrap_or_else(|| icon_name.to_string());
    // Prefiere png, luego svg, con ese nombre.
    for ext in ["png", "svg"] {
        for f in &files {
            if f.file_stem().map(|s| s == base.as_str()).unwrap_or(false)
                && f.extension().and_then(|e| e.to_str()) == Some(ext)
            {
                return Some(f.clone());
            }
        }
    }
    None
}

fn find_any_icon(root: &Path) -> Option<PathBuf> {
    let files = walk_dir(root)?;
    let mut best: Option<PathBuf> = None;
    for f in files {
        let ext = f
            .extension()
            .and_then(|e| e.to_str())
            .map(|s| s.to_string());
        if let Some(ext) = ext.as_deref() {
            if (ext == "png" || ext == "svg") && best.is_none() {
                best = Some(f);
                if ext == "png" {
                    break;
                }
            }
        }
    }
    best
}

fn install_icon(src: &Path, name: &str) -> Result<PathBuf> {
    let icons_root = user_data_home().join("icons");
    let ext = src
        .extension()
        .and_then(|e| e.to_str())
        .unwrap_or("png");
    let slug = slugify(name);
    let subdir = if ext == "svg" { "scalable/apps" } else { "256x256/apps" };
    let dest_dir = icons_root.join("hicolor").join(subdir);
    fs::create_dir_all(&dest_dir)?;
    let dest = dest_dir.join(format!("{slug}.{ext}"));
    fs::copy(src, &dest)?;
    Ok(dest)
}

fn user_data_home() -> PathBuf {
    if let Some(x) = std::env::var_os("XDG_DATA_HOME") {
        return PathBuf::from(x);
    }
    home_dir().join(".local").join("share")
}

fn home_dir() -> PathBuf {
    std::env::var_os("HOME")
        .map(PathBuf::from)
        .unwrap_or_else(|| PathBuf::from("."))
}

fn slugify(s: &str) -> String {
    let mut out = String::new();
    for c in s.chars() {
        if c.is_ascii_alphanumeric() || c == '-' || c == '_' {
            out.push(c.to_ascii_lowercase());
        } else if c.is_whitespace() {
            out.push('-');
        }
    }
    if out.is_empty() {
        "app".to_string()
    } else {
        out
    }
}
