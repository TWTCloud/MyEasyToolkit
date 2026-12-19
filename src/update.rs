//! `myeasytoolkit update` : met à jour une installation directe après avoir
//! vérifié la signature de la publication. Voir docs/mise-a-jour.md.

#[cfg(unix)]
use crate::paths::is_ours;
use crate::{
    paths::{absolute_path, config_directory, create_private_directory},
    repository::GITHUB_TOKEN_ENV,
    texts::t,
    VERSION,
};
use minisign_verify::{PublicKey, Signature};
use reqwest::blocking::Client;
use semver::Version;
use sha2::{Digest, Sha256};
use std::{
    env::{self, consts},
    fs,
    io::{self, Read, Write},
    path::{Path, PathBuf},
    process::Command,
    sync::mpsc,
    thread,
    time::{Duration, SystemTime},
};
use tempfile::{NamedTempFile, TempPath};

const BASE_URL: &str = "https://packages.myeasytoolkit.com/";
const CHANNEL_FILE: &str = "update-channel";
const TRUSTED_KEYS: &str = include_str!("../packaging/update-signing-keys.pub");
const APT_COMMAND: &str = "sudo apt update && sudo apt install --only-upgrade myeasytoolkit";
const DPKG_FILE_LIST: &str = "/var/lib/dpkg/info/myeasytoolkit.list";
const METADATA_LIMIT: u64 = 64 * 1024;
const METADATA_TIMEOUT: Duration = Duration::from_secs(20);
const ARTIFACT_TIMEOUT: Duration = Duration::from_secs(600);
const ANNOUNCE_INTERVAL: Duration = Duration::from_secs(24 * 60 * 60);

const DONE: i32 = 0;
const FAILED: i32 = 1;
const USAGE_ERROR: i32 = 2;
const PACKAGE_MANAGED: i32 = 3;
/// Même convention que `dnf check-update` et `rustup check`.
const UPDATE_AVAILABLE: i32 = 100;

#[derive(Clone, Copy, PartialEq, Eq)]
enum Channel {
    Stable,
    Test,
}

impl Channel {
    fn parse(value: &str) -> Option<Self> {
        match value {
            "stable" => Some(Self::Stable),
            "test" => Some(Self::Test),
            _ => None,
        }
    }

    fn name(self) -> &'static str {
        match self {
            Self::Stable => "stable",
            Self::Test => "test",
        }
    }

    fn release_path(self) -> &'static str {
        match self {
            Self::Stable => "releases/latest/",
            Self::Test => "releases/test/",
        }
    }

    fn cache_file(self) -> &'static str {
        match self {
            Self::Stable => "published-version",
            Self::Test => "published-test-version",
        }
    }

    fn accepts(self, version: &Version) -> bool {
        self == Self::Test || (version.pre.is_empty() && version.build.is_empty())
    }
}

fn saved_channel() -> Result<Channel, String> {
    let Some(directory) = config_directory() else {
        return Ok(Channel::Stable);
    };
    let file = directory.join(CHANNEL_FILE);
    let read = || -> io::Result<String> {
        if !fs::symlink_metadata(&file)?.is_file() {
            return Err(io::Error::from(io::ErrorKind::InvalidData));
        }
        let mut value = String::new();
        fs::File::open(&file)?.take(16).read_to_string(&mut value)?;
        Ok(value)
    };
    match read() {
        Ok(value) => Channel::parse(value.strip_suffix('\n').unwrap_or(&value))
            .ok_or_else(|| (t().invalid_saved_channel)(&display(&file))),
        Err(error) if error.kind() == io::ErrorKind::NotFound => Ok(Channel::Stable),
        Err(error) => Err((t().update_channel_io)(&display(&file), &error.to_string())),
    }
}

fn save_channel(channel: Channel) -> Result<i32, String> {
    let directory = config_directory().ok_or(t().update_config_missing)?;
    let file = directory.join(CHANNEL_FILE);
    let write = || -> io::Result<()> {
        create_private_directory(&directory)?;
        let mut staged = NamedTempFile::new_in(&directory)?;
        writeln!(staged, "{}", channel.name())?;
        staged.as_file().sync_all()?;
        staged.persist(&file)?;
        Ok(())
    };
    write().map_err(|error| (t().update_channel_io)(&display(&file), &error.to_string()))?;
    Ok(DONE)
}

