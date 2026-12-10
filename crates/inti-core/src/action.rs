//! Detección de la acción a realizar (instalar / reinstalar / actualizar)
//! comparando la versión del archivo con la que ya está instalada en el sistema.

use std::cmp::Ordering;
use std::path::Path;

use crate::distro::{Distro, DistroFamily};
use crate::package::{PackageInfo, PackageKind};
use crate::process;

/// Acción a realizar sobre un paquete según lo que ya está instalado.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum InstallAction {
    /// No está instalado: instalación normal.
    Install,
    /// Instalado con la misma versión: reinstalar.
    Reinstall,
    /// Instalado con otra versión (más antigua o más nueva): actualizar.
    Update,
}

impl InstallAction {
    pub fn label(self) -> &'static str {
        match self {
            InstallAction::Install => "Instalar",
            InstallAction::Reinstall => "Reinstalar",
            InstallAction::Update => "Actualizar",
        }
    }
}

/// Decide la acción para un paquete según la versión ya instalada.
///
/// El caso "downgrade" (archivo más viejo que lo instalado) se resume como
/// [`InstallAction::Update`]: en ambos casos se instala encima.
pub fn detect_action(info: &PackageInfo, distro: &Distro) -> InstallAction {
    let Some(installed) = installed_version(info, distro) else {
        return InstallAction::Install;
    };
    if info.version.is_empty() {
        // No conocemos la versión del archivo: si ya está instalado, ofrecer
        // reinstalar en vez de una instalación que no haría nada.
        return InstallAction::Reinstall;
    }
    match compare_versions(info.kind, &info.version, &installed) {
        Ordering::Equal => InstallAction::Reinstall,
        _ => InstallAction::Update,
    }
}

/// Consulta la versión instalada de un paquete, si está presente en el sistema.
pub fn installed_version(info: &PackageInfo, distro: &Distro) -> Option<String> {
    let name = package_name(info)?;
    match info.kind {
        PackageKind::Deb => {
            if distro.family != DistroFamily::Debian {
                return None;
            }
            process::capture("dpkg-query", &["-W", "-f=${Version}", name.as_str()])
        }
        PackageKind::Rpm => {
            // EVR = epoch:version-release, el identificador canónico de rpm.
            process::capture("rpm", &["-q", "--qf", "%{EVR}", name.as_str()])
        }
        PackageKind::Flatpak | PackageKind::FlatpakRef => {
            let out = process::capture("flatpak", &["info", name.as_str()])?;
            extract_key(&out, "Version:")
        }
        PackageKind::Snap => {
            let out = process::capture("snap", &["list", name.as_str()])?;
            snap_version(&out)
        }
        PackageKind::AppImage => None,
    }
}

/// Compara dos versiones usando la herramienta nativa del gestor cuando está
/// disponible; si no, usa una comparación simple por segmentos.
pub fn compare_versions(kind: PackageKind, a: &str, b: &str) -> Ordering {
    match kind {
        PackageKind::Deb => dpkg_compare(a, b),
        PackageKind::Rpm => rpm_compare(a, b),
        _ => simple_compare(a, b),
    }
}

/// Devuelve el identificador con el que el gestor de paquetes conoce al paquete.
pub fn package_name(info: &PackageInfo) -> Option<String> {
    match info.kind {
        PackageKind::Deb | PackageKind::Rpm => non_empty(&info.display_name),
        PackageKind::FlatpakRef => flatpakref_name(&info.path).or_else(|| file_stem(info)),
        PackageKind::Flatpak => file_stem(info),
        PackageKind::Snap => {
            // <nombre>_<versión>_<arquitectura>.snap
            let stem = file_stem(info)?;
            non_empty(stem.split('_').next().unwrap_or(""))
        }
        PackageKind::AppImage => None,
    }
}

fn non_empty(s: &str) -> Option<String> {
    if s.is_empty() {
        None
    } else {
        Some(s.to_string())
    }
}

fn file_stem(info: &PackageInfo) -> Option<String> {
    info.path
        .file_stem()
        .and_then(|s| s.to_str())
        .map(|s| s.to_string())
}

/// Lee el `Name=` (identificador de app) de un archivo `.flatpakref`.
fn flatpakref_name(path: &Path) -> Option<String> {
    let content = std::fs::read_to_string(path).ok()?;
    for line in content.lines() {
        let line = line.trim();
        if let Some(rest) = line.strip_prefix("Name=") {
            let v = rest.trim();
            if !v.is_empty() {
                return Some(v.to_string());
            }
        }
    }
    None
}

/// Extrae el valor de una clave `Clave: valor` de la salida de `flatpak info`.
fn extract_key(out: &str, key: &str) -> Option<String> {
    for line in out.lines() {
        let line = line.trim();
        if let Some(rest) = line.strip_prefix(key) {
            let v = rest.trim();
            if !v.is_empty() {
                return Some(v.to_string());
            }
        }
    }
    None
}

