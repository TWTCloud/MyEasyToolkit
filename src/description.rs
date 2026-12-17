use crate::{
    location::decode_segment,
    repository::{Entry, Repository},
    script::is_script,
    texts::t,
};
use std::{
    collections::{HashMap, VecDeque},
    sync::{mpsc, Arc},
    thread,
};
use url::Url;

pub const LIMIT: usize = 32 * 1024;

// Match actual URL paths as well as labels: HTML index labels are untrusted.
pub fn leaf(entry: &Entry) -> String {
    let segment = entry
        .url
        .path()
        .trim_end_matches('/')
        .rsplit('/')
        .next()
        .unwrap_or("");
    decode_segment(segment)
}

pub fn protected(entry: &Entry) -> bool {
    [&entry.name, &leaf(entry)].iter().any(|name| {
        let name = name.trim_end_matches('/');
        name.eq_ignore_ascii_case(".htaccess") || name.eq_ignore_ascii_case(".htpasswd")
    })
}

/// Description file of each script: `backup.txt` beside `backup.sh`, in the same folder.
pub fn sidecars(entries: &[Entry]) -> HashMap<Url, Url> {
    let folder = |entry: &Entry| {
        let path = entry.url.path();
        path[..path.rfind('/').unwrap_or(0)].to_owned()
    };
    let texts: HashMap<(String, String), &Url> = entries
        .iter()
        .filter(|entry| !entry.directory && leaf(entry).ends_with(".txt") && !protected(entry))
        .map(|entry| ((folder(entry), leaf(entry)), &entry.url))
        .collect();
    entries
        .iter()
        .filter(|entry| is_script(entry))
        .filter_map(|entry| {
            let file = leaf(entry);
            let (stem, _) = file.rsplit_once('.')?;
            let text = texts.get(&(folder(entry), format!("{stem}.txt")))?;
            Some((entry.url.clone(), (*text).clone()))
        })
        .collect()
}

pub fn clean(bytes: &[u8]) -> Result<String, &'static str> {
    if bytes.len() > LIMIT {
        return Err(t().description_too_large);
    }
    let text = std::str::from_utf8(bytes).map_err(|_| t().description_unreadable)?;
    let mut output = String::new();
    let mut chars = text.trim_start_matches('\u{feff}').chars().peekable();
    while let Some(c) = chars.next() {
        if c == '\x1b' {
            if chars.peek() == Some(&'[') {
                chars.next();
                for next in chars.by_ref() {
                    if ('@'..='~').contains(&next) {
                        break;
                    }
                }
            }
            continue;
        }
        if c == '\r' {
            continue;
        }
        if c == '\n' || c == '\t' {
            output.push(if c == '\t' { ' ' } else { c });
        } else if !c.is_control() && !matches!(c, '\u{202a}'..='\u{202e}' | '\u{2066}'..='\u{2069}')
        {
            output.push(c);
        }
    }
    // Blank lines must not push the code out of sight.
    let mut lines: Vec<&str> = Vec::new();
    for line in output.trim().lines().map(str::trim_end) {
        if !line.is_empty() || lines.last().is_some_and(|last| !last.is_empty()) {
            lines.push(line);
        }
    }
    Ok(lines.join("\n"))
}

pub enum Request {
    Replace(u64, Arc<Repository>, Vec<Url>),
    Prioritize(u64, Url),
    /// One more, before the others.
    Add(u64, Arc<Repository>, Url),
}
pub struct Loader {
    pub requests: mpsc::Sender<Request>,
    pub results: mpsc::Receiver<(u64, Url, Result<String, String>)>,
}
impl Loader {
    pub fn new() -> Self {
        let (send, receive) = mpsc::channel::<Request>();
        let (results, output) = mpsc::channel();
        thread::spawn(move || {
            let mut generation = 0;
            let mut repo: Option<Arc<Repository>> = None;
            let mut queue = VecDeque::new();
            loop {
                let request = if queue.is_empty() {
                    match receive.recv() {
                        Ok(r) => Some(r),
                        Err(_) => break,
                    }
                } else {
                    receive.try_recv().ok()
                };
                if let Some(request) = request {
                    match request {
                        Request::Replace(new_generation, new_repo, urls) => {
                            generation = new_generation;
                            repo = Some(new_repo);
                            queue = urls.into();
                        }
                        Request::Prioritize(g, url) if g == generation => {
                            if let Some(i) = queue.iter().position(|item| *item == url) {
                                if let Some(item) = queue.remove(i) {
                                    queue.push_front(item);
                                }
                            }
                        }
                        Request::Add(g, new_repo, url) if g == generation => {
                            repo = Some(new_repo);
                            queue.push_front(url);
                        }
                        Request::Prioritize(..) | Request::Add(..) => {}
                    }
                    continue;
                }
                let Some(url) = queue.pop_front() else {
                    continue;
                };
                let Some(repo) = &repo else { continue };
                let result = repo
                    .fetch_description(&url)
                    .map_err(|_| t().description_unavailable.to_owned())
                    .and_then(|bytes| clean(&bytes).map_err(str::to_string));
                if results.send((generation, url, result)).is_err() {
                    break;
                }
            }
        });
        Self {
            requests: send,
            results: output,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    fn entry(name: &str, path: &str) -> Entry {
        Entry {
            name: name.into(),
            url: Url::parse(&format!("https://example.com/{path}")).unwrap(),
            directory: false,
        }
    }
    #[test]
    fn sidecars_use_actual_filename_and_block_sensitive_names() {
        let entries = vec![
            entry("Backup", "backup.sh"),
            entry("description", "backup.txt"),
            entry("no", "other.sh"),
            entry("innocent", "%2Ehtaccess"),
            entry(".htpasswd", "other"),
        ];
        let sidecars = sidecars(&entries);
        assert_eq!(sidecars.len(), 1);
        assert_eq!(sidecars[&entries[0].url], entries[1].url);
        assert!(protected(&entries[3]));
        assert!(protected(&entries[4]));
    }
    #[test]
    fn sidecars_stay_in_the_folder_of_their_script() {
        let entries = vec![
            entry("backup.sh", "a/backup.sh"),
            entry("backup.txt", "b/backup.txt"),
            entry("backup.sh", "b/backup.sh"),
        ];
        let sidecars = sidecars(&entries);
        assert_eq!(sidecars.len(), 1);
        assert_eq!(sidecars[&entries[2].url], entries[1].url);
    }
    #[test]
    fn descriptions_are_limited_utf8_and_cannot_emit_terminal_controls() {
        assert_eq!(
            clean(b"\xef\xbb\xbfSalut\x1b[31m rouge\x1b[0m\r\nligne\tfin\x07").unwrap(),
            "Salut rouge\nligne fin"
        );
        assert!(clean(&[0xff]).is_err());
        assert!(clean(&vec![b'a'; LIMIT + 1]).is_err());
        assert_eq!(clean("un\u{202e}deux".as_bytes()).unwrap(), "undeux");
    }
}
