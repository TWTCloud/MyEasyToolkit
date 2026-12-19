"""Maintain the dedicated APT installation of MyEasyToolkit."""

import contextlib
import fcntl
from fnmatch import fnmatchcase
import hashlib
import json
import os
from pathlib import Path
import pwd
import re
import shlex
import shutil
import signal
import stat
import subprocess
import sys
import tempfile


APP = 'myeasytoolkit'
RING = 'myeasytoolkit-archive-keyring'
SOURCE = Path('/etc/apt/sources.list.d/myeasytoolkit.list')
KEY = Path('/usr/share/keyrings/myeasytoolkit-archive-keyring.gpg')
TEST_KEY = KEY.with_name('myeasytoolkit-test-keyring.gpg')
BINARY = Path('/usr/bin/myeasytoolkit')
README = Path('/usr/share/doc/myeasytoolkit/README.md')
PACKAGE_DOCS = (README, README.with_name('copyright'), README.with_name('THIRD-PARTY.md'),
                README.with_name('SOURCE.txt'))
JOURNAL = Path('/var/lib/myeasytoolkit-apt-removal.json')
STATUS = Path('/var/lib/dpkg/status')
LISTS = Path('/var/lib/apt/lists')
ARCHIVES = Path('/var/cache/apt/archives')
MAX_AGE_SECONDS = 90 * 24 * 60 * 60
ENV = {'PATH': '/usr/sbin:/usr/bin:/sbin:/bin', 'LC_ALL': 'C'}
# These packages have no application state or maintainer scripts to clean up.
PAYLOAD = {BINARY: APP, README: APP, KEY: RING}


def speaks_french(variables):
    """The terminal chooses the language; without any, English. sudo keeps these variables."""
    names = ('LC_ALL', 'LC_MESSAGES', 'LANG')
    locale = next((variables[name] for name in names if variables.get(name)), '')
    return re.split('[_.@-]', locale)[0] == 'fr'


FRENCH = speaks_french(os.environ)


def text(french, english):
    return french if FRENCH else english


def fail(french, english, detail=''):
    raise RuntimeError(f'{text(french, english)} {detail}'.rstrip())


def run(*args, capture=False, check=True, env=None, **options):
    return subprocess.run(
        [str(arg) for arg in args], check=check, text=True, env=env or ENV,
        stdout=subprocess.PIPE if capture else None, **options,
    )


def output(*args, **options):
    return run(*args, capture=True, **options).stdout.strip()


def mounts():
    return {
        Path(re.sub(r'\\([0-7]{3})', lambda match: chr(int(match[1], 8)), line.split()[4]))
        for line in Path('/proc/self/mountinfo').read_text().splitlines()
    }


def inspect(path, *, directory=False):
    """Accept only root-controlled regular files and real parent directories."""
    for parent in reversed(path.parents):
        info = parent.lstat()
        if not stat.S_ISDIR(info.st_mode) or info.st_uid or info.st_mode & 0o022:
            fail('Répertoire parent non sûr ou lien symbolique.',
                 'Unsafe parent directory or symbolic link.', parent)
    try:
        info = path.lstat()
    except FileNotFoundError:
        return None
    valid_type = stat.S_ISDIR if directory else stat.S_ISREG
    if (not valid_type(info.st_mode) or info.st_uid or info.st_mode & 0o022
            or (not directory and info.st_nlink != 1)):
        fail('Type, propriétaire, permissions ou liens inattendus.',
             'Unexpected type, owner, permissions or links.', path)
    return info


def managed_file(path, mounted):
    if path in mounted:
        fail('Point de montage à vérifier.', 'Mount point to check.', path)
    return inspect(path)


def unlink(path):
    with contextlib.suppress(FileNotFoundError):
        path.unlink()


def identity(info):
    return [info.st_dev, info.st_ino, info.st_mode, info.st_uid, info.st_gid,
            info.st_size, info.st_mtime_ns, info.st_ctime_ns]


def digest(path):
    sha = hashlib.sha256()
    with path.open('rb') as source:
        for chunk in iter(lambda: source.read(65536), b''):
            sha.update(chunk)
    return sha.hexdigest()


