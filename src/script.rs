use crate::{console, description, location::location_label, repository::Entry};
use std::{
    path::{Path, PathBuf},
    process::Command,
};

pub fn is_script(entry: &Entry) -> bool {
    !entry.directory
        && (description::leaf(entry)
            .to_ascii_lowercase()
            .ends_with(".sh")
            || description::leaf(entry)
                .to_ascii_lowercase()
                .ends_with(".ps1"))
}

#[derive(Clone, Debug, Default)]
pub struct Interpreters {
    pub bash: Option<PathBuf>,
    pub powershell: Option<PathBuf>,
}
impl Interpreters {
    pub fn detect() -> Self {
        let paths: Vec<PathBuf> = std::env::var_os("PATH")
            .map(|v| std::env::split_paths(&v).collect())
            .unwrap_or_default();
        let bash = if cfg!(windows) {
            &["bash.exe"][..]
        } else {
            &["bash"][..]
        };
        let powershell = if cfg!(windows) {
            &["pwsh.exe", "powershell.exe"][..]
        } else {
            &["pwsh", "powershell"][..]
        };
        Self {
            bash: find_program(&paths, bash),
            powershell: find_program(&paths, powershell),
        }
    }
    pub fn supports(&self, entry: &Entry) -> bool {
        let name = description::leaf(entry).to_ascii_lowercase();
        !entry.directory
            && ((name.ends_with(".sh") && self.bash.is_some())
                || (name.ends_with(".ps1") && self.powershell.is_some()))
    }
}
pub fn find_program(paths: &[PathBuf], names: &[&str]) -> Option<PathBuf> {
    for name in names {
        for path in paths {
            let candidate = path.join(name);
            if let Ok(meta) = candidate.metadata() {
                #[cfg(unix)]
                let executable = {
                    use std::os::unix::fs::PermissionsExt;
                    meta.permissions().mode() & 0o111 != 0
                };
                #[cfg(not(unix))]
                let executable = true;
                if meta.is_file() && executable {
                    return Some(candidate);
                }
            }
        }
    }
    None
}

pub fn script_command(
    interpreter: &Path,
    script_path: &Path,
    is_ps: bool,
    windows: bool,
) -> Command {
    let mut command = Command::new(interpreter);
    if is_ps {
        command.arg("-NoProfile");
        if windows {
            // Scope the override to the PowerShell process that runs this script.
            command.args(["-ExecutionPolicy", "Bypass"]);
        }
        command.arg("-File");
    }
    command.arg(script_path);
    command
}

pub fn prepare_script(
    entry: &Entry,
    data: &[u8],
) -> Result<(Command, Option<tempfile::TempDir>), String> {
    let is_ps = description::leaf(entry)
        .to_ascii_lowercase()
        .ends_with(".ps1");
    let local_path = entry.url.to_file_path().ok();
    let temporary = if local_path.is_none() {
        let mut builder = tempfile::Builder::new();
        builder.prefix("myeasytoolkit-");
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;

            builder.permissions(std::fs::Permissions::from_mode(0o700));
        }
        let dir = builder.tempdir().map_err(|e| e.to_string())?;
        let path = dir
            .path()
            .join(if is_ps { "script.ps1" } else { "script.sh" });
        // Close the file before launching PowerShell on Windows.
        std::fs::write(&path, data).map_err(|e| e.to_string())?;
        Some((dir, path))
    } else {
        None
    };
    let path = local_path
        .as_deref()
        .or_else(|| temporary.as_ref().map(|(_, path)| path.as_path()))
        .ok_or_else(|| "Chemin du script indisponible.".to_owned())?;
    let interpreters = Interpreters::detect();
    let interpreter = if is_ps {
        interpreters.powershell
    } else {
        interpreters.bash
    }
    .ok_or_else(|| {
        if is_ps {
            "PowerShell est introuvable."
        } else {
            "Bash est introuvable."
        }
        .to_owned()
    })?;
    let command = script_command(&interpreter, path, is_ps, cfg!(windows));
    Ok((command, temporary.map(|(dir, _)| dir)))
}

#[cfg(test)]
pub fn execute_script(entry: &Entry, data: &[u8]) -> Result<(), String> {
    let (mut command, _temporary) = prepare_script(entry, data)?;
    let status = command.status().map_err(|e| e.to_string())?;
    if status.success() {
        Ok(())
    } else {
        Err(format!("code de sortie : {status}"))
    }
}

pub fn run_script(
    entry: &Entry,
    data: &[u8],
    wait_for_user: bool,
    pause_on_error: bool,
) -> Result<(), String> {
    let (command, _temporary) = prepare_script(entry, data)?;
    console::run(
        &location_label(&entry.url),
        &command,
        wait_for_user,
        pause_on_error,
    )
}

#[cfg(test)]
mod tests {
    use super::*;
    use url::Url;

    #[cfg(unix)]
    #[test]
    fn downloaded_scripts_have_a_private_temporary_directory() {
        use std::os::unix::fs::PermissionsExt;

        let entry = Entry {
            name: "script.sh".into(),
            url: Url::parse("https://example.test/script.sh").unwrap(),
            directory: false,
        };
        let (_, temporary) = prepare_script(&entry, b"exit 0\n").unwrap();
        let directory = temporary.unwrap();
        let permissions = directory.path().metadata().unwrap().permissions();
        assert_eq!(permissions.mode() & 0o077, 0);
    }

