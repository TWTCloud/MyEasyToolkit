#!/usr/bin/env python3
"""Calculate the distribution version of a first-parent revision."""

import json
import re
import subprocess
import sys
import tomllib


def git(*arguments):
    return subprocess.check_output(['git', *arguments], text=True).strip()


def cargo_version(revision):
    version = tomllib.loads(git('show', f'{revision}:Cargo.toml'))['package']['version']
    if not re.fullmatch(r'(0|[1-9][0-9]*)\.(0|[1-9][0-9]*)\.(0|[1-9][0-9]*)', version):
        raise ValueError(f'Version Cargo finale attendue pour {revision}: {version}')
    return version, tuple(map(int, version.split('.')))


def distribution_version(revision):
    revision = git('rev-parse', '--verify', f'{revision}^{{commit}}')
    current, numbers = cargo_version(revision)
    _, parent = cargo_version(f'{revision}^1')
    sequence = int(git('rev-list', '--first-parent', '--count', revision))
    if numbers < parent:
        raise ValueError(f'La version Cargo de {revision} a diminué.')
    candidate = numbers > parent
    version = debian_version = current
    if not candidate:
        major, minor, patch = numbers
        base = f'{major}.{minor}.{patch + 1}'
        version = f'{base}-test.{sequence}'
        debian_version = f'{base}~test.{sequence}'
    return dict(revision=revision, version=version, debian_version=debian_version,
                candidate=candidate, sequence=sequence)


if __name__ == '__main__':
    if len(sys.argv) != 2 or not re.fullmatch(r'[0-9a-f]{40}', sys.argv[1]):
        raise SystemExit('Usage: distribution-version.py REVISION')
    try:
        print(json.dumps(distribution_version(sys.argv[1])))
    except (ValueError, KeyError, subprocess.CalledProcessError) as error:
        raise SystemExit(str(error)) from error
