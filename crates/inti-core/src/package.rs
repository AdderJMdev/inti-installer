//! Detección del tipo de paquete y extracción de metadatos.

use std::fs;
use std::path::{Path, PathBuf};

use crate::error::{Error, Result};
use crate::process;

/// Tipo de paquete/artefacto soportado.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum PackageKind {
    Deb,
    Rpm,
    Flatpak,
    FlatpakRef,
    Snap,
    AppImage,
}

impl PackageKind {
    pub fn label(self) -> &'static str {
        match self {
            PackageKind::Deb => ".deb",
            PackageKind::Rpm => ".rpm",
            PackageKind::Flatpak => ".flatpak",
            PackageKind::FlatpakRef => ".flatpakref",
            PackageKind::Snap => ".snap",
            PackageKind::AppImage => ".appimage",
        }
    }

    /// Los paquetes instalables (todo menos AppImage).
    pub fn is_installable(self) -> bool {
        !matches!(self, PackageKind::AppImage)
    }

    /// Los AppImage se ejecutan, no se instalan.
    pub fn is_executable(self) -> bool {
        matches!(self, PackageKind::AppImage)
    }
}

/// Información sobre un paquete detectado.
#[derive(Debug, Clone)]
pub struct PackageInfo {
    pub kind: PackageKind,
    pub path: PathBuf,
    pub file_name: String,
    pub display_name: String,
    pub version: String,
    pub size: Option<u64>,
    pub summary: String,
}

impl PackageInfo {
    pub fn size_human(&self) -> String {
        match self.size {
            Some(s) => human_size(s),
            None => "desconocido".into(),
        }
    }
}

/// Inspecciona un archivo: detecta tipo y extrae metadatos.
pub fn inspect(path: &Path) -> Result<PackageInfo> {
    if !path.exists() {
        return Err(Error::NotFound(path.display().to_string()));
    }
    let kind = detect_kind(path)
        .ok_or_else(|| Error::UnsupportedKind(path.display().to_string()))?;

    let file_name = path
        .file_name()
        .map(|s| s.to_string_lossy().into_owned())
        .unwrap_or_else(|| path.display().to_string());
    let size = fs::metadata(path).ok().map(|m| m.len());

    let (display_name, version, summary) = metadata(path, kind);

    Ok(PackageInfo {
        kind,
        path: path.to_path_buf(),
        file_name,
        display_name: if display_name.is_empty() {
            file_stem_display(path)
        } else {
            display_name
        },
        version,
        size,
        summary,
    })
}

/// Detecta el tipo por extensión y, si no es concluyente, por bytes mágicos.
pub fn detect_kind(path: &Path) -> Option<PackageKind> {
    if let Some(ext) = path.extension().and_then(|e| e.to_str()) {
        match ext.to_ascii_lowercase().as_str() {
            "deb" => return Some(PackageKind::Deb),
            "rpm" => return Some(PackageKind::Rpm),
            "flatpak" => return Some(PackageKind::Flatpak),
            "flatpakref" => return Some(PackageKind::FlatpakRef),
            "snap" => return Some(PackageKind::Snap),
            "appimage" | "appimg" => return Some(PackageKind::AppImage),
            _ => {}
        }
    }
    fs::read(path).ok().as_deref().and_then(detect_magic)
}

fn detect_magic(bytes: &[u8]) -> Option<PackageKind> {
    // ar archive (deb) comienza con "!<arch>\n"
    if bytes.len() >= 8 && &bytes[0..8] == b"!<arch>\n" {
        return Some(PackageKind::Deb);
    }
    // rpm magic: \xED\xAB\xEE\xDB
    if bytes.len() >= 4 && &bytes[0..4] == b"\xed\xab\xee\xdb" {
        return Some(PackageKind::Rpm);
    }
    // AppImage tipo 2: ELF + "AI\x02" en el offset 8
    if bytes.len() >= 11 && &bytes[0..4] == b"\x7fELF" && &bytes[8..11] == b"AI\x02" {
        return Some(PackageKind::AppImage);
    }
    // .flatpakref es un archivo de texto con sección [Flatpak Ref]
    let probe = &bytes[..bytes.len().min(4096)];
    if let Ok(text) = std::str::from_utf8(probe) {
        if text.contains("[Flatpak Ref]") {
            return Some(PackageKind::FlatpakRef);
        }
    }
    None
}

