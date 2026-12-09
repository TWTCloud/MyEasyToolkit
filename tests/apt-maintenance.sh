#!/usr/bin/env bash
set -euo pipefail

repo="$(cd "$(dirname "${BASH_SOURCE[0]}")/.." && pwd)"
for image in debian:12 debian:13; do
  docker run --rm --init -v "$repo:/source:ro" -w /tmp "$image" bash /source/tests/fixtures/apt-maintenance.sh "$image"
done
