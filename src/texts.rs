//! Every text shown to the user. Each language is one `Texts` value: the compiler requires
//! all of its entries, and `t()` is the only place that chooses.
mod english;
mod french;

use crate::{
    app::Scope,
    keys::{Command, Section, Topic},
    location::Source,
    script::Shell,
};
use crossterm::event::KeyCode;
use semver::Version;
use std::time::Duration;

pub use english::ENGLISH;
pub use french::FRENCH;

#[cfg(not(test))]
pub fn t() -> &'static Texts {
    static CHOSEN: std::sync::OnceLock<&Texts> = std::sync::OnceLock::new();
    CHOSEN.get_or_init(|| {
        let variable = |name| std::env::var(name).ok();
        choose(locale(variable, sys_locale::get_locale).as_deref())
    })
}

/// Tests do not depend on the language of the machine: French, unless they ask otherwise.
#[cfg(test)]
pub fn t() -> &'static Texts {
    SPOKEN.get()
}

#[cfg(test)]
thread_local! {
    pub static SPOKEN: std::cell::Cell<&'static Texts> = const { std::cell::Cell::new(&FRENCH) };
}

/// A terminal can have its own language, as for any command; otherwise the system decides.
fn locale(
    variable: impl Fn(&'static str) -> Option<String>,
    system: impl FnOnce() -> Option<String>,
) -> Option<String> {
    ["LC_ALL", "LC_MESSAGES", "LANG"]
        .into_iter()
        .filter_map(variable)
        .find(|value| !value.is_empty())
        .or_else(system)
}

fn choose(locale: Option<&str>) -> &'static Texts {
    let language = locale.and_then(|locale| locale.split(['_', '-', '.', '@']).next());
    match language {
        Some(language) if language.eq_ignore_ascii_case("fr") => &FRENCH,
        _ => &ENGLISH,
    }
}

/// What went wrong, and what the user can do about it.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Problem {
    pub cause: String,
    pub advice: String,
}

/// Exit code that shells give to a command stopped by Ctrl+C.
pub const INTERRUPTED: u32 = 130;

fn problem(cause: impl Into<String>, advice: impl Into<String>) -> Problem {
    Problem {
        cause: cause.into(),
        advice: advice.into(),
    }
}

/// A problem that needs no detail.
pub struct Fixed(&'static str, &'static str);

impl Fixed {
    pub fn problem(&self) -> Problem {
        problem(self.0, self.1)
    }
}

pub struct Texts {
    // Sources and addresses
    pub source: fn(Source) -> &'static str,
    pub address_title: fn(Source) -> &'static str,
    pub address_label: fn(Source) -> &'static str,
    pub address_example: fn(Source) -> &'static str,
    pub invalid_address: Fixed,
    pub unsupported_address: Fixed,
    pub address_with_parameters: Fixed,
    pub not_a_github_address: Fixed,
    pub not_a_github_repository: Fixed,
    pub saved_sources_title: &'static str,
    pub saved_sources_empty: &'static str,
    pub saved_sources_in_memory: &'static str,
    pub saved_sources_read_failed: &'static str,
    pub saved_sources_write_failed: &'static str,
    pub favorite_current: &'static str,
    pub remove_favorite: &'static str,

    // Credentials
    pub login_title: fn(&str) -> String,
    pub username: &'static str,
    pub password: &'static str,
    pub credentials_note: &'static str,
    pub credentials_refused: Fixed,
    pub credentials_need_https: Fixed,
    pub login_canceled: &'static str,

    // Network and files
    pub loading: fn(&str) -> String,
    pub canceled: &'static str,
    pub unknown_host: fn(&str) -> Problem,
    pub connection_refused: fn(&str) -> Problem,
    pub untrusted_certificate: fn(&str) -> Problem,
    pub unreachable: fn(&str) -> Problem,
    pub no_answer: fn(&str, u64) -> Problem,
    pub interrupted: fn(&str, &str) -> Problem,
    pub redirected: fn(&str, &str) -> Problem,
    pub http_status: fn(u16, &str) -> Problem,
    pub too_large: fn(u64) -> Problem,
    pub github_not_found: Fixed,
    pub github_token_invalid: Fixed,
    pub github_token_refused: Fixed,
    pub github_moved: Fixed,
    pub github_rate_limit: fn(Option<u64>) -> Problem,
    pub github_unreadable: Fixed,
    pub github_folder_too_large: Fixed,
    pub invalid_path: Fixed,
    pub access_denied: fn(&str) -> Problem,
    pub missing: fn(&str) -> Problem,
    pub unreadable: fn(&str, &str) -> Problem,
    pub no_current_folder: Fixed,

