//! Núcleo lógico de Inti Installer.
//!
//! Este crate no depende de ningún toolkit gráfico: detecta el tipo de paquete,
//! la distribución, construye el plan de instalación y ejecuta los comandos
//! (elevando con `pkexec` cuando hace falta), emitiendo eventos de progreso.

pub mod action;
pub mod appimage;
pub mod backend;
pub mod distro;
pub mod error;
pub mod package;
pub mod process;
pub mod progress;

pub use action::InstallAction;
pub use backend::{FlatpakScope, Plan};
pub use distro::{Distro, DistroFamily};
pub use error::{Error, Result};
pub use package::{PackageInfo, PackageKind};
pub use progress::ProgressEvent;

use std::path::Path;

/// Fachada principal del núcleo. Agrupa la detección de distro y las operaciones
/// de inspección, planificación, instalación y ejecución.
#[derive(Clone)]
pub struct Installer {
    distro: Distro,
}

impl Installer {
    /// Detecta la distribución del sistema actual.
    pub fn detect() -> Self {
        Installer {
            distro: Distro::detect(),
        }
    }

    /// Construye un instalador con una distribución conocida (útil en tests).
    pub fn with_distro(distro: Distro) -> Self {
        Installer { distro }
    }

    pub fn distro(&self) -> &Distro {
        &self.distro
    }

    /// Inspecciona un archivo: detecta su tipo y extrae metadatos (nombre,
    /// versión, tamaño, resumen) de forma best-effort.
    pub fn inspect(&self, path: &Path) -> Result<PackageInfo> {
        package::inspect(path)
    }

    /// Detecta la acción (instalar / reinstalar / actualizar) para un paquete
    /// comparando su versión con la instalada en el sistema.
    pub fn detect_action(&self, info: &PackageInfo) -> InstallAction {
        action::detect_action(info, &self.distro)
    }

    /// Consulta la versión instalada de un paquete, si está presente.
    pub fn installed_version(&self, info: &PackageInfo) -> Option<String> {
        action::installed_version(info, &self.distro)
    }

    /// Construye el plan de instalación para un paquete instalable.
    ///
    /// Para AppImage (que no se "instala") esto devuelve un error; usa
    /// [`Installer::run_appimage`] o [`Installer::integrate_appimage`] en su lugar.
    pub fn plan(&self, info: &PackageInfo) -> Result<Plan> {
        self.plan_with_scope(info, FlatpakScope::System)
    }

    /// Igual que [`Installer::plan`], pero permite elegir el alcance de flatpak
    /// (usuario o sistema). El alcance se ignora para los demás formatos.
    pub fn plan_with_scope(&self, info: &PackageInfo, scope: FlatpakScope) -> Result<Plan> {
        backend::build_plan(info, &self.distro, scope)
    }

    /// Ejecuta un plan paso a paso, emitiendo eventos de progreso.
    pub fn install(&self, plan: &Plan, on_event: &mut dyn FnMut(ProgressEvent)) -> Result<()> {
        for step in &plan.steps {
            process::run_step(step, on_event)?;
        }
        Ok(())
    }

    /// Ejecuta un AppImage (lo marca ejecutable y lo lanza).
    pub fn run_appimage(&self, info: &PackageInfo) -> Result<()> {
        appimage::run_appimage(info)
    }

    /// Integra un AppImage al menú de aplicaciones del usuario.
    pub fn integrate_appimage(
        &self,
        info: &PackageInfo,
        on_event: &mut dyn FnMut(ProgressEvent),
    ) -> Result<()> {
        appimage::integrate_appimage(info, on_event)
    }

    /// Intenta reparar dependencias faltantes tras una instalación fallida.
    pub fn fix_dependencies(
        &self,
        info: &PackageInfo,
        on_event: &mut dyn FnMut(ProgressEvent),
    ) -> Result<()> {
        let plan = backend::fix_plan(info, &self.distro)?;
        self.install(&plan, on_event)
    }
}
