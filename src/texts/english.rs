use super::{duration, problem, Fixed, Texts, INTERRUPTED};
use crate::{
    app::Scope,
    keys::{Command, Section, Topic},
    location::Source,
    script::Shell,
};
use crossterm::event::KeyCode;

fn plural(count: usize) -> &'static str {
    if count == 1 {
        ""
    } else {
        "s"
    }
}

fn size(bytes: u64) -> String {
    super::size(bytes, ["B", "KiB", "MiB"], ".")
}

fn scope(scope: Scope) -> &'static str {
    match scope {
        Scope::Folder => "in this folder",
        Scope::Subfolders => "in the subfolders",
        Scope::Repository => "in the whole repository",
    }
}

pub static ENGLISH: Texts = Texts {
    source: |source| match source {
        Source::Local => "Local",
        Source::Http => "HTTP",
        Source::Github => "GitHub",
    },
    saved_sources_title: "Favorites and recent sources",
    saved_sources_empty: "No saved sources.",
    saved_sources_in_memory: "Sources are saved for this session only.",
    saved_sources_read_failed: "Could not read the saved sources.",
    saved_sources_write_failed: "Could not save the sources.",
    favorite_current: "Add this folder",
    remove_favorite: "Remove favorite",
    address_title: |source| match source {
        Source::Github => "Open a GitHub repository",
        _ => "Open an HTTP repository",
    },
    address_label: |source| match source {
        Source::Github => "GitHub repository or folder address",
        _ => "Address of the file index",
    },
    address_example: |source| match source {
        Source::Github => "Example: https://github.com/community-scripts/ProxmoxVE",
        _ => "Example: https://scripts.example.com/tools/",
    },
    invalid_address: Fixed(
        "This address is not valid.",
        "Check how it is written, for example https://example.com/scripts/.",
    ),
    unsupported_address: Fixed(
        "This address is not supported.",
        "Use http:// or https://, without credentials: they are asked for if the server needs them.",
    ),
    address_with_parameters: Fixed(
        "The address contains parameters.",
        "Remove everything from “?” or “#” onwards.",
    ),
    not_a_github_address: Fixed(
        "This is not a GitHub address.",
        "It must start with https://github.com/. For another site, choose HTTP.",
    ),
    not_a_github_repository: Fixed(
        "This address is not a repository.",
        "Use https://github.com/owner/repository or add /tree/branch/folder for a specific folder.",
    ),

    login_title: |host| format!("Sign in to {host}"),
    username: "Username",
    password: "Password",
    credentials_note: "Kept in memory until you quit, sent over HTTPS only.",
    credentials_refused: Fixed(
        "Wrong username or password.",
        "Type them again, or cancel.",
    ),
    credentials_need_https: Fixed(
        "This server asks for a password without an encrypted connection.",
        "Use its https:// address: your credentials are never sent in clear text.",
    ),
    login_canceled: "Sign-in canceled",

    loading: |name| format!("Loading {name}"),
    canceled: "Loading canceled",
    unknown_host: |host| {
        problem(
            format!("The server “{host}” cannot be found."),
            "Check the spelling of the address and your Internet connection.",
        )
    },
    connection_refused: |host| {
        problem(
            format!("“{host}” refuses the connection."),
            "Check that the server is running and that the port is right.",
        )
    },
    untrusted_certificate: |host| {
        problem(
            format!("The certificate of “{host}” is not trusted."),
            "It may be expired or self-signed: check it before using this server.",
        )
    },
    unreachable: |host| {
        problem(
            format!("The connection to “{host}” failed."),
            "Check the address and your network (VPN, proxy, firewall), then try again.",
        )
    },
    no_answer: |host, seconds| {
        problem(
            format!("“{host}” did not answer within {seconds} seconds."),
            "Try again, or check your network (VPN, proxy, firewall).",
        )
    },
    interrupted: |host, detail| {
        problem(
            format!("“{host}” interrupted the download."),
            format!("Try again. Detail: {detail}"),
        )
    },
    redirected: |host, target| {
        problem(
            format!("“{host}” redirects to another address."),
            format!("If you trust it, type {target} yourself"),
        )
    },
    http_status: |status, host| match status {
        403 => problem(
            format!("“{host}” denies access to this address (403)."),
            "Check that this folder is public or that your account has access to it.",
        ),
        404 => problem(
            format!("This address does not exist on “{host}” (404)."),
            "Check the path. If it used to work, the contents may have moved.",
        ),
        429 => problem(
            format!("“{host}” is receiving too many requests (429)."),
            "Wait a few minutes before trying again.",
        ),
        500.. => problem(
            format!("“{host}” reported an error ({status})."),
            "The problem is on the server: try again later.",
        ),
        _ => problem(
            format!("“{host}” answered with an error ({status})."),
            "Check the address, then try again.",
        ),
    },
    too_large: |limit| {
        problem(
            format!("This file is over the limit of {}.", size(limit)),
            "Download it with another tool to read or run it.",
        )
    },
    github_not_found: Fixed(
        "GitHub could not find this repository, branch or path.",
        "Check the address and the access granted to MET_GITHUB_TOKEN for a private repository.",
    ),
    github_token_invalid: Fixed(
        "MET_GITHUB_TOKEN contains an invalid value.",
        "Set the variable to a GitHub access token or leave it empty for public access.",
    ),
    github_token_refused: Fixed(
        "GitHub refused access.",
        "Check MET_GITHUB_TOKEN and its repository permissions.",
    ),
    github_moved: Fixed(
        "This repository was renamed or moved.",
        "Open it on github.com to find its new address.",
    ),
    github_rate_limit: |minutes| {
        problem(
            "The GitHub API rate limit has been reached.",
            match minutes {
                Some(minutes) => format!(
                    "Try again in {minutes} minute{}. Folders already opened stay available.",
                    plural(minutes as usize)
                ),
                None => "Try again later. Folders already opened stay available.".into(),
            },
        )
    },
    github_unreadable: Fixed(
        "The answer from GitHub could not be read.",
        "Try again. If it keeps failing, see www.githubstatus.com.",
    ),
    github_folder_too_large: Fixed(
        "This folder contains more than 1,000 items.",
        "GitHub does not list them all: clone the repository, then open it locally.",
    ),
    invalid_path: Fixed(
        "This path cannot be opened.",
        "Only folders and regular files are supported.",
    ),
    access_denied: |name| {
        problem(
            format!("Access denied: {name}"),
            "Check your permissions on this item.",
        )
    },
    missing: |name| {
        problem(
            format!("Not found: {name}"),
            "It was moved or deleted. Refresh the list with r.",
        )
    },
    unreadable: |name, detail| problem(format!("Cannot read {name}"), detail),
    no_current_folder: Fixed(
        "The starting folder cannot be found.",
        "Run myeasytoolkit again from an existing folder.",
    ),

    search_placeholder: |count| match count {
        0 => "Search".into(),
        1 => "Search this folder (1 item)".into(),
        _ => format!("Search {count} items"),
    },
    search_count: |count| match count {
        0 => "no results".into(),
        _ => format!("{count} result{}", plural(count)),
    },
    scope,
    search_further: |query, place| format!("Search for “{query}” {}", scope(place)),
    search_incomplete: "incomplete search",
    no_match: |query, place| format!("No name contains “{query}” {}.", scope(place)),
    no_match_advice: "Esc clears the search.",
    empty_folder: "This folder is empty.",
    nothing_compatible: "No folder and no script to run here.",
    nothing_compatible_advice: "Press t to show every file.",
    hidden: |scripts, shell, others| {
        let mut parts = Vec::new();
        if scripts > 0 {
            let reason = match shell {
                Some(Shell::Bash) => "no Bash",
                Some(Shell::PowerShell) => "no PowerShell",
                None => "no interpreter",
            };
            parts.push(format!(
                "{scripts} script{} hidden ({reason})",
                plural(scripts)
            ));
        }
        if others > 0 {
            parts.push(if scripts > 0 {
                format!("{others} other{}", plural(others))
            } else {
                format!("{others} file{} hidden", plural(others))
            });
        }
        parts.join(", ")
    },
    parent_folder: "Parent folder",
    folder: "Folder",
    queue: |count| format!("{count} selected"),
    queue_more: |count| format!("and {count} more"),
    selection_cleared: |count, key| {
        format!("{count} script{} deselected · {key} to undo", plural(count))
    },
    nothing_to_run: "Move to a script, or select several with Space.",
    escape_does_not_quit: |key| format!("Esc does not quit: press {key} to quit."),

    loading_code: "Loading the code",
    read_code: |key| format!("{key} to read the code"),
    code_summary: |shell, bytes, lines| {
        let kind = match shell {
            Some(Shell::Bash) => "Bash · ",
            Some(Shell::PowerShell) => "PowerShell · ",
            None => "",
        };
        format!("{kind}{} · {lines} line{}", size(bytes), plural(lines))
    },
    code_truncated: |shown| {
        problem(
            format!("File too large: only its first {} can be read here.", size(shown)),
            "Check it in an editor, then run it from your terminal.",
        )
    },
    hidden_characters: "This file contains invisible characters, replaced here with \u{fffd}.",
    empty_file: "This file is empty.",
    run_question: "Run this script with your permissions?",
    run_question_short: "Run it?",
    sudo_button: |enabled| if enabled { "sudo on" } else { "sudo off" },
    sudo_warning: "Runs as administrator (root) through sudo.",
    sudo_question: "Run with sudo?",
    sudo_unavailable: Fixed(
        "A trusted sudo or interpreter is unavailable.",
        "Return to the confirmation and choose regular permissions.",
    ),
    sudo_environment: Fixed(
        "Remove environment options or turn off sudo.",
        "You can keep the script arguments.",
    ),
    sudo_verification_failed: "The confirmed script could not be verified for execution with sudo.",
    run_usage: Fixed(
        "Usage: myeasytoolkit run <url>",
        "Use the URL of a Bash or PowerShell script without credentials or URL parameters.",
    ),
    run_terminal: Fixed(
        "myeasytoolkit run requires an interactive terminal.",
        "Open a terminal to read and confirm the script.",
    ),
    run_options: "Options",
    apply_options: "Apply",
    add_option: "Add",
    add_argument: "Argument",
    add_variable: "Variable",
    remove_option: "Remove",
    argument_value: "One argument",
    argument_hint: "Spaces and quotes are passed as typed. The argument can be empty.",
    variable_name: "Variable name",
    variable_value: "Variable value",
    variable_hint: "The value is hidden. Enter an empty value to set an empty variable.",
    no_options: "No arguments or environment variables set for this script.",
    option_counts: |args, env| format!("{args} arg. · {env} env."),
    bad_environment_name: Fixed(
        "Invalid or reserved variable name.",
        "Start with a letter or _. Use only ASCII letters, digits and _.",
    ),
    single_line_option: Fixed("The text contains control characters.", "Enter a single line."),
    spawn_options_failed: "The interpreter could not start with the supplied options.",
    shell: |shell| match shell {
        Shell::Bash => "Bash",
        Shell::PowerShell => "PowerShell",
    },
    shell_missing: |shell| match shell {
        Shell::Bash => problem(
            "Bash cannot be found on this machine.",
            "Install it, then start myeasytoolkit again.",
        ),
        Shell::PowerShell => problem(
            "PowerShell cannot be found on this machine.",
            "Install it (pwsh command), then start myeasytoolkit again.",
        ),
    },
    changed_since_read: "The script has just changed: read it again before running it.",
    changed_before_series: Fixed(
        "The script has changed since you read it.",
        "Read it again from the batch list, then run the batch again.",
    ),
    description_empty: "The description is empty.",
    description_loading: "Loading the description…",
    description_too_large: "Description too large (32 KiB at most).",
    description_unreadable: "Unreadable description: UTF-8 text expected.",
    description_unavailable: "Description unavailable or too large.",

    go_back: "Back",
    cancel: "Cancel",
    close: "Close",
    open: "Open",
    next: "Continue",
    sign_in: "Sign in",
    retry: "Try again",
    execute: "Run",
    read: "Read the code",
    stay: "Stay",
    quit: "Quit",
    rerun: "Run again",
    save_output: "Save",
    see_output: "See the output",
    interrupt: "Interrupt",
    history: "Scroll back",
    scroll: "Scroll",
    choose: "Choose",
    list: "List",
    clear_search: "Clear",

    series_question: |count| match count {
        1 => "Run this script?".into(),
        _ => format!("Run these {count} scripts, in this order?"),
    },
    series_start: "Run",
    series_up: "Move up",
    series_down: "Move down",
    series_remove: "Remove",
    stop_on_error: |stop| {
        if stop {
            "Stop on error: yes"
        } else {
            "Stop on error: no"
        }
    },
    series_progress: |position, total| format!("{position}/{total}"),
    series_summary: |succeeded, failed, skipped| {
        let mut parts = vec![format!("{succeeded} succeeded")];
        if failed > 0 {
            parts.push(format!("{failed} failed"));
        }
        if skipped > 0 {
            parts.push(format!("{skipped} not run"));
        }
        format!("Batch finished: {}", parts.join(", "))
    },
    not_run: "not run",

    journal_title: "Execution history",
    journal_empty: "No execution attempts have been recorded.",
    journal_unavailable: "The execution history cannot be opened.",
    journal_not_written: "An execution attempt could not be recorded.",
    journal_no_exit_status: "Launch or console failed before reporting an exit code",

    running: "Running",
    finished: "Finished",
    failed: |code| format!("Failed (code {code})"),
    could_not_start: |cause| format!("did not start: {cause}"),
    exit_code: |code| format!("code {code}"),
    exit_hint: |code| match code {
        126 => Some("A command in the script is not executable."),
        127 => Some("A command used by the script is not installed."),
        INTERRUPTED => Some("The script was interrupted."),
        137 | 143 => Some("The script was stopped by the system."),
        _ => None,
    },
    run_finished: |name, elapsed| format!("{name}: finished · {}", duration(elapsed)),
    run_failed: |name, code, elapsed| {
        format!("{name}: failed (code {code}) · {}", duration(elapsed))
    },
    console_problem: |detail| {
        problem(
            "The script could not be started.",
            format!("Detail: {detail}"),
        )
    },
    output_saved: |file| format!("Output saved to {file}, in the folder you started from."),
    output_not_saved: |detail| format!("Cannot write to the folder you started from: {detail}"),
    no_output: "This script printed nothing.",
    output_title: |name| format!("Output of {name}"),
    duration,

    problem_title: "This did not work",
    quit_title: "Quit MyEasyToolkit?",
    quit_question: |count| match count {
        1 => "1 script is selected: it will not be remembered.".into(),
        _ => format!("{count} scripts are selected: they will not be remembered."),
    },
    help_title: "Help",
    section: |section| match section {
        Section::Browse => "Browse",
        Section::Run => "Run",
        Section::Reading => "While reading a script",
        Section::Console => "While a script runs",
        Section::General => "General",
    },
    topic: |topic| match topic {
        Topic::Move => "Move through the list",
        Topic::Pages => "Move by one page",
        Topic::Ends => "Go to the start or the end",
        Topic::Open => "Open the folder, or read the script",
        Topic::Parent => "Go up to the parent folder",
        Topic::Search => "Search the folder, then further",
        Topic::Filter => "Show everything, or only compatible scripts",
        Topic::Refresh => "Refresh the folder",
        Topic::Sources => "Open a source: local, HTTP or GitHub",
        Topic::SavedSources => "Open favorites and recent sources",
        Topic::Address => "Change the address of the repository",
        Topic::Toggle => "Select the script: the number gives the running order",
        Topic::Run => "Run the selected scripts, or else the highlighted one",
        Topic::Clear => "Deselect everything, then undo",
        Topic::ReorderSeries => "In the batch review, move the highlighted script up or down",
        Topic::RemoveFromSeries => "In the batch review, remove the highlighted script",
        Topic::Journal => "Open the saved execution history",
        Topic::Scroll => "Scroll the code",
        Topic::Execute => "Run, after reading",
        Topic::RunOptions => "Set arguments and environment for this script",
        #[cfg(unix)]
        Topic::Elevate => "On a single script: choose sudo and confirm separately",
        Topic::StopOnError => "In a batch: whether to stop at the first error",
        Topic::Interrupt => "Interrupt the script",
        Topic::History => "Scroll back through the output, or use the wheel",
        Topic::Save => "Script finished: save the output to a file",
        Topic::Rerun => "Script finished: read it again, then run it again",
        Topic::Back => "Cancel or go back",
        Topic::Zones => "Move from one area to the next",
        Topic::Glyphs => "Cycle through symbols, including Nerd Font when enabled",
        Topic::Compact => "Toggle compact list view",
        Topic::Help => "Show this help",
        Topic::Quit => "Quit",
        Topic::QuitNow => "Quit without confirmation",
    },
    command: |command| match command {
        Command::Open => "Open",
        Command::Parent => "Up",
        Command::Toggle => "Select",
        Command::Search => "Search",
        Command::Run => "Run",
        Command::Clear => "Deselect",
        Command::Refresh => "Refresh",
        Command::Help => "Help",
        Command::Quit => "Quit",
        Command::Back => "Cancel",
        Command::Address => "Address",
        Command::SavedSources => "Saved",
        Command::Filter => "Filter",
        Command::Glyphs => "Symbols",
        Command::Journal => "History",
        Command::Compact => "Compact",
        _ => "",
    },
    show_all: "Show all",
    show_compatible: "Compatible",
    key: |key| match key {
        KeyCode::Enter => "Enter".into(),
        KeyCode::Esc => "Esc".into(),
        KeyCode::Char(' ') => "Space".into(),
        KeyCode::Tab => "Tab".into(),
        KeyCode::BackTab => "Shift+Tab".into(),
        KeyCode::Backspace => "Backspace".into(),
        KeyCode::Delete => "Delete".into(),
        KeyCode::Up => "↑".into(),
        KeyCode::Down => "↓".into(),
        KeyCode::Left => "←".into(),
        KeyCode::Right => "→".into(),
        KeyCode::PageUp => "PgUp".into(),
        KeyCode::PageDown => "PgDn".into(),
        KeyCode::Home => "Home".into(),
        KeyCode::End => "End".into(),
        KeyCode::F(number) => format!("F{number}"),
        KeyCode::Char(c) => c.to_string(),
        _ => String::new(),
    },
    shift: "Shift",
    usage: "\
Usage: myeasytoolkit [ADDRESS]
       myeasytoolkit update [--check | --channel stable|test | --allow-downgrade X.Y.Z]
       myeasytoolkit run <url>

Find a Bash or PowerShell script, read its code, then run it.

Examples
  myeasytoolkit                                   the last source or the current folder
  myeasytoolkit https://github.com/community-scripts/ProxmoxVE
  myeasytoolkit https://scripts.example.com/tools/

Options
  -h, --help         show this help
  -V, --version      show the version
  update [--check]   update the tool (installed without APT), or only check
  run <url>          open a script for review and confirmation in the terminal
",
    usage_notes: "\
Environment variables
  NO_COLOR=1                       interface without color
  MYEASYTOOLKIT_ASCII=1            ASCII symbols, without color
  MYEASYTOOLKIT_THEME              ANSI palette: default, blue or amber
  MYEASYTOOLKIT_GLYPHS=nerd        use Nerd Font Mono symbols
  MYEASYTOOLKIT_COMPACT=1          start with the compact list view
  MYEASYTOOLKIT_NO_UPDATE_CHECK=1  do not look for a new version
  LC_ALL, LANG                     language: French (fr_FR), otherwise English

Read scripts before confirming execution. They use your account's permissions by default.
Guide: https://github.com/TWTCloud/MyEasyToolkit/blob/main/docs/usage.en.md",
    sources_of_this_version: |url| format!("Source code of this version: {url}"),
    yes: KeyCode::Char('y'),

    update_usage: "\
Usage: myeasytoolkit update [--check | --channel stable|test | --allow-downgrade X.Y.Z]

  (no option)             install a newer signed release from the selected channel
  --check                 report a newer release without installing it
  --channel stable|test   save the channel without installing a release (default: stable)
  --allow-downgrade X.Y.Z allow installing this exact release from the stable channel

Exit codes:
  0    success, including when no newer release is available
  1    failure; the installed version is kept
  2    unknown option
  3    installation managed by APT: nothing was changed
  100  --check: a newer version is available",
    update_guide: "See https://github.com/TWTCloud/MyEasyToolkit/blob/main/docs/mise-a-jour.en.md",
    unknown_option: |option| format!("Unknown option: {option}"),
    update_config_missing: "The user configuration directory could not be found.",
    invalid_saved_channel: |file| {
        format!("Invalid update channel in {file}. Choose stable or test with myeasytoolkit update --channel.")
    },
    update_channel_io: |file, error| format!("Cannot access the update channel in {file} ({error})."),
    downgrade_requires_stable: "Choose the stable channel before allowing a downgrade.",
    downgrade_version_changed: |expected, published| {
        format!("You authorized {expected}. The stable channel offers {published}.")
    },
    new_version: |version| format!("Version {version} available: myeasytoolkit update"),
    update_available: |published, installed, command| {
        format!("MyEasyToolkit {published} is available (installed version: {installed}).\nTo install it: {command}")
    },
    managed_by_packages: |program, command| {
        format!("{program} is managed by the system package manager: nothing was changed.\nTo update it: {command}")
    },
    downloading: |version| format!("Downloading MyEasyToolkit {version}…"),
    update_installed: |version, program, previous| {
        format!("Signature verified. MyEasyToolkit {version} is installed: {program}\nPrevious version kept: {previous}")
    },
    published_is_older: |published, installed| {
        format!("The published version ({published}) is older than the installed one ({installed}): nothing to install.")
    },
    up_to_date: |installed| format!("MyEasyToolkit {installed} is up to date."),
    no_release_for: |system| format!("There is no release for {system}."),
    key_unreadable: |detail| format!("Unreadable built-in verification key: {detail}"),
    no_key: "This version has no verification key and cannot update itself.",
    bad_signature: "The signature of the release is invalid or unknown to this version: nothing was changed.",
    manifest_unreadable: "This version cannot read the release manifest.",
    not_released_here: |version, file| {
        format!("Version {version} is not released for this platform ({file}).")
    },
    not_as_signed: |file| {
        format!("{file} does not match the signed release: nothing was changed.")
    },
    download_failed: |server, detail| {
        format!("Cannot download from {server} ({detail}).\nCheck the network connection, then run the command again.")
    },
    not_on_server: |file, status| {
        format!("The download server does not provide {file} (HTTP {status}). Try again later.")
    },
    download_interrupted: |file, detail| format!("Download of {file} interrupted: {detail}"),
    archive_unreadable: |file, detail| format!("Unreadable archive {file}: {detail}"),
    archive_incomplete: |file| format!("{file} does not contain myeasytoolkit."),
    location_unknown: |detail| format!("Cannot find where myeasytoolkit is installed: {detail}"),
    folder_not_writable: |folder, detail| {
        format!("The folder {folder} is not writable ({detail}).")
    },
    retry_as_administrator: "Run the command again from an administrator terminal.",
    retry_with_sudo: |program| format!("Run again with: sudo {program} update"),
    new_version_not_written: |detail| format!("Cannot write the new version: {detail}"),
    new_version_does_not_start: |version| {
        format!("MyEasyToolkit {version} does not start on this machine: the installed version is kept.")
    },
    replacement_failed: |program, detail| {
        format!("Cannot replace {program}: {detail}. The installed version is kept.")
    },
    close_other_windows: "Close the other MyEasyToolkit windows, then run the command again.",
    replacement_interrupted: |detail, previous, program| {
        format!("Replacement interrupted: {detail}. Rename {previous} to {program} to get your version back.")
    },
};