    // List
    pub search_placeholder: fn(usize) -> String,
    pub search_count: fn(usize) -> String,
    pub scope: fn(Scope) -> &'static str,
    pub search_further: fn(&str, Scope) -> String,
    pub search_incomplete: &'static str,
    pub no_match: fn(&str, Scope) -> String,
    pub no_match_advice: &'static str,
    pub empty_folder: &'static str,
    pub nothing_compatible: &'static str,
    pub nothing_compatible_advice: &'static str,
    pub hidden: fn(usize, Option<Shell>, usize) -> String,
    pub parent_folder: &'static str,
    pub folder: &'static str,
    pub queue: fn(usize) -> String,
    pub queue_more: fn(usize) -> String,
    pub selection_cleared: fn(usize, &str) -> String,
    pub nothing_to_run: &'static str,
    pub escape_does_not_quit: fn(&str) -> String,

    // Reading a script
    pub loading_code: &'static str,
    pub read_code: fn(&str) -> String,
    pub code_summary: fn(Option<Shell>, u64, usize) -> String,
    pub code_truncated: fn(u64) -> Problem,
    pub hidden_characters: &'static str,
    pub empty_file: &'static str,
    pub run_question: &'static str,
    pub run_question_short: &'static str,
    pub sudo_button: fn(bool) -> &'static str,
    pub sudo_warning: &'static str,
    pub sudo_question: &'static str,
    pub sudo_unavailable: Fixed,
    pub sudo_environment: Fixed,
    pub sudo_verification_failed: &'static str,
    pub run_usage: Fixed,
    pub run_terminal: Fixed,
    pub run_options: &'static str,
    pub apply_options: &'static str,
    pub add_option: &'static str,
    pub add_argument: &'static str,
    pub add_variable: &'static str,
    pub remove_option: &'static str,
    pub argument_value: &'static str,
    pub argument_hint: &'static str,
    pub variable_name: &'static str,
    pub variable_value: &'static str,
    pub variable_hint: &'static str,
    pub no_options: &'static str,
    pub option_counts: fn(usize, usize) -> String,
    pub bad_environment_name: Fixed,
    pub single_line_option: Fixed,
    pub spawn_options_failed: &'static str,
    pub shell: fn(Shell) -> &'static str,
    pub shell_missing: fn(Shell) -> Problem,
    pub changed_since_read: &'static str,
    pub changed_before_series: Fixed,
    pub description_empty: &'static str,
    pub description_loading: &'static str,
    pub description_too_large: &'static str,
    pub description_unreadable: &'static str,
    pub description_unavailable: &'static str,

    // Buttons
    pub go_back: &'static str,
    pub cancel: &'static str,
    pub close: &'static str,
    pub open: &'static str,
    pub next: &'static str,
    pub sign_in: &'static str,
    pub retry: &'static str,
    pub execute: &'static str,
    pub read: &'static str,
    pub stay: &'static str,
    pub quit: &'static str,
    pub rerun: &'static str,
    pub save_output: &'static str,
    pub see_output: &'static str,
    pub interrupt: &'static str,
    pub history: &'static str,
    pub scroll: &'static str,
    pub choose: &'static str,
    pub list: &'static str,
    pub clear_search: &'static str,

    // Series
    pub series_question: fn(usize) -> String,
    pub series_start: &'static str,
    pub series_up: &'static str,
    pub series_down: &'static str,
    pub series_remove: &'static str,
    pub stop_on_error: fn(bool) -> &'static str,
    pub series_progress: fn(usize, usize) -> String,
    pub series_summary: fn(usize, usize, usize) -> String,
    pub not_run: &'static str,

