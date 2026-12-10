#!/usr/bin/env bash
# Construye el paquete .deb de Inti Installer.
#
# Uso:
#   packaging/build-deb.sh
#   ARCH=arm64 VERSION=0.2.0 packaging/build-deb.sh
#
# Requiere: cargo (Rust) y dpkg-deb. No requiere root para construir el .deb.
set -euo pipefail

# Asegura que cargo/rustc estén en PATH si rustup aún no está enlazado
# globalmente (p. ej. /usr/local/bin).
if ! command -v cargo >/dev/null 2>&1 && [ -x "$HOME/.cargo/bin/cargo" ]; then
    export PATH="$HOME/.cargo/bin:$PATH"
fi

REPO_ROOT="$(cd "$(dirname "${BASH_SOURCE[0]}")/.." && pwd)"
ARCH="${ARCH:-$(dpkg --print-architecture)}"
VERSION="${VERSION:-0.1.0}"
OUT_DIR="$REPO_ROOT/dist"
PKG="inti-installer_${VERSION}_${ARCH}.deb"

cd "$REPO_ROOT"

echo "==> Compilando binarios (release)..."
cargo build --release

STAGE="$(mktemp -d)"
trap 'rm -rf "$STAGE"' EXIT
chmod 0755 "$STAGE"

echo "==> Preparando árbol del paquete..."
install -Dm755 target/release/inti-installer \
    "$STAGE/usr/bin/inti-installer"
install -Dm755 target/release/inti-cli \
    "$STAGE/usr/bin/inti-cli"
install -Dm644 data/io.inti.Installer.desktop \
    "$STAGE/usr/share/applications/io.inti.Installer.desktop"
install -Dm644 data/io.inti.Installer.policy \
    "$STAGE/usr/share/polkit-1/actions/io.inti.Installer.policy"
install -Dm644 data/icons/io.inti.Installer.svg \
    "$STAGE/usr/share/icons/hicolor/scalable/apps/io.inti.Installer.svg"

# Frontends opcionales: se incluyen si ya están compilados.
for f in gtk qt cosmic; do
    src="crates/inti-$f/target/release/inti-$f"
    if [ -x "$src" ]; then
        echo "==> Incluyendo frontend $f"
        install -Dm755 "$src" "$STAGE/usr/bin/inti-$f"
    fi
done

echo "==> Generando metadatos DEBIAN/..."
mkdir -p "$STAGE/DEBIAN"
sed -e "s/^Architecture:.*/Architecture: ${ARCH}/" \
    -e "s/^Version:.*/Version: ${VERSION}/" \
    packaging/debian/control > "$STAGE/DEBIAN/control"
install -Dm755 packaging/debian/postinst "$STAGE/DEBIAN/postinst"
install -Dm755 packaging/debian/postrm   "$STAGE/DEBIAN/postrm"

echo "==> Construyendo ${PKG}..."
mkdir -p "$OUT_DIR"
dpkg-deb --root-owner-group --build "$STAGE" "$OUT_DIR/$PKG"

echo
echo "==> Paquete creado: $OUT_DIR/$PKG"
echo "    Para inspeccionarlo: dpkg-deb -c $OUT_DIR/$PKG"
echo "    Para instalarlo:      sudo dpkg -i $OUT_DIR/$PKG"