fn metadata(path: &Path, kind: PackageKind) -> (String, String, String) {
    let path_str = match path.to_str() {
        Some(s) => s,
        None => return (String::new(), String::new(), String::new()),
    };
    match kind {
        PackageKind::Deb => deb_metadata(path_str),
        PackageKind::Rpm => rpm_metadata(path_str),
        PackageKind::AppImage => crate::appimage::desktop_metadata(path_str)
            .unwrap_or_else(|| (String::new(), String::new(), String::new())),
        _ => (String::new(), String::new(), String::new()),
    }
}

fn deb_metadata(path: &str) -> (String, String, String) {
    if let Some(out) = process::capture("dpkg-deb", &["-f", path, "Package", "Version", "Description"])
    {
        let mut name = String::new();
        let mut version = String::new();
        let mut desc = String::new();
        for line in out.lines() {
            if let Some(rest) = line.strip_prefix("Package: ") {
                name = rest.trim().to_string();
            } else if let Some(rest) = line.strip_prefix("Version: ") {
                version = rest.trim().to_string();
            } else if let Some(rest) = line.strip_prefix("Description: ") {
                desc = rest.trim().to_string();
            }
        }
        return (name, version, desc);
    }
    (String::new(), String::new(), String::new())
}

fn rpm_metadata(path: &str) -> (String, String, String) {
    // %{EVR} da el identificador canónico epoch:version-release, comparable con
    // la versión instalada que devuelve `rpm -q`.
    if let Some(out) = process::capture("rpm", &["-qp", "--qf", "%{NAME}\n%{EVR}\n%{SUMMARY}\n", path]) {
        let mut lines = out.lines();
        let name = lines.next().unwrap_or("").trim().to_string();
        let version = lines.next().unwrap_or("").trim().to_string();
        let summary = lines.next().unwrap_or("").trim().to_string();
        return (name, version, summary);
    }
    (String::new(), String::new(), String::new())
}

pub(crate) fn file_stem_display(path: &Path) -> String {
    path.file_stem()
        .map(|s| s.to_string_lossy().into_owned())
        .unwrap_or_else(|| path.display().to_string())
        .replace('_', " ")
        .trim()
        .to_string()
}

fn human_size(bytes: u64) -> String {
    const UNITS: [&str; 5] = ["B", "KiB", "MiB", "GiB", "TiB"];
    let mut value = bytes as f64;
    let mut unit = 0;
    while value >= 1024.0 && unit < UNITS.len() - 1 {
        value /= 1024.0;
        unit += 1;
    }
    if unit == 0 {
        format!("{bytes} B")
    } else {
        format!("{value:.1} {}", UNITS[unit])
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn deb_magic() {
        let bytes = b"!<arch>\ndeian-binary  0 0 0 100644 4\n";
        assert_eq!(detect_magic(bytes), Some(PackageKind::Deb));
    }

    #[test]
    fn rpm_magic() {
        let bytes = b"\xed\xab\xee\xdbresto del rpm";
        assert_eq!(detect_magic(bytes), Some(PackageKind::Rpm));
    }

    #[test]
    fn appimage_magic() {
        let mut bytes = vec![0u8; 32];
        bytes[0..4].copy_from_slice(b"\x7fELF");
        bytes[8..11].copy_from_slice(b"AI\x02");
        assert_eq!(detect_magic(&bytes), Some(PackageKind::AppImage));
    }

    #[test]
    fn flatpakref_magic() {
        let bytes = b"[Flatpak Ref]\nName=org.example.App\n";
        assert_eq!(detect_magic(bytes), Some(PackageKind::FlatpakRef));
    }

    #[test]
    fn unknown_magic() {
        assert_eq!(detect_magic(b"esto no es nada"), None);
    }

    #[test]
    fn kind_by_extension() {
        assert_eq!(
            detect_kind(Path::new("paquete.DEB")),
            Some(PackageKind::Deb)
        );
        assert_eq!(
            detect_kind(Path::new("app.AppImage")),
            Some(PackageKind::AppImage)
        );
        assert_eq!(detect_kind(Path::new("x.txt")), None);
    }

    #[test]
    fn human_sizes() {
        assert_eq!(human_size(500), "500 B");
        assert_eq!(human_size(2048), "2.0 KiB");
    }
}