def private_lock(path, flock):
    inspect(path)
    fd = os.open(str(path), os.O_WRONLY | os.O_CREAT | os.O_NOFOLLOW, 0o600)
    lock = fcntl.flock if flock else fcntl.lockf
    try:
        lock(fd, fcntl.LOCK_EX | fcntl.LOCK_NB)
    except OSError:
        os.close(fd)
        fail('Une opération est déjà en cours.', 'Another operation is already running.', path)
    return os.fdopen(fd, 'wb')


def sources_and_config():
    defaults = {
        'ROOT': ('RootDir', '/'),
        'CONF': ('Dir::Etc::sourcelist/f', '/etc/apt/sources.list'),
        'PARTS': ('Dir::Etc::sourceparts/d', str(SOURCE.parent)),
        'TRUST': ('Dir::Etc::trusted/f', '/etc/apt/trusted.gpg'),
        'KEYS': ('Dir::Etc::trustedparts/d', '/etc/apt/trusted.gpg.d'),
        'STATUS': ('Dir::State::status/f', str(STATUS)),
        'LISTS': ('Dir::State::lists/d', str(LISTS)),
        'ARCHIVES': ('Dir::Cache::archives/d', str(ARCHIVES)),
    }
    args = [arg for name, (option, _) in defaults.items() for arg in (name, option)]
    settings = dict(line.rstrip(';').split('=', 1) for line in output(
        'apt-config', 'shell', *args,
    ).splitlines())
    for name, (_, expected) in defaults.items():
        value = shlex.split(settings.get(name, shlex.quote(expected)))[0]
        if Path(value) != Path(expected):
            fail('Configuration APT non standard à vérifier.',
                 'Non-standard APT configuration to check.', f'{name}={value}')
    if not inspect(SOURCE.parent, directory=True):
        fail('Répertoire de sources APT absent.', 'Missing APT sources directory.', SOURCE.parent)
    return [Path(defaults['CONF'][1]), *SOURCE.parent.glob('*.list'),
            *SOURCE.parent.glob('*.sources')]


def check_owner(path, package=None):
    result = run('dpkg-query', '-S', path, capture=True, stderr=subprocess.PIPE, check=False)
    if result.returncode == 1 and not result.stdout:
        return False
    owners = result.stdout.splitlines()
    if result.returncode or len(owners) != 1 or package is None or not re.fullmatch(
        re.escape(package) + r'(?::[a-z0-9-]+)?: ' + re.escape(str(path)), owners[0],
    ):
        fail('Fichier déclaré par un autre paquet ou détourné.',
             'File owned by another package or diverted.', path)
    return True


def source_line(repo, arch, key, suite='stable'):
    return f'deb [arch={arch} signed-by={key}] {repo} {suite} main\n'


def configured_suite(repo):
    # The first stable releases did not specify an architecture.
    active = [line.split('#', 1)[0].strip() for line in SOURCE.read_text().splitlines()]
    active = [line for line in active if line]
    if len(active) == 1:
        for suite, key in (('stable', KEY), ('test', TEST_KEY)):
            expected = (r'deb\s+\[(?:arch=(?:amd64|arm64)\s+)?signed-by='
                        + re.escape(str(key)) + r'\]\s+' + re.escape(repo)
                        + rf'/?\s+{suite}\s+main')
            if re.fullmatch(expected, active[0]):
                return suite
    fail('Source APT dédiée à vérifier.', 'Dedicated APT source to check.', SOURCE)


