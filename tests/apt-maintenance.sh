#!/usr/bin/env bash
set -euo pipefail

# One-off live verification through the existing GitHub Actions shell job.
docker run --rm --init -i debian:13-slim bash -euo pipefail -s <<'DEBIAN'
source /etc/os-release
test "$ID" = debian
test "$VERSION_ID" = 13
printf '%s\n' "$PRETTY_NAME"
export DEBIAN_FRONTEND=noninteractive
apt-get -qq update
apt-get -qq install -y --no-install-recommends ca-certificates curl python3 sudo
test -x /usr/bin/sqv
test -z "$(command -v gpgv)"
test ! -e /usr/bin/myeasytoolkit
echo 'gpgv absent avant installation.'

useradd --create-home --shell /bin/bash met-test
printf '%s\n' 'met-test ALL=(root) NOPASSWD: /usr/bin/python3' > /etc/sudoers.d/met-test
chmod 0440 /etc/sudoers.d/met-test
runuser -u met-test -- bash -o pipefail -c 'curl -fsSL https://myeasytoolkit.com/install.sh | bash'

test -z "$(command -v gpgv)"
version="$(runuser -u met-test -- myeasytoolkit --version)"
printf '%s\n' "$version"
test "$version" = 'myeasytoolkit 0.1.8'
for package in myeasytoolkit myeasytoolkit-archive-keyring; do
  status="$(dpkg-query -W -f='${Status} ${Version}' "$package")"
  printf '%s : %s\n' "$package" "$status"
  test "$status" = 'install ok installed 0.1.8'
done
arch="$(dpkg --print-architecture)"
grep -Fx "deb [arch=$arch signed-by=/usr/share/keyrings/myeasytoolkit-archive-keyring.gpg] https://packages.myeasytoolkit.com/apt stable main" \
  /etc/apt/sources.list.d/myeasytoolkit.list
echo 'gpgv absent après installation.'
DEBIAN
