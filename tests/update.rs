//! Ces tests lancent le vrai binaire contre un serveur local et des clés jetables.
//! Les variables `MET_UPDATE_*` ne sont lues que par les binaires de développement.
#![cfg(debug_assertions)]

use minisign::{KeyAlgorithm, KeyPair};
use portable_pty::{native_pty_system, CommandBuilder, PtySize};
use sha2::{Digest, Sha256};
use std::{
    collections::HashMap,
    fs,
    io::{BufRead, BufReader, Read, Write},
    net::TcpListener,
    path::PathBuf,
    process::{Command, Output},
    sync::{
        atomic::{AtomicUsize, Ordering},
        Arc, Mutex,
    },
    thread,
    time::{Duration, Instant},
};
use tempfile::TempDir;

const INSTALLED: &str = "0.0.1";
// Sous Windows, l'artefact est le binaire testé : il annonce cette version.
const PUBLISHED: &str = env!("CARGO_PKG_VERSION");
const PREVIEW: &str = "0.1.9-test.123";
const EXE: &str = if cfg!(windows) {
    "myeasytoolkit.exe"
} else {
    "myeasytoolkit"
};
const PREVIOUS: &str = if cfg!(windows) {
    "myeasytoolkit.previous.exe"
} else {
    "myeasytoolkit.previous"
};

fn artifact_name() -> String {
    let arch = if cfg!(target_arch = "aarch64") {
        "arm64"
    } else {
        "amd64"
    };
    if cfg!(windows) {
        format!("myeasytoolkit-windows-{arch}.exe")
    } else if cfg!(target_os = "macos") {
        format!("myeasytoolkit-darwin-{arch}.tar.gz")
    } else {
        format!("myeasytoolkit-linux-{arch}.tar.gz")
    }
}

/// Le nouveau programme et l'archive qui le distribue.
fn artifact(announced_version: &str) -> (Vec<u8>, Vec<u8>) {
    if cfg!(windows) {
        let binary = fs::read(env!("CARGO_BIN_EXE_myeasytoolkit")).unwrap();
        return (binary.clone(), binary);
    }
    let binary = format!(
        "#!/bin/sh\nif [ -n \"${{MET_GITHUB_TOKEN+x}}\" ]; then exit 83; fi\necho 'myeasytoolkit {announced_version}'\n"
    )
    .into_bytes();
    let gzip = flate2::write::GzEncoder::new(Vec::new(), flate2::Compression::fast());
    let mut archive = tar::Builder::new(gzip);
    for (name, content) in [("LICENSE", &b"GPL"[..]), ("myeasytoolkit", &binary)] {
        let mut header = tar::Header::new_gnu();
        header.set_size(content.len() as u64);
        header.set_mode(0o755);
        archive.append_data(&mut header, name, content).unwrap();
    }
    (binary, archive.into_inner().unwrap().finish().unwrap())
}

fn manifest(version: &str, file: &str, content: &[u8]) -> Vec<u8> {
    format!(
        r#"{{"schema":1,"product":"myeasytoolkit","version":"{version}","artifacts":{{"{file}":{{"size":{},"sha256":"{}"}}}}}}"#,
        content.len(),
        hex::encode(Sha256::digest(content))
    )
    .into_bytes()
}

fn new_key() -> KeyPair {
    KeyPair::generate_unencrypted_keypair(KeyAlgorithm::Ed25519).unwrap()
}

/// Une installation directe et le serveur qui publie pour elle.
struct Scene {
    directory: TempDir,
    home: TempDir,
    key: KeyPair,
    files: HashMap<String, Vec<u8>>,
    test_files: HashMap<String, Vec<u8>>,
    installed: &'static str,
    locale: &'static str,
    requests: Arc<AtomicUsize>,
}

impl Scene {
    fn publishing(version: &str) -> Self {
        // Un lien dans le même système de fichiers évite d'écrire un exécutable
        // pendant qu'un autre test lance un processus (ETXTBSY sous Linux).
        let directory = tempfile::tempdir_in(env!("CARGO_TARGET_TMPDIR")).unwrap();
        let exe = directory.path().join(EXE);
        if cfg!(windows) {
            fs::copy(env!("CARGO_BIN_EXE_myeasytoolkit"), exe).unwrap();
        } else {
            fs::hard_link(env!("CARGO_BIN_EXE_myeasytoolkit"), exe).unwrap();
        }
        let mut scene = Self {
            directory,
            home: tempfile::tempdir().unwrap(),
            key: new_key(),
            files: HashMap::new(),
            test_files: HashMap::new(),
            installed: INSTALLED,
            locale: "fr_FR.UTF-8",
            requests: Arc::default(),
        };
        let (_, archive) = artifact(version);
        scene.publish(manifest(version, &artifact_name(), &archive));
        scene.files.insert(artifact_name(), archive);
        scene
    }

