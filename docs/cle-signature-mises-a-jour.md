# Clé de signature des mises à jour

`myeasytoolkit update` accepte une publication si son manifeste est signé par l’une des clés publiques de [`packaging/update-signing-keys.pub`](../packaging/update-signing-keys.pub), intégrées au programme à la compilation. Les paquets Debian gardent leur propre clé OpenPGP, décrite dans [Préparer une publication](distribution.md).

## Pourquoi une clé distincte de la clé APT

| | Clé dédiée, format minisign | Sous-clé OpenPGP d’APT |
| --- | --- | --- |
| Vérificateur | `minisign-verify` : MIT, 1 crate, 66 Ko | `sequoia-openpgp` : LGPL, 232 crates, 1,9 Mo |
| Expiration | Aucune : une vieille installation peut toujours se mettre à jour | 20 novembre 2028 : après rotation, les programmes qui ne connaissent pas la nouvelle sous-clé seraient bloqués |
| Compromission | N’affecte pas APT | Affecterait APT et les mises à jour |

Tailles mesurées le 17 décembre 2026 sur un programme macOS arm64 minimal, compilé comme les versions publiées.

## Créer les clés

À faire une fois, sur une machine de confiance. La clé **active** signe en CI. La clé de **secours** reste hors ligne : sa partie publique est intégrée dès maintenant pour que les installations existantes l’acceptent le jour où la clé active doit être remplacée.

```bash
brew install minisign
```

```bash
minisign -G -E -p active.pub -s active.key
```

```bash
minisign -G -E -p secours.pub -s secours.key
```

Choisissez un mot de passe différent pour chaque clé. L’option `-E` est nécessaire : sans elle, minisign 2 crée une clé que la version installée en CI ne sait pas utiliser.

1. Ajoutez la dernière ligne de `active.pub`, puis celle de `secours.pub`, à `packaging/update-signing-keys.pub`. Ces lignes commencent par `RW` et sont publiques.
2. Enregistrez la clé active et son mot de passe dans l’environnement `prod` :

   ```bash
   gh secret set UPDATE_SIGNING_KEY --env prod --repo TWTCloud/MyEasyToolkit < active.key
   ```

   ```bash
   gh secret set UPDATE_SIGNING_PASSWORD --env prod --repo TWTCloud/MyEasyToolkit
   ```

3. Sauvegardez les deux fichiers `.key` hors ligne, leurs mots de passe séparément, puis effacez-les de la machine. Ne committez jamais un fichier `.key`.
4. Après fusion sur `main`, lancez le workflow « Verify distribution signing key ». Il signe un fichier d’essai et le vérifie avec les clés du dépôt, sans rien publier.

La publication s’arrête dès le premier job si un secret ou la clé publique manque, et plus tard si la clé ne correspond à aucune clé intégrée.

## Remplacer la clé active

**Rotation prévue**

1. Créez une nouvelle clé de secours et ajoutez sa partie publique au fichier. Publiez cette version avec la clé active actuelle.
2. Mettez l’ancienne clé de secours dans les deux secrets : elle devient la clé active. Publiez.
3. Retirez l’ancienne clé publique du fichier dans une version ultérieure.

Une installation accepte la nouvelle clé active si sa version contenait déjà sa partie publique. Les plus anciennes doivent être réinstallées.

**Clé compromise**

1. Suspendez les publications et remplacez immédiatement les deux secrets par la clé de secours.
2. Retirez la clé compromise du fichier, ajoutez une nouvelle clé de secours et publiez.
3. Prévenez les utilisateurs par un canal indépendant du serveur de téléchargement. Tant qu’une installation n’est pas mise à jour, elle accepte encore la clé compromise ; un attaquant devrait aussi contrôler le serveur pour en profiter.

Si les deux clés sont perdues ou compromises, seule une réinstallation rétablit la confiance.

## Format du manifeste

`packaging/sign-updates.sh` produit `manifest.json` (`schema`, `product`, `version`, `artifacts`) et le signe avec chaque archive. Les programmes déjà installés liront toujours cette adresse : un changement incompatible doit être publié sous un autre nom, à côté de l’ancien.
