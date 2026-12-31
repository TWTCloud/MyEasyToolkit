use crate::{
    code::Code,
    location::decode_segment,
    texts::{t, Problem},
};
use reqwest::{
    blocking::{Client, RequestBuilder, Response},
    header::{HeaderValue, AUTHORIZATION},
    redirect::Policy,
    StatusCode,
};
use scraper::{Html, Selector};
use std::{
    collections::VecDeque,
    io::{ErrorKind, Read},
    path::Path,
    time::{Duration, Instant, SystemTime, UNIX_EPOCH},
};
use url::Url;

const MAX_BYTES: u64 = 4 * 1024 * 1024;
const GITHUB_CONTENTS_LIMIT: usize = 1_000;
/// GitHub itself stops at 7 MB.
const TREE_BYTES: u64 = 8 * 1024 * 1024;
/// Enough for any collection of scripts, and a bound for a folder that is not one.
const TREE_ENTRIES: usize = 50_000;
const DESCRIPTION_BYTES: u64 = 32 * 1024;
const TIMEOUT: Duration = Duration::from_secs(20);

pub const GITHUB_TOKEN_ENV: &str = "MET_GITHUB_TOKEN";

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Entry {
    pub name: String,
    pub url: Url,
    pub directory: bool,
}

/// Everything below a folder, with the path of each entry from there. The closest come first.
#[derive(Clone, Debug, Default)]
pub struct Tree {
    pub entries: Vec<Entry>,
    pub paths: Vec<String>,
    /// False when a limit was reached or a folder could not be read.
    pub complete: bool,
}

#[derive(Clone)]
pub struct Credentials {
    pub scope: Url,
    pub username: String,
    pub password: String,
}

#[derive(Debug)]
pub enum FetchError {
    Unauthorized,
    Failed(Problem),
}

impl From<Problem> for FetchError {
    fn from(problem: Problem) -> Self {
        Self::Failed(problem)
    }
}

pub fn normalize_url(input: &str) -> Result<Url, Problem> {
    let input = input.trim();
    let text = if input.contains("://") {
        input.to_owned()
    } else {
        format!("https://{input}")
    };
    let mut url = Url::parse(&text).map_err(|_| t().invalid_address.problem())?;
    if !matches!(url.scheme(), "http" | "https")
        || url.host_str().is_none()
        || !url.username().is_empty()
        || url.password().is_some()
    {
        return Err(t().unsupported_address.problem());
    }
    if url.query().is_some() || url.fragment().is_some() {
        return Err(t().address_with_parameters.problem());
    }
    if !url.path().ends_with('/') {
        url.set_path(&format!("{}/", url.path()));
    }
    Ok(url)
}

/// Convert a GitHub repository or tree page into a Contents URL. A branch whose
/// name spans several URL segments is resolved during the background load.
pub fn github_url(input: &str) -> Result<Url, Problem> {
    let url = normalize_url(input)?;
    github_page(&url, "tree")
}

fn github_page(url: &Url, marker: &str) -> Result<Url, Problem> {
    if url.scheme() != "https" || url.host_str() != Some("github.com") || url.port().is_some() {
        return Err(t().not_a_github_address.problem());
    }
    let parts: Vec<_> = url.path().trim_matches('/').split('/').collect();
    let [owner, repo, suffix @ ..] = parts.as_slice() else {
        return Err(t().not_a_github_repository.problem());
    };
    let owner = decode_segment(owner);
    let repo = decode_segment(repo);
    let repo = repo.strip_suffix(".git").unwrap_or(&repo);
    if owner.is_empty()
        || repo.is_empty()
        || owner.contains('/')
        || repo.contains('/')
        || parts.contains(&"")
    {
        return Err(t().not_a_github_repository.problem());
    }
    let directory = marker == "tree";
    let (reference, path) = match suffix {
        [] if directory => (None, &[][..]),
        [kind, reference, path @ ..] if *kind == marker && (directory || !path.is_empty()) => {
            (Some(decode_segment(reference)), path)
        }
        _ => return Err(t().not_a_github_repository.problem()),
    };
    let path: Vec<_> = path.iter().map(|segment| decode_segment(segment)).collect();
    if path.iter().any(|segment| segment.contains('/')) {
        return Err(t().not_a_github_repository.problem());
    }
    let mut api = Url::parse("https://api.github.com/repos/").expect("constant URL");
    let mut segments = api.path_segments_mut().expect("API base URL");
    segments
        .pop_if_empty()
        .push(&owner)
        .push(repo)
        .push("contents")
        .extend(path);
    if directory {
        segments.push("");
    }
    drop(segments);
    if let Some(reference) = reference {
        api.query_pairs_mut().append_pair("ref", &reference);
    }
    Ok(api)
}

pub fn run_entry(address: &str) -> Result<Entry, Problem> {
    let invalid = || t().run_usage.problem();
    let mut url = Url::parse(address.trim()).map_err(|_| invalid())?;
    if url.query().is_some()
        || url.fragment().is_some()
        || !url.username().is_empty()
        || url.password().is_some()
        || url.path().ends_with('/')
    {
        return Err(invalid());
    }
    match url.scheme() {
        "file" if url.to_file_path().is_ok() && url.host_str().is_none() => {}
        "https" if url.host_str() == Some("github.com") => url = github_page(&url, "blob")?,
        "http" | "https" if url.host_str().is_some() && url.host_str() != Some("github.com") => {}
        _ => return Err(invalid()),
    }
    let name = url
        .path_segments()
        .and_then(|mut segments| segments.next_back())
        .map(decode_segment)
        .filter(|name| {
            !name.is_empty() && !name.contains(['/', '\\']) && !name.chars().any(char::is_control)
        })
        .ok_or_else(invalid)?;
    let entry = Entry {
        name,
        url,
        directory: false,
    };
    if crate::script::is_script(&entry) {
        Ok(entry)
    } else {
        Err(invalid())
    }
}

