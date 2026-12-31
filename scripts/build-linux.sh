#!/usr/bin/env bash
set -euo pipefail

ROOT="$(cd "$(dirname "${BASH_SOURCE[0]}")/.." && pwd)"
cd "$ROOT"

if [[ "$(uname -m)" != "x86_64" ]]; then
    echo "This bundle contains the linux-x86_64 runtime only." >&2
    exit 2
fi

CARGO="${CARGO:-cargo}"
if ! command -v "$CARGO" >/dev/null 2>&1; then
    echo "Cargo was not found. Set CARGO to your Cargo executable." >&2
    exit 2
fi
if ! command -v pkg-config >/dev/null 2>&1; then
    echo "pkg-config is required for the Linux build." >&2
    exit 2
fi
if ! pkg-config --exists dbus-1; then
    echo "The D-Bus development package was not found (Debian/Ubuntu: libdbus-1-dev)." >&2
    exit 2
fi
if ! command -v sha256sum >/dev/null 2>&1; then
    echo "sha256sum is required to verify the hybrid GPUI reference." >&2
    exit 2
fi

DIST="$ROOT/dist/linux-x86_64"
if [[ -e "$DIST" ]]; then
    echo "Refusing to overwrite an existing dist directory: $DIST" >&2
    exit 3
fi

HYBRID_MODULE="$ROOT/crates/mica-app/src/hybrid_chrome.rs"
HYBRID_REFERENCE="$ROOT/references/rust-gpui-hybrid-decorations"
if [[ ! -f "$HYBRID_MODULE" || ! -f "$HYBRID_REFERENCE/SHA256SUMS" ]]; then
    echo "The Linux hybrid GPUI module or its reference manifest is missing." >&2
    exit 2
fi
if ! (cd "$HYBRID_REFERENCE" && sha256sum -c SHA256SUMS >/dev/null); then
    echo "The hybrid GPUI reference hash check failed." >&2
    exit 2
fi

DENO_RUNTIME=$(find "$ROOT/tools" -mindepth 1 -maxdepth 1 -type d -name 'deno-*' -print -quit)
if [[ -z "$DENO_RUNTIME" ]]; then
    echo "The pinned Deno runtime directory is missing." >&2
    exit 2
fi
DENO_REL=${DENO_RUNTIME#"$ROOT"/}

export CARGO_TARGET_DIR="$ROOT/target"
"$CARGO" build --locked --offline --release \
    --manifest-path "$ROOT/Cargo.toml" \
    -p mica-app --target x86_64-unknown-linux-gnu

mkdir -p "$DIST"
cp "$ROOT/target/x86_64-unknown-linux-gnu/release/mica-code" "$DIST/mica-code"
cp -a "$ROOT/tools" "$DIST/tools"
cp -a "$ROOT/assets" "$ROOT/licenses" "$DIST/"
cp "$ROOT/README.md" "$ROOT/LICENSE" "$ROOT/THIRD_PARTY_NOTICES.md" "$DIST/"
chmod +x "$DIST/mica-code" "$DIST/$DENO_REL/linux-x86_64/deno"

echo "Build and staging completed: $DIST"
