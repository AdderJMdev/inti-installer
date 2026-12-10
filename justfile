# Inti Installer — justfile

set shell := ["bash", "-uc"]

# Prefijo de instalación del sistema (ajusta a /usr/local si prefieres).
PREFIX := "/usr"

# Compila el núcleo, la CLI y el launcher (sin dependencias de sistema de GUI).
default: build

build:
    cargo build --release

build-gtk:
    cd crates/inti-gtk && cargo build --release

build-qt:
    cd crates/inti-qt && cargo build --release

build-cosmic:
    cd crates/inti-cosmic && cargo build --release

test:
    cargo test

# Instala los binarios y los archivos de escritorio a nivel de sistema.
# Requiere sudo.
install: build build-qt
    sudo install -Dm755 target/release/inti-installer {{PREFIX}}/bin/inti-installer
    sudo install -Dm755 target/release/inti-cli {{PREFIX}}/bin/inti-cli
    sudo install -Dm755 crates/inti-qt/target/release/inti-qt {{PREFIX}}/bin/inti-qt
    sudo install -Dm644 data/io.inti.Installer.desktop {{PREFIX}}/share/applications/io.inti.Installer.desktop
    sudo install -Dm644 data/io.inti.Installer.policy {{PREFIX}}/share/polkit-1/actions/io.inti.Installer.policy
    sudo install -Dm644 data/icons/io.inti.Installer.svg {{PREFIX}}/share/icons/hicolor/scalable/apps/io.inti.Installer.svg
    sudo update-desktop-database {{PREFIX}}/share/applications || true

# Registra la app como manejador de los tipos de paquete.
# Usa `gio mime` (no depende de qtpaths); cae a `xdg-mime` como respaldo.
register:
    for m in \
        application/vnd.debian.binary-package \
        application/x-deb \
        application/x-debian-package \
        application/x-rpm \
        application/x-redhat-package-manager \
        application/vnd.flatpak \
        application/vnd.flatpak.ref \
        application/vnd.snap \
        application/vnd.appimage \
        application/x-iso9660-appimage \
        x-scheme-handler/flatpak \
        x-scheme-handler/snap; do \
        gio mime "$$m" io.inti.Installer.desktop 2>/dev/null || \
        xdg-mime default io.inti.Installer.desktop "$$m" 2>/dev/null || true; \
    done

# Genera el paquete .deb (Ubuntu 26.04+). Incluye núcleo, CLI y frontend Qt.
deb:
    packaging/build-deb.sh

# Genera el paquete .rpm (Fedora 45+). Incluye núcleo, CLI y frontend Qt.
rpm:
    packaging/build-rpm.sh

# Genera ambos paquetes y las sumas de verificación en dist/.
release: deb rpm
    cd dist && sha256sum -- *.deb *.rpm > SHA256SUMS && cat SHA256SUMS
