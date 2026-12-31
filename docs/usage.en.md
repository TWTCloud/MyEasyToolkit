# Using MyEasyToolkit

[Version française](usage.fr.md)

MyEasyToolkit browses folders of scripts in the terminal, shows their code, and runs them after confirmation. Everything works from the keyboard, and with the mouse when the terminal supports it.

```bash
myeasytoolkit
myeasytoolkit https://github.com/community-scripts/ProxmoxVE
```

`myeasytoolkit update` updates the tool outside APT; see the [update guide](mise-a-jour.en.md). To open an HTTP host named `update`, give its full address: `https://update/`.

Without an address, the tool reopens the most recently opened source. It opens the current folder when the history is empty. `myeasytoolkit --help` sums up the options and shortcuts. Press `?` for the same help inside the tool.

## Choose a source

The three sources are at the top of the screen. Click one, or use `1`, `2` and `3`:

- **Local**: the folder you started the tool from. You can go up to the root of the disk.
- **HTTP**: an Apache-style HTTP(S) file index. The prefilled address can be edited to use `http://` if needed.
- **GitHub** opens a repository on its default branch, or a specific branch and folder with a link ending in `/tree/branch/folder`. For example, `https://github.com/community-scripts/ProxmoxVE/tree/main/ct` opens `ct` on `main`. Paste links with branch names containing slashes as copied from GitHub. GitHub limits unauthenticated requests to 60 per hour. When the listing reaches 1,000 items, the tool uses the Git Trees API to fetch the full folder.

For a private repository, set the optional `MET_GITHUB_TOKEN` environment variable before launching the tool. A fine-grained GitHub token needs read access to **Contents** for that repository. The tool uses it only for HTTPS requests to the GitHub API. It keeps the token in memory and excludes it from script environments.

`o` changes the address of a remote repository. After an error, the address stays editable and the cause is shown.

An animation and the elapsed time show when a remote source is loading. Press `Esc` to return immediately. A request already sent finishes in the background and the tool discards its response. A remote folder you already opened comes back without a new request. Press `r` to refresh it.

### Saved sources

Press `f` or click **Saved** (shown as `*` in narrow terminals) to see favorites and the 12 most recent sources. Select a row with the arrows and press `Enter`, or click the selected row to open it. Press `a` or click **Add this folder** to save the folder behind the dialog as a favorite. Select a favorite marked with `*` and press `d` or click **Remove favorite** to remove it from favorites.

The history is updated when a source opens successfully. The **Local** button or `1` opens the working directory. To override the history from the command line, specify an address when starting the tool.

| System | Configuration file |
| --- | --- |
| Linux | `$XDG_CONFIG_HOME/myeasytoolkit/sources.json`, with `~/.config/myeasytoolkit/sources.json` as the default |
| macOS | `~/Library/Application Support/myeasytoolkit/sources.json` |
| Windows | `%APPDATA%\MyEasyToolkit\sources.json` |

The file contains folder addresses. Sign in again when a protected source requests credentials.

## Find a script

| Key | Action |
| --- | --- |
| `↑` `↓` | Move through the list; it stops at both ends |
| `PgUp` `PgDn` | Move by one page |
| `Home` `End` | Go to the start or the end |
| `Enter` or `→` | Open the folder, or read the script |
| `←` or `Backspace` | Go up to the parent folder |
| `/` | Search the folder, then further |
| `t` | Show everything, or only compatible scripts |
| `r` | Refresh |
| `Tab` and `Shift+Tab` | Move from one area to the next; the arrows then choose an item in it |
| `Esc` | Cancel, clear the search, or go back |
| `q` | Quit; a confirmation is asked for if scripts are selected |
| `Ctrl+C` | Quit without confirmation; while a script runs, interrupt it |

The search filters the list as you type, on the names of the items in the open folder. Several words narrow the result, in any order. `Enter` opens the highlighted item, `Tab` moves to the list and keeps the filter, `Esc` clears the search without losing the item you found.

The last line of the list offers to search further; when the folder gives no result, `Enter` is enough:

