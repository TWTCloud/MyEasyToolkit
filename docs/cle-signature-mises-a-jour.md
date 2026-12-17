# Clé de signature des mises à jour

`myeasytoolkit update` accepte une publication si son manifeste est signé par l’une des clés publiques de [`packaging/update-signing-keys.pub`](../packaging/update-signing-keys.pub), intégrées au programme à la compilation. Les paquets Debian gardent leur propre clé OpenPGP, décrite dans [Préparer une publication](distribution.md).

## Pourquoi une clé distincte de la clé APT

| | Clé dédiée, format minisign | Sous-clé OpenPGP d’APT |
| --- | --- | --- |
| Vérificateur | `minisign-verify` : MIT, 1 crate, 66 Ko | `sequoia-openpgp` : LGPL, 232 crates, 1,9 Mo |
| Expiration | Aucune : une vieille installation peut toujours se mettre à jour | 20 novembre 2028 : après rotation, les programmes qui ne connaissent pas la nouvelle sous-clé seraient bloqués |
| Compromission | N’affecte pas APT si seul le fichier de clé a fuité. Une fuite de l’environnement `prod` expose aussi la clé APT | Affecterait APT et les mises à jour |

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

La publication s’arrête dès le premier job si aucune clé publique n’est intégrée, et au job `sign-updates` si un secret manque ou si la clé ne correspond à aucune clé intégrée. Rien n’est publié dans ces cas.

## Remplacer la clé active

**Rotation prévue**

1. Créez une nouvelle clé de secours et ajoutez sa partie publique au fichier. Publiez cette version avec la clé active actuelle.
2. Mettez l’ancienne clé de secours dans les deux secrets : elle devient la clé active. Publiez.
3. Une fois cette publication vérifiée, détruisez toutes les sauvegardes de l’ancienne clé active et de son mot de passe : les installations qui n’ont pas été mises à jour l’acceptent encore.
4. Retirez l’ancienne clé publique du fichier dans une version ultérieure.

Une installation accepte la nouvelle clé active si sa version contenait déjà sa partie publique. Les plus anciennes doivent être réinstallées.

**Clé compromise**

La clé active ne vit qu’en CI : une fuite vient probablement de l’environnement `prod`, qui contient aussi la clé APT et le jeton de déploiement du site. Ne chargez pas la clé de secours dans cet environnement, elle serait exposée à son tour.

1. **Contenir.** Suspendez les publications. Supprimez `UPDATE_SIGNING_KEY` et `UPDATE_SIGNING_PASSWORD`, puis remplacez tous les autres secrets de `prod`. Pour la clé APT, suivez [la procédure d’incident APT](incident-cle-apt.md).
2. **Auditer.** Passez en revue les exécutions des workflows, les modifications de `.github/workflows/`, les accès au dépôt et les publications récentes. Ne continuez qu’une fois l’origine de la fuite connue et corrigée.
3. **Préparer la version corrective.** Créez une nouvelle clé active hors ligne. Dans `packaging/update-signing-keys.pub`, remplacez la clé compromise par sa partie publique et gardez la clé de secours. Augmentez la version, puis fusionnez.
4. **Signer hors ligne avec la clé de secours.** Lancez « Publish validated release » : sans les secrets de mise à jour, l’exécution construit les archives puis s’arrête à `sign-updates`. Si l’audit laisse un doute sur la CI, construisez plutôt les archives sur une machine de confiance. Sur une machine Linux de confiance, dans `bash`, à la racine du dépôt et sur le commit publié :

   ```bash
   gh run download ID_EXECUTION --repo TWTCloud/MyEasyToolkit --pattern 'release-*' --dir telechargement
   mkdir release-artifacts && cp telechargement/*/* release-artifacts/
   read -rsp 'Mot de passe de la clé de secours : ' UPDATE_SIGNING_PASSWORD && export UPDATE_SIGNING_PASSWORD
   UPDATE_SIGNING_KEY="$(cat secours.key)" bash packaging/sign-updates.sh release-artifacts VERSION
   ```

5. **Publier à la main.** La CI ne sait pas reprendre un manifeste signé ailleurs. Rejouez sur cette machine les étapes du job `publish` à partir de « Create corresponding source archive », avec la nouvelle clé APT. Ce parcours n’a pas encore été répété de bout en bout : faites-le une fois avec des clés jetables avant d’en avoir besoin.
6. **Prévenir les utilisateurs** par un canal indépendant du serveur de téléchargement. Tant qu’une installation n’est pas mise à jour, elle accepte encore la clé compromise ; un attaquant doit aussi contrôler ce que sert le serveur pour en profiter.
7. **Rétablir la CI.** Chargez la nouvelle clé active dans `prod` seulement ensuite. Dès la première version qu’elle signe, les installations qui n’ont pas reçu la version corrective devront être réinstallées : laissez-leur le temps de la recevoir, en continuant si besoin à signer hors ligne.

Si les deux clés sont perdues ou compromises, seule une réinstallation rétablit la confiance.

## Format du manifeste

`packaging/sign-updates.sh` produit `manifest.json` (`schema`, `product`, `version`, `artifacts`) et le signe avec chaque archive. Les programmes déjà installés liront toujours cette adresse : un changement incompatible doit être publié sous un autre nom, à côté de l’ancien.
