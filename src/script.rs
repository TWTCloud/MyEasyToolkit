use crate::{
    description,
    elevation::Elevation,
    repository::{Entry, GITHUB_TOKEN_ENV},
    run_options::RunOptions,
    texts::{t, Problem},
};
use std::{
    path::{Path, PathBuf},
    process::Command,
};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Shell {
    Bash,
    PowerShell,
}

/// The interpreter a file needs, if it is a script.
pub fn shell(entry: &Entry) -> Option<Shell> {
    if entry.directory {
        return None;
    }
    let name = description::leaf(entry).to_ascii_lowercase();
    if name.ends_with(".sh") {
        Some(Shell::Bash)
    } else if name.ends_with(".ps1") {
        Some(Shell::PowerShell)
    } else {
        None
    }
}

pub fn is_script(entry: &Entry) -> bool {
    shell(entry).is_some()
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
    pub fn path(&self, shell: Shell) -> Option<&Path> {
        match shell {
            Shell::Bash => self.bash.as_deref(),
            Shell::PowerShell => self.powershell.as_deref(),
        }
    }
    pub fn supports(&self, entry: &Entry) -> bool {
        shell(entry).is_some_and(|shell| self.path(shell).is_some())
    }
}
fn find_program(paths: &[PathBuf], names: &[&str]) -> Option<PathBuf> {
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

fn script_command(interpreter: &Path, script_path: &Path, is_ps: bool, windows: bool) -> Command {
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

pub fn can_use_sudo(shell: Shell) -> bool {
    Elevation::detect(shell).is_some()
}

/// A confirmed script, with a private copy for downloads and elevated runs.
pub fn prepare_script(
    entry: &Entry,
    data: &[u8],
    options: &RunOptions,
    elevate: bool,
) -> Result<(Command, Option<tempfile::TempDir>), Problem> {
    let shell = shell(entry).ok_or_else(|| t().invalid_path.problem())?;
    let is_ps = shell == Shell::PowerShell;
    let failed = |error: std::io::Error| (t().console_problem)(&error.to_string());
    let sudo = if elevate {
        if !options.environment.is_empty() {
            return Err(t().sudo_environment.problem());
        }
        Some(Elevation::detect(shell).ok_or_else(|| t().sudo_unavailable.problem())?)
    } else {
        None
    };
    let (path, temporary) = match (entry.url.to_file_path(), elevate) {
        (Ok(path), false) => (path, None),
        _ => {
            let mut builder = tempfile::Builder::new();
            builder.prefix("myeasytoolkit-");
            #[cfg(unix)]
            {
                use std::os::unix::fs::PermissionsExt;

                builder.permissions(std::fs::Permissions::from_mode(0o700));
            }
            let dir = if elevate {
                // Use the system's sticky temporary directory for privileged runs.
                #[cfg(unix)]
                {
                    use std::os::unix::fs::MetadataExt;
                    let metadata = std::fs::metadata("/tmp").map_err(failed)?;
                    if metadata.uid() != 0
                        || (metadata.mode() & 0o022 != 0 && metadata.mode() & 0o1000 == 0)
                    {
                        return Err(t().sudo_unavailable.problem());
                    }
                }
                builder.tempdir_in("/tmp")
            } else {
                builder.tempdir()
            }
            .map_err(failed)?;
            let path = dir
                .path()
                .join(if is_ps { "script.ps1" } else { "script.sh" });
            // Close the file before launching PowerShell on Windows.
            std::fs::write(&path, data).map_err(failed)?;
            (path, Some(dir))
        }
    };
    if let Some(sudo) = sudo {
        return Ok((sudo.command(&path, data, &options.arguments), temporary));
    }
    let interpreters = Interpreters::detect();
    let interpreter = interpreters
        .path(shell)
        .ok_or_else(|| (t().shell_missing)(shell))?;
    let interpreter = std::path::absolute(interpreter).map_err(failed)?;
    let mut command = script_command(&interpreter, &path, is_ps, cfg!(windows));
    command.args(&options.arguments);
    if !options.environment.is_empty() {
        // The PTY chooses its working directory from HOME or USERPROFILE by default.
        // Keep that choice independent of the environment passed to this script.
        if let Some(dir) = std::env::home_dir()
            .filter(|dir| dir.is_dir())
            .or_else(|| std::env::current_dir().ok())
        {
            command.current_dir(dir);
        }
    }
    command.envs(
        options
            .environment
            .iter()
            .map(|(name, value)| (name, value)),
    );
    command.env_remove(GITHUB_TOKEN_ENV);
    Ok((command, temporary))
}

/// Run a script without the console; `Err` holds its exit code.
#[cfg(test)]
pub fn execute_script(entry: &Entry, data: &[u8]) -> Result<(), Option<i32>> {
    let (mut command, _temporary) =
        prepare_script(entry, data, &RunOptions::default(), false).map_err(|_| None)?;
    let status = command.status().map_err(|_| None)?;
    if status.success() {
        Ok(())
    } else {
        Err(status.code())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use url::Url;

    #[cfg(unix)]
    #[test]
    fn elevated_local_scripts_use_a_private_copy_of_the_confirmed_bytes() {
        if !can_use_sudo(Shell::Bash) {
            return;
        }
        let directory = tempfile::tempdir().unwrap();
        let path = directory.path().join("test.sh");
        std::fs::write(&path, "local bytes").unwrap();
        let entry = Entry {
            name: "test.sh".into(),
            url: Url::from_file_path(path).unwrap(),
            directory: false,
        };
        let (_, private) =
            prepare_script(&entry, b"confirmed bytes", &RunOptions::default(), true).unwrap();
        assert_eq!(
            std::fs::read(private.unwrap().path().join("script.sh")).unwrap(),
            b"confirmed bytes"
        );
    }

    #[cfg(unix)]
    #[test]
    fn downloaded_scripts_have_a_private_temporary_directory() {
        use std::os::unix::fs::PermissionsExt;

        let entry = Entry {
            name: "script.sh".into(),
            url: Url::parse("https://example.test/script.sh").unwrap(),
            directory: false,
        };
        let (_, temporary) =
            prepare_script(&entry, b"exit 0\n", &RunOptions::default(), false).unwrap();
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
