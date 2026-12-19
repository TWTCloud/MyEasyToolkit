use crate::repository::{github_contents, github_ref};
use url::Url;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Source {
    Local,
    Http,
    Github,
}

pub const SOURCES: [Source; 3] = [Source::Local, Source::Http, Source::Github];

pub fn source_for(url: &Url) -> Source {
    if url.scheme() == "file" {
        Source::Local
    } else if github_contents(url).is_some() {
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
    if let Some((owner, repo, tail)) = github_contents(url) {
        let root = format!("https://github.com/{owner}/{repo}/");
        let reference = github_ref(url);
        if reference.is_none() && tail.is_empty() {
            return root;
        }
        let kind = if url.path().ends_with('/') {
            "tree"
        } else {
            "blob"
        };
        let mut page = Url::parse(&root).expect("GitHub Contents URL has an owner and repository");
        page.path_segments_mut()
            .expect("GitHub page URL")
            .pop_if_empty()
            .push(kind)
            .push(reference.as_deref().unwrap_or("HEAD"));
        page.set_path(&format!("{}/{}", page.path(), tail));
        return page.to_string();
    }
    url.to_string()
}

pub fn is_within(url: &Url, root: &Url) -> bool {
    url.scheme() == root.scheme()
        && url.host_str() == root.host_str()
        && url.port() == root.port()
        && url.query() == root.query()
        && url.path().starts_with(root.path())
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
    if let Some((owner, repo, "")) = github_contents(url) {
        return format!("{owner}/{repo}");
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
    if !is_within(current, root) {
        return crumbs;
    }
    let mut url = root.clone();
    let tail = &current.path()[root.path().len()..];
    for segment in tail.split('/').filter(|segment| !segment.is_empty()) {
        let Ok(mut next) = url.join(&format!("./{segment}/")) else {
            break;
        };
        next.set_query(root.query());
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

    #[test]
    fn github_paths_keep_the_branch_in_crumbs_and_public_addresses() {
        let root = github_url("https://github.com/equipe/outils/tree/feature%2Fnet").unwrap();
        let folder =
            github_url("https://github.com/equipe/outils/tree/feature%2Fnet/a/mes%20outils")
                .unwrap();
        let path = crumbs(&root, &folder, None);
        assert_eq!(
            labels(&path),
            [
                "github.com/equipe/outils/tree/feature%2Fnet",
                "a",
                "mes outils"
            ]
        );
        assert!(path.iter().all(|crumb| crumb.url.query() == root.query()));
        assert_eq!(path[2].url, folder);
        assert_eq!(github_url(&location_label(&folder)).unwrap(), folder);
        let mut file = folder.clone();
        file.path_segments_mut()
            .unwrap()
            .pop_if_empty()
            .push("a#b.sh");
        assert_eq!(
            location_label(&file),
            "https://github.com/equipe/outils/blob/feature%2Fnet/a/mes%20outils/a%23b.sh"
        );
        let default = github_url("https://github.com/equipe/outils").unwrap();
        assert_eq!(
            location_label(&default.join("a/").unwrap()),
            "https://github.com/equipe/outils/tree/HEAD/a/"
        );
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
