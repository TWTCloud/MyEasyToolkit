#!/usr/bin/env bash
set -euo pipefail

if [[ $# -ne 3 && $# -ne 6 ]]; then
  echo "Usage: $0 ARTIFACTS_DIR OUTPUT_DIR SIGNING_KEY_FINGERPRINT [PUBLIC_KEYRING FINGERPRINTS_CSV KEYRING_VERSION]" >&2
  exit 2
fi
artifacts_dir="$1"
output_dir="$2"
fingerprint="$3"
if [[ -e "$output_dir" ]]; then echo "Le répertoire de sortie existe déjà : $output_dir" >&2; exit 1; fi
if [[ ! "$fingerprint" =~ ^[A-F0-9]{40}$ ]]; then echo 'Empreinte invalide.' >&2; exit 1; fi
files=(
  myeasytoolkit-darwin-amd64.tar.gz
  myeasytoolkit-darwin-arm64.tar.gz
  myeasytoolkit-linux-amd64.tar.gz
  myeasytoolkit-linux-arm64.tar.gz
  myeasytoolkit-windows-amd64.exe
  myeasytoolkit-windows-arm64.exe
)
for file in "${files[@]}"; do
  if [[ ! -f "$artifacts_dir/$file" ]]; then echo "Fichier manquant : $file" >&2; exit 1; fi
done
shopt -s nullglob
packages=("$artifacts_dir"/*.deb)
declare -A packages_by_arch=()
version=''
for package in "${packages[@]}"; do
  [[ "$(dpkg-deb -f "$package" Package)" == myeasytoolkit ]] || { echo 'Paquet Debian inattendu.' >&2; exit 1; }
  arch="$(dpkg-deb -f "$package" Architecture)"
  case "$arch" in amd64|arm64) ;; *) echo 'Architecture Debian inattendue.' >&2; exit 1 ;; esac
  [[ -z "${packages_by_arch[$arch]:-}" ]] || { echo "Plusieurs paquets pour $arch." >&2; exit 1; }
  package_version="$(dpkg-deb -f "$package" Version)"
  [[ -z "$version" || "$version" == "$package_version" ]] || { echo 'Versions Debian incohérentes.' >&2; exit 1; }
  version="$package_version"
  packages_by_arch[$arch]="$package"
done
for arch in amd64 arm64; do
  [[ -n "${packages_by_arch[$arch]:-}" ]] || { echo "Paquet $arch manquant." >&2; exit 1; }
done
mkdir -p "$output_dir/releases/latest"
for file in "${files[@]}"; do
  cp "$artifacts_dir/$file" "$output_dir/releases/latest/$file"
  (cd "$output_dir/releases/latest" && sha256sum "$file" > "$file.sha256")
done
repo_root="$(cd "$(dirname "${BASH_SOURCE[0]}")/.." && pwd)"
install -m 644 "$repo_root/LICENSE" "$repo_root/THIRD-PARTY.md" "$output_dir/releases/latest/"
if [[ -n "${MET_SOURCE_URL:-}" ]]; then
  printf '%s\n' "$MET_SOURCE_URL" > "$output_dir/releases/latest/SOURCE.txt"
fi
keyring_work="$(mktemp -d)"
trap 'rm -rf "$keyring_work"' EXIT
if [[ $# -eq 6 ]]; then
  cp "$4" "$keyring_work/public.gpg"
  keyring_fingerprints="$5"
  keyring_version="$6"
else
  gpg --batch --export "$fingerprint" > "$keyring_work/public.gpg"
  keyring_fingerprints="$fingerprint"
  keyring_version="$version"
fi
case ",$keyring_fingerprints," in
  *",$fingerprint,"*) ;;
  *) echo 'La clé de signature doit être présente dans le paquet de clés.' >&2; exit 1 ;;
esac
MET_APT_SUITE=stable bash packaging/build-apt-repository.sh "$artifacts_dir" "$keyring_work/probe" "$fingerprint"
apt_keyring="$keyring_work/probe/myeasytoolkit-archive-keyring.gpg"
signer="$(gpgv --status-fd 1 --keyring "$apt_keyring" "$keyring_work/probe/dists/stable/InRelease" 2>/dev/null | awk '$1 == "[GNUPG:]" && $2 == "VALIDSIG" { print $3 }')"
[[ "$signer" =~ ^[A-F0-9]{40}$ ]] || { echo 'Empreinte du signataire APT invalide.' >&2; exit 1; }
allowed_subkeys="${MET_APT_ALLOWED_SUBKEYS:-$signer}"
[[ "$allowed_subkeys" =~ ^[A-F0-9]{40}(,[A-F0-9]{40})*$ ]] || { echo 'Liste de signataires autorisés invalide.' >&2; exit 1; }
case ",$allowed_subkeys," in *",$signer,"*) ;; *) echo 'Le signataire courant doit être autorisé.' >&2; exit 1 ;; esac
mkdir -m 700 "$keyring_work/public-home"
LC_ALL=C gpg --homedir "$keyring_work/public-home" --batch --list-packets "$keyring_work/public.gpg" > "$keyring_work/public-packets"
if grep -Eq '^:secret (sub )?key packet:' "$keyring_work/public-packets"; then
  echo 'Le trousseau de publication ne doit pas contenir de clé privée.' >&2; exit 1
fi
gpg --homedir "$keyring_work/public-home" --batch --import "$keyring_work/public.gpg"
gpg --homedir "$keyring_work/public-home" --batch --with-colons --with-fingerprint --with-subkey-fingerprint --list-keys > "$keyring_work/public-info"
IFS=, read -r -a allowed <<< "$allowed_subkeys"
export_args=()
for allowed_key in "${allowed[@]}"; do
  awk -F: -v expected="$allowed_key" '$1 == "fpr" && $10 == expected { found=1 } END { exit !found }' "$keyring_work/public-info" || { echo 'Signataire autorisé absent du trousseau.' >&2; exit 1; }
  export_args+=("$allowed_key!")
done
# Les clés principales indépendantes capables de signer peuvent assurer une
# transition entre deux certificats ; leurs empreintes sont déclarées en entrée.
IFS=, read -r -a primary_keys <<< "$keyring_fingerprints"
for primary_key in "${primary_keys[@]}"; do
  if gpg --homedir "$keyring_work/public-home" --batch --with-colons --list-keys "$primary_key" | awk -F: '$1 == "pub" && index($12, "s") { found=1 } END { exit !found }'; then
    export_args+=("$primary_key!")
  fi
done
gpg --homedir "$keyring_work/public-home" --batch --export "${export_args[@]}" > "$keyring_work/filtered.gpg"
gpgv --keyring "$keyring_work/filtered.gpg" "$keyring_work/probe/dists/stable/InRelease"
(cd "$keyring_work" && bash "$repo_root/packaging/build-archive-keyring-deb.sh" filtered.gpg "$keyring_fingerprints" "$keyring_version")
MET_APT_SUITE=stable bash packaging/build-apt-repository.sh "$artifacts_dir" "$output_dir/apt" "$fingerprint" "$keyring_work/dist/keyring/myeasytoolkit-archive-keyring_${keyring_version}_all.deb"
sign_args=(--batch --yes --local-user "$signer!")
if [[ -n "${MET_GPG_PASSPHRASE_FILE:-}" ]]; then
  sign_args+=(--pinentry-mode loopback --passphrase-file "$MET_GPG_PASSPHRASE_FILE")
fi
for arch in amd64 arm64; do
  asset="$output_dir/releases/latest/myeasytoolkit-linux-$arch.deb"
  cp "${packages_by_arch[$arch]}" "$asset"
  gpg "${sign_args[@]}" --armor --detach-sign --output "$asset.asc" "$asset"
  gpgv --keyring "$output_dir/apt/myeasytoolkit-archive-keyring.gpg" "$asset.asc" "$asset"
  (cd "$output_dir/releases/latest" && sha256sum "$(basename "$asset")" > "$(basename "$asset").sha256")
done
# Embed the same maintenance code in each public command. All three scripts
# travel with the signed repository and its public keyring in the release bundle.
key_hash="$(sha256sum "$output_dir/apt/myeasytoolkit-archive-keyring.gpg" | cut -d ' ' -f1)"
binary_hashes=()
readme_hashes=()
for arch in amd64 arm64; do
  dpkg-deb -x "${packages_by_arch[$arch]}" "$keyring_work/payload-$arch"
  if [[ -e "$keyring_work/payload-$arch/usr/bin/myeasytoolkit" ]]; then
    binary_hashes+=("$(sha256sum "$keyring_work/payload-$arch/usr/bin/myeasytoolkit" | cut -d ' ' -f1)")
  fi
  if [[ -e "$keyring_work/payload-$arch/usr/share/doc/myeasytoolkit/README.md" ]]; then
    readme_hashes+=("$(sha256sum "$keyring_work/payload-$arch/usr/share/doc/myeasytoolkit/README.md" | cut -d ' ' -f1)")
  fi
done
render_installer() {
  local mode="$1"
  local destination="$2"
  local IFS=,
  sed -e "s/__APT_MODE__/$mode/" \
    -e "s/__APT_KEY_SHA256__/$key_hash/" \
    -e "s/__APT_TEST_KEY_SHA256__/${MET_APT_TEST_KEY_SHA256:-__APT_TEST_KEY_SHA256__}/" \
    -e "s/__APT_BINARY_SHA256__/${binary_hashes[*]}/" -e "s/__APT_README_SHA256__/${readme_hashes[*]}/" \
    -e "/^__APT_MAINTENANCE__$/r installers/apt-maintenance.py" -e '/^__APT_MAINTENANCE__$/d' \
    installers/install.sh > "$destination"
  chmod 644 "$destination"
}
render_installer install "$output_dir/install.sh"
render_installer repair "$output_dir/releases/repair.sh"
render_installer uninstall "$output_dir/releases/uninstall.sh"
cp installers/install.ps1 "$output_dir/install.ps1"
cat > "$output_dir/_headers" <<'HEADERS'
/install.sh
  Content-Type: text/plain; charset=utf-8
  X-Content-Type-Options: nosniff
/repair.sh
  Content-Type: text/plain; charset=utf-8
  X-Content-Type-Options: nosniff
/uninstall.sh
  Content-Type: text/plain; charset=utf-8
  X-Content-Type-Options: nosniff
/releases/repair.sh
  Content-Type: text/plain; charset=utf-8
  X-Content-Type-Options: nosniff
/releases/uninstall.sh
  Content-Type: text/plain; charset=utf-8
  X-Content-Type-Options: nosniff
/install.ps1
  Content-Type: text/plain; charset=utf-8
  X-Content-Type-Options: nosniff
HEADERS
chmod 644 "$output_dir/install.sh" "$output_dir/install.ps1"