fn github_api_path(url: &Url) -> Option<(&str, &str, &str)> {
    if url.scheme() != "https"
        || url.host_str() != Some("api.github.com")
        || url.port().is_some()
        || !url.username().is_empty()
        || url.password().is_some()
    {
        return None;
    }
    let mut parts = url.path().strip_prefix("/repos/")?.splitn(3, '/');
    let owner = parts.next().filter(|part| !part.is_empty())?;
    let repo = parts.next().filter(|part| !part.is_empty())?;
    Some((owner, repo, parts.next()?))
}

pub fn github_contents(url: &Url) -> Option<(&str, &str, &str)> {
    let (owner, repo, path) = github_api_path(url)?;
    Some((owner, repo, path.strip_prefix("contents/")?))
}

fn is_github_api(url: &Url) -> bool {
    github_api_path(url).is_some_and(|(_, _, path)| {
        path.starts_with("contents/")
            || path.starts_with("git/trees/")
            || path.starts_with("git/matching-refs/heads/")
    })
}

pub fn github_ref(url: &Url) -> Option<std::borrow::Cow<'_, str>> {
    url.query_pairs()
        .find_map(|(key, value)| (key == "ref").then_some(value))
}

fn qualified_ref(reference: &str) -> String {
    if reference == "HEAD" {
        return reference.to_owned();
    }
    format!("refs/heads/{reference}")
}

pub fn github_root(url: &Url) -> Option<Url> {
    let (owner, repo, _) = github_contents(url)?;
    let mut root = url.clone();
    root.set_path(&format!("/repos/{owner}/{repo}/contents/"));
    Some(root)
}

fn github_request_url(url: &Url) -> Url {
    // Directory API URLs redirect if they end in a slash; keep redirects disabled.
    let mut request_url = url.clone();
    if let Some((_, _, path)) = github_contents(url) {
        if path.ends_with('/') {
            request_url
                .path_segments_mut()
                .expect("GitHub URL has path segments")
                .pop_if_empty();
        }
        if let Some(reference) = github_ref(url) {
            request_url.set_query(None);
            request_url
                .query_pairs_mut()
                .append_pair("ref", &qualified_ref(&reference));
        }
    }
    request_url
}

fn github_matching_refs_url(url: &Url) -> Option<Url> {
    let (owner, repo, folder) = github_contents(url)?;
    let reference = github_ref(url)?;
    // HEAD is explicit, and a slash here was encoded in one segment of the page URL.
    if folder.is_empty() || reference == "HEAD" || reference.contains('/') {
        return None;
    }
    let mut target = url.clone();
    target.set_query(None);
    target.set_path(&format!("/repos/{owner}/{repo}/git/matching-refs/heads"));
    target.path_segments_mut().ok()?.push(&reference);
    Some(target)
}

fn github_resolved_url(url: &Url, bytes: &[u8]) -> Result<Url, Problem> {
    let unreadable = || t().github_unreadable.problem();
    let data: serde_json::Value = serde_json::from_slice(bytes).map_err(|_| unreadable())?;
    let refs = data.as_array().ok_or_else(unreadable)?;
    let (_, _, folder) = github_contents(url).ok_or_else(unreadable)?;
    let reference = github_ref(url).ok_or_else(unreadable)?;
    let segments: Vec<_> = std::iter::once(reference.into_owned())
        .chain(folder.trim_end_matches('/').split('/').map(decode_segment))
        .collect();
    let branch = refs
        .iter()
        .filter_map(|item| item["ref"].as_str()?.strip_prefix("refs/heads/"))
        .filter(|branch| {
            branch.split('/').eq(segments
                .iter()
                .map(String::as_str)
                .take(branch.split('/').count()))
        })
        .max_by_key(|branch| branch.len())
        .ok_or_else(|| t().github_not_found.problem())?;
    let mut resolved = github_root(url).ok_or_else(unreadable)?;
    resolved.set_query(None);
    resolved.query_pairs_mut().append_pair("ref", branch);
    let rest = &segments[branch.split('/').count()..];
    let directory = url.path().ends_with('/');
    if !directory && rest.is_empty() {
        return Err(t().run_usage.problem());
    }
    let mut path = resolved.path_segments_mut().map_err(|_| unreadable())?;
    path.pop_if_empty().extend(rest);
    if directory {
        path.push("");
    }
    drop(path);
    Ok(resolved)
}

fn github_listing(
    base: &Url,
    bytes: &[u8],
    mut load_tree: impl FnMut(&Url) -> Result<Vec<u8>, FetchError>,
) -> Result<Vec<Entry>, FetchError> {
    let data: serde_json::Value =
        serde_json::from_slice(bytes).map_err(|_| t().github_unreadable.problem())?;
    let items = data
        .as_array()
        .ok_or_else(|| t().github_unreadable.problem())?;
    if items.len() >= GITHUB_CONTENTS_LIMIT {
        return github_folder_tree(base, &mut load_tree);
    }
    let mut entries = Vec::new();
    for item in items {
        let Some(name) = item.get("name").and_then(|v| v.as_str()) else {
            continue;
        };
        let directory = match item.get("type").and_then(|v| v.as_str()) {
            Some("dir") => true,
            Some("file") if item.get("submodule_git_url").is_none_or(|v| v.is_null()) => false,
            _ => continue,
        };
        let mut url = base.clone();
        url.path_segments_mut()
            .map_err(|_| t().invalid_address.problem())?
            .pop_if_empty()
            .push(name);
        if directory {
            url.path_segments_mut()
                .map_err(|_| t().invalid_address.problem())?
                .push("");
        }
        entries.push(Entry {
            name: name.to_owned(),
            url,
            directory,
        });
    }
    sort_entries(&mut entries);
    Ok(entries)
}

fn github_tree_request(base: &Url, reference: &str) -> Result<Url, Problem> {
    let (owner, repo, _) = github_contents(base).ok_or_else(|| t().invalid_address.problem())?;
    let mut url = base.clone();
    url.set_query(None);
    url.set_path(&format!("/repos/{owner}/{repo}/git/trees"));
    url.path_segments_mut()
        .map_err(|_| t().invalid_address.problem())?
        .push(reference);
    Ok(url)
}

fn github_tree_ref(base: &Url) -> String {
    github_ref(base).map_or_else(|| "HEAD".to_owned(), |reference| qualified_ref(&reference))
}