/// La publication signée, décrite pour la plateforme de ce binaire.
struct Release {
    version: Version,
    file: String,
    size: u64,
    sha256: String,
}

impl Release {
    fn is_newer(&self) -> bool {
        self.version > installed_version()
    }
}

pub fn run(arguments: &[String]) -> i32 {
    let arguments: Vec<_> = arguments.iter().map(String::as_str).collect();
    let operation = match arguments.as_slice() {
        [] => Some(Operation::Install(None)),
        ["--check"] => Some(Operation::Check),
        ["--channel", channel] => Channel::parse(channel).map(Operation::Select),
        ["--allow-downgrade", version] => Version::parse(version)
            .ok()
            .filter(|version| Channel::Stable.accepts(version))
            .map(|version| Operation::Install(Some(version))),
        ["--help" | "-h"] => {
            println!("{}", t().update_usage);
            return DONE;
        }
        _ => None,
    };
    let Some(operation) = operation else {
        eprintln!(
            "{}\n\n{}",
            (t().unknown_option)(&arguments.join(" ")),
            t().update_usage
        );
        return USAGE_ERROR;
    };
    perform(operation).unwrap_or_else(|message| {
        eprintln!("{message}");
        FAILED
    })
}

enum Operation {
    Select(Channel),
    Check,
    Install(Option<Version>),
}

fn perform(operation: Operation) -> Result<i32, String> {
    let executable = current_executable()?;
    if is_package_managed(&executable) {
        println!(
            "{}",
            (t().managed_by_packages)(&display(&executable), APT_COMMAND)
        );
        return Ok(PACKAGE_MANAGED);
    }
    match operation {
        Operation::Select(channel) => save_channel(channel),
        Operation::Check => check(saved_channel()?),
        Operation::Install(downgrade) => update(&executable, saved_channel()?, downgrade.as_ref()),
    }
}

fn check(channel: Channel) -> Result<i32, String> {
    let release = published_release(channel)?;
    if !release.is_newer() {
        report_nothing_to_install(&release);
        return Ok(DONE);
    }
    println!(
        "{}",
        (t().update_available)(
            &release.version,
            &installed_version(),
            "myeasytoolkit update"
        )
    );
    Ok(UPDATE_AVAILABLE)
}

fn update(executable: &Path, channel: Channel, downgrade: Option<&Version>) -> Result<i32, String> {
    if downgrade.is_some() && channel != Channel::Stable {
        return Err(t().downgrade_requires_stable.into());
    }
    let release = published_release(channel)?;
    if let Some(expected) = downgrade.filter(|expected| **expected != release.version) {
        return Err((t().downgrade_version_changed)(expected, &release.version));
    }
    let allow_older = downgrade.is_some() && release.version < installed_version();
    if !release.is_newer() && !allow_older {
        report_nothing_to_install(&release);
        return Ok(DONE);
    }
    // Préparé avant le téléchargement : un dossier protégé se signale tout de suite.
    let staging = create_staging_file(executable)?;
    println!("{}", (t().downloading)(&release.version));
    let artifact = download(channel, &release.file, release.size, ARTIFACT_TIMEOUT)?;
    verify_artifact(&release, &artifact)?;
    let staged = stage(
        staging,
        &extract_binary(&release.file, artifact)?,
        executable,
    )?;
    check_starts(&staged, &release.version)?;
    let previous = replace(executable, staged)?;
    println!(
        "{}",
        (t().update_installed)(&release.version, &display(executable), &display(&previous))
    );
    Ok(DONE)
}

fn report_nothing_to_install(release: &Release) {
    let installed = installed_version();
    if release.version < installed {
        println!("{}", (t().published_is_older)(&release.version, &installed));
    } else {
        println!("{}", (t().up_to_date)(&installed));
    }
}

/// Cherche en arrière-plan une version plus récente, pour que l'interface la signale.
/// Rien ne s'installe ici, et un échec reste silencieux : `update --check` l'explique.
pub fn announcements() -> mpsc::Receiver<Version> {
    let (sender, receiver) = mpsc::channel();
    let unwanted = env::var_os("MYEASYTOOLKIT_NO_UPDATE_CHECK").is_some();
    // Sans clé, aucune publication ne peut être vérifiée : rien ne sert de la demander.
    let verifiable = trusted_keys(&setting("MET_UPDATE_KEYS", TRUSTED_KEYS)).is_ok();
    if verifiable && !unwanted {
        thread::spawn(move || {
            if is_package_managed(&current_executable().ok()?) {
                return None;
            }
            let channel = saved_channel().ok()?;
            let record = cache_directory()?.join(channel.cache_file());
            let version = newer_version(&record, || {
                published_release(channel)
                    .ok()
                    .map(|release| release.version)
            })?;
            if channel.accepts(&version) {
                sender.send(version).ok()?;
            }
            Some(())
        });
    }
    receiver
}

