//! Construcción del plan de instalación según tipo de paquete y distribución.

use std::path::Path;

use crate::action::InstallAction;
use crate::distro::{Distro, DistroFamily};
use crate::error::{Error, Result};
use crate::package::{PackageInfo, PackageKind};
use crate::process::{find_tool, Step};

/// Plan de instalación: una secuencia de pasos.
#[derive(Debug, Clone)]
pub struct Plan {
    pub steps: Vec<Step>,
    pub needs_root: bool,
    pub summary: String,
}

/// Alcance de instalación de flatpak: por usuario o a nivel de sistema.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum FlatpakScope {
    User,
    System,
}

impl FlatpakScope {
    /// Flag de `flatpak install`.
    pub fn flag(self) -> &'static str {
        match self {
            FlatpakScope::User => "--user",
            FlatpakScope::System => "--system",
        }
    }

    /// Etiqueta para mensajes ("usuario" / "sistema").
    pub fn label(self) -> &'static str {
        match self {
            FlatpakScope::User => "usuario",
            FlatpakScope::System => "sistema",
        }
    }
}

/// Construye el plan para un paquete instalable.
///
/// `scope` solo afecta a flatpak (usuario vs sistema); se ignora en el resto.
/// Devuelve [`Error::Other`] para AppImage (que no se instala).
pub fn build_plan(info: &PackageInfo, distro: &Distro, scope: FlatpakScope) -> Result<Plan> {
    let action = crate::action::detect_action(info, distro);
    match info.kind {
        PackageKind::Deb => plan_deb(info, distro, action),
        PackageKind::Rpm => plan_rpm(info, distro, action),
        PackageKind::Flatpak | PackageKind::FlatpakRef => plan_flatpak(info, action, scope),
        PackageKind::Snap => plan_snap(info, action),
        PackageKind::AppImage => Err(Error::Other(
            "los AppImage no se instalan; usa ejecutar o integrar al menú".into(),
        )),
    }
}

/// Construye un plan para reparar dependencias tras un fallo.
pub fn fix_plan(info: &PackageInfo, distro: &Distro) -> Result<Plan> {
    let label = format!("Reparando dependencias de {}", info.display_name);
    match info.kind {
        PackageKind::Deb => {
            if distro.family != DistroFamily::Debian {
                return Err(Error::UnsupportedOnDistro(".deb", distro.name.clone()));
            }
            require("apt-get")?;
            Ok(Plan {
                steps: vec![Step {
                    program: "apt-get".into(),
                    args: vec!["install".into(), "-f".into(), "-y".into()],
                    needs_root: true,
                    label,
                }],
                needs_root: true,
                summary: "Instalar dependencias faltantes con apt-get".into(),
            })
        }
        PackageKind::Rpm => match distro.family {
            DistroFamily::Fedora => {
                require("dnf")?;
                Ok(Plan {
                    steps: vec![Step {
                        program: "dnf".into(),
                        args: vec![
                            "install".into(),
                            "-y".into(),
                            "--best".into(),
                            local_path_arg(&info.path),
                        ],
                        needs_root: true,
                        label,
                    }],
                    needs_root: true,
                    summary: "Reintentar instalación resolviendo dependencias".into(),
                })
            }
            DistroFamily::Suse => {
                require("zypper")?;
                Ok(Plan {
                    steps: vec![Step {
                        program: "zypper".into(),
                        args: vec![
                            "--non-interactive".into(),
                            "install".into(),
                            "--force-resolution".into(),
                            local_path_arg(&info.path),
                        ],
                        needs_root: true,
                        label,
                    }],
                    needs_root: true,
                    summary: "Reintentar instalación resolviendo dependencias".into(),
                })
            }
            _ => Err(Error::UnsupportedOnDistro(".rpm", distro.name.clone())),
        },
        _ => Err(Error::Other(
            "este formato no requiere resolución de dependencias externa".into(),
        )),
    }
}

fn plan_deb(info: &PackageInfo, distro: &Distro, action: InstallAction) -> Result<Plan> {
    if distro.family != DistroFamily::Debian {
        return Err(Error::UnsupportedOnDistro(".deb", distro.name.clone()));
    }
    require("apt-get")?;
    let label = format!("{} {}", action.label(), info.display_name);
    let mut args = vec!["install".into(), "-y".into()];
    if action == InstallAction::Reinstall {
        args.push("--reinstall".into());
    }
    args.push(local_path_arg(&info.path));
    Ok(Plan {
        steps: vec![Step {
            program: "apt-get".into(),
            // apt-get resuelve dependencias automáticamente con un archivo local.
            args,
            needs_root: true,
            label,
        }],
        needs_root: true,
        summary: format!("{} {} con apt-get", action.label(), info.display_name),
    })
}