    #[test]
    fn script_command_scopes_windows_policy_to_the_powershell_child() {
        let interpreter = Path::new("interpreter path");
        let script = Path::new("script path/test.ps1");
        let args = |is_ps, windows| {
            script_command(interpreter, script, is_ps, windows)
                .get_args()
                .map(|arg| arg.to_os_string())
                .collect::<Vec<_>>()
        };
        assert_eq!(
            args(true, true),
            [
                "-NoProfile",
                "-ExecutionPolicy",
                "Bypass",
                "-File",
                "script path/test.ps1"
            ]
        );
        assert_eq!(
            args(true, false),
            ["-NoProfile", "-File", "script path/test.ps1"]
        );
        assert_eq!(args(false, true), ["script path/test.ps1"]);
        assert_eq!(args(false, false), ["script path/test.ps1"]);
    }

    #[cfg(windows)]
    #[test]
    fn powershell_executes_selected_scripts_under_a_restricted_parent_policy() {
        const CHILD: &str = "MET_POLICY_TEST_CHILD";
        const MARKER: &str = "MET_POLICY_TEST_MARKER";
        if std::env::var_os(CHILD).is_none() {
            let dir = tempfile::tempdir().unwrap();
            for legacy in [false, true] {
                let marker = dir.path().join("script result.txt");
                let mut child = Command::new(std::env::current_exe().unwrap());
                child
                    .args([
                        "--exact",
                        "script::tests::powershell_executes_selected_scripts_under_a_restricted_parent_policy",
                        "--nocapture",
                    ])
                    .env(CHILD, if legacy { "legacy" } else { "default" })
                    .env(MARKER, &marker)
                    .env("PSExecutionPolicyPreference", "Restricted");
                if legacy {
                    let system_root = PathBuf::from(std::env::var_os("SystemRoot").unwrap());
                    let legacy_dir = system_root.join("System32/WindowsPowerShell/v1.0");
                    #[cfg(target_arch = "x86_64")]
                    assert!(
                        legacy_dir.join("powershell.exe").is_file(),
                        "Windows PowerShell 5.1 missing"
                    );
                    if !legacy_dir.join("powershell.exe").is_file() {
                        continue;
                    }
                    child.env(
                        "PATH",
                        std::env::join_paths([
                            legacy_dir,
                            system_root.join("System32"),
                            system_root,
                        ])
                        .unwrap(),
                    );
                    // GitHub runs cargo under pwsh 7, whose module path can
                    // otherwise be inherited by Windows PowerShell 5.1.
                    child.env_remove("PSModulePath");
                }
                let result = child.output().unwrap();
                assert!(
                    result.status.success(),
                    "child test failed (legacy={legacy}): {}\n{}",
                    String::from_utf8_lossy(&result.stdout),
                    String::from_utf8_lossy(&result.stderr)
                );
                std::fs::remove_file(marker).unwrap();
            }
            return;
        }

        let interpreter = Interpreters::detect()
            .powershell
            .expect("PowerShell required");
        if std::env::var(CHILD).unwrap() == "legacy" {
            assert_eq!(interpreter.file_name().unwrap(), "powershell.exe");
        }
        let parent_policy = || {
            let result = Command::new(&interpreter)
                .args([
                    "-NoProfile",
                    "-NonInteractive",
                    "-Command",
                    "Get-ExecutionPolicy",
                ])
                .output()
                .unwrap();
            assert!(
                result.status.success(),
                "Get-ExecutionPolicy failed: {}",
                String::from_utf8_lossy(&result.stderr)
            );
            String::from_utf8_lossy(&result.stdout).trim().to_owned()
        };
        assert_eq!(parent_policy(), "Restricted");
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("script avec espaces.ps1");
        let marker = PathBuf::from(std::env::var_os(MARKER).unwrap());
        let script = b"Set-Content -LiteralPath $env:MET_POLICY_TEST_MARKER -Value ((Get-ExecutionPolicy).ToString() + '|' + $PSCommandPath)\n";
        std::fs::write(&path, script).unwrap();
        let baseline = Command::new(&interpreter)
            .args(["-NoProfile", "-File"])
            .arg(&path)
            .output()
            .unwrap();
        assert!(!baseline.status.success());
        assert!(!marker.exists());

        let local = Entry {
            name: "script avec espaces.ps1".into(),
            url: Url::from_file_path(&path).unwrap(),
            directory: false,
        };
        execute_script(&local, b"").expect("local script should run");
        let local_result = std::fs::read_to_string(&marker).unwrap();
        let (policy, executed_path) = local_result.trim().split_once('|').unwrap();
        assert_eq!(policy, "Bypass");
        assert_eq!(
            std::fs::canonicalize(executed_path).unwrap(),
            std::fs::canonicalize(&path).unwrap()
        );
        std::fs::remove_file(&marker).unwrap();
        let remote = Entry {
            name: "script.ps1".into(),
            url: Url::parse("https://example.test/script.ps1").unwrap(),
            directory: false,
        };
        execute_script(&remote, script).expect("downloaded script should run");
        let remote_result = std::fs::read_to_string(&marker).unwrap();
        let (policy, executed_path) = remote_result.trim().split_once('|').unwrap();
        assert_eq!(policy, "Bypass");
        assert!(!Path::new(executed_path).exists());
        assert!(execute_script(&remote, b"exit 42\n").is_err());
        assert_eq!(parent_policy(), "Restricted");
    }
}
