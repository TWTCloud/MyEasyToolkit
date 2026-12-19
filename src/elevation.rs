use crate::{script::Shell, texts::t};
use sha2::{Digest, Sha256};
use std::{
    path::{Path, PathBuf},
    process::Command,
};

/// Verify a root-owned copy after sudo has authenticated. The script's stdin stays
/// connected to the console, and its content never appears in sudo's command line.
const VERIFY_AND_RUN: &str = r##"
set -e
source=$1 limit=$2 expected=$3 verifier=$4 algorithm=$5 interpreter=$6 shell=$7 failure=$8 sudo=$9
shift 9
fail() { printf '%s\n' "$failure" >&2; exit 1; }
caller=${SUDO_UID-} group=${SUDO_GID-}
[[ $caller =~ ^[0-9]+$ && $group =~ ^[0-9]+$ ]] || fail
umask 077
work=$(/usr/bin/env -i /usr/bin/mktemp -d /tmp/myeasytoolkit-verified.XXXXXXXXXX) || fail
trap '/usr/bin/env -i /bin/rm -rf -- "$work"' EXIT
trap 'exit 129' HUP
trap 'exit 130' INT
trap 'exit 143' TERM
if [[ $shell == ps ]]; then
    target=$work/script.ps1
else
    target=$work/script.sh
fi
[[ -f $source && ! -L $source ]] || fail
/usr/bin/env -i "$sudo" -n -u "#$caller" -g "#$group" -- /usr/bin/head -c "$limit" -- "$source" < /dev/null > "$target" || fail
if [[ $algorithm == shasum ]]; then
    result=$(/usr/bin/env -i "$verifier" -a 256 -- "$target") || fail
else
    result=$(/usr/bin/env -i "$verifier" -- "$target") || fail
fi
[[ ${result%% *} == "$expected" ]] || fail
if [[ $shell == ps ]]; then
    "$interpreter" -NoProfile -File "$target" "$@"
else
    "$interpreter" "$target" "$@"
fi
"##;

pub struct Elevation {
    sudo: PathBuf,
    verifier: PathBuf,
    uses_shasum: bool,
    bash: PathBuf,
    interpreter: PathBuf,
    shell: Shell,
}

impl Elevation {
    #[cfg(unix)]
    pub fn detect(shell: Shell) -> Option<Self> {
        let bash = trusted_executable(&["/bin/bash", "/usr/bin/bash", "/usr/local/bin/bash"])?;
        let interpreter = match shell {
            Shell::Bash => bash.clone(),
            Shell::PowerShell => trusted_executable(&["/usr/bin/pwsh", "/usr/local/bin/pwsh"])?,
        };
        for path in [
            "/usr/bin/env",
            "/usr/bin/mktemp",
            "/usr/bin/head",
            "/bin/rm",
        ] {
            trusted_executable(&[path])?;
        }
        let (verifier, uses_shasum) =
            match trusted_executable(&["/usr/bin/sha256sum", "/bin/sha256sum"]) {
                Some(verifier) => (verifier, false),
                None => (trusted_executable(&["/usr/bin/shasum"])?, true),
            };
        Some(Self {
            sudo: trusted_executable(&[
                "/usr/bin/sudo",
                "/usr/local/bin/sudo",
                "/run/wrappers/bin/sudo",
            ])?,
            verifier,
            uses_shasum,
            bash,
            interpreter,
            shell,
        })
    }

    #[cfg(not(unix))]
    pub fn detect(_: Shell) -> Option<Self> {
        None
    }

    fn verified_command(&self, source: &Path, bytes: &[u8], arguments: &[String]) -> Command {
        let expected = hex::encode(Sha256::digest(bytes));
        let mut command = Command::new(&self.bash);
        command
            .args([
                "--noprofile",
                "--norc",
                "-p",
                "-c",
                VERIFY_AND_RUN,
                "myeasytoolkit",
            ])
            .arg(source)
            .arg(bytes.len().saturating_add(1).to_string())
            .arg(expected)
            .arg(&self.verifier)
            .arg(if self.uses_shasum {
                "shasum"
            } else {
                "sha256sum"
            })
            .arg(&self.interpreter)
            .arg(if self.shell == Shell::PowerShell {
                "ps"
            } else {
                "sh"
            })
            .arg(t().sudo_verification_failed)
            .arg(&self.sudo)
            .args(arguments);
        command
    }

