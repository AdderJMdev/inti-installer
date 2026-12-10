#!/usr/bin/env bash
# Construye el paquete .rpm de Inti Installer (núcleo, CLI, launcher y Qt).
#
# Uso:
#   packaging/build-rpm.sh
#   VERSION=0.2.0 packaging/build-rpm.sh
#
# Requiere: cargo (Rust), Qt 6 (qt6-qtbase-devel, qt6-qtdeclarative-devel),
# CMake, g++ y rpmbuild. No requiere root para construir el .rpm.
set -euo pipefail

# shellcheck source=packaging/common.sh
. "$(dirname "${BASH_SOURCE[0]}")/common.sh"

VERSION="$(pkg_version)"
RPM_ARCH="$(rpm_arch)"
OUT_DIR="$REPO_ROOT/dist"
WORK="$(mktemp -d)"
TOP="$WORK/rpmbuild"
STAGE="$WORK/inti-installer-${VERSION}"
trap 'rm -rf "$WORK"' EXIT

cd "$REPO_ROOT"

echo "==> Compilando binarios (release) para ${RPM_ARCH}..."
build_binaries

mkdir -p "$STAGE"
stage_files "$STAGE"
install -Dm644 "$REPO_ROOT/LICENSE"   "$STAGE/LICENSE"
install -Dm644 "$REPO_ROOT/README.md" "$STAGE/README.md"

echo "==> Preparando árbol de rpmbuild..."
mkdir -p "$TOP"/{BUILD,BUILDROOT,RPMS,SOURCES,SPECS,SRPMS}
tar -C "$WORK" -czf "$TOP/SOURCES/inti-installer-${VERSION}.tar.gz" "inti-installer-${VERSION}"
sed "s/@VERSION@/${VERSION}/" \
    packaging/rpm/inti-installer.spec.in > "$TOP/SPECS/inti-installer.spec"

echo "==> Construyendo el .rpm..."
rpmbuild -bb "$TOP/SPECS/inti-installer.spec" \
    --define "_topdir $TOP" \
    --target "$RPM_ARCH"

mkdir -p "$OUT_DIR"
cp "$TOP"/RPMS/*/*.rpm "$OUT_DIR"/

echo
echo "==> Paquete creado en $OUT_DIR:"
ls -1 "$OUT_DIR"/*.rpm
echo "    Inspeccionar: rpm -qip $OUT_DIR/*.rpm"
echo "    Instalar:     sudo dnf install ./inti-installer-${VERSION}*.rpm"
