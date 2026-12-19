//! Folder addresses persisted without credentials. Updates from separate sessions are merged.
use crate::{paths::create_private_directory, repository::github_contents};
use serde_json::{json, Value};
use std::{
    collections::HashSet,
    fs::{self, File},
    io::{self, Read, Write},
    path::{Path, PathBuf},
};
use url::Url;

const RECENT_LIMIT: usize = 12;
const FILE_LIMIT: u64 = 1024 * 1024;
const CONFIG_FILE: &str = "sources.json";

#[derive(Default)]
struct Remembered {
    favorites: Vec<Url>,
    recent: Vec<Url>,
}

#[derive(Default)]
pub struct SavedSources {
    directory: Option<PathBuf>,
    remembered: Remembered,
}

impl SavedSources {
    pub fn load(directory: PathBuf) -> io::Result<Self> {
        let remembered = Remembered::read(&directory.join(CONFIG_FILE))?;
        Ok(Self {
            directory: Some(directory),
            remembered,
        })
    }

    pub fn is_persistent(&self) -> bool {
        self.directory.is_some()
    }

    pub fn recent(&self) -> &[Url] {
        &self.remembered.recent
    }

    /// Favorites first. A recent favorite only needs one row.
    pub fn rows(&self) -> impl Iterator<Item = (bool, &Url)> {
        let favorites = &self.remembered.favorites;
        favorites.iter().map(|url| (true, url)).chain(
            self.recent()
                .iter()
                .filter(|url| !favorites.contains(url))
                .map(|url| (false, url)),
        )
    }

    pub fn can_favorite(&self, url: &Url) -> bool {
        source_address(url) && !self.remembered.favorites.contains(url)
    }

    pub fn visit(&mut self, url: &Url) -> io::Result<()> {
        if !source_address(url) {
            return Ok(());
        }
        self.change(|sources| {
            if sources.recent.first() == Some(url) {
                return false;
            }
            sources.recent.retain(|entry| entry != url);
            sources.recent.insert(0, url.clone());
            sources.recent.truncate(RECENT_LIMIT);
            true
        })
    }

    pub fn add_favorite(&mut self, url: &Url) -> io::Result<()> {
        if !self.can_favorite(url) {
            return Ok(());
        }
        self.change(|sources| {
            if sources.favorites.contains(url) {
                return false;
            }
            sources.favorites.insert(0, url.clone());
            true
        })
    }

    pub fn remove_favorite(&mut self, url: &Url) -> io::Result<()> {
        self.change(|sources| {
            let before = sources.favorites.len();
            sources.favorites.retain(|entry| entry != url);
            sources.favorites.len() != before
        })
    }

    fn change(&mut self, edit: impl FnOnce(&mut Remembered) -> bool) -> io::Result<()> {
        let Some(directory) = &self.directory else {
            edit(&mut self.remembered);
            return Ok(());
        };
        create_private_directory(directory)?;
        // The lock has a stable name while the configuration file is replaced atomically.
        let mut options = File::options();
        options.read(true).write(true).create(true).truncate(false);
        #[cfg(unix)]
        {
            use std::os::unix::fs::OpenOptionsExt;
            options.mode(0o600);
        }
        let lock = options.open(directory.join("sources.lock"))?;
        lock.lock()?;
        let path = directory.join(CONFIG_FILE);
        let mut latest = Remembered::read(&path)?;
        if edit(&mut latest) {
            latest.write(&path, directory)?;
        }
        self.remembered = latest;
        Ok(())
    }
}

impl Remembered {
    fn read(path: &Path) -> io::Result<Self> {
        let file = match fs::symlink_metadata(path) {
            Ok(metadata) if metadata.is_file() => File::open(path)?,
            Ok(_) => return Err(invalid_config()),
            Err(error) if error.kind() == io::ErrorKind::NotFound => return Ok(Self::default()),
            Err(error) => return Err(error),
        };
        let mut bytes = Vec::new();
        file.take(FILE_LIMIT + 1).read_to_end(&mut bytes)?;
        if bytes.len() as u64 > FILE_LIMIT {
            return Err(invalid_config());
        }
        let data: Value = serde_json::from_slice(&bytes)?;
        if data["version"] != 1 {
            return Err(invalid_config());
        }
        Ok(Self {
            favorites: read_addresses(&data["favorites"], usize::MAX)?,
            recent: read_addresses(&data["recent"], RECENT_LIMIT)?,
        })
    }

    fn write(&self, path: &Path, directory: &Path) -> io::Result<()> {
        let favorites: Vec<_> = self.favorites.iter().map(Url::as_str).collect();
        let recent: Vec<_> = self.recent.iter().map(Url::as_str).collect();
        let data = json!({"version": 1, "favorites": favorites, "recent": recent});
        let bytes = serde_json::to_vec_pretty(&data)?;
        if bytes.len() as u64 >= FILE_LIMIT {
            return Err(invalid_config());
        }
        let mut temporary = tempfile::NamedTempFile::new_in(directory)?;
        temporary.write_all(&bytes)?;
        temporary.write_all(b"\n")?;
        temporary.as_file().sync_all()?;
        temporary.persist(path)?;
        Ok(())
    }
}

fn invalid_config() -> io::Error {
    io::Error::new(io::ErrorKind::InvalidData, "invalid saved sources")
}

