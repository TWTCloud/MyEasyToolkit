//! A private, independent record for each execution attempt.
use crate::{description, location::location_label, paths, repository::Entry};
use serde::{Deserialize, Serialize};
use std::{
    fs::{self, File},
    io::{self, Read, Write},
    path::PathBuf,
    time::Duration,
};
use time::OffsetDateTime;
use url::Url;

const MAX_RECORD_BYTES: u64 = 256 * 1024;

#[derive(Debug, PartialEq, Eq, Deserialize, Serialize)]
#[serde(tag = "status", rename_all = "snake_case")]
pub enum ResultStatus {
    Exited { exit_code: u32, duration_ms: u64 },
    NoExitStatus,
}

impl ResultStatus {
    pub fn exited(exit_code: u32, duration: Duration) -> Self {
        Self::Exited {
            exit_code,
            duration_ms: u64::try_from(duration.as_millis()).unwrap_or(u64::MAX),
        }
    }
}

#[derive(Debug, PartialEq, Eq, Deserialize, Serialize)]
pub struct Record {
    pub recorded_at_utc: String,
    pub script: String,
    pub source: String,
    pub result: ResultStatus,
}

pub struct Journal {
    directory: PathBuf,
}

impl Journal {
    pub fn new(directory: PathBuf) -> Self {
        Self { directory }
    }

    pub fn record(&self, script: &Entry, result: ResultStatus) -> io::Result<()> {
        paths::create_private_directory(&self.directory)?;
        self.check_directory()?;
        let now = OffsetDateTime::now_utc();
        let record = Record {
            recorded_at_utc: format!(
                "{}T{:02}:{:02}:{:02}.{:09}Z",
                now.date(),
                now.hour(),
                now.minute(),
                now.second(),
                now.nanosecond()
            ),
            script: single_line(&description::leaf(script)),
            source: source(&script.url),
            result,
        };
        let prefix = format!("run-{}-", now.unix_timestamp_nanos());
        loop {
            let mut staged = tempfile::Builder::new()
                .prefix(&prefix)
                .suffix(".tmp")
                .rand_bytes(12)
                .tempfile_in(&self.directory)?;
            serde_json::to_writer_pretty(&mut staged, &record).map_err(io::Error::other)?;
            staged.write_all(b"\n")?;
            staged.as_file().sync_all()?;
            let destination = staged.path().with_extension("json");
            // A reader only sees published files, each of which was written in full.
            match staged.persist_noclobber(destination) {
                Ok(_) => return Ok(()),
                Err(error) if error.error.kind() == io::ErrorKind::AlreadyExists => continue,
                Err(error) => return Err(error.error),
            }
        }
    }

    pub fn records(&self) -> io::Result<Vec<Record>> {
        match self.check_directory() {
            Ok(()) => {}
            Err(error) if error.kind() == io::ErrorKind::NotFound => return Ok(Vec::new()),
            Err(error) => return Err(error),
        }
        let mut records: Vec<Record> = Vec::new();
        for entry in fs::read_dir(&self.directory)? {
            let entry = entry?;
            let path = entry.path();
            if path.extension().is_none_or(|ext| ext != "json")
                || !entry.file_type().is_ok_and(|kind| kind.is_file())
            {
                continue;
            }
            if let Some(record) = File::open(path)
                .ok()
                .and_then(|file| serde_json::from_reader(file.take(MAX_RECORD_BYTES)).ok())
            {
                records.push(record);
            }
        }
        records.sort_by(|left, right| right.recorded_at_utc.cmp(&left.recorded_at_utc));
        Ok(records)
    }

    fn check_directory(&self) -> io::Result<()> {
        let metadata = fs::symlink_metadata(&self.directory)?;
        #[cfg(unix)]
        {
            use std::os::unix::fs::MetadataExt;
            if metadata.uid() != rustix::process::geteuid().as_raw() || metadata.mode() & 0o077 != 0
            {
                return Err(io::ErrorKind::PermissionDenied.into());
            }
        }
        if !metadata.is_dir() {
            return Err(io::ErrorKind::NotADirectory.into());
        }
        Ok(())
    }
}

