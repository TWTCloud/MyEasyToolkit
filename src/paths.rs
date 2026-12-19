//! Paths for files that belong to the current user's installation.
use std::{
    env,
    ffi::OsString,
    fs::DirBuilder,
    io,
    path::{Path, PathBuf},
};

fn absolute(value: Option<OsString>) -> Option<PathBuf> {
    value.map(PathBuf::from).filter(|path| path.is_absolute())
}

pub fn absolute_path(variable: &str) -> Option<PathBuf> {
    absolute(env::var_os(variable))
}

#[cfg(unix)]
pub fn is_ours(directory: &Path) -> bool {
    use std::os::unix::fs::MetadataExt;
    std::fs::metadata(directory)
        .is_ok_and(|found| found.uid() == rustix::process::geteuid().as_raw())
}

pub fn config_directory() -> Option<PathBuf> {
    config_directory_with(|name| env::var_os(name))
}

fn config_directory_with(variable: impl Fn(&str) -> Option<OsString>) -> Option<PathBuf> {
    let path = |name| absolute(variable(name));
    #[cfg(windows)]
    let folder = path("APPDATA")?.join("MyEasyToolkit");
    #[cfg(unix)]
    let home = || path("HOME").filter(|directory| is_ours(directory));
    #[cfg(target_os = "macos")]
    let folder = home()?.join("Library/Application Support/myeasytoolkit");
    #[cfg(all(unix, not(target_os = "macos")))]
    let folder = path("XDG_CONFIG_HOME")
        .or_else(|| home().map(|directory| directory.join(".config")))?
        .join("myeasytoolkit");
    Some(folder)
}

pub fn state_directory() -> Option<PathBuf> {
    state_directory_with(|name| env::var_os(name))
}

fn state_directory_with(variable: impl Fn(&str) -> Option<OsString>) -> Option<PathBuf> {
    let path = |name| absolute(variable(name));
    #[cfg(windows)]
    let folder = path("LOCALAPPDATA")?.join("MyEasyToolkit");
    #[cfg(unix)]
    let home = || path("HOME").filter(|directory| is_ours(directory));
    #[cfg(target_os = "macos")]
    let folder = home()?.join("Library/Application Support/myeasytoolkit");
    #[cfg(all(unix, not(target_os = "macos")))]
    let folder = path("XDG_STATE_HOME")
        .or_else(|| home().map(|directory| directory.join(".local/state")))?
        .join("myeasytoolkit");
    Some(folder)
}

pub fn create_private_directory(path: &Path) -> io::Result<()> {
    let mut builder = DirBuilder::new();
    builder.recursive(true);
    #[cfg(unix)]
    {
        use std::os::unix::fs::DirBuilderExt;
        builder.mode(0o700);
    }
    builder.create(path)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn config_uses_the_platform_directory() {
        let home = tempfile::tempdir().unwrap();
        let supplied = |variable: &str| match variable {
            "HOME" | "APPDATA" => Some(home.path().as_os_str().to_owned()),
            "XDG_CONFIG_HOME" => Some(home.path().join("config").into_os_string()),
            _ => None,
        };
        #[cfg(windows)]
        let expected = "MyEasyToolkit";
        #[cfg(target_os = "macos")]
        let expected = "Library/Application Support/myeasytoolkit";
        #[cfg(all(unix, not(target_os = "macos")))]
        let expected = "config/myeasytoolkit";
        assert_eq!(
            config_directory_with(supplied),
            Some(home.path().join(expected))
        );
    }

    #[cfg(all(unix, not(target_os = "macos")))]
    #[test]
    fn a_relative_xdg_path_falls_back_to_the_users_config_directory() {
        let home = tempfile::tempdir().unwrap();
        let supplied = |variable: &str| match variable {
            "HOME" => Some(home.path().as_os_str().to_owned()),
            "XDG_CONFIG_HOME" => Some("relative".into()),
            _ => None,
        };
        assert_eq!(
            config_directory_with(supplied),
            Some(home.path().join(".config/myeasytoolkit"))
        );
    }

    #[test]
    fn state_uses_the_platform_directory() {
        let home = tempfile::tempdir().unwrap();
        let supplied = |variable: &str| match variable {
            "HOME" | "LOCALAPPDATA" => Some(home.path().as_os_str().to_owned()),
            "XDG_STATE_HOME" => Some(home.path().join("state").into_os_string()),
            _ => None,
        };
        #[cfg(windows)]
        let expected = "MyEasyToolkit";
        #[cfg(target_os = "macos")]
        let expected = "Library/Application Support/myeasytoolkit";
        #[cfg(all(unix, not(target_os = "macos")))]
        let expected = "state/myeasytoolkit";
        assert_eq!(
            state_directory_with(supplied),
            Some(home.path().join(expected))
        );
    }

    #[cfg(all(unix, not(target_os = "macos")))]
    #[test]
    fn a_relative_xdg_path_falls_back_to_the_users_state_directory() {
        let home = tempfile::tempdir().unwrap();
        let supplied = |variable: &str| match variable {
            "HOME" => Some(home.path().as_os_str().to_owned()),
            "XDG_STATE_HOME" => Some("relative".into()),
            _ => None,
        };
        assert_eq!(
            state_directory_with(supplied),
            Some(home.path().join(".local/state/myeasytoolkit"))
        );
    }
}