fn read_addresses(items: &Value, limit: usize) -> io::Result<Vec<Url>> {
    let items = items.as_array().ok_or_else(invalid_config)?;
    let mut addresses = Vec::new();
    let mut seen = HashSet::new();
    for item in items {
        let Some(url) = item.as_str().and_then(|text| Url::parse(text).ok()) else {
            continue;
        };
        if source_address(&url) && seen.insert(url.clone()) {
            addresses.push(url);
            if addresses.len() == limit {
                break;
            }
        }
    }
    Ok(addresses)
}

fn source_address(url: &Url) -> bool {
    if !url.path().ends_with('/')
        || !url.username().is_empty()
        || url.password().is_some()
        || url.fragment().is_some()
    {
        return false;
    }
    if url.query().is_some() {
        let mut pairs = url.query_pairs();
        let branch = pairs.next().is_some_and(|(key, value)| {
            key == "ref" && !value.is_empty() && !value.contains(char::is_control)
        });
        return github_contents(url).is_some() && branch && pairs.next().is_none();
    }
    match url.scheme() {
        "file" => url.to_file_path().is_ok(),
        "http" | "https" => url.has_host(),
        _ => false,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn recents_are_bounded_and_duplicate_favorites_have_one_row() {
        let folder = tempfile::tempdir().unwrap();
        let directory = folder.path().join("config");
        let mut saved = SavedSources::load(directory.clone()).unwrap();
        let url = |number| Url::parse(&format!("https://example.com/folder-{number}/")).unwrap();
        for number in 0..=RECENT_LIMIT {
            saved.visit(&url(number)).unwrap();
        }
        saved.visit(&url(4)).unwrap();
        saved.add_favorite(&url(4)).unwrap();
        saved.add_favorite(&url(4)).unwrap();
        let saved = SavedSources::load(directory).unwrap();
        assert_eq!(saved.recent().len(), RECENT_LIMIT);
        assert_eq!(saved.recent().first(), Some(&url(4)));
        assert!(!saved.recent().contains(&url(0)));
        assert_eq!(saved.rows().count(), RECENT_LIMIT);
        assert_eq!(saved.rows().next(), Some((true, &url(4))));
    }

    #[test]
    fn edits_merge_with_other_sessions_and_invalid_files_are_kept() {
        let folder = tempfile::tempdir().unwrap();
        let directory = folder.path().join("config");
        let mut first = SavedSources::load(directory.clone()).unwrap();
        let mut second = SavedSources::load(directory.clone()).unwrap();
        let url = |name| Url::parse(&format!("https://example.com/{name}/")).unwrap();
        first.add_favorite(&url("favorite")).unwrap();
        second.visit(&url("recent")).unwrap();
        first.visit(&url("new")).unwrap();
        assert_eq!(
            first
                .rows()
                .map(|(favorite, url)| (favorite, url.clone()))
                .collect::<Vec<_>>(),
            [
                (true, url("favorite")),
                (false, url("new")),
                (false, url("recent"))
            ]
        );
        second.remove_favorite(&url("favorite")).unwrap();
        let path = directory.join(CONFIG_FILE);
        fs::write(&path, b"incomplete config").unwrap();
        assert!(first.visit(&url("never-written")).is_err());
        assert!(SavedSources::load(directory).is_err());
        assert_eq!(fs::read(path).unwrap(), b"incomplete config");
    }

    #[test]
    fn only_folder_addresses_and_an_explicit_github_ref_are_stored() {
        let folder = tempfile::tempdir().unwrap();
        let directory = folder.path().join("config");
        let mut saved = SavedSources::load(directory.clone()).unwrap();
        let github = Url::parse(
            "https://api.github.com/repos/demo/scripts/contents/tools/?ref=feature%2Fnotes",
        )
        .unwrap();
        saved.visit(&github).unwrap();
        let bad = [
            "https://alice:private@example.com/scripts/",
            "https://example.com/tools/?ref=private",
            "https://example.com/tools/#private",
            "https://api.github.com/repos/demo/scripts/contents/tools/?ref=main&token=private",
            "https://api.github.com:123/repos/demo/scripts/contents/tools/?ref=private",
            "https://api.github.com/repos/demo/scripts/git/trees/?ref=private",
        ];
        for text in bad {
            let url = Url::parse(text).unwrap();
            saved.visit(&url).unwrap();
            saved.add_favorite(&url).unwrap();
        }
        let file = directory.join(CONFIG_FILE);
        let content = fs::read_to_string(&file).unwrap();
        assert!(content.contains("ref=feature%2Fnotes"));
        assert!(!content.contains("private") && !content.contains("alice"));
        assert_eq!(
            SavedSources::load(directory.clone()).unwrap().recent(),
            [github]
        );
        // An edited configuration goes through the same address validation.
        fs::write(
            &file,
            json!({"version": 1, "recent": bad, "favorites": bad}).to_string(),
        )
        .unwrap();
        assert_eq!(SavedSources::load(directory).unwrap().rows().count(), 0);
    }

    #[cfg(unix)]
    #[test]
    fn new_storage_is_private() {
        use std::os::unix::fs::PermissionsExt;
        let folder = tempfile::tempdir().unwrap();
        let directory = folder.path().join("config");
        let mut saved = SavedSources::load(directory.clone()).unwrap();
        saved
            .visit(&Url::from_directory_path(folder.path()).unwrap())
            .unwrap();
        let permissions = |path| fs::metadata(path).unwrap().permissions().mode() & 0o077;
        assert_eq!(permissions(directory.clone()), 0);
        assert_eq!(permissions(directory.join(CONFIG_FILE)), 0);
        assert_eq!(permissions(directory.join("sources.lock")), 0);
    }
}