def configuration(repo):
    mounted = mounts()
    if SOURCE.parent in mounted or KEY.parent in mounted:
        fail('Un répertoire de configuration APT est monté séparément.',
             'An APT configuration directory is mounted separately.')
    source = managed_file(SOURCE, mounted)
    key = managed_file(KEY, mounted)
    test_key = managed_file(TEST_KEY, mounted)
    check_owner(SOURCE)
    check_owner(KEY, RING)
    check_owner(TEST_KEY)
    if source:
        configured_suite(repo)
    for path in sources_and_config():
        if path == SOURCE:
            continue
        info = inspect(path)
        if info is None:
            continue
        if info.st_size > 1024 * 1024:
            fail('Source APT trop volumineuse pour être vérifiée.',
                 'APT source too large to be checked.', path)
        data = '\n'.join(line.split('#', 1)[0] for line in path.read_text().splitlines())
        host = re.escape(repo.split('/')[2])
        if re.search(r'https?://' + host + r'(?::[0-9]+)?/apt(?=[/\s]|$)(?!/[\w.-])',
                     data, re.I):
            fail('Une autre source utilise le dépôt MyEasyToolkit.',
                 'Another source uses the MyEasyToolkit repository.', path)
        for name in re.findall(r'''(?<![\w:/])(/[^\s\[\](),"';=]+)''', data):
            if Path(name).resolve() in (KEY, TEST_KEY, SOURCE):
                fail('Une autre source référence le trousseau ou la source.',
                     'Another source refers to the keyring or to the source.', path)
        if re.search(r'signed-by[^\n]*[\\%]', data, re.I):
            fail('Référence APT ambiguë.', 'Ambiguous APT reference.', path)
    trusted = Path('/etc/apt/trusted.gpg')
    trusted_parts = Path('/etc/apt/trusted.gpg.d')
    aliases = [trusted]
    if inspect(trusted_parts, directory=True):
        aliases.extend(trusted_parts.glob('*'))
    if any(alias.resolve() in (KEY, TEST_KEY) for alias in aliases):
        fail('Le trousseau MyEasyToolkit est référencé dans la confiance APT globale.',
             'The MyEasyToolkit keyring is part of the global APT trust.')
    return {
        path: identity(info) if info else None
        for path, info in ((SOURCE, source), (KEY, key), (TEST_KEY, test_key))
    }


def package_state(package):
    value = output('dpkg-query', '-W', '-f=${db:Status-Abbrev}\t${Version}', package,
                   stderr=subprocess.DEVNULL, check=False)
    if not value:
        return 'n', ''
    status, _, version = value.partition('\t')
    return ('R' if status[2:3] == 'R' else status[1]), version


def apt_options(source, lists):
    return (
        '-o', f'Dir::Etc::sourcelist={source}', '-o', 'Dir::Etc::sourceparts=-',
        '-o', f'Dir::State::lists={lists}', '-o', 'Dir::Cache::pkgcache=',
        '-o', 'Dir::Cache::srcpkgcache=', '-o', 'APT::Update::Error-Mode=any',
        '-o', 'Acquire::AllowInsecureRepositories=false',
        '-o', 'Acquire::AllowDowngradeToInsecureRepositories=false',
        '-o', 'APT::Get::AllowUnauthenticated=false', '-o', 'Acquire::Check-Date=true',
        '-o', 'Acquire::Check-Valid-Until=true',
        '-o', f'Acquire::Max-ValidTime={MAX_AGE_SECONDS}',
    )


def update_release(work, repo, arch, key, suite='stable'):
    source = work / SOURCE.name
    source.write_text(source_line(repo, arch, key, suite))
    lists = work / 'lists'
    lists.mkdir(mode=0o755)
    options = apt_options(source, lists)
    run('apt-get', *options, 'update')
    if len(list(lists.glob('*_InRelease'))) != 1 or not list(lists.glob(f'*_binary-{arch}_Packages*')):
        fail('Un index APT signé et les listes de paquets sont requis.',
             'A signed APT index and the package lists are required.')
    return options


def fetch_release(work, repo, arch, key_hash, suite='stable'):
    if not re.fullmatch(r'[a-f0-9]{64}', key_hash):
        fail('Somme de contrôle du trousseau officiel manquante dans le lanceur.',
             'The checksum of the official keyring is missing from this script.')
    key = work / (TEST_KEY if suite == 'test' else KEY).name
    run('curl', '-q', '--fail', '--silent', '--show-error', '--location', '--proto', '=https',
        '--proto-redir', '=https', '--max-time', '60', '--max-filesize', '1048576',
        '--output', key, repo + '/' + key.name)
    if digest(key) != key_hash:
        fail('Le trousseau téléchargé diffère du trousseau public officiel.',
             'The downloaded keyring differs from the official public keyring.')
    key.chmod(0o644)
    return update_release(work, repo, arch, key, suite)


def check_keyring(work, repo, arch, key, key_hash):
    if digest(key) != key_hash:
        # A transition keyring may differ from the one already accepted by APT.
        with tempfile.TemporaryDirectory(dir=work) as directory:
            candidate = Path(directory)
            candidate.chmod(0o755)
            update_release(candidate, repo, arch, key)


