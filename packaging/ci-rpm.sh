#!/usr/bin/env bash
# Entorno de CI para construir el .rpm dentro de un contenedor Fedora 45.
# Uso (desde la raíz del repo):
#   docker run --rm -v "$PWD:/src" -w /src quay.io/fedora/fedora:45 bash packaging/ci-rpm.sh
set -euo pipefail

dnf install -y --setopt=install_weak_deps=False \
    cargo \
    cmake \
    gcc-c++ \
    git \
    make \
    qt6-qtbase-devel \
    qt6-qtdeclarative-devel \
    rpm-build \
    tar

exec bash "$(dirname "${BASH_SOURCE[0]}")/build-rpm.sh"
