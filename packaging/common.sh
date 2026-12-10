# Utilidades compartidas por los scripts de empaquetado de Inti Installer.
#
# La plantilla packaging/debian/control usa los marcadores @VERSION@, @ARCH@,
# @LIBC@ y @INSTALLED_SIZE@, que build-deb.sh sustituye al construir.

REPO_ROOT="$(cd "$(dirname "${BASH_SOURCE[0]}")/.." && pwd)"

# Asegura que cargo/rustc estén en PATH si rustup no está enlazado globalmente.
if ! command -v cargo >/dev/null 2>&1 && [ -x "$HOME/.cargo/bin/cargo" ]; then
    export PATH="$HOME/.cargo/bin:$PATH"
fi

# Versión del paquete: $VERSION > tag exacto de git > Cargo.toml.
pkg_version() {
    local v="${VERSION:-}"
    if [ -z "$v" ] && git -C "$REPO_ROOT" describe --tags --exact-match >/dev/null 2>&1; then
        v="$(git -C "$REPO_ROOT" describe --tags --exact-match)"
    fi
    if [ -z "$v" ]; then
        v="$(sed -n 's/^version = "\(.*\)"/\1/p' "$REPO_ROOT/Cargo.toml" | head -n1)"
    fi
    printf '%s\n' "${v#v}"
}

# Arquitectura Debian (amd64, arm64, ...) del host.
host_deb_arch() {
    case "$(uname -m)" in
        x86_64) printf 'amd64\n' ;;
        aarch64|arm64) printf 'arm64\n' ;;
        *) printf '%s\n' "$(uname -m)" ;;
    esac
}

# Arquitectura del paquete. Se compila para la arquitectura del host; un
# ARCH distinto produciría un paquete que miente sobre sus binarios.
deb_arch() {
    local host arch
    host="$(host_deb_arch)"
    arch="${ARCH:-$host}"
    if [ "$arch" != "$host" ]; then
        echo "error: ARCH=${arch} no coincide con la arquitectura del host (${host})." >&2
        echo "       compila en esa arquitectura (runner nativo) en lugar de forzar ARCH." >&2
        exit 1
    fi
    printf '%s\n' "$arch"
}

# Arquitectura RPM (x86_64, aarch64, ...) a partir de la Debian.
rpm_arch() {
    case "$(deb_arch)" in
        amd64) printf 'x86_64\n' ;;
        arm64) printf 'aarch64\n' ;;
        *) printf '%s\n' "$(uname -m)" ;;
    esac
}

# Compila el núcleo, la CLI, el launcher y el frontend Qt.
build_binaries() {
    cargo build --release --manifest-path "$REPO_ROOT/Cargo.toml"
    cargo build --release --manifest-path "$REPO_ROOT/crates/inti-qt/Cargo.toml"
}

# Versión mínima de glibc que exige un binario (p. ej. 2.43), leída de sus
# símbolos versionados. Así la dependencia libc6 no se desincroniza del build.
min_libc() {
    local max
    max="$(objdump -T "$1" 2>/dev/null \
        | grep -o 'GLIBC_[0-9.]*' \
        | sed 's/^GLIBC_//' \
        | sort -Vu \
        | tail -n1)"
    printf '%s\n' "${max:-2.17}"
}

# La mayor versión de glibc exigida por un conjunto de binarios.
min_libc_all() {
    local bin
    for bin in "$@"; do
        min_libc "$bin"
    done | sort -Vu | tail -n1
}

# Copia binarios y archivos de integración al árbol de staging indicado.
stage_files() {
    local stage="$1"
    install -Dm755 "$REPO_ROOT/target/release/inti-installer"        "$stage/usr/bin/inti-installer"
    install -Dm755 "$REPO_ROOT/target/release/inti-cli"              "$stage/usr/bin/inti-cli"
    install -Dm755 "$REPO_ROOT/crates/inti-qt/target/release/inti-qt" "$stage/usr/bin/inti-qt"
    install -Dm644 "$REPO_ROOT/data/io.inti.Installer.desktop"       "$stage/usr/share/applications/io.inti.Installer.desktop"
    install -Dm644 "$REPO_ROOT/data/io.inti.Installer.policy"        "$stage/usr/share/polkit-1/actions/io.inti.Installer.policy"
    install -Dm644 "$REPO_ROOT/data/icons/io.inti.Installer.svg"     "$stage/usr/share/icons/hicolor/scalable/apps/io.inti.Installer.svg"
}

# Rellena las plantillas (control de Debian, changelog, copyright).
debian_doc_dir() {
    printf '%s\n' "$1/usr/share/doc/inti-installer"
}