class ArchiveUnavailable(RuntimeError):
    pass


def latest_version(options, package):
    # Unlike policy's candidate, madison lists versions in the repository even
    # when the local package is newer than every version in the selected suite.
    latest = ''
    for line in output('apt-cache', *options, 'madison', package).splitlines():
        _, version, _ = (field.strip() for field in line.split('|', 2))
        if not latest or run('dpkg', '--compare-versions', version, 'gt', latest, check=False).returncode == 0:
            latest = version
    if not latest:
        raise ArchiveUnavailable(
            text('Version absente du dépôt signé.', 'Version missing from the signed repository.')
            + f' {package}')
    return latest


def download(work, options, package, version, arch):
    with tempfile.TemporaryDirectory(dir=work) as directory:
        folder = Path(directory)
        request = package + ('=' + version if version else '')
        result = run('apt-get', *options, '--print-uris', 'download', request,
                     cwd=folder, capture=True, check=False)
        if result.returncode:
            raise ArchiveUnavailable(
                text('Version absente du dépôt signé.', 'Version missing from the signed repository.')
                + f' {request}')
        uris = result.stdout.strip().splitlines()
        fields = shlex.split(uris[0]) if len(uris) == 1 else []
        if len(fields) != 4 or not re.fullmatch(r'SHA256:[a-f0-9]{64}', fields[3]):
            fail('Somme SHA-256 absente des listes APT.',
                 'SHA-256 checksum missing from the APT lists.', request)
        apt_user = pwd.getpwnam('_apt')
        os.chown(folder, apt_user.pw_uid, apt_user.pw_gid)
        run('apt-get', *options, '-o', 'APT::Sandbox::User=_apt', 'download', request, cwd=folder)
        os.chown(folder, 0, 0)
        files = list(folder.glob('*.deb'))
        if len(files) != 1 or not stat.S_ISREG(files[0].lstat().st_mode):
            fail('Téléchargement APT incomplet.', 'Incomplete APT download.', package)
        archive = work / (package + '.deb')
        shutil.copyfile(files[0], archive)
        if digest(archive) != fields[3].split(':')[1]:
            fail('Somme de contrôle du paquet incorrecte.', 'Wrong package checksum.', package)
        metadata = {field: output('dpkg-deb', '-f', archive, field)
                    for field in ('Package', 'Version', 'Architecture')}
        if (metadata['Package'] != package or (version and metadata['Version'] != version)
                or metadata['Architecture'] != ('all' if package == RING else arch)):
            fail('Archive de paquet inattendue.', 'Unexpected package archive.', package)
        if not version:
            _, installed_version = package_state(package)
            if installed_version and run('dpkg', '--compare-versions', metadata['Version'], 'lt',
                                         installed_version, check=False).returncode == 0:
                fail(f'La version publiée de {package} est antérieure à la version locale.',
                     f'The published version of {package} is older than the local one.')
        return archive


def package_payload(package):
    return [path for path, owner in PAYLOAD.items() if owner == package]


def documentation_excluded(document):
    config = Path('/etc/dpkg')
    snippets = sorted(path for path in (config / 'dpkg.cfg.d').glob('*')
                      if re.fullmatch(r'[0-9A-Za-z_-]+', path.name))
    excluded = False
    # dpkg loads the snippets in order, then the main file. Its last matching
    # path filter wins. The command environment here does not set HOME.
    for path in (*snippets, config / 'dpkg.cfg'):
        if not path.is_file():
            continue
        for line in path.read_text().splitlines():
            rule = re.fullmatch(r'path-(exclude|include)\s*(?:=\s*|\s+)(.+)', line.strip())
            if rule and fnmatchcase(str(document), rule[2].strip("'").strip('"')):
                excluded = rule[1] == 'exclude'
    return excluded


def installed_payload(package):
    paths = package_payload(package)
    if package == APP and not README.exists() and documentation_excluded(README):
        # The CLI and keyring are required regardless of dpkg's path filters.
        paths.remove(README)
    return paths

