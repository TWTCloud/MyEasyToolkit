use super::{duration, problem, Fixed, Texts, INTERRUPTED};
use crate::{
    app::Scope,
    keys::{Command, Section, Topic},
    location::Source,
    script::Shell,
};
use crossterm::event::KeyCode;

fn plural(count: usize) -> &'static str {
    if count > 1 {
        "s"
    } else {
        ""
    }
}

fn size(bytes: u64) -> String {
    super::size(bytes, ["o", "Kio", "Mio"], ",")
}

fn scope(scope: Scope) -> &'static str {
    match scope {
        Scope::Folder => "dans ce dossier",
        Scope::Subfolders => "dans les sous-dossiers",
        Scope::Repository => "dans tout le dépôt",
    }
}

pub static FRENCH: Texts = Texts {
    source: |source| match source {
        Source::Local => "Local",
        Source::Http => "HTTP",
        Source::Github => "GitHub",
    },
    saved_sources_title: "Favoris et sources récentes",
    saved_sources_empty: "Aucune source mémorisée.",
    saved_sources_in_memory: "Les sources restent en mémoire pendant cette session.",
    saved_sources_read_failed: "Impossible de lire les sources mémorisées.",
    saved_sources_write_failed: "Impossible d’enregistrer les sources.",
    favorite_current: "Ajouter ce dossier",
    remove_favorite: "Retirer le favori",
    address_title: |source| match source {
        Source::Github => "Ouvrir un dépôt GitHub",
        _ => "Ouvrir un dépôt HTTP",
    },
    address_label: |source| match source {
        Source::Github => "Adresse du dépôt ou dossier GitHub",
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
        "Utilisez https://github.com/propriétaire/dépôt ou ajoutez /tree/branche/dossier pour ouvrir un dossier précis.",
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
        "GitHub ne trouve pas ce dépôt, cette branche ou ce chemin.",
        "Vérifiez l’adresse et les droits de MET_GITHUB_TOKEN si le dépôt est privé.",
    ),
    github_token_invalid: Fixed(
        "La valeur de MET_GITHUB_TOKEN est invalide.",
        "Renseignez un jeton d’accès GitHub ou laissez la variable vide pour l’accès public.",
    ),
    github_token_refused: Fixed(
        "GitHub a refusé l’accès.",
        "Vérifiez MET_GITHUB_TOKEN et ses droits sur le dépôt.",
    ),
    github_moved: Fixed(
        "Ce dépôt a été renommé ou déplacé.",
        "Ouvrez-le sur github.com pour trouver sa nouvelle adresse.",
    ),
    github_rate_limit: |minutes| {
        problem(
            "La limite de requêtes de l’API GitHub est atteinte.",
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
        "La réponse de GitHub est illisible.",
        "Réessayez. Si l’erreur persiste, consultez www.githubstatus.com.",
    ),
    github_folder_too_large: Fixed(
        "GitHub n’a renvoyé qu’une partie du dossier.",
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
    scope,
    search_further: |query, place| format!("Chercher « {query} » {}", scope(place)),
    search_incomplete: "recherche incomplète",
    no_match: |query, place| format!("Aucun nom ne contient « {query} » {}.", scope(place)),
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
    sudo_button: |enabled| if enabled { "sudo actif" } else { "sudo inactif" },
    sudo_warning: "S’exécute en administrateur (root) via sudo.",
    sudo_question: "Exécuter via sudo ?",
    sudo_unavailable: Fixed(
        "sudo ou l’interpréteur système est indisponible.",
        "Revenez à la confirmation et choisissez les droits ordinaires.",
    ),
    sudo_environment: Fixed(
        "Retirez les variables saisies ou désactivez sudo.",
        "Vous pouvez conserver les arguments du script.",
    ),
    sudo_verification_failed: "La vérification du script confirmé pour sudo a échoué.",
    run_usage: Fixed(
        "Usage : myeasytoolkit run <url>",
        "Saisissez l’URL d’un script Bash ou PowerShell sans identifiants ni paramètres d’URL.",
    ),
    run_terminal: Fixed(
        "myeasytoolkit run requiert un terminal interactif.",
        "Ouvrez un terminal pour relire et confirmer le script.",
    ),
    run_options: "Options",
    apply_options: "Appliquer",
    add_option: "Ajouter",
    add_argument: "Argument",
    add_variable: "Variable",
    remove_option: "Retirer",
    argument_value: "Un argument",
    argument_hint: "Les espaces et guillemets sont transmis tels quels. L’argument peut être vide.",
    variable_name: "Nom de la variable",
    variable_value: "Valeur de la variable",
    variable_hint: "La valeur est masquée. Laissez le champ vide pour définir une variable vide.",
    no_options: "Aucun argument ni variable d’environnement défini pour ce script.",
    option_counts: |args, env| format!("{args} arg. · {env} var."),
    bad_environment_name: Fixed(
        "Nom de variable invalide ou réservé.",
        "Commencez par une lettre ou _. Utilisez seulement des lettres ASCII, des chiffres et _.",
    ),
    single_line_option: Fixed("Le texte contient des caractères de contrôle.", "Saisissez une seule ligne."),
    spawn_options_failed: "L’interpréteur n’a pas pu démarrer avec les options saisies.",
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
    series_up: "Monter",
    series_down: "Descendre",
    series_remove: "Retirer",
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

    journal_title: "Journal des exécutions",
    journal_empty: "Aucune tentative d’exécution enregistrée.",
    journal_unavailable: "Le journal des exécutions est inaccessible.",
    journal_not_written: "Une tentative d’exécution n’a pas pu être enregistrée.",
    journal_no_exit_status: "Échec du lancement ou de la console, sans code de sortie",

    running: "En cours",
    finished: "Terminé",
    failed: |code| format!("Échec (code {code})"),
    could_not_start: |cause| format!("n’a pas démarré : {cause}"),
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
        Topic::SavedSources => "Ouvrir les favoris et les sources récentes",
        Topic::Address => "Modifier l’adresse du dépôt",
        Topic::Toggle => "Cocher le script : le numéro donne l’ordre d’exécution",
        Topic::Run => "Lancer les scripts cochés, sinon le script surligné",
        Topic::Clear => "Tout décocher, puis rétablir",
        Topic::ReorderSeries => "Dans la vérification, monter ou descendre le script surligné",
        Topic::RemoveFromSeries => "Dans la vérification, retirer le script surligné",
        Topic::Journal => "Ouvrir le journal des exécutions",
        Topic::Scroll => "Faire défiler le code",
        Topic::Execute => "Exécuter, après lecture",
        Topic::RunOptions => "Configurer les arguments et variables de ce script",
        #[cfg(unix)]
        Topic::Elevate => "Pour un script seul : choisir sudo, puis confirmer",
        Topic::StopOnError => "Dans une série : arrêter ou non à la première erreur",
        Topic::Interrupt => "Interrompre le script",
        Topic::History => "Remonter dans la sortie, ou avec la molette",
        Topic::Save => "Script terminé : enregistrer la sortie dans un fichier",
        Topic::Rerun => "Script terminé : le relire, puis le relancer",
        Topic::Back => "Annuler ou revenir en arrière",
        Topic::Zones => "Passer d’une zone à l’autre",
        Topic::Glyphs => "Faire défiler les symboles, dont Nerd Font si activé",
        Topic::Compact => "Basculer l’affichage compact de la liste",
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
        Command::SavedSources => "Favoris",
        Command::Filter => "Filtre",
        Command::Glyphs => "Symboles",
        Command::Journal => "Journal",
        Command::Compact => "Compact",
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
        KeyCode::Delete => "Suppr".into(),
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
        myeasytoolkit update [--check | --channel stable|test | --allow-downgrade X.Y.Z]
        myeasytoolkit run <url>

Trouvez un script Bash ou PowerShell, lisez son code, puis lancez-le.

Exemples
  myeasytoolkit                                   la dernière source ou le dossier courant
  myeasytoolkit https://github.com/community-scripts/ProxmoxVE
  myeasytoolkit https://scripts.exemple.fr/outils/

Options
  -h, --help         afficher cette aide
  -V, --version      afficher la version
  update [--check]   mettre l’outil à jour hors APT, ou seulement vérifier
  run <url>          ouvrir un script à relire et confirmer dans le terminal
",
    usage_notes: "\
Variables d’environnement
  NO_COLOR=1                       interface sans couleur
  MYEASYTOOLKIT_ASCII=1            symboles ASCII, sans couleur
  MYEASYTOOLKIT_THEME              palette ANSI : default, blue ou amber
  MYEASYTOOLKIT_GLYPHS=nerd        activer les symboles Nerd Font Mono
  MYEASYTOOLKIT_COMPACT=1          démarrer avec la liste compacte
  MYEASYTOOLKIT_NO_UPDATE_CHECK=1  ne pas chercher de nouvelle version
  LC_ALL, LANG                     langue : français (fr_FR), sinon anglais

Relisez les scripts avant de confirmer l’exécution. Ils utilisent par défaut les droits de votre compte.
Guide : https://github.com/TWTCloud/MyEasyToolkit/blob/main/docs/usage.fr.md",
    sources_of_this_version: |url| format!("Sources de cette version : {url}"),
    yes: KeyCode::Char('o'),

    update_usage: "\
Usage : myeasytoolkit update [--check | --channel stable|test | --allow-downgrade X.Y.Z]

  (sans option)            installe une version signée plus récente du canal enregistré
  --check                  indique si une version plus récente existe, sans l’installer
  --channel stable|test    enregistre le canal, sans installer de version (stable par défaut)
  --allow-downgrade X.Y.Z  autorise l’installation de cette version exacte sur le canal stable

Codes de sortie :
  0    succès, y compris si aucune version plus récente n’existe
  1    échec ; la version en place est conservée
  2    option inconnue
  3    installation gérée par APT : rien n’a été modifié
  100  --check : une version plus récente est disponible",
    update_guide: "Consultez https://github.com/TWTCloud/MyEasyToolkit/blob/main/docs/mise-a-jour.md",
    unknown_option: |option| format!("Option inconnue : {option}"),
    update_config_missing: "Le dossier de configuration utilisateur est introuvable.",
    invalid_saved_channel: |file| {
        format!("Canal de mise à jour invalide dans {file}. Choisissez stable ou test avec myeasytoolkit update --channel.")
    },
    update_channel_io: |file, error| format!("Accès au canal de mise à jour dans {file} impossible ({error})."),
    downgrade_requires_stable: "Choisissez le canal stable avant d’autoriser une rétrogradation.",
    downgrade_version_changed: |expected, published| {
        format!("La version autorisée est {expected}. Le canal stable propose {published}.")
    },
    new_version: |version| format!("Version {version} disponible : myeasytoolkit update"),
    update_available: |published, installed, command| {
        format!("MyEasyToolkit {published} est disponible (version installée : {installed}).\nPour l’installer : {command}")
    },
    managed_by_packages: |program, command| {
        format!("{program} est géré par le gestionnaire de paquets du système : rien n’a été modifié.\nPour mettre à jour : {command}")
    },
    downloading: |version| format!("Téléchargement de MyEasyToolkit {version}…"),
    update_installed: |version, program, previous| {
        format!("Signature vérifiée. MyEasyToolkit {version} est installé : {program}\nVersion précédente conservée : {previous}")
    },
    published_is_older: |published, installed| {
        format!("La version publiée ({published}) est plus ancienne que la version installée ({installed}) : rien à installer.")
    },
    up_to_date: |installed| format!("MyEasyToolkit {installed} est à jour."),
    no_release_for: |system| format!("Aucune publication n’existe pour {system}."),
    key_unreadable: |detail| format!("Clé de vérification intégrée illisible : {detail}"),
    no_key: "Cette version ne contient pas de clé de vérification et ne peut pas se mettre à jour seule.",
    bad_signature: "Signature de la publication invalide ou inconnue de cette version : rien n’a été modifié.",
    manifest_unreadable: "Manifeste de publication illisible par cette version.",
    not_released_here: |version, file| {
        format!("La version {version} n’est pas publiée pour cette plateforme ({file}).")
    },
    not_as_signed: |file| {
        format!("{file} ne correspond pas à la publication signée : rien n’a été modifié.")
    },
    download_failed: |server, detail| {
        format!("Téléchargement impossible depuis {server} ({detail}).\nVérifiez la connexion réseau, puis relancez la commande.")
    },
    not_on_server: |file, status| {
        format!("Le serveur de téléchargement ne fournit pas {file} (HTTP {status}). Réessayez plus tard.")
    },
    download_interrupted: |file, detail| format!("Téléchargement de {file} interrompu : {detail}"),
    archive_unreadable: |file, detail| format!("Archive {file} illisible : {detail}"),
    archive_incomplete: |file| format!("{file} ne contient pas myeasytoolkit."),
    location_unknown: |detail| format!("Emplacement de myeasytoolkit introuvable : {detail}"),
    folder_not_writable: |folder, detail| {
        format!("Le dossier {folder} n’est pas accessible en écriture ({detail}).")
    },
    retry_as_administrator: "Relancez la commande depuis un terminal administrateur.",
    retry_with_sudo: |program| format!("Relancez avec : sudo {program} update"),
    new_version_not_written: |detail| format!("Écriture de la nouvelle version impossible : {detail}"),
    new_version_does_not_start: |version| {
        format!("MyEasyToolkit {version} ne démarre pas sur cette machine : la version en place est conservée.")
    },
    replacement_failed: |program, detail| {
        format!("Remplacement de {program} impossible : {detail}. La version en place est conservée.")
    },
    close_other_windows: "Fermez les autres fenêtres MyEasyToolkit, puis relancez la commande.",
    replacement_interrupted: |detail, previous, program| {
        format!("Remplacement interrompu : {detail}. Renommez {previous} en {program} pour retrouver votre version.")
    },
};
