#!/usr/bin/env bash
set -euo pipefail
host_os="$(uname -s)"
work_dir="$(mktemp -d)"
trap 'rm -rf "$work_dir"' EXIT
mkdir -p "$work_dir/bin" "$work_dir/fixture" "$work_dir/payload" "$work_dir/home"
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
cp "$FIXTURE/${url##*/}" "$out"
MOCK
chmod +x "$work_dir/bin/uname" "$work_dir/bin/curl"
printf '#!/usr/bin/env bash\nprintf "installed\\n"\n' > "$work_dir/payload/myeasytoolkit"
tar -czf "$work_dir/fixture/myeasytoolkit-darwin-arm64.tar.gz" -C "$work_dir/payload" myeasytoolkit
sha256sum "$work_dir/fixture/myeasytoolkit-darwin-arm64.tar.gz" > "$work_dir/fixture/myeasytoolkit-darwin-arm64.tar.gz.sha256"
export FIXTURE="$work_dir/fixture" MET_INSTALL_DIR="$work_dir/home/.local/bin" PATH="$work_dir/bin:$PATH"

# Dernière ligne affichée par l'installateur pour une langue du terminal.
installer_says() {
  LC_ALL="$1" bash installers/install.sh 2>&1 | grep -v setlocale | grep -F -- "$2"
}
installer_says fr_FR.UTF-8 'Installation terminée : '
installer_says en_US.UTF-8 'Installed: '
installer_says de_DE.UTF-8 'Installed: '
[[ "$("$MET_INSTALL_DIR/myeasytoolkit")" == installed ]]
printf 'wrong checksum\n' > "$FIXTURE/myeasytoolkit-darwin-arm64.tar.gz.sha256"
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