fn source(url: &Url) -> String {
    let mut safe = url.clone();
    let _ = safe.set_password(None);
    let _ = safe.set_username("");
    safe.set_fragment(None);
    if safe.scheme() == "file" {
        safe.set_query(None);
        return single_line(&location_label(&safe));
    }
    // A GitHub browser link can include the branch as a path segment. A query
    // on an HTTP source is excluded in full.
    let label = location_label(&safe);
    single_line(label.split_once('?').map_or(&label, |(address, _)| address))
}

pub fn single_line(text: &str) -> String {
    let end = text.floor_char_boundary(text.len().min(description::LIMIT));
    description::clean(&text.as_bytes()[..end])
        .unwrap_or_default()
        .replace('\n', " ")
}

#[cfg(test)]
mod tests {
    use super::*;

    fn script(url: &str) -> Entry {
        Entry {
            name: "untrusted index label".to_owned(),
            url: Url::parse(url).unwrap(),
            directory: false,
        }
    }

    #[test]
    fn a_github_source_keeps_the_branch_in_its_browser_path() {
        let url = Url::parse(
            "https://api.github.com/repos/example/tools/contents/test.sh?ref=feature%2Freports&token=private",
        )
        .unwrap();
        assert_eq!(
            source(&url),
            "https://github.com/example/tools/blob/feature%2Freports/test.sh"
        );
    }

    #[test]
    fn a_new_session_reads_the_metadata_without_any_credentials() {
        let profile = tempfile::tempdir().unwrap();
        let directory = profile.path().join("journal");
        let script = script(
            "https://alice:privatepass@example.test/tools/test.sh?access_token=secretvalue#privateanchor",
        );
        Journal::new(directory.clone())
            .record(
                &script,
                ResultStatus::exited(3, Duration::from_millis(1420)),
            )
            .unwrap();

        let records = Journal::new(directory.clone()).records().unwrap();
        assert_eq!(records.len(), 1);
        assert!(records[0].recorded_at_utc.ends_with('Z'));
        assert_eq!(records[0].script, "test.sh");
        assert_eq!(records[0].source, "https://example.test/tools/test.sh");
        assert_eq!(
            records[0].result,
            ResultStatus::Exited {
                exit_code: 3,
                duration_ms: 1420
            }
        );
        let files = fs::read_dir(&directory)
            .unwrap()
            .collect::<Result<Vec<_>, _>>()
            .unwrap();
        assert_eq!(files.len(), 1);
        let path = files[0].path();
        let saved = fs::read_to_string(&path).unwrap();
        for secret in [
            "alice",
            "privatepass",
            "access_token",
            "secretvalue",
            "privateanchor",
            &script.name,
        ] {
            assert!(!saved.contains(secret));
        }
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            assert_eq!(
                fs::metadata(&directory).unwrap().permissions().mode() & 0o777,
                0o700
            );
            assert_eq!(
                fs::metadata(&path).unwrap().permissions().mode() & 0o777,
                0o600
            );
        }
    }

    #[test]
    fn concurrent_attempts_keep_all_records_and_ignore_partial_files() {
        const WRITERS: usize = 12;
        let profile = tempfile::tempdir().unwrap();
        let directory = profile.path().join("journal");
        let journal = Journal::new(directory.clone());
        assert!(journal.records().unwrap().is_empty());
        let start = std::sync::Barrier::new(WRITERS);
        std::thread::scope(|threads| {
            for index in 0..WRITERS {
                let (journal, start) = (&journal, &start);
                threads.spawn(move || {
                    let url = format!("https://example.test/script-{index}.sh");
                    start.wait();
                    journal
                        .record(&script(&url), ResultStatus::NoExitStatus)
                        .unwrap();
                });
            }
        });
        fs::write(directory.join("run-interrupted.tmp"), b"{\"script\":").unwrap();
        fs::write(directory.join("run-corrupt.json"), b"{\"script\":").unwrap();

        let records = Journal::new(directory).records().unwrap();
        let scripts = records
            .iter()
            .map(|record| record.script.as_str())
            .collect::<std::collections::HashSet<_>>();
        assert_eq!(records.len(), WRITERS);
        for index in 0..WRITERS {
            assert!(scripts.contains(format!("script-{index}.sh").as_str()));
        }
    }
}