def verified(package):
    paths = installed_payload(package)
    if any(not path.is_file() or stat.S_IMODE(path.stat().st_mode) != (0o755 if path == BINARY else 0o644)
           for path in paths):
        return False
    # dpkg --verify is silent when neither the package nor its database entry
    # carries checksums. Older MyEasyToolkit packages used this layout.
    sums = run('dpkg-query', '--control-show', package, 'md5sums',
               capture=True, stderr=subprocess.DEVNULL, check=False)
    names = set(re.findall(r'^[a-f0-9]{32}  (.+)$', sums.stdout, re.M))
    if not all(str(path.relative_to('/')) in names for path in paths):
        return False
    problems = output('dpkg', '--verify', package).splitlines()
    excluded_docs = {
        str(path) for path in PACKAGE_DOCS
        if package == APP and not path.exists() and documentation_excluded(path)
    }
    for line in problems:
        if re.match(r'^.{9}\s+c\s', line):
            continue
        missing = re.match(r'^missing\s+(\S+)', line)
        if not missing or missing[1] not in excluded_docs:
            return False
    return True


def archive_payload(work, archive, package):
    extracted = work / ('payload-' + package)
    run('dpkg-deb', '-x', archive, extracted)
    paths = {path: extracted / path.relative_to('/') for path in package_payload(package)}
    for path in paths.values():
        if not path.is_file() or path.is_symlink():
            fail('Fichier attendu absent du paquet signé.',
                 'Expected file missing from the signed package.', path.name)
    return paths


def atomic_write(path, data, mode=0o644, owner=(0, 0)):
    fd, name = tempfile.mkstemp(prefix='.myeasytoolkit-', dir=path.parent)
    try:
        with os.fdopen(fd, 'wb') as stream:
            os.fchown(stream.fileno(), *owner)
            os.fchmod(stream.fileno(), mode)
            stream.write(data)
            stream.flush()
            os.fsync(stream.fileno())
        os.replace(name, path)
        sync_directory(path.parent)
    finally:
        unlink(Path(name))


def sync_directory(path):
    fd = os.open(str(path), os.O_RDONLY | os.O_DIRECTORY)
    try:
        os.fsync(fd)
    finally:
        os.close(fd)


def validate_payload():
    current_mounts = mounts()
    if README.parent in current_mounts:
        fail('Répertoire documentaire monté séparément.',
             'Documentation directory mounted separately.', README.parent)
    for path, package in PAYLOAD.items():
        if path.parent.is_symlink():
            fail('Répertoire de paquet lié.', 'Package directory is a link.', path.parent)
        if path.parent.exists():
            managed_file(path, current_mounts)
        check_owner(path, package)