/// One request gives the whole branch, whatever its number of folders.
fn github_tree_url(root: &Url) -> Result<Url, Problem> {
    let mut url = github_tree_request(root, &github_tree_ref(root))?;
    url.set_query(Some("recursive=1"));
    Ok(url)
}

/// Find the requested subtree without downloading the unrelated parts of the branch.
fn github_folder_tree(
    base: &Url,
    load_tree: &mut impl FnMut(&Url) -> Result<Vec<u8>, FetchError>,
) -> Result<Vec<Entry>, FetchError> {
    let unreadable = || t().github_unreadable.problem();
    let (_, _, folder) = github_contents(base).ok_or_else(unreadable)?;
    let mut reference = github_tree_ref(base);
    for segment in folder.split_terminator('/') {
        let name = decode_segment(segment);
        let bytes = load_tree(&github_tree_request(base, &reference)?)?;
        let data: serde_json::Value = serde_json::from_slice(&bytes).map_err(|_| unreadable())?;
        if data["truncated"] != false {
            return Err(t().github_folder_too_large.problem().into());
        }
        let entries = data["tree"].as_array().ok_or_else(unreadable)?;
        let child = entries
            .iter()
            .find(|entry| entry["type"] == "tree" && entry["path"] == name.as_str())
            .ok_or_else(|| t().github_not_found.problem())?;
        reference = child["sha"]
            .as_str()
            .filter(|sha| sha.len() == 40 && sha.bytes().all(|byte| byte.is_ascii_hexdigit()))
            .ok_or_else(unreadable)?
            .to_owned();
    }
    let bytes = load_tree(&github_tree_request(base, &reference)?)?;
    let mut tree = parse_github_tree(base, &bytes)?;
    if !tree.complete {
        return Err(t().github_folder_too_large.problem().into());
    }
    sort_entries(&mut tree.entries);
    Ok(tree.entries)
}

fn parse_github_tree(root: &Url, bytes: &[u8]) -> Result<Tree, Problem> {
    let unreadable = || t().github_unreadable.problem();
    let data: serde_json::Value = serde_json::from_slice(bytes).map_err(|_| unreadable())?;
    let items = data["tree"].as_array().ok_or_else(unreadable)?;
    let mut found = Vec::new();
    for item in items {
        let (Some(path), Some(kind)) = (item["path"].as_str(), item["type"].as_str()) else {
            continue;
        };
        // Links and submodules are left out of folders too.
        if !matches!(kind, "blob" | "tree") || item["mode"] == "120000" {
            continue;
        }
        let directory = kind == "tree";
        let mut url = root.clone();
        url.path_segments_mut()
            .map_err(|_| t().invalid_address.problem())?
            .pop_if_empty()
            .extend(path.split('/'))
            .extend(directory.then_some(""));
        let name = path.rsplit('/').next().unwrap_or(path).to_owned();
        let entry = Entry {
            name,
            url,
            directory,
        };
        found.push((path.to_owned(), entry));
    }
    found.sort_by_cached_key(|(path, _)| (path.matches('/').count(), path.to_lowercase()));
    let (paths, entries) = found.into_iter().unzip();
    Ok(Tree {
        entries,
        paths,
        complete: data["truncated"] == false,
    })
}

/// Folder by folder, so that the closest entries are there even when the limit is reached.
fn local_tree(root: &Url, limit: usize) -> Result<Tree, Problem> {
    let mut tree = Tree {
        complete: true,
        ..Tree::default()
    };
    let mut folders = VecDeque::from([(String::new(), root.clone())]);
    while let Some((prefix, folder)) = folders.pop_front() {
        let entries = match local_listing(&folder) {
            Ok(entries) => entries,
            Err(problem) if prefix.is_empty() => return Err(problem),
            Err(_) => {
                tree.complete = false;
                continue;
            }
        };
        for entry in entries {
            if tree.entries.len() == limit {
                tree.complete = false;
                return Ok(tree);
            }
            let path = format!("{prefix}{}", entry.name);
            if entry.directory && !entry.name.starts_with('.') {
                folders.push_back((format!("{path}/"), entry.url.clone()));
            }
            tree.paths.push(path);
            tree.entries.push(entry);
        }
    }
    Ok(tree)
}

fn local_listing(url: &Url) -> Result<Vec<Entry>, Problem> {
    let path = url.to_file_path().map_err(|_| t().invalid_path.problem())?;
    let mut entries = Vec::new();
    for item in std::fs::read_dir(&path).map_err(|e| local_problem(&path, &e))? {
        let item = item.map_err(|e| local_problem(&path, &e))?;
        let kind = item
            .file_type()
            .map_err(|e| local_problem(&item.path(), &e))?;
        // Do not follow symlinks out of the chosen root.
        if !kind.is_dir() && !kind.is_file() {
            continue;
        }
        let url = if kind.is_dir() {
            Url::from_directory_path(item.path())
        } else {
            Url::from_file_path(item.path())
        }
        .map_err(|_| t().invalid_path.problem())?;
        entries.push(Entry {
            name: item.file_name().to_string_lossy().into_owned(),
            url,
            directory: kind.is_dir(),
        });
    }
    sort_entries(&mut entries);
    Ok(entries)
}

fn local_problem(path: &Path, error: &std::io::Error) -> Problem {
    let name = path.display().to_string();
    match error.kind() {
        ErrorKind::PermissionDenied => (t().access_denied)(&name),
        ErrorKind::NotFound => (t().missing)(&name),
        _ => (t().unreadable)(&name, &error.to_string()),
    }
}

/// At most `limit` bytes, with the real size of the file. Links are never followed.
fn read_local(url: &Url, limit: u64) -> Result<(Vec<u8>, u64), Problem> {
    let path = url.to_file_path().map_err(|_| t().invalid_path.problem())?;
    let problem = |error: std::io::Error| local_problem(&path, &error);
    let metadata = std::fs::symlink_metadata(&path).map_err(problem)?;
    if !metadata.file_type().is_file() {
        return Err(t().invalid_path.problem());
    }
    let mut bytes = Vec::new();
    std::fs::File::open(&path)
        .and_then(|file| file.take(limit).read_to_end(&mut bytes))
        .map_err(problem)?;
    let size = metadata.len().max(bytes.len() as u64);
    Ok((bytes, size))
}