    fn publish(&mut self, manifest: Vec<u8>) {
        Self::publish_to(&self.key, &mut self.files, manifest);
    }

    fn publish_test(&mut self, version: &str) {
        let (_, archive) = artifact(version);
        let file = artifact_name();
        Self::publish_to(
            &self.key,
            &mut self.test_files,
            manifest(version, &file, &archive),
        );
        self.test_files.insert(file, archive);
    }

    fn publish_to(key: &KeyPair, files: &mut HashMap<String, Vec<u8>>, manifest: Vec<u8>) {
        let signature = minisign::sign(None, &key.sk, manifest.as_slice(), None, None).unwrap();
        files.insert(
            "manifest.json.minisig".into(),
            signature.into_string().into(),
        );
        files.insert("manifest.json".into(), manifest);
    }

    fn exe(&self) -> PathBuf {
        self.directory.path().join(EXE)
    }

    fn serve(&self) -> String {
        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        let url = format!("http://{}/", listener.local_addr().unwrap());
        let files = self.files.clone();
        let test_files = self.test_files.clone();
        let requests = self.requests.clone();
        thread::spawn(move || {
            for stream in listener.incoming() {
                requests.fetch_add(1, Ordering::SeqCst);
                let mut stream = stream.unwrap();
                let mut lines = BufReader::new(stream.try_clone().unwrap()).lines();
                let request = lines.next().unwrap().unwrap();
                lines.find(|line| line.as_ref().is_ok_and(|line| line.is_empty()));
                let path = request.split(' ').nth(1).unwrap();
                let file = path
                    .strip_prefix("/releases/latest/")
                    .and_then(|path| files.get(path))
                    .or_else(|| {
                        path.strip_prefix("/releases/test/")
                            .and_then(|path| test_files.get(path))
                    });
                let (status, body) = match file {
                    Some(body) => ("200 OK", body.as_slice()),
                    None => ("404 Not Found", &b""[..]),
                };
                let head = format!(
                    "HTTP/1.1 {status}\r\nContent-Length: {}\r\nConnection: close\r\n\r\n",
                    body.len()
                );
                let _ = stream.write_all(head.as_bytes());
                let _ = stream.write_all(body);
            }
        });
        url
    }

    fn run_from(&self, mut command: Command, base_url: &str, arguments: &[&str]) -> Output {
        command
            .arg("update")
            .args(arguments)
            .env("HOME", self.home.path())
            .env("APPDATA", self.home.path())
            .env_remove("XDG_CONFIG_HOME")
            .env("LC_ALL", self.locale)
            .env("MET_UPDATE_BASE_URL", base_url)
            .env("MET_UPDATE_KEYS", self.key.pk.to_base64())
            .env("MET_UPDATE_INSTALLED", self.installed)
            .env("MET_GITHUB_TOKEN", "local-test-value")
            .output()
            .unwrap()
    }

    fn run_at(&self, base_url: &str, arguments: &[&str]) -> Output {
        self.run_from(Command::new(self.exe()), base_url, arguments)
    }

    fn run(&self, arguments: &[&str]) -> Output {
        self.run_at(&self.serve(), arguments)
    }

    /// La commande échoue avec ce message et ne laisse aucune trace dans le dossier.
    fn assert_refused(&self, expected: &str) {
        let before = fs::metadata(self.exe()).unwrap().len();
        let output = self.run(&[]);
        assert_failure(&output, expected);
        assert_eq!(fs::metadata(self.exe()).unwrap().len(), before);
        assert_eq!(self.installed_files(), [EXE]);
    }

    fn installed_files(&self) -> Vec<String> {
        let mut names: Vec<_> = fs::read_dir(self.directory.path())
            .unwrap()
            .map(|entry| entry.unwrap().file_name().into_string().unwrap())
            .collect();
        names.sort();
        names
    }

    fn channel_file(&self) -> PathBuf {
        let folder = if cfg!(windows) {
            "MyEasyToolkit"
        } else if cfg!(target_os = "macos") {
            "Library/Application Support/myeasytoolkit"
        } else {
            ".config/myeasytoolkit"
        };
        self.home.path().join(folder).join("update-channel")
    }
}