    pub journal_title: &'static str,
    pub journal_empty: &'static str,
    pub journal_unavailable: &'static str,
    pub journal_not_written: &'static str,
    pub journal_no_exit_status: &'static str,

    // Execution
    pub running: &'static str,
    pub finished: &'static str,
    pub failed: fn(u32) -> String,
    pub could_not_start: fn(&str) -> String,
    pub exit_code: fn(u32) -> String,
    pub exit_hint: fn(u32) -> Option<&'static str>,
    pub run_finished: fn(&str, Duration) -> String,
    pub run_failed: fn(&str, u32, Duration) -> String,
    pub console_problem: fn(&str) -> Problem,
    pub output_saved: fn(&str) -> String,
    pub output_not_saved: fn(&str) -> String,
    pub no_output: &'static str,
    pub output_title: fn(&str) -> String,
    pub duration: fn(Duration) -> String,

    // Quitting, problems, help
    pub problem_title: &'static str,
    pub quit_title: &'static str,
    pub quit_question: fn(usize) -> String,
    pub help_title: &'static str,
    pub section: fn(Section) -> &'static str,
    pub topic: fn(Topic) -> &'static str,
    pub command: fn(Command) -> &'static str,
    pub show_all: &'static str,
    pub show_compatible: &'static str,
    pub key: fn(KeyCode) -> String,
    pub shift: &'static str,
    pub usage: &'static str,
    pub usage_notes: &'static str,
    pub sources_of_this_version: fn(&str) -> String,
    /// Answers the question on screen, as `EXECUTE` does.
    pub yes: KeyCode,

    // Updating
    pub update_usage: &'static str,
    pub update_guide: &'static str,
    pub unknown_option: fn(&str) -> String,
    pub update_config_missing: &'static str,
    pub invalid_saved_channel: fn(&str) -> String,
    pub update_channel_io: fn(&str, &str) -> String,
    pub downgrade_requires_stable: &'static str,
    pub downgrade_version_changed: fn(&Version, &Version) -> String,
    /// In the interface, where it must leave room for the hidden files.
    pub new_version: fn(&Version) -> String,
    pub update_available: fn(&Version, &Version, &str) -> String,
    pub managed_by_packages: fn(&str, &str) -> String,
    pub downloading: fn(&Version) -> String,
    pub update_installed: fn(&Version, &str, &str) -> String,
    pub published_is_older: fn(&Version, &Version) -> String,
    pub up_to_date: fn(&Version) -> String,
    pub no_release_for: fn(&str) -> String,
    pub key_unreadable: fn(&str) -> String,
    pub no_key: &'static str,
    pub bad_signature: &'static str,
    pub manifest_unreadable: &'static str,
    pub not_released_here: fn(&Version, &str) -> String,
    pub not_as_signed: fn(&str) -> String,
    pub download_failed: fn(&str, &str) -> String,
    pub not_on_server: fn(&str, u16) -> String,
    pub download_interrupted: fn(&str, &str) -> String,
    pub archive_unreadable: fn(&str, &str) -> String,
    pub archive_incomplete: fn(&str) -> String,
    pub location_unknown: fn(&str) -> String,
    pub folder_not_writable: fn(&str, &str) -> String,
    pub retry_as_administrator: &'static str,
    pub retry_with_sudo: fn(&str) -> String,
    pub new_version_not_written: fn(&str) -> String,
    pub new_version_does_not_start: fn(&Version) -> String,
    pub replacement_failed: fn(&str, &str) -> String,
    pub close_other_windows: &'static str,
    pub replacement_interrupted: fn(&str, &str, &str) -> String,
}

/// `units` are bytes, then multiples of 1024 and of 1024².
fn size(bytes: u64, units: [&str; 3], decimal_point: &str) -> String {
    let decimal = |value: f64| {
        let text = format!("{value:.1}").replace('.', decimal_point);
        let whole = text.strip_suffix(&format!("{decimal_point}0"));
        whole.map(str::to_owned).unwrap_or(text)
    };
    match bytes {
        0..1024 => format!("{bytes} {}", units[0]),
        1024..1_048_576 => format!("{} {}", decimal(bytes as f64 / 1024.0), units[1]),
        _ => format!("{} {}", decimal(bytes as f64 / 1_048_576.0), units[2]),
    }
}

