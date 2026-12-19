#!/usr/bin/env bash
set -euo pipefail

script_dir="$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)"

if [[ $# -ne 3 && $# -ne 4 ]]; then
  echo "Usage: $0 PACKAGES_DIR OUTPUT_DIR SIGNING_KEY_FINGERPRINT [KEYRING_DEB]" >&2
  exit 2
fi
packages_dir="$1"
output_dir="$2"
signing_key="$3"
suite="${MET_APT_SUITE:-stable}"
signing_subkey="${MET_APT_SIGNING_SUBKEY:-}"
case "$suite" in stable|test|testing) ;; *) echo 'Canal APT invalide : utiliser stable ou test.' >&2; exit 1 ;; esac
if [[ -e "$output_dir" ]]; then
  echo "Le répertoire de sortie existe déjà : $output_dir" >&2
  exit 1
fi
if [[ ! "$signing_key" =~ ^[A-Fa-f0-9]{40}$ ]]; then
  echo 'Indiquez une empreinte OpenPGP complète de 40 caractères.' >&2
  exit 1
fi
if [[ -n "$signing_subkey" ]]; then
  [[ "$signing_subkey" =~ ^[A-F0-9]{40}$ ]] || { echo 'Empreinte de sous-clé invalide.' >&2; exit 1; }
  if ! gpg --batch --with-colons --with-fingerprint --with-subkey-fingerprint --list-keys "$signing_key" |
    awk -F: -v expected="$signing_subkey" '$1 == "sub" { subkey=1; next } subkey && $1 == "fpr" { if ($10 == expected) found=1; subkey=0 } END { exit !found }'; then
    echo 'La sous-clé ne correspond pas à la clé principale du dépôt.' >&2; exit 1
  fi
  sign_args=(--batch --yes --local-user "$signing_subkey!")
else
  [[ "$suite" == stable ]] || { echo 'Le canal de test exige une sous-clé de signature explicite.' >&2; exit 1; }
  if ! gpg --batch --with-colons --list-secret-keys "$signing_key" |
    awk -F: '$1 == "ssb" && index($12, "s") && $15 != "#" { n++ } END { exit (n > 1) }'; then
    echo 'Plusieurs sous-clés de signature disponibles : sélectionnez explicitement MET_APT_SIGNING_SUBKEY.' >&2; exit 1
  fi
  sign_args=(--batch --yes --local-user "$signing_key")
fi
if [[ -n "${MET_GPG_PASSPHRASE_FILE:-}" ]]; then
  sign_args+=(--pinentry-mode loopback --passphrase-file "$MET_GPG_PASSPHRASE_FILE")
fi
shopt -s nullglob
packages=("$packages_dir"/*.deb)
if [[ ${#packages[@]} -eq 0 ]]; then
  echo 'Aucun paquet Debian trouvé.' >&2
  exit 1
fi
for package in "${packages[@]}"; do
  if [[ "$(dpkg-deb -f "$package" Package)" != myeasytoolkit ]]; then
    echo "Paquet inattendu : $package" >&2
    exit 1
  fi
  case "$(dpkg-deb -f "$package" Architecture)" in
    amd64|arm64) ;;
    *) echo "Architecture inattendue : $package" >&2; exit 1 ;;
  esac
done
mkdir -p "$output_dir/pool/main/m/myeasytoolkit" "$output_dir/dists/$suite/main/binary-amd64" "$output_dir/dists/$suite/main/binary-arm64"
cp "${packages[@]}" "$output_dir/pool/main/m/myeasytoolkit/"
if [[ $# -eq 4 ]]; then
  keyring_deb="$4"
  [[ -f "$keyring_deb" && "$(dpkg-deb -f "$keyring_deb" Package)" == myeasytoolkit-archive-keyring && "$(dpkg-deb -f "$keyring_deb" Architecture)" == all ]] || { echo 'Paquet de clés invalide.' >&2; exit 1; }
  mkdir -p "$output_dir/pool/main/m/myeasytoolkit-archive-keyring"
  cp "$keyring_deb" "$output_dir/pool/main/m/myeasytoolkit-archive-keyring/"
fi
if [[ "$suite" == stable ]]; then
  for changelog in "$script_dir"/changelogs/*_changelog; do
    filename="${changelog##*/}"
    if [[ ! "$filename" =~ ^(myeasytoolkit(-archive-keyring)?)_([0-9][A-Za-z0-9.+~-]{0,100})_changelog$ ]]; then
      echo "Nom de changelog APT invalide : $filename" >&2
      exit 1
    fi
    source_name="${BASH_REMATCH[1]}"
    version="${BASH_REMATCH[3]}"
    if ! IFS= read -r header < "$changelog" || [[ "$header" != "$source_name ($version) "* ]]; then
      echo "En-tête de changelog APT invalide : $filename" >&2
      exit 1
    fi
    install -d "$output_dir/changelogs/main/m/$source_name"
    install -m 644 "$changelog" "$output_dir/changelogs/main/m/$source_name/$filename"
  done
fi
(
  cd "$output_dir"
  for arch in amd64 arm64; do
    dpkg-scanpackages --multiversion --arch "$arch" pool /dev/null > "dists/$suite/main/binary-$arch/Packages"
    gzip -n -c "dists/$suite/main/binary-$arch/Packages" > "dists/$suite/main/binary-$arch/Packages.gz"
  done
  release_date=()
  if [[ -n "${MET_APT_RELEASE_DATE:-}" ]]; then
    release_date=(-o "APT::FTPArchive::Release::Date=$MET_APT_RELEASE_DATE")
  fi
  release_metadata="$(apt-ftparchive "${release_date[@]}" -o APT::FTPArchive::Release::Origin=MyEasyToolkit \
      -o APT::FTPArchive::Release::Label=MyEasyToolkit \
      -o "APT::FTPArchive::Release::Suite=$suite" \
      -o "APT::FTPArchive::Release::Codename=$suite" \
      -o 'APT::FTPArchive::Release::Architectures=amd64 arm64' \
      -o APT::FTPArchive::Release::Components=main \
      release "dists/$suite")"
  {
    # Some apt-ftparchive versions ignore Changelogs in their configuration.
    if [[ "$suite" == stable ]]; then
      printf '%s\n' 'Changelogs: https://packages.myeasytoolkit.com/apt/changelogs/@CHANGEPATH@_changelog'
    fi
    printf '%s\n' "$release_metadata"
  } > "dists/$suite/Release"
  gpg "${sign_args[@]}" --clearsign --output "dists/$suite/InRelease" "dists/$suite/Release"
  gpg "${sign_args[@]}" --armor --detach-sign --output "dists/$suite/Release.gpg" "dists/$suite/Release"
  actual_signer="$(gpg --batch --status-fd 1 --verify "dists/$suite/InRelease" 2>/dev/null | awk '$1 == "[GNUPG:]" && $2 == "VALIDSIG" { print $3 }')"
  [[ "$actual_signer" =~ ^[A-F0-9]{40}$ ]] || { echo 'Signataire du dépôt non identifié.' >&2; exit 1; }
  if [[ -n "$signing_subkey" && "$actual_signer" != "$signing_subkey" ]]; then
    echo 'La signature ne correspond pas à la sous-clé sélectionnée.' >&2; exit 1
  fi
  # Exporter la clé principale et uniquement la sous-clé effectivement utilisée.
  gpg --batch --export "$actual_signer!" > myeasytoolkit-archive-keyring.gpg
  test -s myeasytoolkit-archive-keyring.gpg
)
