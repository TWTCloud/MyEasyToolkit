#!/usr/bin/env bash
set -euo pipefail

: "${MET_SOURCE_URL:?}" "${PLATFORM:?}" "${ARCHITECTURE:?}"
binary_dir="$(cd "$1" && pwd)"
scratch="$(mktemp -d)"
trap 'rm -rf "$scratch"' EXIT
mkdir -p dist
printf '%s\n' "$MET_SOURCE_URL" > "$scratch/SOURCE.txt"
tar -czf "dist/myeasytoolkit-$PLATFORM-$ARCHITECTURE.tar.gz" \
  -C "$binary_dir" myeasytoolkit -C "$PWD" LICENSE THIRD-PARTY.md -C "$scratch" SOURCE.txt
