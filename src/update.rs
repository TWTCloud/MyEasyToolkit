//! `myeasytoolkit update` : met à jour une installation directe après avoir
//! vérifié la signature de la publication. Voir docs/mise-a-jour.md.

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
    time::Duration,
};
use tempfile::{NamedTempFile, TempPath};

const BASE_URL: &str = "https://packages.myeasytoolkit.com/releases/latest/";
const TRUSTED_KEYS: &str = include_str!("../packaging/update-signing-keys.pub");
const DOCUMENTATION: &str =
    "https://github.com/TWTCloud/MyEasyToolkit/blob/main/docs/mise-a-jour.md";
const APT_COMMAND: &str = "sudo apt update && sudo apt install --only-upgrade myeasytoolkit";
const DPKG_FILE_LIST: &str = "/var/lib/dpkg/info/myeasytoolkit.list";
const METADATA_LIMIT: u64 = 64 * 1024;
const METADATA_TIMEOUT: Duration = Duration::from_secs(20);
const ARTIFACT_TIMEOUT: Duration = Duration::from_secs(600);

const DONE: i32 = 0;
const FAILED: i32 = 1;
const USAGE_ERROR: i32 = 2;
const PACKAGE_MANAGED: i32 = 3;
/// Même convention que `dnf check-update` et `rustup check`.
const UPDATE_AVAILABLE: i32 = 100;

const USAGE: &str = "Usage : myeasytoolkit update [--check]

  (sans option)  installe la dernière version publiée, après vérification de sa signature
  --check        indique si une version plus récente existe, sans rien installer

Codes de sortie :
  0    à jour, ou mise à jour installée
  1    échec ; la version en place est conservée
  2    option inconnue
  3    installation gérée par APT : rien n’a été modifié
  100  --check : une version plus récente est disponible";

/// La publication signée, décrite pour la plateforme de ce binaire.
pub struct Release {
    pub version: Version,
    file: String,
    size: u64,
    sha256: String,
}

impl Release {
    pub fn is_newer(&self) -> bool {
        self.version > installed_version()
    }
}

pub fn run(arguments: &[String]) -> i32 {
    let arguments: Vec<_> = arguments.iter().map(String::as_str).collect();
    let result = match arguments.as_slice() {
        [] => update(),
        ["--check"] => check(),
        ["--help" | "-h"] => {
            println!("{USAGE}");
            Ok(DONE)
        }
        _ => {
            eprintln!("Option inconnue : {}\n\n{USAGE}", arguments.join(" "));
            Ok(USAGE_ERROR)
        }
    };
    result.unwrap_or_else(|message| {
        eprintln!("{message}");
        FAILED
    })
}

fn check() -> Result<i32, String> {
    let release = published_release()?;
    if !release.is_newer() {
        report_nothing_to_install(&release);
        return Ok(DONE);
    }
    let command = if is_package_managed(&current_executable()?) {
        APT_COMMAND
    } else {
        "myeasytoolkit update"
    };
    println!(
        "MyEasyToolkit {} est disponible (version installée : {}).\nPour l’installer : {command}",
        release.version,
        installed_version()
    );
    Ok(UPDATE_AVAILABLE)
}

fn update() -> Result<i32, String> {
    let executable = current_executable()?;
    if is_package_managed(&executable) {
        println!(
            "{} est géré par le gestionnaire de paquets du système : rien n’a été modifié.\nPour mettre à jour : {APT_COMMAND}",
            display(&executable)
        );
        return Ok(PACKAGE_MANAGED);
    }
    let release = published_release()?;
    if !release.is_newer() {
        report_nothing_to_install(&release);
        return Ok(DONE);
    }
    // Préparé avant le téléchargement : un dossier protégé se signale tout de suite.
    let staging = create_staging_file(&executable)?;
    println!("Téléchargement de MyEasyToolkit {}…", release.version);
    let artifact = download(&release.file, release.size, ARTIFACT_TIMEOUT)?;
    verify_artifact(&release, &artifact)?;
    let staged = stage(
        staging,
        &extract_binary(&release.file, artifact)?,
        &executable,
    )?;
    check_starts(&staged, &release.version)?;
    let previous = replace(&executable, staged)?;
    println!(
        "Signature vérifiée. MyEasyToolkit {} est installé : {}\nVersion précédente conservée : {}",
        release.version,
        display(&executable),
        display(&previous)
    );
    Ok(DONE)
}