fn text(output: &Output) -> String {
    format!(
        "{}{}",
        String::from_utf8_lossy(&output.stdout),
        String::from_utf8_lossy(&output.stderr)
    )
}

#[track_caller]
fn assert_code(output: &Output, code: i32) {
    assert_eq!(output.status.code(), Some(code), "{}", text(output));
}

#[track_caller]
fn assert_failure(output: &Output, expected: &str) {
    assert_code(output, 1);
    let message = String::from_utf8_lossy(&output.stderr);
    assert!(message.contains(expected), "{message}");
}

#[test]
fn check_reports_a_newer_version_without_installing_it() {
    let scene = Scene::publishing(PUBLISHED);
    let output = scene.run(&["--check"]);
    assert_code(&output, 100);
    assert!(text(&output).contains(PUBLISHED), "{}", text(&output));
    assert!(text(&output).contains(INSTALLED), "{}", text(&output));
    assert_eq!(scene.installed_files(), [EXE]);
}

#[test]
fn check_succeeds_when_up_to_date() {
    let mut scene = Scene::publishing(PUBLISHED);
    scene.installed = PUBLISHED;
    let output = scene.run(&["--check"]);
    assert_code(&output, 0);
    assert!(text(&output).contains("à jour"), "{}", text(&output));
}

#[test]
fn update_replaces_the_running_binary_and_keeps_the_previous_one() {
    let scene = Scene::publishing(PUBLISHED);
    let before = fs::read(scene.exe()).unwrap();
    let output = scene.run(&[]);
    assert_code(&output, 0);
    assert!(fs::read(scene.exe()).unwrap() == artifact(PUBLISHED).0);
    assert!(fs::read(scene.directory.path().join(PREVIOUS)).unwrap() == before);
    assert_eq!(scene.installed_files(), [EXE, PREVIOUS]);
    let version = Command::new(scene.exe())
        .arg("--version")
        .env_remove("MET_GITHUB_TOKEN")
        .output()
        .unwrap();
    assert_eq!(text(&version).trim(), format!("myeasytoolkit {PUBLISHED}"));
}

#[test]
fn a_second_update_replaces_the_kept_version() {
    let scene = Scene::publishing(PUBLISHED);
    let previous = scene.directory.path().join(PREVIOUS);
    fs::write(&previous, "ancienne version").unwrap();
    assert_code(&scene.run(&[]), 0);
    assert_ne!(fs::read(previous).unwrap(), b"ancienne version");
}

#[test]
fn update_does_nothing_when_up_to_date() {
    let mut scene = Scene::publishing(PUBLISHED);
    scene.installed = PUBLISHED;
    let output = scene.run(&[]);
    assert_code(&output, 0);
    assert!(text(&output).contains("à jour"), "{}", text(&output));
    assert_eq!(scene.installed_files(), [EXE]);
}

#[test]
fn an_older_published_version_is_never_installed() {
    let mut scene = Scene::publishing(PUBLISHED);
    scene.installed = "999.0.0";
    let output = scene.run(&[]);
    assert_code(&output, 0);
    assert!(text(&output).contains("plus ancienne"), "{}", text(&output));
    assert_eq!(scene.installed_files(), [EXE]);
}

#[test]
fn the_saved_channel_selects_the_release_and_implicitly_preserves_a_newer_test_build() {
    let mut scene = Scene::publishing(PUBLISHED);
    scene.publish_test(PREVIEW);
    let server = scene.serve();
    let default = scene.run_at(&server, &["--check"]);
    assert_code(&default, 100);
    assert!(text(&default).contains(PUBLISHED));
    assert!(!scene.channel_file().exists());

    assert_code(&scene.run_at(&server, &["--channel", "test"]), 0);
    assert_eq!(fs::read_to_string(scene.channel_file()).unwrap(), "test\n");
    assert_eq!(scene.requests.load(Ordering::SeqCst), 2);
    let test = scene.run_at(&server, &["--check"]);
    assert_code(&test, 100);
    assert!(text(&test).contains(PREVIEW));

    scene.installed = PREVIEW;
    assert_code(&scene.run_at(&server, &["--channel", "stable"]), 0);
    assert_eq!(
        fs::read_to_string(scene.channel_file()).unwrap(),
        "stable\n"
    );
    let stable = scene.run_at(&server, &[]);
    assert_code(&stable, 0);
    assert!(text(&stable).contains("plus ancienne"));
    assert_eq!(scene.installed_files(), [EXE]);
    assert_eq!(scene.requests.load(Ordering::SeqCst), 6);
}