def maintain(mode, base, key_hash, arch, suite='stable', test_key_hash=''):
    repo = base + '/apt'
    before = configuration(repo)
    if mode == 'repair' and before[SOURCE]:
        suite = configured_suite(repo)
    key_path = TEST_KEY if suite == 'test' else KEY
    if suite == 'test':
        key_hash = test_key_hash
    managed_packages = (APP,) if suite == 'test' else (RING, APP)
    validate_payload()
    if mode == 'repair' and all(package_state(package)[0] in ('n', 'c') for package in managed_packages):
        fail('Aucun paquet MyEasyToolkit à réparer. Lancez l’installation.',
             'No MyEasyToolkit package to repair. Run the installation.')
    with tempfile.TemporaryDirectory(prefix='myeasytoolkit-apt-', dir='/tmp') as directory:
        work = Path(directory)
        work.chmod(0o755)
        options = fetch_release(work, repo, arch, key_hash, suite)
        print(text('Dépôt APT et signature vérifiés.', 'APT repository and signature verified.'), flush=True)
        dpkg_options = ('--refuse-downgrade',)
        if mode == 'repair':
            dpkg_options += ('--force-confold',)
        with private_lock(STATUS.parent / 'lock-frontend', False):
            dpkg_env = dict(ENV, DPKG_FRONTEND_LOCKED='true')
            if before != configuration(repo):
                fail('La configuration APT a changé pendant la vérification.',
                     'The APT configuration changed during the check.')
            validate_payload()
            requested = {}
            for package in managed_packages:
                state, version = package_state(package)
                if mode == 'repair' and state in ('U', 'F'):
                    run('dpkg', *dpkg_options, '--configure', package, env=dpkg_env, check=False)
                    state, version = package_state(package)
                if mode == 'repair' and state == 'i' and verified(package):
                    if package == APP:
                        continue
                    if digest(KEY) == key_hash:
                        continue
                    # An authorised transition ring may differ from the bootstrap
                    # key. Check it against the keyring package from the signed index.
                if mode == 'repair' and state not in ('n', 'c'):
                    requested[package] = version
                    continue
                available = latest_version(options, package)
                if version and run('dpkg', '--compare-versions', available, 'lt', version,
                                   check=False).returncode == 0:
                    if package == APP and state == 'i' and verified(APP):
                        print(text('Version installée plus récente conservée.',
                                   'Kept the newer installed version.'))
                        continue
                    fail(f'La version publiée de {package} est antérieure à la version locale.',
                         f'The published version of {package} is older than the local one.')
                requested[package] = available
            packages = {}
            payload = {}
            for package, version in requested.items():
                try:
                    archive = download(work, options, package, version, arch)
                    contents = archive_payload(work, archive, package)
                    if package == RING:
                        try:
                            check_keyring(work, repo, arch, contents[KEY], key_hash)
                        except (RuntimeError, subprocess.CalledProcessError) as error:
                            raise ArchiveUnavailable(text(
                                'Version du trousseau antérieure à la rotation.',
                                'This keyring version predates the rotation.')) from error
                except ArchiveUnavailable:
                    if package != RING or not version:
                        raise
                    # The keyring is updated when the recorded version predates
                    # a rotation. Application repair always keeps its version.
                    archive = download(work, options, package, '', arch)
                    shutil.rmtree(work / ('payload-' + package), ignore_errors=True)
                    contents = archive_payload(work, archive, package)
                    check_keyring(work, repo, arch, contents[KEY], key_hash)
                packages[package] = archive
                payload.update(contents)
            if before != configuration(repo):
                fail('La source ou le trousseau a changé pendant le téléchargement.',
                     'The source or the keyring changed during the download.')
            validate_payload()
            key_info = KEY.stat() if before[KEY] else None
            saved_key = KEY.read_bytes() if key_info else None
            test_key_info = TEST_KEY.stat() if before[TEST_KEY] else None
            saved_test_key = TEST_KEY.read_bytes() if test_key_info else None
            source_info = SOURCE.stat() if before[SOURCE] else None
            old_source = SOURCE.read_bytes() if source_info else None
            source_changed = False
            test_key_changed = False
            try:
                for package, archive in packages.items():
                    run('dpkg', *dpkg_options, '--unpack', archive, env=dpkg_env)
                    run('dpkg', *dpkg_options, '--configure', package, env=dpkg_env)
                validate_payload()
                for package in managed_packages:
                    paths = installed_payload(package)
                    intact = (
                        all(path.is_file() and digest(path) == digest(payload[path]) for path in paths)
                        if package in packages else verified(package)
                    )
                    if package_state(package)[0] != 'i' or not intact:
                        fail('Intégrité ou configuration du paquet à vérifier.',
                             'Package integrity or configuration to check.', package)
                if mode == 'repair':
                    version = output('runuser', '-u', 'nobody', '--', BINARY, '--version', timeout=15)
                    help_text = output('runuser', '-u', 'nobody', '--', BINARY, '--help', timeout=15)
                    if not version.startswith(APP + ' ') or 'Usage' not in help_text:
                        fail('La CLI MyEasyToolkit a renvoyé une réponse inattendue.',
                             'The MyEasyToolkit command gave an unexpected answer.')
                    print(version)
                if suite == 'test':
                    test_key_bytes = (work / TEST_KEY.name).read_bytes()
                    if saved_test_key != test_key_bytes or stat.S_IMODE(test_key_info.st_mode) != 0o644:
                        test_key_changed = True
                        atomic_write(TEST_KEY, test_key_bytes)
                source_bytes = source_line(repo, arch, key_path, suite).encode()
                if old_source != source_bytes:
                    source_changed = True
                    atomic_write(SOURCE, source_bytes)
                # Populate only the project lists so a broken unrelated source
                # does not affect the operation or lose its cached indexes.
                run('apt-get', *apt_options(SOURCE, LISTS), '-o', 'APT::Get::List-Cleanup=0', 'update')
            except (Exception, KeyboardInterrupt):
                if source_changed:
                    if old_source is None:
                        unlink(SOURCE)
                    else:
                        atomic_write(SOURCE, old_source, stat.S_IMODE(source_info.st_mode),
                                     (source_info.st_uid, source_info.st_gid))
                if key_info is None:
                    unlink(KEY)
                elif not KEY.exists() or KEY.read_bytes() != saved_key or KEY.stat().st_mode != key_info.st_mode:
                    atomic_write(KEY, saved_key, stat.S_IMODE(key_info.st_mode),
                                 (key_info.st_uid, key_info.st_gid))
                if test_key_changed:
                    if test_key_info is None:
                        unlink(TEST_KEY)
                    else:
                        atomic_write(TEST_KEY, saved_test_key, stat.S_IMODE(test_key_info.st_mode),
                                     (test_key_info.st_uid, test_key_info.st_gid))
                raise
    print(text('Opération terminée. Lancez myeasytoolkit.', 'Done. Run myeasytoolkit.'))


