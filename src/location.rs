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