#[test]
fn an_invalid_channel_is_refused_and_an_explicit_choice_can_repair_it() {
    let scene = Scene::publishing(PUBLISHED);
    let server = scene.serve();
    assert_code(&scene.run_at(&server, &["--channel", "nightly"]), 2);
    assert!(!scene.channel_file().exists());
    assert_code(&scene.run_at(&server, &["--channel", "test"]), 0);
    fs::write(scene.channel_file(), "nightly\n").unwrap();
    assert_failure(&scene.run_at(&server, &[]), "Canal de mise à jour invalide");
    assert_eq!(scene.requests.load(Ordering::SeqCst), 0);
    assert_code(&scene.run_at(&server, &["--channel", "stable"]), 0);
    assert_code(&scene.run_at(&server, &["--check"]), 100);
}

#[test]
fn a_signed_prerelease_in_stable_is_refused() {
    Scene::publishing(PREVIEW).assert_refused("Manifeste");
}

#[test]
fn a_downgrade_requires_the_exact_published_version_on_stable() {
    let mut scene = Scene::publishing(PUBLISHED);
    scene.installed = "999.0.0-test.1";
    let server = scene.serve();
    assert_code(&scene.run_at(&server, &["--channel", "test"]), 0);
    assert_failure(
        &scene.run_at(&server, &["--allow-downgrade", PUBLISHED]),
        "canal stable",
    );
    assert_eq!(scene.requests.load(Ordering::SeqCst), 0);
    assert_code(&scene.run_at(&server, &["--channel", "stable"]), 0);
    assert_failure(
        &scene.run_at(&server, &["--allow-downgrade", "0.0.2"]),
        "version autorisée",
    );
    assert_eq!(scene.installed_files(), [EXE]);
    let before = fs::read(scene.exe()).unwrap();
    assert_code(&scene.run_at(&server, &["--allow-downgrade", PUBLISHED]), 0);
    assert!(fs::read(scene.exe()).unwrap() == artifact(PUBLISHED).0);
    assert!(fs::read(scene.directory.path().join(PREVIOUS)).unwrap() == before);
    assert_eq!(scene.requests.load(Ordering::SeqCst), 5);
}

#[cfg(unix)]
#[test]
fn installing_from_test_downloads_the_artifact_from_test() {
    let mut scene = Scene::publishing(PUBLISHED);
    scene.publish_test(PREVIEW);
    let server = scene.serve();
    assert_code(&scene.run_at(&server, &["--channel", "test"]), 0);
    assert_code(&scene.run_at(&server, &[]), 0);
    assert!(fs::read(scene.exe()).unwrap() == artifact(PREVIEW).0);
    assert_eq!(scene.requests.load(Ordering::SeqCst), 3);
}

#[test]
fn a_manifest_signed_with_another_key_is_refused() {
    let mut scene = Scene::publishing(PUBLISHED);
    scene.key = new_key();
    scene.assert_refused("Signature");
}

#[test]
fn a_manifest_altered_after_signing_is_refused() {
    let mut scene = Scene::publishing(PUBLISHED);
    let manifest = scene.files.get_mut("manifest.json").unwrap();
    *manifest = String::from_utf8(manifest.clone())
        .unwrap()
        .replace(PUBLISHED, "999.0.0")
        .into_bytes();
    scene.assert_refused("Signature");
}

#[test]
fn an_altered_archive_is_refused() {
    let mut scene = Scene::publishing(PUBLISHED);
    let archive = scene.files.get_mut(&artifact_name()).unwrap();
    let middle = archive.len() / 2;
    archive[middle] ^= 1;
    scene.assert_refused("ne correspond pas");
}

#[test]
fn an_archive_longer_than_signed_is_refused() {
    let mut scene = Scene::publishing(PUBLISHED);
    scene.files.get_mut(&artifact_name()).unwrap().push(0);
    scene.assert_refused("ne correspond pas");
}

#[test]
fn a_manifest_without_this_platform_is_refused() {
    let mut scene = Scene::publishing(PUBLISHED);
    scene.publish(manifest(PUBLISHED, "myeasytoolkit-plan9-mips.tar.gz", b""));
    scene.assert_refused(&artifact_name());
}

