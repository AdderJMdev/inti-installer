//! Detección de la distribución a partir de `/etc/os-release`.

use std::fs;
use std::path::Path;

/// Familia de distribuciones, que determina el gestor de paquetes nativo.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum DistroFamily {
    Debian,
    Fedora,
    Suse,
    Arch,
    Other,
}

impl DistroFamily {
    pub fn label(self) -> &'static str {
        match self {
            DistroFamily::Debian => "Debian/Ubuntu (apt)",
            DistroFamily::Fedora => "Fedora/RHEL (dnf)",
            DistroFamily::Suse => "openSUSE (zypper)",
            DistroFamily::Arch => "Arch (pacman)",
            DistroFamily::Other => "otra",
        }
    }
}

#[derive(Debug, Clone)]
pub struct Distro {
    pub id: String,
    pub name: String,
    pub family: DistroFamily,
}

impl Distro {
    /// Detecta la distribución actual.
    pub fn detect() -> Self {
        detect_os_release()
    }

    /// Indica si esta distribución puede instalar el tipo dado.
    pub fn supports(&self, kind: crate::package::PackageKind) -> bool {
        use crate::package::PackageKind::*;
        match kind {
            Deb => self.family == DistroFamily::Debian,
            Rpm => matches!(self.family, DistroFamily::Fedora | DistroFamily::Suse),
            Flatpak | FlatpakRef | Snap | AppImage => true,
        }
    }
}

pub fn detect_os_release() -> Distro {
    let path = Path::new("/etc/os-release");
    let mut id = String::new();
    let mut id_like = String::new();
    let mut name = String::new();

    if let Ok(content) = fs::read_to_string(path) {
        for line in content.lines() {
            let line = line.trim();
            if let Some(rest) = line.strip_prefix("ID=") {
                id = unquote(rest);
            } else if let Some(rest) = line.strip_prefix("ID_LIKE=") {
                id_like = unquote(rest);
            } else if let Some(rest) = line.strip_prefix("PRETTY_NAME=") {
                name = unquote(rest);
            }
        }
    }

    if name.is_empty() {
        name = id.clone();
    }

    let mut tokens = id.to_ascii_lowercase();
    tokens.push(' ');
    tokens.push_str(&id_like.to_ascii_lowercase());

    let family = if tokens.contains("suse")
        || tokens.contains("opensuse")
        || tokens.contains("sled")
    {
        DistroFamily::Suse
    } else if tokens.contains("debian")
        || tokens.contains("ubuntu")
        || tokens.contains("linuxmint")
        || tokens.contains("elementary")
        || tokens.contains("kali")
        || tokens.contains("raspbian")
        || tokens.contains("neon")
        || tokens.contains("zorin")
        || tokens.contains("pop!")
        || tokens.contains("pop")
    {
        DistroFamily::Debian
    } else if tokens.contains("fedora")
        || tokens.contains("rhel")
        || tokens.contains("redhat")
        || tokens.contains("centos")
        || tokens.contains("rocky")
        || tokens.contains("alma")
        || tokens.contains("scientific")
        || tokens.contains("ol")
    {
        DistroFamily::Fedora
    } else if tokens.contains("arch")
        || tokens.contains("manjaro")
        || tokens.contains("endeavour")
        || tokens.contains("artix")
    {
        DistroFamily::Arch
    } else {
        DistroFamily::Other
    };

    Distro { id, name, family }
}

fn unquote(s: &str) -> String {
    s.trim().trim_matches('"').trim_matches('\'').to_string()
}