fn report_nothing_to_install(release: &Release) {
    let installed = installed_version();
    if release.version < installed {
        println!(
            "La version publiée ({}) est plus ancienne que la version installée ({installed}) : rien à installer.",
            release.version
        );
    } else {
        println!("MyEasyToolkit {installed} est à jour.");
    }
}

/// Télécharge et authentifie la description de la dernière publication.
/// L'appel est bloquant : l'interface doit le lancer dans un thread.
pub fn published_release() -> Result<Release, String> {
    let keys = trusted_keys(&setting("MET_UPDATE_KEYS", TRUSTED_KEYS))?;
    let manifest = download("manifest.json", METADATA_LIMIT, METADATA_TIMEOUT)?;
    let signature = download("manifest.json.minisig", METADATA_LIMIT, METADATA_TIMEOUT)?;
    verify_signature(&keys, &manifest, &signature)?;
    parse_manifest(&manifest, &artifact_name()?)
}

fn installed_version() -> Version {
    Version::parse(&setting("MET_UPDATE_INSTALLED", env!("CARGO_PKG_VERSION")))
        .expect("Cargo impose une version SemVer")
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
        other => return Err(format!("Aucune publication n’existe pour {other}.")),
    };
    let architecture = match consts::ARCH {
        "x86_64" => "amd64",
        "aarch64" => "arm64",
        other => return Err(format!("Aucune publication n’existe pour {other}.")),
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
        .map_err(|e| format!("Clé de vérification intégrée illisible : {e}"))?;
    if keys.is_empty() {
        return Err(format!(
            "Cette version ne contient pas de clé de vérification et ne peut pas se mettre à jour seule.\nConsultez {DOCUMENTATION}"
        ));
    }
    Ok(keys)
}

fn verify_signature(keys: &[PublicKey], content: &[u8], signature: &[u8]) -> Result<(), String> {
    let signature = Signature::decode(&String::from_utf8_lossy(signature)).ok();
    if signature.is_some_and(|s| keys.iter().any(|k| k.verify(content, &s, false).is_ok())) {
        return Ok(());
    }
    Err(format!(
        "Signature de la publication invalide ou inconnue de cette version : rien n’a été modifié.\nConsultez {DOCUMENTATION}"
    ))
}

fn parse_manifest(manifest: &[u8], file: &str) -> Result<Release, String> {
    let manifest: serde_json::Value = serde_json::from_slice(manifest).unwrap_or_default();
    let version = manifest["version"]
        .as_str()
        .and_then(|version| Version::parse(version).ok())
        .filter(|_| manifest["schema"] == 1 && manifest["product"] == "myeasytoolkit")
        .ok_or("Manifeste de publication illisible par cette version.")?;
    let artifact = &manifest["artifacts"][file];
    match (artifact["size"].as_u64(), artifact["sha256"].as_str()) {
        (Some(size), Some(sha256)) => Ok(Release {
            version,
            file: file.to_owned(),
            size,
            sha256: sha256.to_owned(),
        }),
        _ => Err(format!(
            "La version {version} n’est pas publiée pour cette plateforme ({file})."
        )),
    }
}

fn verify_artifact(release: &Release, content: &[u8]) -> Result<(), String> {
    if format!("{:x}", Sha256::digest(content)) == release.sha256 {
        Ok(())
    } else {
        Err(mismatch(&release.file))
    }
}

fn mismatch(file: &str) -> String {
    format!("{file} ne correspond pas à la publication signée : rien n’a été modifié.")
}