/// La date du fichier `record` est celle de la dernière demande, son contenu la dernière
/// version connue. La demande est notée avant d'être envoyée : un échec compte aussi, et
/// rien n'est demandé si rien ne peut être noté.
fn newer_version(record: &Path, request: impl FnOnce() -> Option<Version>) -> Option<Version> {
    let now = SystemTime::now();
    let asked_recently = fs::metadata(record)
        .and_then(|file| file.modified())
        .is_ok_and(|asked| {
            now.duration_since(asked)
                .is_ok_and(|age| age < ANNOUNCE_INTERVAL)
        });
    if !asked_recently {
        fs::create_dir_all(record.parent()?).ok()?;
        fs::File::options()
            .write(true)
            .create(true)
            .truncate(false)
            .open(record)
            .and_then(|file| file.set_modified(now))
            .ok()?;
        if let Some(version) = request() {
            fs::write(record, version.to_string()).ok()?;
        }
    }
    let known = Version::parse(&fs::read_to_string(record).ok()?).ok()?;
    (known > installed_version()).then_some(known)
}

#[cfg(windows)]
fn cache_directory() -> Option<PathBuf> {
    Some(absolute_path("LOCALAPPDATA")?.join("MyEasyToolkit"))
}

/// `sudo` peut garder le dossier personnel de l'utilisateur : un fichier écrit alors
/// appartiendrait à root, et l'utilisateur ne serait plus jamais prévenu.
#[cfg(unix)]
fn cache_directory() -> Option<PathBuf> {
    let home = absolute_path("HOME").filter(|home| is_ours(home))?;
    if cfg!(target_os = "macos") {
        return Some(home.join("Library/Caches/myeasytoolkit"));
    }
    let cache = absolute_path("XDG_CACHE_HOME").unwrap_or_else(|| home.join(".cache"));
    Some(cache.join("myeasytoolkit"))
}

/// Télécharge et authentifie la description de la dernière publication.
/// L'appel est bloquant : l'interface doit le lancer dans un thread.
fn published_release(channel: Channel) -> Result<Release, String> {
    let keys = trusted_keys(&setting("MET_UPDATE_KEYS", TRUSTED_KEYS))?;
    let manifest = download(channel, "manifest.json", METADATA_LIMIT, METADATA_TIMEOUT)?;
    let signature = download(
        channel,
        "manifest.json.minisig",
        METADATA_LIMIT,
        METADATA_TIMEOUT,
    )?;
    verify_signature(&keys, &manifest, &signature)?;
    parse_manifest(&manifest, &artifact_name()?, channel)
}

fn installed_version() -> Version {
    Version::parse(&setting("MET_UPDATE_INSTALLED", VERSION))
        .expect("the build provides a SemVer version")
}

/// Les tests visent un serveur local avec une clé jetable. Un binaire publié
/// ignore ces variables : seules ses constantes désignent le serveur et les clés.
fn setting(variable: &str, value: &str) -> String {
    if cfg!(debug_assertions) {
        if let Ok(value) = env::var(variable) {
            return value;
        }
    }
    value.to_owned()
}

fn artifact_name() -> Result<String, String> {
    let (system, extension) = match consts::OS {
        "macos" => ("darwin", "tar.gz"),
        "linux" => ("linux", "tar.gz"),
        "windows" => ("windows", "exe"),
        other => return Err((t().no_release_for)(other)),
    };
    let architecture = match consts::ARCH {
        "x86_64" => "amd64",
        "aarch64" => "arm64",
        other => return Err((t().no_release_for)(other)),
    };
    Ok(format!("myeasytoolkit-{system}-{architecture}.{extension}"))
}

