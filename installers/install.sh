#!/usr/bin/env bash
set -euo pipefail

base_url='https://packages.myeasytoolkit.com'
mode='__APT_MODE__'
case "$mode" in repair|uninstall) ;; *) mode=install ;; esac
# The terminal chooses the language; without any, English.
say() {
  case "${LC_ALL:-${LC_MESSAGES:-${LANG:-}}}" in
    fr|fr[_.@-]*) printf '%s\n' "$1" ;;
    *) printf '%s\n' "$2" ;;
  esac
}
if [[ "$(uname -s)" == Linux ]] && command -v apt-get >/dev/null; then
  if [[ ! -x /usr/bin/python3 ]]; then
    say 'Python 3 est requis pour les opérations APT MyEasyToolkit.' \
      'Python 3 is required for MyEasyToolkit APT operations.' >&2
    exit 1
  fi
  root=()
  if [[ "$(id -u)" != 0 ]]; then root=(sudo --); fi
  exec "${root[@]}" /usr/bin/python3 -I - "$mode" "$base_url" \
    '__APT_KEY_SHA256__' \
    '__APT_BINARY_SHA256__' '__APT_README_SHA256__' <<'MET_APT_MAINTENANCE'
__APT_MAINTENANCE__
MET_APT_MAINTENANCE
elif [[ "$mode" != install ]]; then
  say 'Ce lanceur est réservé à Linux avec APT.' 'This script only works on Linux with APT.' >&2
  exit 1
fi
work_dir="$(mktemp -d)"
trap 'rm -rf "$work_dir"' EXIT

case "$(uname -m)" in
  x86_64|amd64) arch=amd64 ;;
  arm64|aarch64) arch=arm64 ;;
  *) say 'Architecture non prise en charge.' 'Unsupported architecture.' >&2; exit 1 ;;
esac

case "$(uname -s)" in
  Darwin) platform=darwin ;;
  Linux) platform=linux ;;
  *) say 'Système non pris en charge par cet installateur.' 'This installer does not support this system.' >&2; exit 1 ;;
esac
file="myeasytoolkit-$platform-$arch.tar.gz"
curl -fsSL "$base_url/releases/latest/$file" -o "$work_dir/$file"
curl -fsSL "$base_url/releases/latest/$file.sha256" -o "$work_dir/$file.sha256"
expected="$(awk 'NR == 1 {print $1}' "$work_dir/$file.sha256")"
if [[ ! "$expected" =~ ^[a-fA-F0-9]{64}$ ]]; then say 'Somme de contrôle invalide.' 'Invalid checksum.' >&2; exit 1; fi
if command -v sha256sum >/dev/null; then
  actual="$(sha256sum "$work_dir/$file" | awk '{print $1}')"
else
  actual="$(shasum -a 256 "$work_dir/$file" | awk '{print $1}')"
fi
if [[ "$actual" != "$expected" ]]; then say 'La somme de contrôle ne correspond pas.' 'The checksum does not match.' >&2; exit 1; fi
bin_dir="${MET_INSTALL_DIR:-$HOME/.local/bin}"
mkdir -p "$work_dir/unpacked" "$bin_dir"
tar -xzf "$work_dir/$file" -C "$work_dir/unpacked"
install -m 755 "$work_dir/unpacked/myeasytoolkit" "$bin_dir/myeasytoolkit"
say "Installation terminée : $bin_dir/myeasytoolkit" "Installed: $bin_dir/myeasytoolkit"
case ":$PATH:" in
  *":$bin_dir:"*) ;;
  *)
    # shellcheck disable=SC2016 # $PATH is for the shell of the user, not for this script.
    command="$(printf 'export PATH=%q:"$PATH"' "$bin_dir")"
    say "Pour cette session, exécutez : $command" "For this session, run: $command"
    ;;
esac