fn download(file: &str, limit: u64, timeout: Duration) -> Result<Vec<u8>, String> {
    let base_url = setting("MET_UPDATE_BASE_URL", BASE_URL);
    let unreachable = |e: reqwest::Error| {
        let mut cause: &dyn std::error::Error = &e;
        while let Some(source) = cause.source() {
            cause = source;
        }
        format!("Téléchargement impossible depuis {base_url} ({cause}).\nVérifiez la connexion réseau, puis relancez la commande.")
    };
    let response = Client::builder()
        .connect_timeout(Duration::from_secs(10))
        .timeout(timeout)
        .https_only(base_url.starts_with("https://"))
        .user_agent(concat!("MyEasyToolkit/", env!("CARGO_PKG_VERSION")))
        .build()
        .and_then(|client| client.get(format!("{base_url}{file}")).send())
        .map_err(unreachable)?;
    if !response.status().is_success() {
        return Err(format!(
            "Le serveur de téléchargement ne fournit pas {file} (HTTP {}). Réessayez plus tard.",
            response.status().as_u16()
        ));
    }
    let mut content = Vec::new();
    response
        .take(limit + 1)
        .read_to_end(&mut content)
        .map_err(|e| format!("Téléchargement de {file} interrompu : {e}"))?;
    if content.len() as u64 > limit {
        return Err(mismatch(file));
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
        .map_err(|e| format!("Archive {file} illisible : {e}"))?
        .ok_or_else(|| format!("{file} ne contient pas myeasytoolkit."))
}

fn current_executable() -> Result<PathBuf, String> {
    // Remplacer la cible d'un lien symbolique, pas le lien.
    env::current_exe()
        .and_then(fs::canonicalize)
        .map_err(|e| format!("Emplacement de myeasytoolkit introuvable : {e}"))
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
                "Relancez la commande depuis un terminal administrateur.".to_owned()
            } else {
                format!("Relancez avec : sudo {} update", display(executable))
            };
            format!(
                "Le dossier {} n’est pas accessible en écriture ({}).\n{advice}",
                display(directory),
                e.kind()
            )
        })
}

fn stage(mut file: NamedTempFile, binary: &[u8], executable: &Path) -> Result<TempPath, String> {
    file.write_all(binary)
        .and_then(|()| fs::metadata(executable))
        .and_then(|current| file.as_file().set_permissions(current.permissions()))
        .and_then(|()| file.as_file().sync_all())
        .map_err(|e| format!("Écriture de la nouvelle version impossible : {e}"))?;
    // Un fichier encore ouvert en écriture ne peut pas être exécuté.
    Ok(file.into_temp_path())
}

fn check_starts(staged: &Path, version: &Version) -> Result<(), String> {
    let output = Command::new(staged).arg("--version").output();
    let expected = format!("myeasytoolkit {version}");
    if output
        .is_ok_and(|o| o.status.success() && String::from_utf8_lossy(&o.stdout).trim() == expected)
    {
        Ok(())
    } else {
        Err(format!(
            "MyEasyToolkit {version} ne démarre pas sur cette machine : la version en place est conservée."
        ))
    }
}

/// Installe le fichier préparé et renvoie le chemin de la version précédente.
fn replace(executable: &Path, staged: TempPath) -> Result<PathBuf, String> {
    let name = executable.file_name().unwrap_or_default().to_string_lossy();
    let name = name.strip_suffix(consts::EXE_SUFFIX).unwrap_or(&name);
    let previous = executable.with_file_name(format!("{name}.previous{}", consts::EXE_SUFFIX));
    let failed = |e: io::Error| {
        let advice = if cfg!(windows) {
            "\nFermez les autres fenêtres MyEasyToolkit, puis relancez la commande."
        } else {
            ""
        };
        format!(
            "Remplacement de {} impossible : {e}. La version en place est conservée.{advice}",
            display(executable)
        )
    };
    if cfg!(windows) {
        // Windows refuse d'écraser un exécutable lancé, mais accepte de le renommer.
        fs::rename(executable, &previous).map_err(failed)?;
        if let Err(e) = staged.persist(executable) {
            return Err(match fs::rename(&previous, executable) {
                Ok(()) => failed(e.error),
                Err(_) => format!(
                    "Remplacement interrompu : {}. Renommez {} en {} pour retrouver votre version.",
                    e.error,
                    display(&previous),
                    display(executable)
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
