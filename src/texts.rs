//! Every text shown to the user. A second language is a second `Texts` value: the compiler
//! then requires each of its entries, and `t()` is the only place that chooses.
use crate::{
    app::Scope,
    keys::{Command, Section, Topic},
    location::Source,
    script::Shell,
};
use crossterm::event::KeyCode;
use std::time::Duration;

pub fn t() -> &'static Texts {
    &FRENCH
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
    pub stop_on_error: fn(bool) -> &'static str,
    pub series_progress: fn(usize, usize) -> String,
    pub series_summary: fn(usize, usize, usize) -> String,
    pub not_run: &'static str,

    // Execution
    pub running: &'static str,
    pub finished: &'static str,
    pub failed: fn(u32) -> String,
    pub could_not_start: &'static str,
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
}

fn plural(count: usize) -> &'static str {
    if count > 1 {
        "s"
    } else {
        ""
    }
}

fn decimal(value: f64) -> String {
    let text = format!("{value:.1}").replace('.', ",");
    text.strip_suffix(",0").map(str::to_owned).unwrap_or(text)
}

fn size(bytes: u64) -> String {
    match bytes {
        0..1024 => format!("{bytes} o"),
        1024..1_048_576 => format!("{} Kio", decimal(bytes as f64 / 1024.0)),
        _ => format!("{} Mio", decimal(bytes as f64 / 1_048_576.0)),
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

static FRENCH: Texts = Texts {
    source: |source| match source {
        Source::Local => "Local",
        Source::Http => "HTTP",
        Source::Github => "GitHub",
    },
    address_title: |source| match source {
        Source::Github => "Ouvrir un dépôt GitHub",
        _ => "Ouvrir un dépôt HTTP",
    },
    address_label: |source| match source {
        Source::Github => "Adresse du dépôt public",
        _ => "Adresse de l’index de fichiers",
    },
    address_example: |source| match source {
        Source::Github => "Exemple : https://github.com/community-scripts/ProxmoxVE",
        _ => "Exemple : https://scripts.exemple.fr/outils/",
    },
    invalid_address: Fixed(
        "Cette adresse n’est pas valide.",
        "Vérifiez sa forme, par exemple https://exemple.fr/scripts/.",
    ),
    unsupported_address: Fixed(
        "Cette adresse n’est pas prise en charge.",
        "Utilisez http:// ou https://, sans identifiants : ils sont demandés si le serveur les exige.",
    ),
    address_with_parameters: Fixed(
        "L’adresse contient des paramètres.",
        "Retirez tout ce qui suit « ? » ou « # ».",
    ),
    not_a_github_address: Fixed(
        "Ce n’est pas une adresse GitHub.",
        "Elle doit commencer par https://github.com/. Pour un autre site, choisissez HTTP.",
    ),
    not_a_github_repository: Fixed(
        "Cette adresse ne désigne pas un dépôt.",
        "Gardez seulement https://github.com/propriétaire/dépôt, sans branche ni sous-dossier.",
    ),

    login_title: |host| format!("Connexion à {host}"),
    username: "Identifiant",
    password: "Mot de passe",
    credentials_note: "Gardé en mémoire jusqu’à la fermeture, envoyé seulement en HTTPS.",
    credentials_refused: Fixed(
        "Identifiant ou mot de passe refusé.",
        "Saisissez-les de nouveau, ou annulez.",
    ),
    credentials_need_https: Fixed(
        "Ce serveur demande un mot de passe sans connexion chiffrée.",
        "Utilisez son adresse https:// : vos identifiants ne sont jamais envoyés en clair.",
    ),
    login_canceled: "Connexion annulée",

    loading: |name| format!("Chargement de {name}"),
    canceled: "Chargement annulé",
    unknown_host: |host| {
        problem(
            format!("Le serveur « {host} » est introuvable."),
            "Vérifiez l’orthographe de l’adresse et votre connexion à Internet.",
        )
    },
    connection_refused: |host| {
        problem(
            format!("« {host} » refuse la connexion."),
            "Vérifiez que le serveur est démarré et que le port est le bon.",
        )
    },
    untrusted_certificate: |host| {
        problem(
            format!("Le certificat de « {host} » n’est pas reconnu."),
            "Il peut être expiré ou autosigné : vérifiez-le avant d’utiliser ce serveur.",
        )
    },
    unreachable: |host| {
        problem(
            format!("La connexion à « {host} » a échoué."),
            "Vérifiez l’adresse et votre réseau (VPN, proxy, pare-feu), puis réessayez.",
        )
    },
    no_answer: |host, seconds| {
        problem(
            format!("« {host} » n’a pas répondu en {seconds} secondes."),
            "Réessayez, ou vérifiez votre réseau (VPN, proxy, pare-feu).",
        )
    },
    interrupted: |host, detail| {
        problem(
            format!("« {host} » a interrompu le téléchargement."),
            format!("Réessayez. Détail : {detail}"),
        )
    },
    redirected: |host, target| {
        problem(
            format!("« {host} » renvoie vers une autre adresse."),
            format!("Si vous lui faites confiance, saisissez directement {target}"),
        )
    },
    http_status: |status, host| match status {
        403 => problem(
            format!("« {host} » refuse l’accès à cette adresse (403)."),
            "Vérifiez que ce dossier est public ou que votre compte y a droit.",
        ),
        404 => problem(
            format!("Cette adresse n’existe pas sur « {host} » (404)."),
            "Vérifiez le chemin. S’il était bon, le contenu a pu être déplacé.",
        ),
        429 => problem(
            format!("« {host} » reçoit trop de demandes (429)."),
            "Attendez quelques minutes avant de réessayer.",
        ),
        500.. => problem(
            format!("« {host} » rencontre une erreur ({status})."),
            "Le problème vient du serveur : réessayez plus tard.",
        ),
        _ => problem(
            format!("« {host} » a répondu par une erreur ({status})."),
            "Vérifiez l’adresse, puis réessayez.",
        ),
    },
    too_large: |limit| {
        problem(
            format!("Ce fichier dépasse la limite de {}.", size(limit)),
            "Téléchargez-le avec un autre outil pour le lire ou le lancer.",
        )
    },
    github_not_found: Fixed(
        "Ce dépôt ou ce dossier est introuvable sur GitHub.",
        "Vérifiez l’adresse. Les dépôts privés ne sont pas pris en charge.",
    ),
    github_moved: Fixed(
        "Ce dépôt a été renommé ou déplacé.",
        "Ouvrez-le sur github.com pour trouver sa nouvelle adresse.",
    ),
    github_rate_limit: |minutes| {
        problem(
            "GitHub limite les demandes sans compte à 60 par heure.",
            match minutes {
                Some(minutes) => format!(
                    "Réessayez dans {minutes} minute{}. Les dossiers déjà ouverts restent accessibles.",
                    plural(minutes as usize)
                ),
                None => "Réessayez plus tard. Les dossiers déjà ouverts restent accessibles.".into(),
            },
        )
    },
    github_unreadable: Fixed(
        "La réponse de GitHub n’est pas une liste de fichiers.",
        "Réessayez. Si l’erreur persiste, consultez www.githubstatus.com.",
    ),
    github_folder_too_large: Fixed(
        "Ce dossier contient plus de 1 000 éléments.",
        "GitHub ne les liste pas tous : clonez le dépôt, puis ouvrez-le en local.",
    ),
    invalid_path: Fixed(
        "Ce chemin ne peut pas être ouvert.",
        "Seuls les dossiers et les fichiers ordinaires sont pris en charge.",
    ),
    access_denied: |name| {
        problem(
            format!("Accès refusé : {name}"),
            "Vérifiez vos droits sur cet élément.",
        )
    },
    missing: |name| {
        problem(
            format!("Introuvable : {name}"),
            "Il a été déplacé ou supprimé. Actualisez la liste avec r.",
        )
    },
    unreadable: |name, detail| problem(format!("Lecture impossible : {name}"), detail),
    no_current_folder: Fixed(
        "Le dossier de départ est introuvable.",
        "Relancez myeasytoolkit depuis un dossier existant.",
    ),

    search_placeholder: |count| match count {
        0 => "Chercher".into(),
        1 => "Chercher dans ce dossier (1 élément)".into(),
        _ => format!("Chercher parmi {count} éléments"),
    },
    search_count: |count| match count {
        0 => "aucun résultat".into(),
        _ => format!("{count} résultat{}", plural(count)),
    },
    scope: |scope| match scope {
        Scope::Folder => "dans ce dossier",
        Scope::Subfolders => "dans les sous-dossiers",
        Scope::Repository => "dans tout le dépôt",
    },
    search_further: |query, scope| format!("Chercher « {query} » {}", (FRENCH.scope)(scope)),
    search_incomplete: "recherche incomplète",
    no_match: |query, scope| {
        format!("Aucun nom ne contient « {query} » {}.", (FRENCH.scope)(scope))
    },
    no_match_advice: "Échap efface la recherche.",
    empty_folder: "Ce dossier est vide.",
    nothing_compatible: "Aucun dossier ni script à lancer ici.",
    nothing_compatible_advice: "Appuyez sur t pour afficher tous les fichiers.",
    hidden: |scripts, shell, others| {
        let mut parts = Vec::new();
        if scripts > 0 {
            let reason = match shell {
                Some(Shell::Bash) => "Bash absent",
                Some(Shell::PowerShell) => "PowerShell absent",
                None => "interpréteurs absents",
            };
            parts.push(format!(
                "{scripts} script{0} masqué{0} ({reason})",
                plural(scripts)
            ));
        }
        if others > 0 {
            parts.push(if scripts > 0 {
                format!("{others} autre{}", plural(others))
            } else {
                format!("{others} fichier{0} masqué{0}", plural(others))
            });
        }
        parts.join(", ")
    },
    parent_folder: "Dossier parent",
    folder: "Dossier",
    queue: |count| format!("{count} coché{}", plural(count)),
    queue_more: |count| format!("et {count} autre{}", plural(count)),
    selection_cleared: |count, key| {
        format!("{count} script{0} décoché{0} · {key} pour rétablir", plural(count))
    },
    nothing_to_run: "Placez-vous sur un script, ou cochez-en plusieurs avec Espace.",
    escape_does_not_quit: |key| format!("Échap ne quitte pas : appuyez sur {key} pour quitter."),

    loading_code: "Chargement du code",
    read_code: |key| format!("{key} pour lire le code"),
    code_summary: |shell, bytes, lines| {
        let kind = match shell {
            Some(Shell::Bash) => "Bash · ",
            Some(Shell::PowerShell) => "PowerShell · ",
            None => "",
        };
        format!("{kind}{} · {lines} ligne{}", size(bytes), plural(lines))
    },
    code_truncated: |shown| {
        problem(
            format!("Fichier trop volumineux : seuls ses premiers {} peuvent être lus ici.", size(shown)),
            "Vérifiez-le dans un éditeur, puis lancez-le depuis votre terminal.",
        )
    },
    hidden_characters: "Ce fichier contient des caractères invisibles, remplacés ici par \u{fffd}.",
    empty_file: "Ce fichier est vide.",
    run_question: "Exécuter ce script avec vos droits ?",
    run_question_short: "Exécuter ?",
    shell: |shell| match shell {
        Shell::Bash => "Bash",
        Shell::PowerShell => "PowerShell",
    },
    shell_missing: |shell| match shell {
        Shell::Bash => problem(
            "Bash est introuvable sur cette machine.",
            "Installez-le, puis relancez myeasytoolkit.",
        ),
        Shell::PowerShell => problem(
            "PowerShell est introuvable sur cette machine.",
            "Installez-le (commande pwsh), puis relancez myeasytoolkit.",
        ),
    },
    changed_since_read: "Le script vient de changer : relisez-le avant de l’exécuter.",
    changed_before_series: Fixed(
        "Le script a changé depuis sa lecture.",
        "Relisez-le depuis la vérification de la série, puis relancez.",
    ),
    description_empty: "La description est vide.",
    description_loading: "Chargement de la description…",
    description_too_large: "Description trop volumineuse (32 Kio maximum).",
    description_unreadable: "Description illisible : texte UTF-8 attendu.",
    description_unavailable: "Description indisponible ou trop volumineuse.",

    go_back: "Retour",
    cancel: "Annuler",
    close: "Fermer",
    open: "Ouvrir",
    next: "Continuer",
    sign_in: "Se connecter",
    retry: "Réessayer",
    execute: "Exécuter",
    read: "Lire le code",
    stay: "Rester",
    quit: "Quitter",
    rerun: "Relancer",
    save_output: "Enregistrer",
    see_output: "Voir la sortie",
    interrupt: "Interrompre",
    history: "Historique",
    scroll: "Défiler",
    choose: "Choisir",
    list: "Liste",
    clear_search: "Effacer",

    series_question: |count| match count {
        1 => "Lancer ce script ?".into(),
        _ => format!("Lancer ces {count} scripts, dans cet ordre ?"),
    },
    series_start: "Lancer",
    stop_on_error: |stop| {
        if stop {
            "Arrêter si erreur : oui"
        } else {
            "Arrêter si erreur : non"
        }
    },
    series_progress: |position, total| format!("{position}/{total}"),
    series_summary: |succeeded, failed, skipped| {
        let mut parts = vec![format!("{succeeded} réussi{}", plural(succeeded))];
        if failed > 0 {
            parts.push(format!("{failed} échec{}", plural(failed)));
        }
        if skipped > 0 {
            parts.push(format!("{skipped} non lancé{}", plural(skipped)));
        }
        format!("Série terminée : {}", parts.join(", "))
    },
    not_run: "non lancé",

    running: "En cours",
    finished: "Terminé",
    failed: |code| format!("Échec (code {code})"),
    could_not_start: "n’a pas démarré",
    exit_code: |code| format!("code {code}"),
    exit_hint: |code| match code {
        126 => Some("Une commande du script n’est pas exécutable."),
        127 => Some("Une commande utilisée par le script n’est pas installée."),
        INTERRUPTED => Some("Le script a été interrompu."),
        137 | 143 => Some("Le script a été arrêté par le système."),
        _ => None,
    },
    run_finished: |name, elapsed| format!("{name} : terminé · {}", duration(elapsed)),
    run_failed: |name, code, elapsed| {
        format!("{name} : échec (code {code}) · {}", duration(elapsed))
    },
    console_problem: |detail| {
        problem(
            "Le script n’a pas pu être lancé.",
            format!("Détail : {detail}"),
        )
    },
    output_saved: |file| format!("Sortie enregistrée dans {file}, dans le dossier de lancement."),
    output_not_saved: |detail| format!("Écriture impossible dans le dossier de lancement : {detail}"),
    no_output: "Ce script n’a rien affiché.",
    output_title: |name| format!("Sortie de {name}"),
    duration,

    problem_title: "Action impossible",
    quit_title: "Quitter MyEasyToolkit ?",
    quit_question: |count| match count {
        1 => "1 script est coché : il ne sera pas mémorisé.".into(),
        _ => format!("{count} scripts sont cochés : ils ne seront pas mémorisés."),
    },
    help_title: "Aide",
    section: |section| match section {
        Section::Browse => "Parcourir",
        Section::Run => "Lancer",
        Section::Reading => "Pendant la lecture d’un script",
        Section::Console => "Pendant l’exécution",
        Section::General => "Général",
    },
    topic: |topic| match topic {
        Topic::Move => "Parcourir la liste",
        Topic::Pages => "Avancer d’une page",
        Topic::Ends => "Aller au début ou à la fin",
        Topic::Open => "Ouvrir le dossier, ou lire le script",
        Topic::Parent => "Remonter au dossier parent",
        Topic::Search => "Chercher dans le dossier, puis plus loin",
        Topic::Filter => "Tout voir, ou seulement les scripts compatibles",
        Topic::Refresh => "Actualiser le dossier",
        Topic::Sources => "Ouvrir une source : local, HTTP ou GitHub",
        Topic::Address => "Modifier l’adresse du dépôt",
        Topic::Toggle => "Cocher le script : le numéro donne l’ordre d’exécution",
        Topic::Run => "Lancer les scripts cochés, sinon le script surligné",
        Topic::Clear => "Tout décocher, puis rétablir",
        Topic::Scroll => "Faire défiler le code",
        Topic::Execute => "Exécuter, après lecture",
        Topic::StopOnError => "Dans une série : arrêter ou non à la première erreur",
        Topic::Interrupt => "Interrompre le script",
        Topic::History => "Remonter dans la sortie, ou avec la molette",
        Topic::Save => "Script terminé : enregistrer la sortie dans un fichier",
        Topic::Rerun => "Script terminé : le relire, puis le relancer",
        Topic::Back => "Annuler ou revenir en arrière",
        Topic::Zones => "Passer d’une zone à l’autre",
        Topic::Glyphs => "Changer de symboles : simples, emoji ou ASCII",
        Topic::Help => "Afficher cette aide",
        Topic::Quit => "Quitter",
        Topic::QuitNow => "Quitter sans confirmation",
    },
    command: |command| match command {
        Command::Open => "Ouvrir",
        Command::Parent => "Remonter",
        Command::Toggle => "Cocher",
        Command::Search => "Chercher",
        Command::Run => "Lancer",
        Command::Clear => "Décocher",
        Command::Refresh => "Actualiser",
        Command::Help => "Aide",
        Command::Quit => "Quitter",
        Command::Back => "Annuler",
        Command::Address => "Adresse",
        Command::Filter => "Filtre",
        Command::Glyphs => "Symboles",
        _ => "",
    },
    show_all: "Tout voir",
    show_compatible: "Compatibles",
    key: |key| match key {
        KeyCode::Enter => "Entrée".into(),
        KeyCode::Esc => "Échap".into(),
        KeyCode::Char(' ') => "Espace".into(),
        KeyCode::Tab => "Tab".into(),
        KeyCode::BackTab => "Maj+Tab".into(),
        KeyCode::Backspace => "Retour arrière".into(),
        KeyCode::Up => "↑".into(),
        KeyCode::Down => "↓".into(),
        KeyCode::Left => "←".into(),
        KeyCode::Right => "→".into(),
        KeyCode::PageUp => "Pg↑".into(),
        KeyCode::PageDown => "Pg↓".into(),
        KeyCode::Home => "Début".into(),
        KeyCode::End => "Fin".into(),
        KeyCode::F(number) => format!("F{number}"),
        KeyCode::Char(c) => c.to_string(),
        _ => String::new(),
    },
    shift: "Maj",
    usage: "\
Usage : myeasytoolkit [ADRESSE]
        myeasytoolkit update [--check]

Trouvez un script Bash ou PowerShell, lisez son code, puis lancez-le.

Exemples
  myeasytoolkit                                   le dossier courant
  myeasytoolkit https://github.com/community-scripts/ProxmoxVE
  myeasytoolkit https://scripts.exemple.fr/outils/

Options
  -h, --help         afficher cette aide
  -V, --version      afficher la version
  update [--check]   mettre l’outil à jour hors APT, ou seulement vérifier
",
    usage_notes: "\
Variables d’environnement
  NO_COLOR=1                 interface sans couleur
  MYEASYTOOLKIT_ASCII=1      symboles ASCII, sans couleur

Rien ne s’exécute sans confirmation. Les scripts ont les droits de votre compte :
lisez-les avant de les lancer.
Guide : https://github.com/TWTCloud/MyEasyToolkit/blob/main/docs/usage.fr.md",
    sources_of_this_version: |url| format!("Sources de cette version : {url}"),
};

#[cfg(test)]
mod tests {
    use super::*;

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
    }

    #[test]
    fn sizes_and_durations_are_readable() {
        assert_eq!(size(435), "435 o");
        assert_eq!(size(1229), "1,2 Kio");
        assert_eq!(size(4 * 1024 * 1024), "4 Mio");
        assert_eq!(duration(Duration::from_millis(200)), "< 1 s");
        assert_eq!(duration(Duration::from_secs(75)), "1 min 15 s");
        assert_eq!(duration(Duration::from_secs(3720)), "1 h 02 min");
    }
}