#[test]
fn a_signed_manifest_of_another_format_or_product_is_refused() {
    for (ours, other) in [
        (r#""schema":1"#, r#""schema":2"#),
        (r#":"myeasytoolkit""#, r#":"autre-outil""#),
    ] {
        let mut scene = Scene::publishing(PUBLISHED);
        let manifest = String::from_utf8(scene.files["manifest.json"].clone()).unwrap();
        assert!(manifest.contains(ours));
        scene.publish(manifest.replace(ours, other).into_bytes());
        scene.assert_refused("Manifeste");
    }
}

#[test]
fn a_binary_that_announces_another_version_is_refused() {
    let mut scene = Scene::publishing(PUBLISHED);
    let (_, archive) = artifact("0.0.0");
    scene.publish(manifest("999.0.0", &artifact_name(), &archive));
    scene.files.insert(artifact_name(), archive);
    scene.assert_refused("ne démarre pas");
}

#[test]
fn a_server_without_signed_manifest_is_reported() {
    let mut scene = Scene::publishing(PUBLISHED);
    scene.files.clear();
    scene.assert_refused("404");
}

#[test]
fn an_unreachable_server_is_reported_as_a_network_problem() {
    let scene = Scene::publishing(PUBLISHED);
    let closed = TcpListener::bind("127.0.0.1:0").unwrap();
    let url = format!("http://{}/", closed.local_addr().unwrap());
    drop(closed);
    assert_failure(&scene.run_at(&url, &["--check"]), "connexion réseau");
}

#[cfg(unix)]
#[test]
fn a_read_only_directory_is_reported_before_downloading() {
    use std::os::unix::fs::PermissionsExt;
    let mut scene = Scene::publishing(PUBLISHED);
    scene.files.remove(&artifact_name());
    let directory = scene.directory.path();
    fs::set_permissions(directory, fs::Permissions::from_mode(0o555)).unwrap();
    // Root écrit malgré les permissions : le cas n'existe pas pour lui.
    let writable = fs::write(directory.join("essai"), "").is_ok();
    let output = scene.run(&[]);
    fs::set_permissions(directory, fs::Permissions::from_mode(0o755)).unwrap();
    if !writable {
        assert_failure(&output, "écriture");
    }
}

#[cfg(unix)]
#[test]
fn a_symbolic_link_is_followed_and_kept() {
    let scene = Scene::publishing(PUBLISHED);
    let links = tempfile::tempdir().unwrap();
    let link = links.path().join("met");
    std::os::unix::fs::symlink(scene.exe(), &link).unwrap();
    let output = scene.run_from(Command::new(&link), &scene.serve(), &[]);
    assert_code(&output, 0);
    assert!(link.is_symlink());
    assert!(fs::read(scene.exe()).unwrap() == artifact(PUBLISHED).0);
}

#[test]
fn unknown_arguments_are_rejected() {
    let scene = Scene::publishing(PUBLISHED);
    let output = scene.run(&["--chekc"]);
    assert_code(&output, 2);
    assert!(text(&output).contains("--check"), "{}", text(&output));
}

#[test]
fn help_documents_the_command() {
    let scene = Scene::publishing(PUBLISHED);
    let output = scene.run(&["--help"]);
    assert_code(&output, 0);
    assert!(text(&output).contains("100"), "{}", text(&output));
    let general = Command::new(scene.exe()).arg("--help").output().unwrap();
    assert!(text(&general).contains("myeasytoolkit update"));
}

#[test]
fn the_command_speaks_the_language_of_the_system() {
    let mut scene = Scene::publishing(PUBLISHED);
    for (locale, usage, newer, unknown) in [
        (
            "fr_FR.UTF-8",
            "Usage : ",
            "est disponible",
            "Option inconnue",
        ),
        ("en_US.UTF-8", "Usage: ", "is available", "Unknown option"),
        // Neither French nor English: English.
        ("de_DE.UTF-8", "Usage: ", "is available", "Unknown option"),
    ] {
        scene.locale = locale;
        let help = text(&scene.run(&["--help"]));
        assert!(help.contains(usage) && help.contains("100"), "{help}");
        let check = text(&scene.run(&["--check"]));
        assert!(check.contains(newer), "{check}");
        let error = text(&scene.run(&["--chekc"]));
        assert!(error.contains(unknown), "{error}");
        let general = Command::new(scene.exe())
            .arg("--help")
            .env("LC_ALL", locale)
            .output()
            .unwrap();
        let general = text(&general);
        assert!(general.contains(usage), "{general}");
    }
}

impl Scene {
    /// Open the interface, quit once `expected` is on screen, and give what was displayed.
    fn open_until(&self, base_url: &str, variables: &[(&str, &str)], expected: &str) -> String {
        let pty = native_pty_system()
            .openpty(PtySize {
                rows: 24,
                cols: 100,
                pixel_width: 0,
                pixel_height: 0,
            })
            .unwrap();
        let home = self.home.path();
        let mut command = CommandBuilder::new(self.exe());
        command.cwd(home);
        command.env_remove("XDG_CACHE_HOME");
        command.env_remove("XDG_CONFIG_HOME");
        command.env_remove("MYEASYTOOLKIT_NO_UPDATE_CHECK");
        for (name, value) in [
            ("TERM", "xterm-256color"),
            ("LC_ALL", self.locale),
            ("HOME", home.to_str().unwrap()),
            ("APPDATA", home.to_str().unwrap()),
            ("LOCALAPPDATA", home.to_str().unwrap()),
            ("MET_UPDATE_BASE_URL", base_url),
            ("MET_UPDATE_KEYS", &self.key.pk.to_base64()),
            ("MET_UPDATE_INSTALLED", self.installed),
        ]
        .iter()
        .chain(variables)
        {
            command.env(name, value);
        }
        let mut child = pty.slave.spawn_command(command).unwrap();
        drop(pty.slave);
        let mut reader = pty.master.try_clone_reader().unwrap();
        let mut writer = pty.master.take_writer().unwrap();
        let displayed = Arc::new(Mutex::new(Vec::new()));
        let sink = displayed.clone();
        thread::spawn(move || {
            let mut buffer = [0; 4096];
            while let Ok(count @ 1..) = reader.read(&mut buffer) {
                sink.lock().unwrap().extend_from_slice(&buffer[..count]);
            }
        });
        // Windows peut couper un texte par une séquence : seul l'écran obtenu compte.
        let screen = || {
            let mut terminal = vt100::Parser::new(24, 100, 0);
            terminal.process(&displayed.lock().unwrap());
            terminal.screen().contents()
        };
        let deadline = Instant::now() + Duration::from_secs(15);
        while !screen().contains(expected) {
            assert!(Instant::now() < deadline, "{expected} :\n{}", screen());
            thread::sleep(Duration::from_millis(20));
        }
        writer.write_all(b"q").unwrap();
        while child.try_wait().unwrap().is_none() {
            assert!(Instant::now() < deadline, "{}", screen());
            thread::sleep(Duration::from_millis(20));
        }
        let displayed = displayed.lock().unwrap();
        String::from_utf8_lossy(&displayed).into_owned()
    }
}

#[test]
fn the_interface_announces_a_newer_version_after_one_request_a_day() {
    // Même pile que les tests de console, qui plantaient sur Linux amd64/musl.
    thread::Builder::new()
        .stack_size(8 * 1024 * 1024)
        .spawn(check_announcements)
        .unwrap()
        .join()
        .unwrap();
}

fn check_announcements() {
    let mut scene = Scene::publishing(PUBLISHED);
    scene.publish_test(PREVIEW);
    let server = scene.serve();
    let silent = ("MYEASYTOOLKIT_NO_UPDATE_CHECK", "1");
    scene.open_until(&server, &[silent], "Local");
    assert_eq!(scene.requests.load(Ordering::SeqCst), 0);
    let announced = format!("Version {PUBLISHED}");
    scene.open_until(&server, &[], &announced);
    // The manifest and its signature.
    assert_eq!(scene.requests.load(Ordering::SeqCst), 2);
    scene.open_until(&server, &[], &announced);
    assert_eq!(scene.requests.load(Ordering::SeqCst), 2);
    let displayed = scene.open_until(&server, &[silent], "Local");
    assert!(!displayed.contains(&announced), "{displayed}");
    assert_code(&scene.run_at(&server, &["--channel", "test"]), 0);
    scene.open_until(&server, &[], &format!("Version {PREVIEW}"));
    assert_eq!(scene.requests.load(Ordering::SeqCst), 4);
    assert_code(&scene.run_at(&server, &["--channel", "stable"]), 0);
    scene.open_until(&server, &[], &announced);
    assert_eq!(scene.requests.load(Ordering::SeqCst), 4);
}