fn sort_entries(entries: &mut [Entry]) {
    entries.sort_by(|a, b| {
        b.directory
            .cmp(&a.directory)
            .then_with(|| a.name.to_lowercase().cmp(&b.name.to_lowercase()))
    });
}

fn same_origin(a: &Url, b: &Url) -> bool {
    a.origin() == b.origin()
}

fn parse_listing(base: &Url, html: &str) -> Vec<Entry> {
    let document = Html::parse_document(html);
    let selector = Selector::parse("a[href]").expect("valid selector");
    let mut result: Vec<Entry> = Vec::new();
    for link in document.select(&selector) {
        let href = link.value().attr("href").unwrap_or_default();
        if href.starts_with('?') || href.starts_with('#') {
            continue;
        }
        let Ok(mut url) = base.join(href) else {
            continue;
        };
        if !same_origin(base, &url)
            || url.query().is_some()
            || url.fragment().is_some()
            || !url.username().is_empty()
        {
            continue;
        }
        let Some(tail) = url.path().strip_prefix(base.path()) else {
            continue;
        };
        let directory = tail.ends_with('/');
        let leaf = tail.trim_end_matches('/');
        if leaf.is_empty() || leaf.contains('/') || leaf.eq_ignore_ascii_case("%2e%2e") {
            continue;
        }
        let mut name = link.text().collect::<String>().trim().to_owned();
        if name.is_empty() || name == "Parent Directory" {
            continue;
        }
        // Apache shortens long link labels to a prefix followed by "..>".
        if let Some(prefix) = name.strip_suffix("..>") {
            let full_name = decode_segment(tail);
            // Apache can truncate in the middle of a UTF-8 character.
            if full_name
                .trim_start()
                .starts_with(prefix.trim_end_matches('\u{fffd}'))
                && !full_name.chars().any(char::is_control)
            {
                name = full_name;
            }
        }
        url.set_fragment(None);
        if !result.iter().any(|entry| entry.url == url) {
            result.push(Entry {
                name,
                url,
                directory,
            });
        }
    }
    sort_entries(&mut result);
    result
}

#[derive(Clone)]
pub struct Repository {
    client: Client,
    credentials: Vec<Credentials>,
    github_token: Result<Option<HeaderValue>, ()>,
}
impl Repository {
    pub fn new() -> Result<Self, reqwest::Error> {
        let client = Client::builder()
            .timeout(TIMEOUT)
            .redirect(Policy::none())
            .user_agent(format!("MyEasyToolkit/{}", crate::VERSION))
            .build()?;
        Ok(Self {
            client,
            credentials: Vec::new(),
            github_token: std::env::var_os(GITHUB_TOKEN_ENV)
                .filter(|token| !token.is_empty())
                .map(|token| {
                    let token = token.into_string().map_err(|_| ())?;
                    github_authorization(&token)
                })
                .transpose(),
        })
    }
    pub fn authenticate(&mut self, scope: Url, username: String, password: String) {
        self.credentials.retain(|c| c.scope != scope);
        self.credentials.push(Credentials {
            scope,
            username,
            password,
        });
    }
    /// Whether a refused request was already sent with credentials for this location.
    pub fn has_credentials(&self, url: &Url) -> bool {
        self.credentials_for(url).is_some()
    }
    fn credentials_for(&self, url: &Url) -> Option<&Credentials> {
        self.credentials
            .iter()
            .filter(|c| same_origin(&c.scope, url) && url.path().starts_with(c.scope.path()))
            .max_by_key(|c| c.scope.path().len())
    }
    /// The copied tree page can encode slashes literally, so check the branch
    /// prefix before loading its folder. This runs on the same worker as list().
    pub fn resolve_github_url(&self, url: &Url) -> Result<Url, FetchError> {
        let Some(refs) = github_matching_refs_url(url) else {
            return Ok(url.clone());
        };
        let data = self.fetch(&refs, None, MAX_BYTES, TIMEOUT)?;
        Ok(github_resolved_url(url, &data)?)
    }

    pub fn list(&self, url: &Url) -> Result<Vec<Entry>, FetchError> {
        if url.scheme() == "file" {
            return Ok(local_listing(url)?);
        }
        let started = Instant::now();
        let data = self.fetch(url, None, MAX_BYTES, TIMEOUT)?;
        if github_contents(url).is_some() {
            github_listing(url, &data, |tree_url| {
                let remaining = TIMEOUT.saturating_sub(started.elapsed());
                if remaining.is_zero() {
                    return Err((t().no_answer)(host(url), TIMEOUT.as_secs()).into());
                }
                self.fetch(tree_url, None, TREE_BYTES, remaining)
            })
        } else {
            Ok(parse_listing(url, &String::from_utf8_lossy(&data)))
        }
    }
    /// Everything below a local folder, or the whole branch of a GitHub repository.
    pub fn tree(&self, url: &Url) -> Result<Tree, FetchError> {
        if url.scheme() == "file" {
            return Ok(local_tree(url, TREE_ENTRIES)?);
        }
        let root = github_root(url).ok_or_else(|| t().invalid_address.problem())?;
        let data = self.fetch(&github_tree_url(&root)?, None, TREE_BYTES, TIMEOUT)?;
        Ok(parse_github_tree(&root, &data)?)
    }
    pub fn read(&self, url: &Url) -> Result<Code, FetchError> {
        let (bytes, size) = if url.scheme() == "file" {
            read_local(url, MAX_BYTES)?
        } else {
            let bytes = self.fetch(url, raw_accept(url), MAX_BYTES, TIMEOUT)?;
            let size = bytes.len() as u64;
            (bytes, size)
        };
        Ok(Code::new(bytes, size))
    }
    pub fn fetch_description(&self, url: &Url) -> Result<Vec<u8>, FetchError> {
        if url.scheme() == "file" {
            let (bytes, size) = read_local(url, DESCRIPTION_BYTES)?;
            if size > DESCRIPTION_BYTES {
                return Err((t().too_large)(DESCRIPTION_BYTES).into());
            }
            return Ok(bytes);
        }
        self.fetch(
            url,
            raw_accept(url),
            DESCRIPTION_BYTES,
            Duration::from_secs(5),
        )
    }
    fn request(
        &self,
        url: &Url,
        accept: Option<&str>,
        timeout: Duration,
    ) -> Result<RequestBuilder, FetchError> {
        let mut request = self.client.get(github_request_url(url)).timeout(timeout);
        if let Some(accept) = accept {
            request = request.header("Accept", accept);
        }
        if is_github_api(url) {
            let token = self
                .github_token
                .as_ref()
                .map_err(|_| t().github_token_invalid.problem())?;
            if let Some(token) = token {
                request = request.header(AUTHORIZATION, token.clone());
            }
        } else if let Some(credentials) = self.credentials_for(url) {
            if !protects_credentials(url) {
                return Err(t().credentials_need_https.problem().into());
            }
            request = request.basic_auth(&credentials.username, Some(&credentials.password));
        }
        Ok(request)
    }

