use crate::repository::is_github_api;
use url::Url;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Source {
    Local,
    Http,
    Github,
}

pub const SOURCES: [Source; 3] = [Source::Local, Source::Http, Source::Github];

pub fn source_for(url: &Url) -> Source {
    if url.scheme() == "file" {
        Source::Local
    } else if is_github_api(url) {
        Source::Github
    } else {
        Source::Http
    }
}

pub fn location_label(url: &Url) -> String {
    if url.scheme() == "file" {
        return url
            .to_file_path()
            .map_or_else(|_| url.to_string(), |p| p.display().to_string());
    }
    if is_github_api(url) {
        let parts: Vec<_> = url
            .path()
            .trim_start_matches("/repos/")
            .splitn(3, '/')
            .collect();
        if parts.len() == 3 {
            let tail = parts[2].strip_prefix("contents/").unwrap_or("");
            return format!("https://github.com/{}/{}/{}", parts[0], parts[1], tail);
        }
    }
    url.to_string()
}

pub fn decode_segment(segment: &str) -> String {
    let bytes = segment.as_bytes();
    let mut decoded = Vec::with_capacity(bytes.len());
    let mut i = 0;
    while i < bytes.len() {
        if bytes[i] == b'%' && i + 2 < bytes.len() {
            if let (Some(a), Some(b)) = (
                (bytes[i + 1] as char).to_digit(16),
                (bytes[i + 2] as char).to_digit(16),
            ) {
                decoded.push((a * 16 + b) as u8);
                i += 3;
                continue;
            }
        }
        decoded.push(bytes[i]);
        i += 1;
    }
    String::from_utf8_lossy(&decoded).into_owned()
}

/// Nearest readable name of a location: its last segment, or its host.
pub fn short_label(url: &Url) -> String {
    let path = url.path().trim_end_matches('/');
    let name = decode_segment(path.rsplit('/').next().unwrap_or(""));
    if is_github_api(url) && path.ends_with("/contents") {
        return location_label(url)
            .trim_start_matches("https://github.com/")
            .trim_end_matches('/')
            .to_owned();
    }
    if name.is_empty() {
        return url.host_str().unwrap_or("/").to_owned();
    }
    name
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Crumb {
    pub label: String,
    pub url: Url,
}

/// Every folder between the root and the current one, so that each can be opened directly.
pub fn crumbs(root: &Url, current: &Url, home: Option<&std::path::Path>) -> Vec<Crumb> {
    let mut crumbs = Vec::new();
    if let Ok(path) = current.to_file_path() {
        for folder in path.ancestors() {
            let Ok(url) = Url::from_directory_path(folder) else {
                break;
            };
            let at_home = home == Some(folder);
            let label = match folder.file_name() {
                _ if at_home => "~".to_owned(),
                Some(name) => name.to_string_lossy().into_owned(),
                None => folder.display().to_string(),
            };
            crumbs.push(Crumb { label, url });
            if at_home {
                break;
            }
        }
        crumbs.reverse();
        return crumbs;
    }
    let label = location_label(root);
    crumbs.push(Crumb {
        // Plain HTTP stays visible; HTTPS is the expected case.
        label: label
            .trim_start_matches("https://")
            .trim_end_matches('/')
            .to_owned(),
        url: root.clone(),
    });
    let mut url = root.clone();
    let tail = current.path().strip_prefix(root.path()).unwrap_or("");
    for segment in tail.split('/').filter(|segment| !segment.is_empty()) {
        let Ok(next) = url.join(&format!("./{segment}/")) else {
            break;
        };
        url = next;
        crumbs.push(Crumb {
            label: decode_segment(segment),
            url: url.clone(),
        });
    }
    crumbs
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::repository::github_url;

    fn labels(crumbs: &[Crumb]) -> Vec<&str> {
        crumbs.iter().map(|crumb| crumb.label.as_str()).collect()
    }

    #[test]
    fn remote_crumbs_start_at_the_repository_and_open_each_folder() {
        let root = github_url("https://github.com/community-scripts/ProxmoxVE").unwrap();
        let current = root.join("misc/mes%20outils/").unwrap();
        let path = crumbs(&root, &current, None);
        assert_eq!(
            labels(&path),
            [
                "github.com/community-scripts/ProxmoxVE",
                "misc",
                "mes outils"
            ]
        );
        assert_eq!(path[0].url, root);
        assert_eq!(path[1].url, root.join("misc/").unwrap());
        assert_eq!(path[2].url, current);
        assert_eq!(short_label(&root), "community-scripts/ProxmoxVE");
        assert_eq!(short_label(&current), "mes outils");
    }

    #[cfg(unix)]
    #[test]
    fn local_crumbs_shorten_the_home_folder() {
        let url = |path: &str| Url::from_directory_path(path).unwrap();
        let home = Some(std::path::Path::new("/home/demo"));
        let path = crumbs(&url("/"), &url("/home/demo/scripts"), home);
        assert_eq!(labels(&path), ["~", "scripts"]);
        assert_eq!(path[0].url, url("/home/demo"));
        let path = crumbs(&url("/"), &url("/srv/scripts"), home);
        assert_eq!(labels(&path), ["/", "srv", "scripts"]);
        assert_eq!(path[0].url, url("/"));
    }
}