- **Local**: the open folder and its subfolders. Hidden folders (such as `.git`) and links are not followed.
- **GitHub**: the whole selected branch, in a single request, whichever folder is open.
- **HTTP**: not offered, because every folder would have to be requested from the server.

Each result then shows its path, which counts in the search: `vpn wire` or `vpn/wire` finds `network/vpn/wireguard.sh`. “Incomplete search”, at the bottom right, means that a folder could not be read or that a limit was reached: 50,000 items locally, GitHub's own limit for a very large repository.

With the mouse, one click highlights a line and a second click opens it. The check box, the “..” line, each part of the path, the scroll bar and every command on screen can be clicked.

By default, only folders and scripts whose interpreter is present are listed: Bash for `.sh`, PowerShell for `.ps1`. Hidden items are counted at the bottom right, with the reason. This filter checks that the interpreter is present, not that the commands of the script suit your system. `.htaccess` and `.htpasswd` always stay hidden.

## Read, then run

`Enter` opens a script on its code, with line numbers, size, interpreter and original address. Long lines continue on the next line so that nothing leaves the screen, and invisible characters that could mislead you are pointed out. From 100 columns, a preview also appears beside the list; the code of a remote script is only downloaded when you open it.

`x` runs the script on screen. `Enter` goes back: pressing it several times never runs anything. The script runs with the permissions of your account, so read it and check where it comes from. If a local script changes after you read it, the tool makes you read it again.

Local scripts run from their original location. Remote scripts are downloaded one by one into a private temporary folder: a script that needs other files of the repository must fetch them itself. Other file types can be read, not run.

### Set arguments and environment variables

On the script confirmation screen, press `a` or click **Options**. Add one argument at a time with `a` and a variable with `v`. Arguments keep spaces and quotes exactly as entered. Enter a variable name, then its masked value. A value may be empty. Select a row and press Delete to remove it. Select **Apply** (`s`) to return to the code, then confirm with `x` when ready.

For a batch, open a script from the review with Enter, configure it, and return to the list. Each script receives only its own options for that confirmation. Options are kept in memory for the current confirmation.

### Request administrator permissions on Unix

When a trusted system `sudo` and interpreter are available, press `u` or click the **sudo** button in the single-script confirmation. The screen identifies the requested root permissions. Review the code and confirm with `x`. `sudo` prompts in the console when required. After authentication, the privileged process verifies the confirmed bytes in a private copy, including for local scripts. Arguments work with `sudo`. The environment variables set in **Options** are available for runs with your account's permissions. Each new confirmation starts with your account's permissions.

### Open a script directly from the command line

```sh
myeasytoolkit run https://scripts.example.com/tools/backup.sh
```

Use a `.sh` or `.ps1` file URL over HTTP(S), an absolute `file://` URL, or a GitHub `blob/<branch>/<file>` link. The GitHub API uses `MET_GITHUB_TOKEN` if supplied. `run` requires an interactive terminal and opens the same code and confirmation screen as the explorer. Canceling with `Enter` or `Esc` returns status 130. Closing a read error returns 1. After execution, close the console to return the script's exit status.

### Describe a script

Put a UTF-8 text file `backup.txt` beside `backup.sh` or `backup.ps1`. Its first non-empty line is the summary shown in the list; the full text appears above the code. It is limited to 32 KiB. It is displayed, never run, and can be misleading: only the code counts.

## Run several scripts

| Key | Action |
| --- | --- |
| `Space` | Select or deselect; the number gives the running order |
| `x` | Review the batch, then run it |
| `c` | Deselect everything; the same key restores the selection |
| `u` / `d` | In the review, move the highlighted script up or down |
| `Delete` | In the review, remove the highlighted script |
| `e` | In the review: whether to stop at the first error |

The selection is kept from one folder and one source to the next. In the review, use the arrows or click a row to highlight a script. Press `Enter` to read it. Use the Move up, Move down and Remove buttons with the mouse. Changes apply immediately and the review closes when you remove its last script. Confirm with `x` once the new order is shown.

By default, a batch stops at the first error: a non-zero exit code, a failed start or a failed download. Canceling a sign-in always stops it. The report gives the result and the duration of each script; `Enter` shows the output, `s` saves it.

