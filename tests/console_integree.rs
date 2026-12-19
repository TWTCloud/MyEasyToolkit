use portable_pty::{native_pty_system, CommandBuilder, PtySize};
use std::{
    io::{Read, Write},
    path::Path,
    process::Command,
    sync::mpsc,
    thread,
    time::{Duration, Instant},
};
use url::Url;

#[derive(Clone, Copy, PartialEq, Eq)]
enum OpenMode {
    Browser,
    Batch,
    Direct,
    DirectSudo,
    DirectCancel,
    DirectMissing,
}

impl OpenMode {
    fn is_direct(self) -> bool {
        !matches!(self, Self::Browser | Self::Batch)
    }
}

fn run_interactive_failure(mode: OpenMode, with_options: bool) {
    // Ces tests peuvent planter avec la pile par défaut sur Linux amd64/musl.
    if cfg!(all(
        target_os = "linux",
        target_arch = "x86_64",
        target_env = "musl"
    )) {
        let result = thread::Builder::new()
            .stack_size(8 * 1024 * 1024)
            .spawn(move || check_interactive_failure(mode, with_options))
            .unwrap()
            .join();
        if let Err(panic) = result {
            std::panic::resume_unwind(panic);
        }
        return;
    }
    check_interactive_failure(mode, with_options);
}

