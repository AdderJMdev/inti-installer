#!/usr/bin/env bash
# Entorno de CI para construir el .deb dentro de un contenedor Ubuntu 26.04.
# Uso (desde la raíz del repo):
#   docker run --rm -v "$PWD:/src" -w /src ubuntu:26.04 bash packaging/ci-deb.sh
set -euo pipefail

export DEBIAN_FRONTEND=noninteractive

apt-get update
apt-get install -y --no-install-recommends \
    build-essential \
    ca-certificates \
    cmake \
    curl \
    dpkg-dev \
    file \
    git \
    qt6-base-dev \
    qt6-declarative-dev

if ! command -v cargo >/dev/null 2>&1; then
    curl -sSf https://sh.rustup.rs | sh -s -- -y --profile minimal --default-toolchain stable
fi
# shellcheck disable=SC1091
. "$HOME/.cargo/env"

exec bash "$(dirname "${BASH_SOURCE[0]}")/build-deb.sh"