fn trusted_keys(text: &str) -> Result<Vec<PublicKey>, String> {
    let keys = text
        .lines()
        .map(str::trim)
        .filter(|line| !line.is_empty() && !line.starts_with('#'))
        .map(PublicKey::from_base64)
        .collect::<Result<Vec<_>, _>>()
        .map_err(|e| (t().key_unreadable)(&e.to_string()))?;
    if keys.is_empty() {
        return Err(format!("{}\n{}", t().no_key, t().update_guide));
    }
    Ok(keys)
}

fn verify_signature(keys: &[PublicKey], content: &[u8], signature: &[u8]) -> Result<(), String> {
    let signature = Signature::decode(&String::from_utf8_lossy(signature)).ok();
    if signature.is_some_and(|s| keys.iter().any(|k| k.verify(content, &s, false).is_ok())) {
        return Ok(());
    }
    Err(format!("{}\n{}", t().bad_signature, t().update_guide))
}

fn parse_manifest(manifest: &[u8], file: &str, channel: Channel) -> Result<Release, String> {
    let manifest: serde_json::Value = serde_json::from_slice(manifest).unwrap_or_default();
    let version = manifest["version"]
        .as_str()
        .and_then(|version| Version::parse(version).ok())
        .filter(|version| channel.accepts(version))
        .filter(|_| manifest["schema"] == 1 && manifest["product"] == "myeasytoolkit")
        .ok_or(t().manifest_unreadable)?;
    let artifact = &manifest["artifacts"][file];
    match (artifact["size"].as_u64(), artifact["sha256"].as_str()) {
        (Some(size), Some(sha256)) => Ok(Release {
            version,
            file: file.to_owned(),
            size,
            sha256: sha256.to_owned(),
        }),
        _ => Err((t().not_released_here)(&version, file)),
    }
}

fn verify_artifact(release: &Release, content: &[u8]) -> Result<(), String> {
    if hex::encode(Sha256::digest(content)) == release.sha256 {
        Ok(())
    } else {
        Err((t().not_as_signed)(&release.file))
    }
}

fn download(
    channel: Channel,
    file: &str,
    limit: u64,
    timeout: Duration,
) -> Result<Vec<u8>, String> {
    let base_url = format!(
        "{}{}",
        setting("MET_UPDATE_BASE_URL", BASE_URL),
        channel.release_path()
    );
    let unreachable = |e: reqwest::Error| {
        let mut cause: &dyn std::error::Error = &e;
        while let Some(source) = cause.source() {
            cause = source;
        }
        (t().download_failed)(&base_url, &cause.to_string())
    };
    let response = Client::builder()
        .connect_timeout(Duration::from_secs(10))
        .timeout(timeout)
        .https_only(base_url.starts_with("https://"))
        .user_agent(format!("MyEasyToolkit/{VERSION}"))
        .build()
        .and_then(|client| client.get(format!("{base_url}{file}")).send())
        .map_err(unreachable)?;
    if !response.status().is_success() {
        return Err((t().not_on_server)(file, response.status().as_u16()));
    }
    if response.content_length().is_some_and(|size| size > limit) {
        return Err((t().not_as_signed)(file));
    }
    let mut content = Vec::new();
    response
        .take(limit + 1)
        .read_to_end(&mut content)
        .map_err(|e| (t().download_interrupted)(file, &e.to_string()))?;
    if content.len() as u64 > limit {
        return Err((t().not_as_signed)(file));
    }
    Ok(content)
}

fn extract_binary(file: &str, artifact: Vec<u8>) -> Result<Vec<u8>, String> {
    if !file.ends_with(".tar.gz") {
        return Ok(artifact);
    }
    let read = || -> io::Result<Option<Vec<u8>>> {
        let mut archive = tar::Archive::new(flate2::read::GzDecoder::new(artifact.as_slice()));
        for entry in archive.entries()? {
            let mut entry = entry?;
            if entry.path()? == Path::new("myeasytoolkit") {
                let mut binary = Vec::new();
                entry.read_to_end(&mut binary)?;
                return Ok(Some(binary));
            }
        }
        Ok(None)
    };
    read()
        .map_err(|e| (t().archive_unreadable)(file, &e.to_string()))?
        .ok_or_else(|| (t().archive_incomplete)(file))
}

fn current_executable() -> Result<PathBuf, String> {
    // Remplacer la cible d'un lien symbolique, pas le lien.
    env::current_exe()
        .and_then(fs::canonicalize)
        .map_err(|e| (t().location_unknown)(&e.to_string()))
}

