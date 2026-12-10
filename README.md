# Inti Installer

Asistente gráfico de instalación de paquetes para Linux, escrito en **Rust**.

Recibe un archivo y, según su tipo:

| Formato | Acción | Backend |
|---|---|---|
| `.deb` | Instalar | `apt-get` (resuelve dependencias) |
| `.rpm` | Instalar | `dnf` (Fedora/RHEL) o `zypper` (openSUSE) |
| `.flatpak` / `.flatpakref` | Instalar | `flatpak` |
| `.snap` | Instalar | `snap` |
| `.appimage` | Ejecutar / integrar al menú | directo (sin root) |

Muestra una **confirmación previa**, una **barra de progreso** durante la
instalación, y notifica **errores** y **dependencias faltantes** sugiriendo
instalarlas. Se integra con el explorador de archivos y el navegador mediante
registro MIME + `.desktop`.

## Arquitectura

- **`crates/inti-core`** — núcleo lógico sin GUI (detección de formato y
  distribución, construcción del plan, `pkexec`, eventos de progreso, ejecución
  e integración de AppImage). Incluye el binario **`inti-cli`**.
- **`crates/inti-installer`** — launcher que detecta el escritorio
  (`XDG_CURRENT_DESKTOP`) y lanza el frontend nativo adecuado.
- **`crates/inti-gtk`** — frontend **GTK4 + libadwaita** (GNOME, XFCE, Cinnamon,
  MATE, Budgie, Pantheon…).
- **`crates/inti-qt`** — frontend **Qt** (cxx-qt + QML) para KDE/Plasma y LXQt.
- **`crates/inti-cosmic`** — frontend **libcosmic** para COSMIC.

Cada frontend hereda el tema, los bordes de ventana y los estilos de su
escritorio al usar el toolkit nativo correspondiente.

## Requisitos por frontend

### Núcleo, CLI y launcher (sin dependencias de sistema)

```sh
cargo build --release        # compila inti-core + inti-cli + inti-installer
cargo test
./target/release/inti-cli ./paquete.deb
```

### GTK4 (libadwaita)

```sh
sudo apt install libgtk-4-dev libadwaita-1-dev   # Debian/Ubuntu
cd crates/inti-gtk && cargo build --release
```

### Qt (cxx-qt)

Requiere Qt 6, CMake (≥ 3.24), un compilador C++17 y `qmake` en el `PATH`:

```sh
sudo apt install qt6-base-dev qt6-declarative-dev cmake g++
cd crates/inti-qt && cargo build --release
```

> La sintaxis del bridge sigue cxx-qt 0.10
> (https://kdab.github.io/cxx-qt/book/). Si cambia la versión de cxx-qt,
> consulta su guía de threading para el patrón `qt_thread().queue(...)`.

### COSMIC (libcosmic)

libcosmic se distribuye por git y usa submódulos (incluye una copia de `iced`):

```sh
sudo apt install cargo cmake just libexpat1-dev libfontconfig-dev \
  libfreetype-dev libxkbcommon-dev pkgconf
cd crates/inti-cosmic && cargo build --release
```

## Instalación e integración con el escritorio

```sh
just install        # copia binarios + .desktop + .policy + icono (usa sudo)
just register       # registra la app como manejador de los tipos de paquete
```

`just register` ejecuta `xdg-mime default` para que el explorador y el navegador
ofrezcan "Abrir con Inti Installer".

## Empaquetado (.deb y .rpm)

Requisitos: Rust, Qt 6 (`qt6-base-dev` + `qt6-declarative-dev` en Debian/Ubuntu;
`qt6-qtbase-devel` + `qt6-qtdeclarative-devel` en Fedora), CMake, un compilador
C++ y `dpkg-deb` o `rpmbuild` según el formato.

```sh
just deb      # dist/inti-installer_<versión>_<arch>.deb
just rpm      # dist/inti-installer-<versión>-1.<arch>.rpm
just release  # ambos + dist/SHA256SUMS
```

Cada paquete incluye el launcher, la CLI, el frontend **Qt** (QML), el
`.desktop`, la política polkit y el icono. Los frontends GTK y COSMIC siguen en
el repositorio, pero no se empaquetan.

Instalación:

```sh
sudo apt install ./dist/inti-installer_*.deb      # Debian/Ubuntu
sudo dnf install ./dist/inti-installer-*.rpm      # Fedora
```

Los paquetes se compilan contra Qt 6.10+ y glibc 2.43, así que el `.deb`
corresponde a **Ubuntu 26.04+** (Debian 14+) y el `.rpm` a **Fedora 45+**.
La arquitectura se toma del host de compilación (amd64/x86_64 por defecto);
para ARM hay que compilar en esa arquitectura.

### Publicar una release

El workflow `.github/workflows/release.yml` compila ambos paquetes en
contenedores (`ubuntu:26.04` y `quay.io/fedora/fedora:45`) y los adjunta a la
release junto con `SHA256SUMS`:

```sh
git tag v0.1.0
git push origin v0.1.0
```

## Uso

- **Explorador**: haz clic derecho sobre un paquete → *Abrir con* → *Inti
  Installer* (o doble clic si es el manejador por defecto).
- **Terminal**:
  ```sh
  inti-installer ./paquete.deb        # frontend gráfico según el escritorio
  inti-cli ./paquete.deb              # CLI (útil sin entorno gráfico)
  ```

## Privilegios

La instalación a nivel de sistema usa **`pkexec`** (polkit), por lo que aparece
el diálogo de autenticación nativo del escritorio. `flatpak install --system` se
autentica por su propio mecanismo polkit (sin `pkexec`), y los AppImage no
necesitan privilegios.

## Seguridad de los AppImage

Un AppImage es código ejecutable. Por eso **no** se registra como manejador por
defecto que lo ejecute a ciegas; queda como asociación "Abrir con…" y siempre se
muestran sus metadatos y una confirmación explícita antes de ejecutarlo.

## Licencia

GPL-3.0-or-later. Consulta el archivo [`LICENSE`](LICENSE) para el texto
completo de la licencia.
