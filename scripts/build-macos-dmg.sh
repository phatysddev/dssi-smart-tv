#!/usr/bin/env bash
set -euo pipefail

ROOT_DIR="$(cd "$(dirname "${BASH_SOURCE[0]}")/.." && pwd)"
OUT_DIR="${ROOT_DIR}/docs/build/macos"
TARGET="aarch64-apple-darwin"

if [[ "$(uname -s)" != "Darwin" ]]; then
  echo "Error: Tauri macOS (.dmg) packaging requires a macOS host (Apple SDK + hdiutil + arm64 codesign)." >&2
  echo "Current OS: $(uname -s). Run this script on macOS or trigger '.github/workflows/build-macos.yml' on GitHub Actions (macos-14 Apple Silicon)." >&2
  exit 1
fi

cd "${ROOT_DIR}"

if ! rustup target list --installed | grep -qx "${TARGET}"; then
  echo "==> Installing Rust target ${TARGET}..."
  rustup target add "${TARGET}"
fi

if [[ ! -d node_modules ]]; then
  echo "==> Installing npm dependencies..."
  npm ci
fi

echo "==> Building DSSI Smart TV for macOS Apple Silicon (${TARGET})..."
npx tauri build --target "${TARGET}" --bundles dmg

mkdir -p "${OUT_DIR}"
rm -f "${OUT_DIR}"/*.dmg

DMG_SRC_DIR="${ROOT_DIR}/src-tauri/target/${TARGET}/release/bundle/dmg"
cp -v "${DMG_SRC_DIR}"/*.dmg "${OUT_DIR}/"

echo "==> Done! macOS Apple Silicon installer saved to:"
ls -lh "${OUT_DIR}"/*.dmg