/// Sous Linux, `/usr` appartient au gestionnaire de paquets, sauf `/usr/local`.
/// La liste de dpkg couvre un paquet qui s'installerait ailleurs.
fn is_package_managed(executable: &Path) -> bool {
    cfg!(target_os = "linux")
        && (executable.starts_with("/usr") && !executable.starts_with("/usr/local")
            || is_listed_by_dpkg(executable, Path::new(DPKG_FILE_LIST)))
}

fn is_listed_by_dpkg(executable: &Path, list: &Path) -> bool {
    fs::read_to_string(list)
        .is_ok_and(|files| files.lines().any(|file| Path::new(file) == executable))
}

/// Le fichier est créé à côté de l'exécutable : un renommage n'est atomique que
/// dans un même système de fichiers.
fn create_staging_file(executable: &Path) -> Result<NamedTempFile, String> {
    let directory = executable.parent().unwrap_or(Path::new("."));
    tempfile::Builder::new()
        .prefix(".myeasytoolkit-")
        .suffix(consts::EXE_SUFFIX)
        .tempfile_in(directory)
        .map_err(|e| {
            let advice = if cfg!(windows) {
                t().retry_as_administrator.to_owned()
            } else {
                (t().retry_with_sudo)(&display(executable))
            };
            let cause = (t().folder_not_writable)(&display(directory), &e.kind().to_string());
            format!("{cause}\n{advice}")
        })
}

fn stage(mut file: NamedTempFile, binary: &[u8], executable: &Path) -> Result<TempPath, String> {
    file.write_all(binary)
        .and_then(|()| fs::metadata(executable))
        .and_then(|current| file.as_file().set_permissions(current.permissions()))
        .and_then(|()| file.as_file().sync_all())
        .map_err(|e| (t().new_version_not_written)(&e.to_string()))?;
    // Un fichier encore ouvert en écriture ne peut pas être exécuté.
    Ok(file.into_temp_path())
}

fn check_starts(staged: &Path, version: &Version) -> Result<(), String> {
    let output = Command::new(staged)
        .arg("--version")
        .env_remove(GITHUB_TOKEN_ENV)
        .output();
    let expected = format!("myeasytoolkit {version}");
    if output
        .is_ok_and(|o| o.status.success() && String::from_utf8_lossy(&o.stdout).trim() == expected)
    {
        Ok(())
    } else {
        Err((t().new_version_does_not_start)(version))
    }
}

/// Installe le fichier préparé et renvoie le chemin de la version précédente.
fn replace(executable: &Path, staged: TempPath) -> Result<PathBuf, String> {
    let name = executable.file_name().unwrap_or_default().to_string_lossy();
    let name = name.strip_suffix(consts::EXE_SUFFIX).unwrap_or(&name);
    let previous = executable.with_file_name(format!("{name}.previous{}", consts::EXE_SUFFIX));
    let failed = |e: io::Error| {
        let cause = (t().replacement_failed)(&display(executable), &e.to_string());
        if cfg!(windows) {
            format!("{cause}\n{}", t().close_other_windows)
        } else {
            cause
        }
    };
    if cfg!(windows) {
        // Windows refuse d'écraser un exécutable lancé, mais accepte de le renommer.
        fs::rename(executable, &previous).map_err(failed)?;
        if let Err(e) = staged.persist(executable) {
            return Err(match fs::rename(&previous, executable) {
                Ok(()) => failed(e.error),
                Err(_) => (t().replacement_interrupted)(
                    &e.error.to_string(),
                    &display(&previous),
                    &display(executable),
                ),
            });
        }
    } else {
        // L'exécutable reste en place jusqu'au renommage, qui est atomique.
        let keep = || {
            match fs::remove_file(&previous) {
                Err(e) if e.kind() != io::ErrorKind::NotFound => return Err(e),
                _ => {}
            }
            fs::hard_link(executable, &previous)
                .or_else(|_| fs::copy(executable, &previous).map(drop))
        };
        keep().map_err(failed)?;
        staged.persist(executable).map_err(|e| failed(e.error))?;
    }
    Ok(previous)
}

