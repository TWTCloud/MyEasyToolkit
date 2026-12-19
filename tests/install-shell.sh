#!/usr/bin/env bash
set -euo pipefail
host_os="$(uname -s)"
work_dir="$(mktemp -d)"
trap 'rm -rf "$work_dir"' EXIT
mkdir -p "$work_dir/bin" "$work_dir/fixture/latest" "$work_dir/fixture/test" "$work_dir/payload" "$work_dir/home"
cat > "$work_dir/bin/uname" <<'MOCK'
#!/usr/bin/env bash
if [[ "$1" == '-s' ]]; then echo "${TEST_OS:-Darwin}"; else echo arm64; fi
MOCK
cat > "$work_dir/bin/curl" <<'MOCK'
#!/usr/bin/env bash
url=''
out=''
while [[ $# -gt 0 ]]; do
  case "$1" in
    -o) out="$2"; shift 2 ;;
    -*) shift ;;
    *) url="$1"; shift ;;
  esac
done
cp "$FIXTURE/${url#https://packages.myeasytoolkit.com/releases/}" "$out"
MOCK
chmod +x "$work_dir/bin/uname" "$work_dir/bin/curl"
fixture() {
  local release="$1" version="$2" payload="$work_dir/payload" archive
  archive="$work_dir/fixture/$release/myeasytoolkit-darwin-arm64.tar.gz"
  cat > "$payload/myeasytoolkit" <<CLI
#!/usr/bin/env bash
case "\$1" in
  --version) echo 'myeasytoolkit $version' ;;
  update) [[ "\$2" == --channel ]] && printf '%s\\n' "\$3" > "\$SELECTED_CHANNEL" ;;
  *) echo installed ;;
esac
CLI
  chmod +x "$payload/myeasytoolkit"
  tar -czf "$archive" -C "$payload" myeasytoolkit
  if command -v sha256sum >/dev/null; then
    sha256sum "$archive" > "$archive.sha256"
  else
    shasum -a 256 "$archive" > "$archive.sha256"
  fi
}
fixture latest 0.1.8
fixture test 0.1.9-test.123
export FIXTURE="$work_dir/fixture" MET_INSTALL_DIR="$work_dir/home/.local/bin" PATH="$work_dir/bin:$PATH"
export SELECTED_CHANNEL="$work_dir/home/update-channel"

# Dernière ligne affichée par l'installateur pour une langue du terminal.
installer_says() {
  LC_ALL="$1" bash installers/install.sh 2>&1 | grep -v setlocale | grep -F -- "$2"
}
installer_says fr_FR.UTF-8 'Installation terminée : '
installer_says en_US.UTF-8 'Installed: '
installer_says de_DE.UTF-8 'Installed: '
[[ "$("$MET_INSTALL_DIR/myeasytoolkit")" == installed ]]
test ! -e "$SELECTED_CHANNEL"
bash installers/install.sh --channel test
[[ "$("$MET_INSTALL_DIR/myeasytoolkit" --version)" == 'myeasytoolkit 0.1.9-test.123' ]]
[[ "$(cat "$SELECTED_CHANNEL")" == test ]]
bash installers/install.sh --channel stable
[[ "$("$MET_INSTALL_DIR/myeasytoolkit" --version)" == 'myeasytoolkit 0.1.9-test.123' ]]
[[ "$(cat "$SELECTED_CHANNEL")" == stable ]]
if bash installers/install.sh --channel other; then
  echo 'An unknown channel was accepted.' >&2
  exit 1
fi
fixture latest 0.1.9-test.124
if bash installers/install.sh; then
  echo 'A pre-release was accepted on stable.' >&2
  exit 1
fi
printf 'wrong checksum\n' > "$FIXTURE/latest/myeasytoolkit-darwin-arm64.tar.gz.sha256"
if bash installers/install.sh; then
  echo 'Une somme de contrôle invalide aurait dû faire échouer l installation.' >&2
  exit 1
fi
# pipefail transmettrait l'échec attendu de l'installateur.
set +o pipefail
installer_says fr_FR.UTF-8 'Somme de contrôle invalide.'
installer_says en_US.UTF-8 'Invalid checksum.'
set -o pipefail

# The APT scenarios mutate only the filesystem of a disposable Linux container.
if [[ "$host_os" == Linux ]]; then
  bash tests/apt-maintenance.sh
fi