fn check_interactive_failure(mode: OpenMode, with_options: bool) {
    let directory = tempfile::tempdir().unwrap();
    let profile = tempfile::tempdir().unwrap();
    let (filename, script) = if cfg!(windows) {
        ("test.ps1", "if ($null -ne [Environment]::GetEnvironmentVariable('MET_GITHUB_TOKEN')) { exit 83 }\n$answer = Read-Host 'REPONSE?'\n[Console]::Error.WriteLine(\"ERREUR: $answer\")\nexit 1\n")
    } else {
        ("test.sh", "#!/usr/bin/env bash\nif [ -n \"${MET_GITHUB_TOKEN+x}\" ]; then exit 83; fi\nprintf 'REPONSE? '\nread -r answer\nprintf 'ERREUR: %s\\n' \"$answer\" >&2\nexit 1\n")
    };
    let options = if cfg!(windows) {
        "Write-Host ('OPTIONS [{0}] [{1}]' -f $args[0], $env:MET_OPTIONS_TEST)\n"
    } else {
        "printf 'OPTIONS [%s] [%s]\\n' \"$1\" \"$MET_OPTIONS_TEST\"\n"
    };
    let script = if mode == OpenMode::DirectSudo {
        format!("printf 'MET-EUID [%s]\\n' \"$EUID\"\n{script}")
    } else if with_options {
        format!("{options}{script}")
    } else {
        script.to_owned()
    };
    let path = directory.path().join(filename);
    if mode != OpenMode::DirectMissing {
        std::fs::write(&path, script).unwrap();
    }
    let pty = native_pty_system()
        .openpty(PtySize {
            rows: 30,
            cols: 100,
            pixel_width: 0,
            pixel_height: 0,
        })
        .unwrap();
    let mut command = CommandBuilder::new(env!("CARGO_BIN_EXE_myeasytoolkit"));
    command.cwd(directory.path());
    command.env("HOME", profile.path());
    command.env("APPDATA", profile.path());
    command.env("LOCALAPPDATA", profile.path());
    command.env("XDG_CONFIG_HOME", profile.path());
    command.env("XDG_STATE_HOME", profile.path());
    if mode.is_direct() {
        let url = Url::from_file_path(&path).unwrap();
        command.args(["run", url.as_str()]);
    }
    command.env("TERM", "xterm-256color");
    command.env("LC_ALL", "fr_FR.UTF-8");
    command.env("MYEASYTOOLKIT_NO_UPDATE_CHECK", "1");
    command.env("MET_GITHUB_TOKEN", "local-test-value");
    let mut child = pty.slave.spawn_command(command).unwrap();
    drop(pty.slave);
    let mut reader = pty.master.try_clone_reader().unwrap();
    let mut writer = pty.master.take_writer().unwrap();
    let (tx, rx) = mpsc::channel();
    thread::spawn(move || {
        let mut buf = [0; 8192];
        while let Ok(n) = reader.read(&mut buf) {
            if n == 0 || tx.send(buf[..n].to_vec()).is_err() {
                break;
            }
        }
    });
    let mut screen = vt100::Parser::new(30, 100, 1000);
    let mut wait_for = |text: &str| -> String {
        let deadline = Instant::now() + Duration::from_secs(15);
        while Instant::now() < deadline {
            if screen.screen().contents().contains(text) {
                return screen.screen().contents();
            }
            if let Ok(bytes) = rx.recv_timeout(Duration::from_millis(100)) {
                screen.process(&bytes);
            }
        }
        panic!(
            "'{text}' absent de l'écran : {}",
            screen.screen().contents()
        );
    };
    wait_for(filename);
    match mode {
        OpenMode::Batch => {
            // Le second « x » arrive trop tôt pour être une réponse : il est ignoré.
            writer.write_all(b" xx").unwrap();
            wait_for("Lancer ce script ?");
        }
        OpenMode::Browser => {
            writer.write_all(b"\r").unwrap();
            wait_for("Exécuter ce script");
        }
        OpenMode::Direct | OpenMode::DirectSudo | OpenMode::DirectCancel => {
            wait_for("Exécuter ce script");
            if mode == OpenMode::DirectCancel {
                writer.write_all(b"\r").unwrap();
                expect_exit(&mut *child, 130);
                check_journal(profile.path(), filename, false);
                return;
            }
            if mode == OpenMode::DirectSudo {
                writer.write_all(b"u").unwrap();
                wait_for("administrateur (root)");
            }
        }
        OpenMode::DirectMissing => {
            wait_for("Introuvable");
            writer.write_all(b"\x1b").unwrap();
            expect_exit(&mut *child, 1);
            check_journal(profile.path(), filename, false);
            return;
        }
    }
    if with_options {
        writer.write_all(b"aa").unwrap();
        wait_for("Un argument");
        writer.write_all(b"hello world\r").unwrap();
        wait_for("hello world");
        writer.write_all(b"v").unwrap();
        wait_for("Nom de la variable");
        writer.write_all(b"MET_OPTIONS_TEST\r").unwrap();
        wait_for("Valeur de la variable");
        writer.write_all(b"env=value\r").unwrap();
        wait_for("MET_OPTIONS_TEST =");
        writer.write_all(b"v").unwrap();
        wait_for("Nom de la variable");
        let home = if cfg!(windows) { "USERPROFILE" } else { "HOME" };
        writer.write_all(format!("{home}\r").as_bytes()).unwrap();
        wait_for("Valeur de la variable");
        writer.write_all(b"\r").unwrap();
        wait_for(&format!("{home} ="));
        writer.write_all(b"s").unwrap();
        wait_for("1 arg. · 2 var.");
    }
    // Une réponse n'est prise en compte qu'après le délai d'un double-clic.
    thread::sleep(Duration::from_secs(1));
    writer.write_all(b"x").unwrap();
    // Le code affiché avant la confirmation contient aussi la question.
    wait_for("En cours");
    if mode == OpenMode::DirectSudo {
        wait_for("MET-EUID [0]");
    }
    if with_options {
        wait_for("OPTIONS [hello world] [env=value]");
    }
    let console = wait_for("REPONSE?");
    assert!(
        !console.contains("ce script"),
        "La confirmation reste affichée : {console}"
    );
    assert!(
        !console.contains("Échap Retour"),
        "Les anciens boutons restent affichés : {console}"
    );
    writer.write_all(b"bonjour\r").unwrap();
    if mode == OpenMode::Batch {
        // La série ne s'arrête pas sur la console : la sortie se relit depuis le rapport.
        wait_for("Série terminée : 0 réussi, 1 échec");
        writer.write_all(b"\r").unwrap();
        wait_for("ERREUR: bonjour");
        writer.write_all(b"\x1b").unwrap();
        wait_for("Voir la sortie");
        writer.write_all(b"\x1b").unwrap();
        wait_for("1 coché");
        writer.write_all(b"q").unwrap();
        wait_for("Quitter MyEasyToolkit ?");
    } else {
        wait_for("ERREUR: bonjour");
        wait_for("Échec (code 1)");
        writer.write_all(b"\r").unwrap();
        if mode.is_direct() {
            expect_exit(&mut *child, 1);
            check_journal(profile.path(), filename, true);
            return;
        }
        wait_for("échec (code 1)");
    }
    writer.write_all(b"q").unwrap();
    expect_exit(&mut *child, 0);
    check_journal(profile.path(), filename, true);
}