/// Retire le préfixe `\\?\` que Windows ajoute aux chemins canoniques.
fn display(path: &Path) -> String {
    let text = path.display().to_string();
    text.strip_prefix(r"\\?\").unwrap_or(&text).to_owned()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn artifact_matches_the_published_lowercase_hex_format() {
        let release = Release {
            version: Version::new(1, 0, 0),
            file: "archive.tar.gz".to_owned(),
            size: 3,
            sha256: "ba7816bf8f01cfea414140de5dae2223b00361a396177a9cb410ff61f20015ad".to_owned(),
        };
        assert!(verify_artifact(&release, b"abc").is_ok());
        assert!(verify_artifact(&release, b"abd").is_err());
    }

    #[test]
    fn embedded_keys_are_readable() {
        let contains_a_key = TRUSTED_KEYS
            .lines()
            .any(|line| !line.trim().is_empty() && !line.starts_with('#'));
        assert_eq!(trusted_keys(TRUSTED_KEYS).is_ok(), contains_a_key);
    }

    #[test]
    fn a_build_without_key_refuses_to_update() {
        assert!(trusted_keys("# commentaire\n\n").is_err());
    }

    #[test]
    fn a_binary_listed_by_dpkg_belongs_to_the_package_manager() {
        let directory = tempfile::tempdir().unwrap();
        let list = directory.path().join("myeasytoolkit.list");
        let executable = Path::new("/opt/met/myeasytoolkit");
        assert!(!is_listed_by_dpkg(executable, &list));
        fs::write(&list, "/.\n/opt\n/opt/met\n/opt/met/myeasytoolkit\n").unwrap();
        assert!(is_listed_by_dpkg(executable, &list));
        assert!(!is_listed_by_dpkg(
            Path::new("/opt/autre/myeasytoolkit"),
            &list
        ));
    }

    #[test]
    fn a_new_version_is_looked_for_once_a_day_even_after_a_failure() {
        let directory = tempfile::tempdir().unwrap();
        let record = directory.path().join("myeasytoolkit/published-version");
        let date_record = |date| {
            let file = fs::File::options().write(true).open(&record).unwrap();
            file.set_modified(date).unwrap();
        };
        let hours = |count: u64| Duration::from_secs(count * 60 * 60);
        let hours_pass = |count| date_record(SystemTime::now() - hours(count));
        let unexpected = || panic!("une seule demande par jour");
        let newer = Version::new(99, 0, 0);

        assert_eq!(newer_version(&record, || None), None);
        hours_pass(23);
        assert_eq!(newer_version(&record, unexpected), None);
        hours_pass(25);
        let found = newer_version(&record, || Some(newer.clone()));
        assert_eq!(found, Some(newer.clone()));
        // Known until the next day, and after a day without network.
        hours_pass(23);
        assert_eq!(newer_version(&record, unexpected), Some(newer.clone()));
        hours_pass(25);
        assert_eq!(newer_version(&record, || None), Some(newer.clone()));
        assert_eq!(newer_version(&record, unexpected), Some(newer));
        // A clock set back does not stop the search for good.
        date_record(SystemTime::now() + hours(1000));
        // Once installed, nothing is left to announce.
        let found = newer_version(&record, || Some(installed_version()));
        assert_eq!(found, None);
        assert_eq!(newer_version(&record, unexpected), None);
    }

    #[test]
    fn nothing_is_asked_when_the_request_cannot_be_recorded() {
        let directory = tempfile::tempdir().unwrap();
        let file = directory.path().join("file");
        fs::write(&file, "").unwrap();
        let record = file.join("published-version");
        assert_eq!(newer_version(&record, || panic!("demande non notée")), None);
    }

    #[cfg(unix)]
    #[test]
    fn the_home_of_another_account_is_left_alone() {
        assert!(is_ours(tempfile::tempdir().unwrap().path()));
        assert_eq!(
            is_ours(Path::new("/")),
            rustix::process::geteuid().is_root()
        );
        assert!(!is_ours(Path::new("/does-not-exist")));
    }

    #[cfg(target_os = "linux")]
    #[test]
    fn only_system_directories_belong_to_the_package_manager() {
        assert!(is_package_managed(Path::new("/usr/bin/myeasytoolkit")));
        for direct in [
            "/usr/local/bin/myeasytoolkit",
            "/home/a/.local/bin/myeasytoolkit",
            "/opt/met/myeasytoolkit",
        ] {
            assert!(!is_package_managed(Path::new(direct)), "{direct}");
        }
    }
}
