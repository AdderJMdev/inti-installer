#!/usr/bin/env bash
# Construye el paquete .deb de Inti Installer (núcleo, CLI, launcher y Qt).
#
# Uso:
#   packaging/build-deb.sh
#   VERSION=0.2.0 packaging/build-deb.sh
#
# Requiere: cargo (Rust), Qt 6 (qt6-base-dev, qt6-declarative-dev), CMake,
# g++ y dpkg-deb. No requiere root para construir el .deb.
set -euo pipefail

# shellcheck source=packaging/common.sh
. "$(dirname "${BASH_SOURCE[0]}")/common.sh"

VERSION="$(pkg_version)"
ARCH="$(deb_arch)"
OUT_DIR="$REPO_ROOT/dist"
PKG="inti-installer_${VERSION}_${ARCH}.deb"

cd "$REPO_ROOT"

echo "==> Compilando binarios (release) para ${ARCH}..."
build_binaries

STAGE="$(mktemp -d)"
trap 'rm -rf "$STAGE"' EXIT
chmod 0755 "$STAGE"

echo "==> Preparando árbol del paquete..."
stage_files "$STAGE"

LIBC_MIN="$(min_libc_all \
    "$STAGE/usr/bin/inti-installer" \
    "$STAGE/usr/bin/inti-cli" \
    "$STAGE/usr/bin/inti-qt")"
echo "==> glibc mínima detectada: ${LIBC_MIN}"

DOC_DIR="$(debian_doc_dir "$STAGE")"
install -Dm644 "$REPO_ROOT/packaging/debian/copyright" "$DOC_DIR/copyright"
install -Dm644 "$REPO_ROOT/LICENSE" "$DOC_DIR/LICENSE"

cat > "$DOC_DIR/changelog" <<EOF
inti-installer (${VERSION}) unstable; urgency=medium

  * Publicación ${VERSION}.

 -- AdderJMdev <AdderJMdev@users.noreply.github.com>  $(LC_ALL=C date -R)
EOF
gzip -9n "$DOC_DIR/changelog"
chmod 0644 "$DOC_DIR/changelog.gz"

echo "==> Generando metadatos DEBIAN/..."
mkdir -p "$STAGE/DEBIAN"
sed -e "s/@VERSION@/${VERSION}/" \
    -e "s/@ARCH@/${ARCH}/" \
    -e "s/@LIBC@/${LIBC_MIN}/" \
    packaging/debian/control > "$STAGE/DEBIAN/control"

INSTALLED_SIZE="$(du -sk --exclude=DEBIAN "$STAGE" | cut -f1)"
sed -i "s/@INSTALLED_SIZE@/${INSTALLED_SIZE}/" "$STAGE/DEBIAN/control"

install -Dm755 packaging/debian/postinst "$STAGE/DEBIAN/postinst"
install -Dm755 packaging/debian/postrm   "$STAGE/DEBIAN/postrm"

# Sumas de verificación de los archivos instalados (dpkg las usa al verificar).
( cd "$STAGE" && find usr -type f -exec md5sum {} + | sort -k2 > DEBIAN/md5sums )
chmod 0644 "$STAGE/DEBIAN/md5sums"

echo "==> Construyendo ${PKG}..."
mkdir -p "$OUT_DIR"
dpkg-deb --root-owner-group --build "$STAGE" "$OUT_DIR/$PKG"

echo
echo "==> Paquete creado: $OUT_DIR/$PKG"
echo "    Inspeccionar: dpkg-deb -c $OUT_DIR/$PKG"
echo "    Instalar:     sudo apt install ./$PKG"