## While a script runs

The built-in console shows the output, accepts input and passes keys to the script, including `Ctrl+C`. It shows the script, its position in the batch and the elapsed time. The mouse wheel or `Shift` + `PgUp` / `PgDn` scrolls back through the history without sending anything to the script.

A script run on its own leaves its output on screen:

- `Enter` returns to the list;
- `r` reads the script again, to run it again;
- `s` saves the output to a new `.log` file in the folder you started from. On Unix, the file is created with mode `0600`. On Windows, it inherits the folder’s permissions. If the output contains sensitive data, start the tool from a private folder.
- `↑` `↓` `PgUp` `PgDn` `Home` `End` scroll through the history.

The history is limited to 10,000 lines and stays in memory unless you save it.

On Windows, confirmed `.ps1` scripts run with a `Bypass` execution policy limited to the PowerShell process of the script. The tool does not change the policy saved for the user or the machine; a group policy may still take precedence.

## Execution history

Press `J` in the browser to open the history. Use the arrows, page keys or mouse wheel to browse your most recent attempts first.

Each confirmed launch attempt records the script, its source and the time when the record was written in UTC. The history shows the duration and exit code when available. It also shows failed launches. For an HTTP source, it keeps the scheme, host, port and path. To save the output separately, press `s` while the output is on screen after the run or after opening it from the batch report.

Each entry is stored as a separate JSON file under your profile.

| Platform | History directory |
| --- | --- |
| Linux | `$XDG_STATE_HOME/myeasytoolkit/journal`, or `~/.local/state/myeasytoolkit/journal` by default |
| macOS | `~/Library/Application Support/myeasytoolkit/journal` |
| Windows | `%LOCALAPPDATA%\MyEasyToolkit\journal` |

## Protected HTTP repositories

Basic credentials are asked for after a 401 response. They stay in memory during the session and are only sent over HTTPS, except to localhost for tests. A server that asks for them without HTTPS is refused before you type anything.

## Display

The interface uses the terminal's 16 ANSI colors on its existing background. The default palette uses cyan accents, magenta selections, and yellow search highlights. The `blue` palette uses bright blue accents and bright cyan selections. The `amber` palette uses yellow accents, bright magenta selections, and bright cyan search highlights.

Press `m` or click **Compact** when it fits in the action bar. The compact view gives the list the entire width and reclaims the horizontal divider's row. Essential actions fit in smaller terminals, including at 80 × 24. Press `Enter` on a script to read its code in the full-screen confirmation.

For Nerd Font glyphs, select a Nerd Font Mono in your terminal, then set `MYEASYTOOLKIT_GLYPHS=nerd`. The app uses single-cell icons for folders, files and shells. Press `i` to cycle through the glyph sets. [Nerd Font downloads](https://www.nerdfonts.com/font-downloads)

The tool speaks French or English. It follows the language of the terminal, or else that of the system; any other language gives English. To change it once: `LC_ALL=fr_FR.UTF-8 myeasytoolkit`.

| Setting | Effect |
| --- | --- |
| `LC_ALL`, `LC_MESSAGES` or `LANG` | Language, in this order of priority: `fr_FR.UTF-8` gives French |
| `NO_COLOR=1` | No color; bold, underline and reverse video are enough to find your way |
| `MYEASYTOOLKIT_ASCII=1` or `TERM=dumb` | Force ASCII symbols and frames without color |
| `MYEASYTOOLKIT_THEME` | ANSI palette. Choose `default`, `blue` or `amber` |
| `MYEASYTOOLKIT_GLYPHS=nerd` | Include Nerd Font glyphs and select them at launch. Forced ASCII takes priority |
| `MYEASYTOOLKIT_COMPACT=1` | Start in compact view |
| `MYEASYTOOLKIT_NO_UPDATE_CHECK=1` | Do not look for a [new version](mise-a-jour.en.md#be-told-about-a-new-version) |
| `i` | Cycle through simple, emoji and ASCII symbols, plus Nerd Font when enabled |