/// `snap list <nombre>` imprime cabecera + una fila; la versión es la 2ª columna.
fn snap_version(out: &str) -> Option<String> {
    let body = out.lines().nth(1)?;
    body.split_whitespace().nth(1).map(|s| s.to_string())
}

/// Comparación exacta de versiones Debian con `dpkg --compare-versions`.
fn dpkg_compare(a: &str, b: &str) -> Ordering {
    if process::capture("dpkg", &["--compare-versions", a, "lt", b]).is_some() {
        Ordering::Less
    } else if process::capture("dpkg", &["--compare-versions", a, "gt", b]).is_some() {
        Ordering::Greater
    } else {
        Ordering::Equal
    }
}

/// Comparación de versiones rpm: usa `rpmdev-vercmp` si está, si no la simple.
fn rpm_compare(a: &str, b: &str) -> Ordering {
    if let Some(out) = process::capture("rpmdev-vercmp", &[a, b]) {
        return match out.trim() {
            "<" => Ordering::Less,
            ">" => Ordering::Greater,
            _ => Ordering::Equal,
        };
    }
    simple_compare(a, b)
}

/// Comparación simple de versiones por segmentos numéricos/alfanuméricos.
/// Suficiente para versiones "planas" (p. ej. `1.10` > `1.9`); los gestores con
/// reglas propias (deb, rpm) usan sus herramientas nativas en lugar de esto.
fn simple_compare(a: &str, b: &str) -> Ordering {
    let (ea, ra) = split_epoch(a);
    let (eb, rb) = split_epoch(b);
    match ea.cmp(&eb) {
        Ordering::Equal => {}
        other => return other,
    }

    let sa = split_segments(ra);
    let sb = split_segments(rb);
    let n = sa.len().max(sb.len());
    for i in 0..n {
        match (sa.get(i), sb.get(i)) {
            (Some(x), Some(y)) => {
                let ord = cmp_segment(x, y);
                if ord != Ordering::Equal {
                    return ord;
                }
            }
            (Some(x), None) => {
                if zero_segment(x) {
                    continue;
                }
                return if x.chars().next().is_some_and(|c| c.is_ascii_digit()) {
                    Ordering::Greater
                } else {
                    Ordering::Less
                };
            }
            (None, Some(y)) => {
                if zero_segment(y) {
                    continue;
                }
                return if y.chars().next().is_some_and(|c| c.is_ascii_digit()) {
                    Ordering::Less
                } else {
                    Ordering::Greater
                };
            }
            (None, None) => break,
        }
    }
    Ordering::Equal
}

/// Separa la época (Debian `epoch:version`); sin época equivale a 0.
fn split_epoch(s: &str) -> (u64, &str) {
    match s.find(':') {
        Some(i) => (s[..i].parse().unwrap_or(0), &s[i + 1..]),
        None => (0, s),
    }
}

/// Trocea por separadores no alfanuméricos (`.`, `-`, `~`, `_`, `+`, …).
fn split_segments(s: &str) -> Vec<&str> {
    s.split(|c: char| !c.is_ascii_alphanumeric())
        .filter(|seg| !seg.is_empty())
        .collect()
}

fn cmp_segment(a: &str, b: &str) -> Ordering {
    match (a.parse::<u64>(), b.parse::<u64>()) {
        (Ok(x), Ok(y)) => x.cmp(&y),
        _ => a.cmp(b),
    }
}

fn zero_segment(s: &str) -> bool {
    s.parse::<u64>().is_ok_and(|n| n == 0)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn labels() {
        assert_eq!(InstallAction::Install.label(), "Instalar");
        assert_eq!(InstallAction::Reinstall.label(), "Reinstalar");
        assert_eq!(InstallAction::Update.label(), "Actualizar");
    }

    #[test]
    fn numeric_segments() {
        assert_eq!(simple_compare("1.10", "1.9"), Ordering::Greater);
        assert_eq!(simple_compare("2.0", "2.0.0"), Ordering::Equal);
        assert_eq!(simple_compare("1.2.3", "1.2.4"), Ordering::Less);
    }

    #[test]
    fn trailing_and_prerelease() {
        assert_eq!(simple_compare("1.0", "1.0.1"), Ordering::Less);
        assert_eq!(simple_compare("1.0~rc1", "1.0"), Ordering::Less);
    }

    #[test]
    fn epoch() {
        assert_eq!(simple_compare("1:2.0", "2.0"), Ordering::Greater);
        assert_eq!(simple_compare("1.0", "2:0.5"), Ordering::Less);
    }
}