    pub fn command(&self, source: &Path, bytes: &[u8], arguments: &[String]) -> Command {
        let verified = self.verified_command(source, bytes, arguments);
        let mut command = Command::new(&self.sudo);
        command
            .args(["-u", "root", "--"])
            .arg(verified.get_program())
            .args(verified.get_args())
            .env_clear();
        command
    }
}

#[cfg(unix)]
fn trusted_executable(candidates: &[&str]) -> Option<PathBuf> {
    use std::os::unix::fs::MetadataExt;

    let trusted =
        |metadata: &std::fs::Metadata| metadata.uid() == 0 && metadata.mode() & 0o022 == 0;
    let trusted_parents = |path: &Path| {
        path.ancestors().skip(1).all(|parent| {
            parent
                .metadata()
                .is_ok_and(|metadata| metadata.is_dir() && trusted(&metadata))
        })
    };
    candidates.iter().find_map(|candidate| {
        let candidate = Path::new(candidate);
        let resolved = candidate.canonicalize().ok()?;
        let metadata = resolved.metadata().ok()?;
        (metadata.is_file()
            && metadata.mode() & 0o111 != 0
            && trusted(&metadata)
            && trusted_parents(candidate)
            && trusted_parents(&resolved))
        .then_some(resolved)
    })
}

#[cfg(all(test, unix))]
mod tests {
    use super::*;
    use std::os::unix::fs::PermissionsExt;

    #[test]
    fn the_wrapper_runs_only_the_confirmed_bytes_and_keeps_stdin_and_arguments() {
        let Some(mut elevation) = Elevation::detect(Shell::Bash) else {
            return;
        };
        let directory = tempfile::tempdir().unwrap();
        let source = directory.path().join("approved.sh");
        let data = b"read -r value\nprintf '%s|%s' \"$1\" \"$value\"\n";
        std::fs::write(&source, data).unwrap();
        let arguments = ["two words".to_owned()];

        let command = elevation.command(&source, data, &arguments);
        let sudo_arguments: Vec<_> = command.get_args().collect();
        assert_eq!(&sudo_arguments[..3], ["-u", "root", "--"]);
        assert!(!sudo_arguments
            .iter()
            .any(|arg| arg.to_string_lossy().contains("read -r value")));

        let reader = directory.path().join("reader");
        std::fs::write(&reader, b"#!/bin/sh\n[ \"$1 $2 $3 $4 $5 $6\" = '-n -u #501 -g #20 --' ] || exit 99\nshift 6\nexec \"$@\"\n").unwrap();
        std::fs::set_permissions(&reader, std::fs::Permissions::from_mode(0o700)).unwrap();
        elevation.sudo = reader;
        let verified = || {
            let mut command = elevation.verified_command(&source, data, &arguments);
            command.env("SUDO_UID", "501").env("SUDO_GID", "20");
            command
        };

        let input = directory.path().join("input.txt");
        std::fs::write(&input, "reply\n").unwrap();
        // The reader stub checks the handoff without changing the test process's identity.
        let output = verified()
            .stdin(std::fs::File::open(input).unwrap())
            .output()
            .unwrap();
        assert!(
            output.status.success(),
            "{}",
            String::from_utf8_lossy(&output.stderr)
        );
        assert_eq!(output.stdout, b"two words|reply");

        std::fs::write(&source, b"printf 'other bytes'\n").unwrap();
        let rejected = verified().output().unwrap();
        assert_eq!(rejected.status.code(), Some(1));
        assert!(rejected.stdout.is_empty());
    }
}