fn plan_rpm(info: &PackageInfo, distro: &Distro, action: InstallAction) -> Result<Plan> {
    let label = format!("{} {}", action.label(), info.display_name);
    match distro.family {
        DistroFamily::Fedora => {
            require("dnf")?;
            if action == InstallAction::Reinstall {
                // dnf no reinstala un rpm local ya instalado con `install`;
                // `rpm -U --replacepkgs` es el equivalente.
                return Ok(Plan {
                    steps: vec![Step {
                        program: "rpm".into(),
                        args: vec![
                            "-U".into(),
                            "--replacepkgs".into(),
                            "--replacefiles".into(),
                            local_path_arg(&info.path),
                        ],
                        needs_root: true,
                        label,
                    }],
                    needs_root: true,
                    summary: format!("Reinstalar {} con rpm", info.display_name),
                });
            }
            Ok(Plan {
                steps: vec![Step {
                    program: "dnf".into(),
                    args: vec![
                        "install".into(),
                        "-y".into(),
                        local_path_arg(&info.path),
                    ],
                    needs_root: true,
                    label,
                }],
                needs_root: true,
                summary: format!("{} {} con dnf", action.label(), info.display_name),
            })
        }
        DistroFamily::Suse => {
            require("zypper")?;
            let mut args = vec![
                "--non-interactive".into(),
                "install".into(),
            ];
            if action == InstallAction::Reinstall {
                args.push("--force".into());
            }
            args.push("--allow-unsigned-rpm".into());
            args.push(local_path_arg(&info.path));
            Ok(Plan {
                steps: vec![Step {
                    program: "zypper".into(),
                    args,
                    needs_root: true,
                    label,
                }],
                needs_root: true,
                summary: format!("{} {} con zypper", action.label(), info.display_name),
            })
        }
        _ => Err(Error::UnsupportedOnDistro(".rpm", distro.name.clone())),
    }
}

fn plan_flatpak(info: &PackageInfo, action: InstallAction, scope: FlatpakScope) -> Result<Plan> {
    require("flatpak")?;
    let label = format!("{} {}", action.label(), info.display_name);
    let mut args = vec![
        "install".into(),
        scope.flag().into(),
        "--noninteractive".into(),
    ];
    if action == InstallAction::Reinstall {
        args.push("--reinstall".into());
    }
    args.push(local_path_arg(&info.path));
    // `flatpak install --user/--system` se autentica por polkit sin necesidad de
    // pkexec (necesita la sesión de usuario para hablar con el helper).
    Ok(Plan {
        steps: vec![Step {
            program: "flatpak".into(),
            args,
            needs_root: false,
            label,
        }],
        needs_root: false,
        summary: format!(
            "{} {} (para {}) con flatpak",
            action.label(),
            info.display_name,
            scope.label()
        ),
    })
}

fn plan_snap(info: &PackageInfo, action: InstallAction) -> Result<Plan> {
    require("snap")?;
    let label = format!("{} {}", action.label(), info.display_name);
    let mut steps = Vec::new();
    if action == InstallAction::Reinstall {
        // snap no permite reinstalar encima; primero se quita (sin purgar datos).
        if let Some(name) = crate::action::package_name(info) {
            steps.push(Step {
                program: "snap".into(),
                args: vec!["remove".into(), name],
                needs_root: true,
                label: format!("Quitando {}", info.display_name),
            });
        }
    }
    steps.push(Step {
        program: "snap".into(),
        args: vec![
            "install".into(),
            "--dangerous".into(),
            local_path_arg(&info.path),
        ],
        // snap no se auto-eleva; requiere root.
        needs_root: true,
        label,
    });
    Ok(Plan {
        steps,
        needs_root: true,
        summary: format!("{} {} con snap", action.label(), info.display_name),
    })
}

fn require(tool: &str) -> Result<()> {
    if find_tool(tool) {
        Ok(())
    } else {
        Err(Error::MissingTool(tool.to_string()))
    }
}

/// Prefija `./` a rutas relativas para que los gestores no las confundan con
/// nombres de paquete; las rutas absolutas se pasan tal cual.
fn local_path_arg(path: &Path) -> String {
    if path.is_absolute() {
        path.display().to_string()
    } else {
        format!("./{}", path.display())
    }
}