    fn fetch(
        &self,
        url: &Url,
        accept: Option<&str>,
        limit: u64,
        timeout: Duration,
    ) -> Result<Vec<u8>, FetchError> {
        let request = self.request(url, accept, timeout)?;
        let response = request
            .send()
            .map_err(|e| connection_problem(&e, url, timeout))?;
        if response.status() == StatusCode::UNAUTHORIZED {
            if is_github_api(url) {
                return Err(t().github_token_refused.problem().into());
            }
            // Do not ask for a password that could not be sent.
            return Err(if protects_credentials(url) {
                FetchError::Unauthorized
            } else {
                t().credentials_need_https.problem().into()
            });
        }
        if !response.status().is_success() {
            return Err(status_problem(&response, url).into());
        }
        if response.content_length().is_some_and(|n| n > limit) {
            return Err((t().too_large)(limit).into());
        }
        let mut data = Vec::new();
        response
            .take(limit + 1)
            .read_to_end(&mut data)
            .map_err(|e| (t().interrupted)(host(url), &e.to_string()))?;
        if data.len() as u64 > limit {
            return Err((t().too_large)(limit).into());
        }
        Ok(data)
    }
}

fn github_authorization(token: &str) -> Result<HeaderValue, ()> {
    let mut header = HeaderValue::from_str(&format!("Bearer {token}")).map_err(|_| ())?;
    header.set_sensitive(true);
    Ok(header)
}

fn protects_credentials(url: &Url) -> bool {
    url.scheme() == "https" || matches!(url.host_str(), Some("localhost" | "127.0.0.1" | "[::1]"))
}

fn raw_accept(url: &Url) -> Option<&'static str> {
    github_contents(url)
        .is_some()
        .then_some("application/vnd.github.raw+json")
}

fn host(url: &Url) -> &str {
    if is_github_api(url) {
        "github.com"
    } else {
        url.host_str().unwrap_or_default()
    }
}

fn connection_problem(error: &reqwest::Error, url: &Url, timeout: Duration) -> Problem {
    let t = t();
    let host = host(url);
    if error.is_timeout() {
        return (t.no_answer)(host, timeout.as_secs());
    }
    let mut detail = String::new();
    let mut refused = false;
    let mut source = std::error::Error::source(error);
    while let Some(cause) = source {
        refused |= cause
            .downcast_ref::<std::io::Error>()
            .is_some_and(|e| e.kind() == ErrorKind::ConnectionRefused);
        detail = format!("{detail} {cause}");
        source = cause.source();
    }
    if detail.contains("dns error") {
        (t.unknown_host)(host)
    } else if refused {
        (t.connection_refused)(host)
    } else if detail.contains("certificate") {
        (t.untrusted_certificate)(host)
    } else {
        (t.unreachable)(host)
    }
}

