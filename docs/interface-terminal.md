# Interface dans le terminal : principes

MyEasyToolkit est une application Rust compilée, dessinée avec Ratatui ; Crossterm gère les événements. Les scripts sont exécutés par Bash ou PowerShell. Ce document fixe les règles à suivre pour faire évoluer l’interface sans la rendre incohérente.

## Disposition

La liste est la zone principale : une ligne par élément, sans cadre.

```text
 MyEasyToolkit    1 Local   2 HTTP   3 GitHub                      version
 chemin › cliquable › par › partie
 / recherche, toujours visible                              position ou résultats
 ───────────────────────────────────────────────────────────────────────────
 liste                                        │ aperçu, à partir de 100 colonnes
 message, sinon scripts cochés                             éléments masqués
 commandes, les plus utiles en priorité
```

- En 80 × 24, la liste garde 18 lignes. Dans une fenêtre plus petite, les lignes les moins utiles disparaissent d’abord.
- Lire demande de la place : code, sortie, série et aide occupent tout l’écran. Une fenêtre centrée sert aux saisies et aux questions courtes.
- Un nom se coupe à la fin, un chemin au milieu. Une ligne de code ne se coupe jamais : elle continue à la ligne suivante. Tout texte se mesure avec `cells`, par graphème comme Ratatui : une autre mesure ferait disparaître la fin de la ligne.
- La description porte une barre à gauche, pour ne jamais passer pour du code.

## Grammaire des commandes

- Une commande s’écrit toujours `touche Libellé`, la touche en couleur d’accent. Barre de commandes, boutons et aide utilisent la même notation.
- Toute commande écrite à l’écran est cliquable, sauf les simples rappels de flèches ; toute action à la souris existe au clavier.
- `Échap` annule ou revient en arrière, et ne quitte jamais. `q` quitte.
- Dans une fenêtre, le retour vient en premier et reçoit le focus. `Entrée` seule ne doit jamais exécuter un script ni faire perdre un travail.
- Le geste qui ouvre une question ne peut pas y répondre : « Exécuter » reste atténué 0,8 s, et toute réponse trop rapide relance ce délai.
- Un raccourci se déclare une seule fois, dans les tables de `src/keys.rs` : la barre, l’aide `?` et `--help` en découlent.

## Couleurs et symboles

- Uniquement les 16 couleurs ANSI nommées, pour suivre le thème du terminal. Jamais de couleur de fond.
- La couleur n’est jamais seule à porter une information : gras, souligné, inversion ou texte la doublent.
- L’élément actif est en vidéo inverse, sans autre couleur sur la ligne.
- Les symboles occupent une seule colonne par défaut. Les emoji restent une option, car leur largeur varie selon le terminal.

## Textes

Tous les textes affichés, y compris les pluriels et les formats, sont dans `src/texts/french.rs` et `src/texts/english.rs`. `src/texts.rs` décrit la structure commune et choisit la langue : un texte ajouté dans une seule langue ne compile pas. Une erreur indique sa cause, puis ce que l’utilisateur peut faire.

## Organisation du code

| Module | Rôle |
| --- | --- |
| `session` | Préparation du terminal et boucle d’événements |
| `app` | État et transitions ; aucun dessin, aucune attente |
| `keys`, `mouse` | Entrées ; `keys` contient les tables de raccourcis |
| `view`, `dialogs`, `console` | Dessin |
| `paint`, `theme`, `cells` | Éléments de dessin, couleurs et symboles, mesure du texte |
| `code`, `description`, `repository`, `script` | Contenu des fichiers, descriptions, accès aux sources, lancement |

Les zones cliquables sont enregistrées pendant le dessin, avec les cellules réellement occupées. Aucune coordonnée n’est recopiée ailleurs : modifier la disposition ne peut pas décaler les clics.

Les demandes réseau partent dans un fil d’exécution séparé et reviennent par un canal relevé avant chaque dessin. Annuler une demande consiste à ne plus écouter son résultat.