def residual_plan(repo, hashes):
    files = configuration(repo)
    validate_payload()
    mounted = mounts()
    for path, approved in hashes.items():
        if path.parent.exists():
            info = managed_file(path, mounted)
            if info and (check_owner(path, APP) or digest(path) in approved):
                files[path] = identity(info)
            elif info:
                print(text('Fichier conservé, appartenance non établie.', 'File kept, owner unknown.'), path)
    for path in LISTS.glob('packages.myeasytoolkit.com_apt_dists_*'):
        if re.fullmatch(r'packages\.myeasytoolkit\.com_apt_dists_(?:stable|test)_(?:InRelease|Release(?:\.gpg)?|main_binary-(?:amd64|arm64)_Packages(?:\.[a-z0-9]+)?)', path.name):
            info = managed_file(path, mounted)
            if info:
                check_owner(path)
                files[path] = identity(info)
    for path in ARCHIVES.glob('myeasytoolkit*.deb'):
        name = re.fullmatch(r'(myeasytoolkit(?:-archive-keyring)?)_[A-Za-z0-9+.~%:-]+_(all|amd64|arm64)\.deb', path.name)
        if name:
            info = managed_file(path, mounted)
            metadata = output('dpkg-deb', '-f', path, 'Package', 'Architecture',
                              stderr=subprocess.DEVNULL, check=False)
            if info and metadata.splitlines() == [f'Package: {name[1]}', f'Architecture: {name[2]}']:
                check_owner(path)
                files[path] = identity(info)
    return {str(path): info for path, info in files.items() if info}


def confirm():
    try:
        terminal = open('/dev/tty', 'r', encoding='utf-8')
    except OSError:
        fail('Ouvrez un terminal interactif pour confirmer la purge.',
             'Open an interactive terminal to confirm the purge.')
    with terminal:
        for word, prompt in (
            text(('OUI', 'Confirmer le plan en tapant OUI'),
                 ('YES', 'Confirm the plan by typing YES')),
            text(('PURGER', 'Autoriser la purge définitive en tapant PURGER'),
                 ('PURGE', 'Allow the permanent purge by typing PURGE')),
        ):
            print(prompt, flush=True)
            if terminal.readline().rstrip('\r\n') != word:
                print(text('Purge annulée.', 'Purge canceled.'))
                return False
    return True