fn status_problem(response: &Response, url: &Url) -> Problem {
    let t = t();
    let status = response.status();
    let header = |name| {
        response
            .headers()
            .get(name)
            .and_then(|value| value.to_str().ok())
    };
    if is_github_api(url) {
        if matches!(status.as_u16(), 403 | 429) && header("x-ratelimit-remaining") == Some("0") {
            let now = SystemTime::now()
                .duration_since(UNIX_EPOCH)
                .map_or(0, |elapsed| elapsed.as_secs());
            let reset: Option<u64> = header("x-ratelimit-reset").and_then(|v| v.parse().ok());
            return (t.github_rate_limit)(
                reset.map(|reset| reset.saturating_sub(now).div_ceil(60).max(1)),
            );
        }
        if status == StatusCode::NOT_FOUND {
            return t.github_not_found.problem();
        }
        if status.is_redirection() {
            return t.github_moved.problem();
        }
    } else if let Some(target) = header("location").filter(|_| status.is_redirection()) {
        return (t.redirected)(host(url), target);
    }
    (t.http_status)(status.as_u16(), host(url))
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn descriptions_respect_basic_auth_and_size_limit() {
        use std::{
            io::{BufRead, BufReader, Write},
            net::TcpListener,
            thread,
        };
        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        let addr = listener.local_addr().unwrap();
        let server = thread::spawn(move || {
            let mut requests = Vec::new();
            for size in [2usize, 32 * 1024 + 1] {
                let (mut stream, _) = listener.accept().unwrap();
                let mut request = String::new();
                let mut reader = BufReader::new(stream.try_clone().unwrap());
                loop {
                    let mut line = String::new();
                    reader.read_line(&mut line).unwrap();
                    if line == "\r\n" || line.is_empty() {
                        break;
                    }
                    request.push_str(&line);
                }
                requests.push(request);
                write!(
                    stream,
                    "HTTP/1.1 200 OK\r\nContent-Length: {size}\r\nConnection: close\r\n\r\n"
                )
                .unwrap();
                let _ = stream.write_all(&vec![b'a'; size]);
            }
            requests
        });
        let mut repo = Repository::new().unwrap();
        let base = Url::parse(&format!("http://{addr}/private/")).unwrap();
        repo.authenticate(base.clone(), "user".into(), "secret".into());
        assert!(
            matches!(repo.fetch_description(&base.join("a.txt").unwrap()), Ok(bytes) if bytes == b"aa")
        );
        assert!(repo
            .fetch_description(&base.join("large.txt").unwrap())
            .is_err());
        let requests = server.join().unwrap();
        assert!(requests
            .iter()
            .all(|r| r.to_ascii_lowercase().contains("authorization: basic ")));
    }

    #[test]
    fn local_descriptions_are_size_limited() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("large.txt");
        std::fs::write(&path, vec![b'a'; 32 * 1024 + 1]).unwrap();
        let url = Url::from_file_path(path).unwrap();
        assert!(Repository::new().unwrap().fetch_description(&url).is_err());
    }

    #[test]
    fn github_repository_and_children_are_constrained_to_the_contents_api() {
        let root = github_url("https://github.com/community-scripts/ProxmoxVE").unwrap();
        assert_eq!(
            root.as_str(),
            "https://api.github.com/repos/community-scripts/ProxmoxVE/contents/"
        );
        assert!(github_url("http://github.com/community-scripts/ProxmoxVE").is_err());
        let branch =
            github_url("https://github.com/community-scripts/ProxmoxVE/tree/main").unwrap();
        assert_eq!(
            branch.as_str(),
            "https://api.github.com/repos/community-scripts/ProxmoxVE/contents/?ref=main"
        );
        assert!(github_url("https://github.com:444/equipe/outils/tree/main").is_err());
        assert!(github_url("https://github.com/equipe/outils/blob/main/test.sh").is_err());
        assert!(github_url("https://github.com/equipe/outils/tree/main?token=example").is_err());
        let data = br#"[{"name":"z.sh","type":"file"},{"name":"ct","type":"dir"},{"name":"link","type":"symlink"}]"#;
        let entries =
            github_listing(&root, data, |_| panic!("small folder needs no tree")).unwrap();
        assert_eq!(entries.len(), 2);
        assert_eq!(
            entries[0].url.as_str(),
            "https://api.github.com/repos/community-scripts/ProxmoxVE/contents/ct/"
        );
        assert_eq!(github_request_url(&root), root);
        assert_eq!(
            github_request_url(&entries[0].url).as_str(),
            "https://api.github.com/repos/community-scripts/ProxmoxVE/contents/ct"
        );
        assert_eq!(github_request_url(&entries[1].url), entries[1].url);
        assert_eq!(
            entries[1].url.as_str(),
            "https://api.github.com/repos/community-scripts/ProxmoxVE/contents/z.sh"
        );
    }

    #[test]
    fn a_github_tree_names_the_same_files_as_its_folders() {
        let root = github_url("https://github.com/equipe/outils").unwrap();
        let tree = parse_github_tree(
            &root,
            br#"{"truncated":false,"tree":[
                {"path":"mes outils","mode":"040000","type":"tree"},
                {"path":"mes outils/a#b.sh","mode":"100755","type":"blob"},
                {"path":"lien.sh","mode":"120000","type":"blob"},
                {"path":"module","mode":"160000","type":"commit"},
                {"path":"z.sh","mode":"100644","type":"blob"}]}"#,
        )
        .unwrap();
        // The closest first; links and submodules are left out, as in a folder.
        assert_eq!(tree.paths, ["mes outils", "z.sh", "mes outils/a#b.sh"]);
        assert!(tree.complete);
        let folder = github_listing(
            &root,
            br#"[{"name":"mes outils","type":"dir"},{"name":"z.sh","type":"file"}]"#,
            |_| panic!("small folder needs no tree"),
        )
        .unwrap();
        assert_eq!(tree.entries[..2], folder);
        let file = github_listing(
            &folder[0].url,
            br##"[{"name":"a#b.sh","type":"file"}]"##,
            |_| panic!("small folder needs no tree"),
        );
        assert_eq!(tree.entries[2..], file.unwrap());

        let partial = parse_github_tree(&root, br#"{"truncated":true,"tree":[]}"#).unwrap();
        assert!(!partial.complete);
        assert!(parse_github_tree(&root, b"[]").is_err());
        assert_eq!(
            github_tree_url(&root).unwrap().as_str(),
            "https://api.github.com/repos/equipe/outils/git/trees/HEAD?recursive=1"
        );
        let root = github_url("https://github.com/equipe/table-of-contents").unwrap();
        assert_eq!(
            github_tree_url(&root).unwrap().path(),
            "/repos/equipe/table-of-contents/git/trees/HEAD"
        );
    }

    #[test]
    fn a_full_contents_response_lists_the_entire_selected_subtree() {
        use serde_json::json;

        let folder =
            github_url("https://github.com/equipe/outils/tree/feature%2Fnet/mes%20outils").unwrap();
        let sha = "a".repeat(40);
        let root_tree = json!({"truncated": false, "tree": [
            {"path": "mes outils", "type": "tree", "sha": sha},
            {"path": "autres", "type": "tree", "sha": "b".repeat(40)}
        ]});
        let initial: Vec<_> = (0..GITHUB_CONTENTS_LIMIT)
            .map(|index| json!({"name": format!("script-{index:04}.sh"), "type": "file"}))
            .collect();
        let mut children: Vec<_> = (0..=GITHUB_CONTENTS_LIMIT)
            .map(|index| json!({"path": format!("script-{index:04}.sh"), "type": "blob"}))
            .collect();
        children.extend([
            json!({"path": "outils#bis", "type": "tree"}),
            json!({"path": "lien.sh", "type": "blob", "mode": "120000"}),
            json!({"path": "module", "type": "commit"}),
        ]);
        let child_tree = json!({"truncated": false, "tree": children});
        let mut replies = [
            ("refs%2Fheads%2Ffeature%2Fnet".to_owned(), root_tree),
            (sha, child_tree),
        ]
        .into_iter();
        let entries = github_listing(&folder, &serde_json::to_vec(&initial).unwrap(), |url| {
            let (reference, body) = replies
                .next()
                .expect("only the selected subtree is visited");
            assert_eq!(
                url.path(),
                format!("/repos/equipe/outils/git/trees/{reference}")
            );
            assert_eq!(url.query(), None);
            Ok(serde_json::to_vec(&body).unwrap())
        })
        .unwrap();
        assert!(replies.next().is_none());
        assert_eq!(entries.len(), GITHUB_CONTENTS_LIMIT + 2);
        assert_eq!(entries[0].name, "outils#bis");
        assert!(entries[0].directory);
        assert!(entries[0]
            .url
            .path()
            .ends_with("/mes%20outils/outils%23bis/"));
        let last = entries.last().unwrap();
        assert_eq!(last.name, "script-1000.sh");
        assert_eq!(github_ref(&last.url).as_deref(), Some("feature/net"));
    }

    #[test]
    fn a_truncated_subtree_does_not_replace_the_folder_with_partial_results() {
        let root = github_url("https://github.com/equipe/outils").unwrap();
        let result = github_folder_tree(&root, &mut |url| {
            assert!(url.path().ends_with("/git/trees/HEAD"));
            Ok(br#"{"truncated":true,"tree":[]}"#.to_vec())
        });
        assert!(result.is_err());
    }

    #[test]
    fn github_tree_pages_resolve_branch_names_with_slashes() {
        let address = "https://github.com/equipe/contents/tree/feature/net/tools%20here/";
        let provisional = github_url(address).unwrap();
        assert_eq!(
            github_matching_refs_url(&provisional).unwrap().as_str(),
            "https://api.github.com/repos/equipe/contents/git/matching-refs/heads/feature"
        );
        let data = br#"[
            {"ref":"refs/heads/feature/network"},
            {"ref":"refs/heads/feature-other"},
            {"ref":"refs/tags/feature/net/tools here"},
            {"ref":"refs/heads/feature/net"}
        ]"#;
        let resolved = github_resolved_url(&provisional, data).unwrap();
        assert_eq!(
            resolved.as_str(),
            "https://api.github.com/repos/equipe/contents/contents/tools%20here/?ref=feature%2Fnet"
        );
        assert_eq!(
            github_url("https://github.com/equipe/contents/tree/feature%2Fnet/tools%20here")
                .unwrap(),
            resolved
        );
        assert!(github_matching_refs_url(&resolved).is_none());
        assert!(
            github_resolved_url(&provisional, br#"[{"ref":"refs/heads/feature/network"}]"#)
                .is_err()
        );
    }

    #[test]
    fn a_script_url_keeps_the_file_and_resolves_its_github_branch() {
        let entry =
            run_entry("https://github.com/equipe/outils/blob/feature/net/dir/test%20here.sh")
                .unwrap();
        assert_eq!(entry.name, "test here.sh");
        let refs = br#"[{"ref":"refs/heads/feature/net"}]"#;
        let resolved = github_resolved_url(&entry.url, refs).unwrap();
        assert_eq!(
            resolved.as_str(),
            "https://api.github.com/repos/equipe/outils/contents/dir/test%20here.sh?ref=feature%2Fnet"
        );
        assert_eq!(
            run_entry("http://localhost/test.ps1").unwrap().name,
            "test.ps1"
        );
        for invalid in [
            "https://github.com/equipe/outils/tree/main/test.sh",
            "https://example.test/test.sh/?key=value",
            "https://person@example.test/test.sh",
            "https://example.test/test.sh/",
            "https://example.test/test.txt",
        ] {
            assert!(run_entry(invalid).is_err(), "{invalid}");
        }
    }

    #[test]
    fn github_folder_tree_and_file_requests_keep_the_selected_branch() {
        let opened =
            github_url("https://github.com/equipe/outils/tree/feature%2Fnet/tools%20here").unwrap();
        assert_eq!(
            github_request_url(&opened).as_str(),
            "https://api.github.com/repos/equipe/outils/contents/tools%20here?ref=refs%2Fheads%2Ffeature%2Fnet"
        );
        let data = br#"[{"name":"test.sh","type":"file"},{"name":"test.txt","type":"file"}]"#;
        let entries =
            github_listing(&opened, data, |_| panic!("small folder needs no tree")).unwrap();
        for entry in &entries {
            let url = github_request_url(&entry.url);
            assert_eq!(github_ref(&url).as_deref(), Some("refs/heads/feature/net"));
            assert!(url.path().ends_with(&entry.name));
            assert_eq!(raw_accept(&url), Some("application/vnd.github.raw+json"));
        }
        let root = github_root(&opened).unwrap();
        assert_eq!(
            github_tree_url(&root).unwrap().as_str(),
            "https://api.github.com/repos/equipe/outils/git/trees/refs%2Fheads%2Ffeature%2Fnet?recursive=1"
        );
        let tree = parse_github_tree(
            &root,
            br#"{"tree":[
                {"path":"tools here/test.sh","type":"blob"},
                {"path":"tools here/test.txt","type":"blob"}
            ],"truncated":false}"#,
        )
        .unwrap();
        assert_eq!(tree.entries, entries);
    }

    #[test]
    fn github_token_goes_only_to_the_github_api_and_is_sensitive() {
        let secret = "local-test-value";
        let mut repo = Repository::new().unwrap();
        repo.github_token = github_authorization(secret).map(Some);
        let folder = github_url("https://github.com/equipe/outils/tree/main/subfolder").unwrap();
        for url in [
            folder.clone(),
            github_tree_url(&folder).unwrap(),
            github_matching_refs_url(&folder).unwrap(),
        ] {
            let request = repo.request(&url, None, TIMEOUT).unwrap().build().unwrap();
            let header = &request.headers()[AUTHORIZATION];
            assert_eq!(header.to_str().unwrap(), "Bearer local-test-value");
            assert!(header.is_sensitive());
            assert!(!format!("{request:?}").contains(secret));
            assert!(!request.url().as_str().contains(secret));
        }
        for address in [
            "https://api.github.com:444/repos/equipe/outils/contents/",
            "https://api.github.com.example/repos/equipe/outils/contents/",
            "http://api.github.com/repos/equipe/outils/contents/",
            "https://raw.githubusercontent.com/equipe/outils/main/test.sh",
            "https://api.github.com/repos/equipe/outils/branches",
        ] {
            let url = Url::parse(address).unwrap();
            let request = repo.request(&url, None, TIMEOUT).unwrap().build().unwrap();
            assert!(!request.headers().contains_key(AUTHORIZATION));
        }
        repo.github_token = github_authorization("never-disclose-this\ninvalid").map(Some);
        let error = repo.request(&folder, None, TIMEOUT).unwrap_err();
        assert!(!format!("{error:?}").contains("never-disclose-this"));
    }

    #[test]
    fn a_local_tree_starts_with_the_closest_and_says_when_it_stops() {
        let root = tempfile::tempdir().unwrap();
        for folder in ["b/c", ".git/hooks"] {
            std::fs::create_dir_all(root.path().join(folder)).unwrap();
        }
        for file in ["b/c/loin.sh", "b/milieu.sh", "z.sh", ".git/hooks/commit.sh"] {
            std::fs::write(root.path().join(file), "").unwrap();
        }
        let url = Url::from_directory_path(root.path()).unwrap();
        let tree = local_tree(&url, 100).unwrap();
        assert!(tree.complete);
        // Hidden folders are listed, not searched.
        assert_eq!(
            tree.paths,
            [".git", "b", "z.sh", "b/c", "b/milieu.sh", "b/c/loin.sh"]
        );
        assert_eq!(tree.entries[5].name, "loin.sh");
        let partial = local_tree(&url, 3).unwrap();
        assert_eq!(partial.paths, [".git", "b", "z.sh"]);
        assert!(!partial.complete);
        assert!(local_tree(&url.join("absent/").unwrap(), 100).is_err());
    }

    #[test]
    fn local_listing_uses_real_directories_and_files() {
        let dir = tempfile::tempdir().unwrap();
        std::fs::create_dir(dir.path().join("sub")).unwrap();
        std::fs::write(dir.path().join("test.sh"), "echo ok").unwrap();
        let root = Url::from_directory_path(dir.path()).unwrap();
        let entries = local_listing(&root).unwrap();
        assert_eq!(
            entries.iter().map(|e| e.name.as_str()).collect::<Vec<_>>(),
            ["sub", "test.sh"]
        );
        assert!(entries[0].directory);
        assert_eq!(
            entries[1].url.to_file_path().unwrap(),
            dir.path().join("test.sh")
        );
    }

    #[test]
    fn apache_listing_only_immediate_same_origin_children() {
        let base = normalize_url("https://example.com/root/").unwrap();
        let html = r#"<a href="?C=N;O=D">Name</a><a href="/">Parent Directory</a><a href="private/">private/</a><a href="install.sh">install.sh</a><a href="https://evil.example/x">bad</a><a href="deep/file">deep</a><a href="/root/file?q=1">sort</a>"#;
        let entries = parse_listing(&base, html);
        assert_eq!(
            entries.iter().map(|e| e.name.as_str()).collect::<Vec<_>>(),
            ["private/", "install.sh"]
        );
    }
    #[test]
    fn urls_are_normalized_and_credentials_rejected() {
        assert_eq!(
            normalize_url("exemple.invalid").unwrap().as_str(),
            "https://exemple.invalid/"
        );
        assert!(normalize_url("https://user:pass@example.com/").is_err());
        assert!(normalize_url("https://example.com/?sort=1").is_err());
    }
    #[test]
    fn a_password_is_only_asked_where_it_can_be_sent() {
        for (address, expected) in [
            ("https://exemple.invalid/", true),
            ("http://exemple.invalid/", false),
            ("http://127.0.0.1:8080/", true),
            ("http://[::1]:8080/", true),
            ("http://[2001:db8::1]:8080/", false),
            ("http://127.0.0.1.exemple.invalid/", false),
        ] {
            let url = Url::parse(address).unwrap();
            assert_eq!(protects_credentials(&url), expected, "{address}");
        }
    }
    #[test]
    fn basic_credentials_stay_in_the_protected_subtree() {
        use std::{
            io::{BufRead, BufReader, Write},
            net::TcpListener,
            thread,
        };
        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        let address = listener.local_addr().unwrap();
        let server = thread::spawn(move || {
            let mut received = Vec::new();
            for _ in 0..3 {
                let (mut stream, _) = listener.accept().unwrap();
                let mut request = String::new();
                {
                    let mut reader = BufReader::new(&mut stream);
                    loop {
                        let mut line = String::new();
                        reader.read_line(&mut line).unwrap();
                        if line == "\r\n" || line.is_empty() {
                            break;
                        }
                        request.push_str(&line);
                    }
                }
                let first = received.is_empty();
                received.push(request);
                let status = if first { "401 Unauthorized" } else { "200 OK" };
                write!(
                    stream,
                    "HTTP/1.1 {status}\r\nContent-Length: 0\r\nConnection: close\r\n\r\n"
                )
                .unwrap();
            }
            received
        });
        let root = Url::parse(&format!("http://{address}/")).unwrap();
        let private = root.join("private/").unwrap();
        let mut repo = Repository::new().unwrap();
        assert!(matches!(repo.read(&private), Err(FetchError::Unauthorized)));
        repo.authenticate(private.clone(), "user".into(), "secret".into());
        assert!(repo.read(&private.join("script.sh").unwrap()).is_ok());
        assert!(repo.list(&root.join("public/").unwrap()).is_ok());
        let received = server.join().unwrap();
        assert!(!received[0].to_ascii_lowercase().contains("authorization:"));
        assert!(received[1]
            .to_ascii_lowercase()
            .contains("authorization: basic "));
        assert!(!received[2].to_ascii_lowercase().contains("authorization:"));
    }

    #[test]
    fn refuses_basic_credentials_over_plain_http() {
        let url = Url::parse("http://example.com/private/").unwrap();
        let mut repo = Repository::new().unwrap();
        repo.authenticate(url.clone(), "user".into(), "secret".into());
        assert!(matches!(repo.list(&url), Err(FetchError::Failed(_))));
    }
}