fn duration(elapsed: Duration) -> String {
    let seconds = elapsed.as_secs();
    match seconds {
        0 => "< 1 s".into(),
        1..60 => format!("{seconds} s"),
        60..3600 => format!("{} min {:02} s", seconds / 60, seconds % 60),
        _ => format!("{} h {:02} min", seconds / 3600, seconds % 3600 / 60),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_terminal_then_the_system_choose_the_language() {
        let chosen = |variables: &[(&str, &str)], system: Option<&str>| {
            let variable = |name: &str| {
                let found = variables.iter().find(|(known, _)| *known == name);
                found.map(|(_, value)| value.to_string())
            };
            let locale = locale(variable, || system.map(str::to_owned));
            std::ptr::eq(choose(locale.as_deref()), &FRENCH)
        };
        for french in ["fr", "fr_FR.UTF-8", "fr-CA", "FR_be@euro"] {
            assert!(chosen(&[("LANG", french)], None), "{french}");
        }
        // `frr` is another language; `C` is the choice of a machine without one.
        for other in ["en_US.UTF-8", "de_DE", "frr_DE", "C", "C.UTF-8", "POSIX"] {
            assert!(!chosen(&[("LANG", other)], Some("fr-FR")), "{other}");
        }
        assert!(chosen(&[("LANG", "en_US"), ("LC_MESSAGES", "fr_FR")], None));
        assert!(!chosen(
            &[("LC_MESSAGES", "fr_FR"), ("LC_ALL", "en_US")],
            None
        ));
        assert!(chosen(&[("LC_ALL", ""), ("LANG", "")], Some("fr-FR")));
        assert!(!chosen(&[], None));
    }

    #[test]
    fn hidden_items_are_counted_with_their_reason() {
        let hidden = FRENCH.hidden;
        assert_eq!(
            hidden(1, Some(Shell::PowerShell), 0),
            "1 script masqué (PowerShell absent)"
        );
        assert_eq!(
            hidden(2, None, 3),
            "2 scripts masqués (interpréteurs absents), 3 autres"
        );
        assert_eq!(hidden(0, None, 2), "2 fichiers masqués");
        let hidden = ENGLISH.hidden;
        assert_eq!(
            hidden(1, Some(Shell::PowerShell), 0),
            "1 script hidden (no PowerShell)"
        );
        assert_eq!(
            hidden(2, None, 3),
            "2 scripts hidden (no interpreter), 3 others"
        );
        assert_eq!(hidden(0, None, 1), "1 file hidden");
    }

    #[test]
    fn zero_is_plural_in_english_only() {
        assert_eq!((FRENCH.search_count)(0), "aucun résultat");
        assert_eq!((ENGLISH.search_count)(0), "no results");
        assert_eq!(
            (FRENCH.series_summary)(0, 1, 0),
            "Série terminée : 0 réussi, 1 échec"
        );
        assert_eq!(
            (ENGLISH.series_summary)(0, 1, 0),
            "Batch finished: 0 succeeded, 1 failed"
        );
        assert_eq!((FRENCH.code_summary)(None, 0, 0), "0 o · 0 ligne");
        assert_eq!((ENGLISH.code_summary)(None, 0, 0), "0 B · 0 lines");
    }

    #[test]
    fn sizes_and_durations_are_readable() {
        let french = |bytes| size(bytes, ["o", "Kio", "Mio"], ",");
        assert_eq!(french(435), "435 o");
        assert_eq!(french(1229), "1,2 Kio");
        assert_eq!(french(4 * 1024 * 1024), "4 Mio");
        assert_eq!(size(1229, ["B", "KiB", "MiB"], "."), "1.2 KiB");
        assert_eq!(duration(Duration::from_millis(200)), "< 1 s");
        assert_eq!(duration(Duration::from_secs(75)), "1 min 15 s");
        assert_eq!(duration(Duration::from_secs(3720)), "1 h 02 min");
    }
}