fn expect_exit(child: &mut dyn portable_pty::Child, expected: u32) {
    let deadline = Instant::now() + Duration::from_secs(5);
    while Instant::now() < deadline {
        if let Some(status) = child.try_wait().unwrap() {
            assert_eq!(status.exit_code(), expected);
            return;
        }
        thread::sleep(Duration::from_millis(50));
    }
    let _ = child.kill();
    panic!("L'application ne s'est pas fermée");
}

fn check_journal(profile: &Path, filename: &str, launched: bool) {
    let journal = profile.join(if cfg!(windows) {
        "MyEasyToolkit/journal"
    } else if cfg!(target_os = "macos") {
        "Library/Application Support/myeasytoolkit/journal"
    } else {
        "myeasytoolkit/journal"
    });
    if !launched {
        assert!(!journal.exists());
        return;
    }
    let records = std::fs::read_dir(journal)
        .unwrap()
        .collect::<Result<Vec<_>, _>>()
        .unwrap();
    assert_eq!(records.len(), 1);
    let raw = std::fs::read_to_string(records[0].path()).unwrap();
    let entry: serde_json::Value = serde_json::from_str(&raw).unwrap();
    assert_eq!(entry["script"], filename);
    assert_eq!(entry["result"]["exit_code"], 1);
    assert!(entry["result"]["duration_ms"].is_u64());
    for value in [
        "bonjour",
        "hello world",
        "MET_OPTIONS_TEST",
        "env=value",
        "local-test-value",
    ] {
        assert!(
            !raw.contains(value),
            "Valeur d'exécution ou d'authentification consignée"
        );
    }
}

#[test]
fn single_script_has_a_clean_console() {
    run_interactive_failure(OpenMode::Browser, false);
}

#[test]
fn batch_script_has_a_clean_console() {
    run_interactive_failure(OpenMode::Batch, false);
}

#[test]
fn script_receives_the_confirmed_argument_and_variable() {
    run_interactive_failure(OpenMode::Browser, true);
}

#[test]
fn run_url_uses_the_same_confirmation_and_returns_the_script_status() {
    run_interactive_failure(OpenMode::Direct, false);
}

#[test]
fn run_url_with_sudo_executes_after_confirmation_on_the_linux_runner() {
    // The disposable hosted Linux runners provide passwordless sudo. Local tests
    // exercise the verifier with a reader stub and do not request elevation.
    if cfg!(target_os = "linux")
        && std::env::var("RUNNER_ENVIRONMENT").as_deref() == Ok("github-hosted")
        && std::env::var("GITHUB_ACTIONS").as_deref() == Ok("true")
    {
        run_interactive_failure(OpenMode::DirectSudo, false);
    }
}

#[test]
fn run_url_enter_cancels_the_confirmation() {
    run_interactive_failure(OpenMode::DirectCancel, false);
}

#[test]
fn run_url_distinguishes_a_missing_script_from_cancellation() {
    run_interactive_failure(OpenMode::DirectMissing, false);
}

#[test]
fn run_url_refuses_to_start_without_a_terminal() {
    let output = Command::new(env!("CARGO_BIN_EXE_myeasytoolkit"))
        .args(["run", "https://example.test/script.sh"])
        .env("LC_ALL", "en_US.UTF-8")
        .output()
        .unwrap();
    assert_eq!(output.status.code(), Some(2));
    assert!(String::from_utf8_lossy(&output.stderr).contains("interactive terminal"));
}
