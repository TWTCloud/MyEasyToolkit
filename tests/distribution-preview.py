"""Exercise the two channel layouts and compare a candidate's public bytes."""

import hashlib
import json
import shutil
import subprocess
import sys
from pathlib import Path


def files(directory):
    return {path.relative_to(directory): hashlib.sha256(path.read_bytes()).hexdigest()
            for path in directory.rglob('*') if path.is_file()}


def verify_update(stage, expected):
    release = stage / 'releases/latest'
    manifest = json.loads((release / 'manifest.json').read_text())
    assert manifest['schema'] == 1 and manifest['version'] == expected
    assert len(manifest['artifacts']) == 6
    key = (stage / 'update-signing-keys.pub').read_text().strip()
    for name in ('manifest.json', *manifest['artifacts']):
        subprocess.run(['minisign', '-Vqm', str(release / name), '-P', key], check=True)
    for name, metadata in manifest['artifacts'].items():
        file = release / name
        assert file.stat().st_size == metadata['size']
        assert hashlib.sha256(file.read_bytes()).hexdigest() == metadata['sha256']


def verify_apt(stage, suite, key_filename, version):
    index = stage / 'apt/dists' / suite
    key = stage / 'apt' / key_filename
    subprocess.run(['gpgv', '--keyring', str(key), str(index / 'InRelease')], check=True)
    subprocess.run(['gpgv', '--keyring', str(key), str(index / 'Release.gpg'), str(index / 'Release')], check=True)
    assert f'Suite: {suite}\n' in (index / 'Release').read_text()
    for arch in ('amd64', 'arm64'):
        packages = (index / 'main' / f'binary-{arch}' / 'Packages').read_text()
        assert f'Version: {version}\n' in packages
        if suite == 'test':
            assert 'Package: myeasytoolkit-archive-keyring\n' not in packages


work = Path(sys.argv[1])
daily, candidate = work / 'daily', work / 'candidate'
test_key = 'myeasytoolkit-test-keyring.gpg'
stable_key = 'myeasytoolkit-archive-keyring.gpg'
for stage, version, debian_version in ((daily, '9.8.8-test.3', '9.8.8~test.3'), (candidate, '9.8.7', '9.8.7')):
    verify_update(stage, version)
    verify_apt(stage, 'test', test_key, debian_version)
verify_apt(candidate, 'stable', stable_key, '9.8.7')
for suite, other_key in (('stable', test_key), ('test', stable_key)):
    result = subprocess.run(['gpgv', '--keyring', str(candidate / 'apt' / other_key),
                             str(candidate / 'apt/dists' / suite / 'InRelease')],
                            capture_output=True)
    assert result.returncode != 0, f'{suite} accepted the other channel’s signature key'
assert not (daily / 'apt/dists/stable').exists()

site = work / 'site'
stable = site / 'releases/latest'
stable.mkdir(parents=True)
(stable / 'legacy-archive').write_text('fixture stable')
old_stable = files(stable)
test = site / 'releases/test'
candidate_test = test / '9.8.7'
shutil.copytree(candidate / 'releases/latest', candidate_test)
shutil.copytree(candidate / 'apt/dists/stable', candidate_test / 'apt/dists/stable')
shutil.copytree(daily / 'releases/latest', test, dirs_exist_ok=True)
shutil.copytree(daily / 'apt/dists/test', site / 'apt/dists/test')
assert files(stable) == old_stable
candidate_bytes = files(candidate_test)
assert all(candidate_bytes[path] == sha for path, sha in files(candidate / 'releases/latest').items())
shutil.rmtree(stable)
shutil.copytree(candidate_test, stable, ignore=shutil.ignore_patterns('apt'))
shutil.copytree(candidate_test / 'apt/dists/stable', site / 'apt/dists/stable')
assert files(stable) == files(candidate / 'releases/latest')
assert files(site / 'apt/dists/stable') == files(candidate / 'apt/dists/stable')
assert files(candidate_test) == candidate_bytes
