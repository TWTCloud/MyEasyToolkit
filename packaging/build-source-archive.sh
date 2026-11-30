#!/usr/bin/env bash
set -euo pipefail

if [[ $# -ne 1 ]]; then
  echo 'Usage: build-source-archive.sh OUTPUT.tar.gz' >&2
  exit 2
fi

archive="$1"
repo_root="$(git -C "$(dirname "${BASH_SOURCE[0]}")" rev-parse --show-toplevel)"
staging="$(mktemp -d)"
trap 'rm -rf "$staging"' EXIT

git -C "$repo_root" archive --prefix=myeasytoolkit-source/ HEAD | tar -x -C "$staging"
(
  cd "$staging/myeasytoolkit-source"
  cargo vendor --locked --versioned-dirs \
    --sync experiments/verification-mises-a-jour/Cargo.toml vendor > "$staging/vendor-config.toml"
  printf '\n' >> .cargo/config.toml
  cat "$staging/vendor-config.toml" >> .cargo/config.toml
)
tar -C "$staging" -czf "$archive" myeasytoolkit-source
