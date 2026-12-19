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
channel=stable
if [[ $# -ne 0 ]]; then
  if [[ "$mode" != install || $# -ne 2 || "$1" != --channel || ( "$2" != stable && "$2" != test ) ]]; then
    say 'Usage : install.sh [--channel stable|test]' 'Usage: install.sh [--channel stable|test]' >&2
    exit 2
  fi
  channel="$2"
fi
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
    '__APT_BINARY_SHA256__' '__APT_README_SHA256__' "$channel" '__APT_TEST_KEY_SHA256__' <<'MET_APT_MAINTENANCE'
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
release=latest
if [[ "$channel" == test ]]; then release='test'; fi
curl -fsSL "$base_url/releases/$release/$file" -o "$work_dir/$file"
curl -fsSL "$base_url/releases/$release/$file.sha256" -o "$work_dir/$file.sha256"
expected="$(awk 'NR == 1 {print $1}' "$work_dir/$file.sha256")"
if [[ ! "$expected" =~ ^[a-fA-F0-9]{64}$ ]]; then say 'Somme de contrôle invalide.' 'Invalid checksum.' >&2; exit 1; fi
if command -v sha256sum >/dev/null; then
  actual="$(sha256sum "$work_dir/$file" | awk '{print $1}')"
else
  actual="$(shasum -a 256 "$work_dir/$file" | awk '{print $1}')"
fi
if [[ "$actual" != "$expected" ]]; then say 'La somme de contrôle ne correspond pas.' 'The checksum does not match.' >&2; exit 1; fi
bin_dir="${MET_INSTALL_DIR:-$HOME/.local/bin}"
mkdir -p "$work_dir/unpacked"
tar -xzf "$work_dir/$file" -C "$work_dir/unpacked"
version_key() {
  local executable="$1" version pattern
  pattern='^myeasytoolkit (0|[1-9][0-9]*)\.(0|[1-9][0-9]*)\.(0|[1-9][0-9]*)(-test\.([1-9][0-9]*))?$'
  if ! version="$("$executable" --version)" || [[ ! "$version" =~ $pattern ]]; then
    say 'Version MyEasyToolkit illisible.' 'Cannot read the MyEasyToolkit version.' >&2
    return 1
  fi
  local final=0
  if [[ -z "${BASH_REMATCH[5]}" ]]; then final=1; fi
  printf '%s.%s.%s.%s.%s\n' "${BASH_REMATCH[1]}" "${BASH_REMATCH[2]}" "${BASH_REMATCH[3]}" "$final" "${BASH_REMATCH[5]:-0}"
}
earliest() {
  LC_ALL=C sort -t '.' -k1,1n -k2,2n -k3,3n -k4,4n -k5,5n | sed -n '1p'
}
select_channel() {
  local executable="$1" version="$2"
  # The last historical standalone installer deployed 0.1.8 without update.
  local historical=0.1.8.1.0
  if [[ "$channel" == test || ( "$version" != "$historical" && "$(printf '%s\n' "$version" "$historical" | earliest)" == "$historical" ) ]]; then
    "$executable" update --channel "$channel"
  fi
}
binary="$work_dir/unpacked/myeasytoolkit"
installed="$bin_dir/myeasytoolkit"
new_version="$(version_key "$binary")"
if [[ "$channel" == stable && ! "$new_version" =~ \.1\.0$ ]]; then
  say 'La version stable doit être finale.' 'The stable version must be final.' >&2
  exit 1
fi
if [[ -e "$installed" || -L "$installed" ]]; then
  old_version="$(version_key "$installed")"
  if [[ "$old_version" != "$new_version" && "$(printf '%s\n' "$old_version" "$new_version" | earliest)" == "$new_version" ]]; then
    select_channel "$installed" "$old_version"
    say 'Version installée plus récente conservée.' 'Kept the newer installed version.'
    exit 0
  fi
fi
mkdir -p "$bin_dir"
select_channel "$binary" "$new_version"
install -m 755 "$binary" "$installed"
say "Installation terminée : $bin_dir/myeasytoolkit" "Installed: $bin_dir/myeasytoolkit"
case ":$PATH:" in
  *":$bin_dir:"*) ;;
  *)
    # shellcheck disable=SC2016 # $PATH is for the shell of the user, not for this script.
    command="$(printf 'export PATH=%q:"$PATH"' "$bin_dir")"
    say "Pour cette session, exécutez : $command" "For this session, run: $command"
    ;;
esac