def uninstall(repo, hashes):
    mounted = mounts()
    info = managed_file(JOURNAL, mounted)
    if info and (stat.S_IMODE(info.st_mode) != 0o600 or info.st_size > 1024 * 1024):
        fail('Journal de purge à vérifier.', 'Purge journal to check.', JOURNAL)
    files = residual_plan(repo, hashes)
    packages = [package for package in (APP, RING) if package_state(package)[0] != 'n']
    if info:
        print(text('Reprise d’une purge MyEasyToolkit interrompue.',
                   'Resuming an interrupted MyEasyToolkit purge.'))
        saved = json.loads(JOURNAL.read_text())
        if not set(packages).issubset(saved['packages']) or any(
            saved['files'].get(path) != stamp for path, stamp in files.items()
        ):
            fail('Le plan a changé depuis la confirmation. Examinez le journal avant de reprendre.',
                 'The plan changed since the confirmation. Examine the journal before resuming.')
        # A file from the plan can cease to be recognised after dpkg purges
        # its ownership record. Verify each surviving inode before resuming.
        for name, stamp in saved['files'].items():
            path = Path(name)
            current = managed_file(path, mounted) if path.parent.exists() else None
            if current and identity(current) != stamp:
                fail('Fichier modifié depuis la confirmation.',
                     'File changed since the confirmation.', path)
            if current:
                files[name] = stamp
    if not files and not packages and not info:
        print(text('Aucun paquet ni résidu MyEasyToolkit reconnu.',
                   'No MyEasyToolkit package or leftover found.'))
        return
    print(text('Aperçu de la purge MyEasyToolkit', 'MyEasyToolkit purge preview'))
    for package in packages:
        print(text('  Paquet', '  Package'), package)
    for path in sorted(files):
        print(text('  Fichier', '  File'), path)
    if not confirm():
        return
    with private_lock(STATUS.parent / 'lock-frontend', False):
        after = residual_plan(repo, hashes)
        if any(files.get(path) != stamp for path, stamp in after.items()) or packages != [
            package for package in (APP, RING) if package_state(package)[0] != 'n'
        ]:
            fail('Le plan a changé après l’aperçu. Relancez la désinstallation.',
                 'The plan changed after the preview. Run the removal again.')
        mounted = mounts()
        for name, stamp in files.items():
            path = Path(name)
            current = managed_file(path, mounted) if path.parent.exists() else None
            if not current or identity(current) != stamp:
                fail('Fichier modifié depuis l’aperçu.', 'File changed since the preview.', path)
        if not info:
            atomic_write(JOURNAL, json.dumps({'packages': packages, 'files': files}).encode(), 0o600)
        if packages:
            # Restrict dpkg to the two confirmed packages even if a previous
            # interruption marked one of them as requiring reinstallation.
            dpkg_options = ['--force-remove-reinstreq'] if any(
                package_state(package)[0] == 'R' for package in packages
            ) else []
            run('dpkg', *dpkg_options, '--purge', *packages, env=dict(ENV, DPKG_FRONTEND_LOCKED='true'))
            if any(package_state(package)[0] != 'n' for package in packages):
                fail('Purge de paquets incomplète. Relancez la désinstallation.',
                     'Incomplete package purge. Run the removal again.')
        configuration(repo)
        for name, stamp in files.items():
            path = Path(name)
            current = managed_file(path, mounts()) if path.parent.exists() else None
            if current:
                if identity(current) != stamp:
                    fail('Fichier modifié pendant la purge.',
                         'File changed during the purge.', path)
                check_owner(path)
                path.unlink()
                sync_directory(path.parent)
        JOURNAL.unlink()
        sync_directory(JOURNAL.parent)
    print(text('Purge MyEasyToolkit terminée.', 'MyEasyToolkit purge finished.'))


def main():
    mode, base, key_hash, binary_hashes, readme_hashes, suite, test_key_hash = sys.argv[1:]
    if os.geteuid() != 0:
        fail('Cette opération APT nécessite les droits administrateur.',
             'This APT operation requires administrator rights.')
    arch = output('dpkg', '--print-architecture')
    if arch not in ('amd64', 'arm64'):
        fail('Architecture Debian non prise en charge.', 'Unsupported Debian architecture.', arch)
    os.umask(0o022)
    with private_lock(Path('/run/myeasytoolkit-apt.lock'), True):
        if mode == 'uninstall':
            uninstall(base + '/apt', {BINARY: binary_hashes.split(','), README: readme_hashes.split(',')})
        else:
            if managed_file(JOURNAL, mounts()):
                fail('Une purge MyEasyToolkit est en cours. Relancez la désinstallation pour la terminer.',
                     'A MyEasyToolkit purge is in progress. Run the removal again to finish it.')
            maintain(mode, base, key_hash, arch, suite, test_key_hash)


def interrupt(_number, _frame):
    raise KeyboardInterrupt


if __name__ == '__main__':
    signal.signal(signal.SIGTERM, interrupt)
    try:
        main()
    except (OSError, ValueError, RuntimeError, subprocess.SubprocessError, KeyboardInterrupt) as error:
        sys.exit(text('Opération APT MyEasyToolkit interrompue.',
                      'MyEasyToolkit APT operation interrupted.') + f' {error}')
