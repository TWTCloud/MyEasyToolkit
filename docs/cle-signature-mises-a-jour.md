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

Le build de distribution exige une clé publique intégrée. Le job de signature dans `prod` exige les secrets et une signature compatible avec une clé intégrée avant toute publication.

## Remplacer la clé active

**Rotation prévue**

1. Créez une nouvelle clé de secours et ajoutez sa partie publique au fichier. Essayez le candidat signé avec la clé active actuelle dans `test`, puis promouvez-le en `stable`.
2. Mettez l’ancienne clé de secours dans les deux secrets pour qu’elle devienne la clé active. Suivez le même parcours test puis stable. [Procédure de promotion](distribution.md#promouvoir-en-stable)
3. Une fois cette publication vérifiée, détruisez toutes les sauvegardes de l’ancienne clé active et de son mot de passe : les installations qui n’ont pas été mises à jour l’acceptent encore.
4. Retirez l’ancienne clé publique du fichier dans une version ultérieure.

Une installation accepte la nouvelle clé active si sa version contenait déjà sa partie publique. Les plus anciennes doivent être réinstallées.

**Clé compromise**

La clé active ne vit qu’en CI. Une fuite peut toucher l’environnement `prod`, qui contient aussi les clés APT et le jeton de déploiement du site. Gardez la clé de secours hors ligne pendant l’enquête et le rétablissement de l’environnement.

1. **Contenir.** Suspendez les publications. Supprimez `UPDATE_SIGNING_KEY` et `UPDATE_SIGNING_PASSWORD`, puis remplacez tous les autres secrets de `prod`. Pour la clé APT, suivez [la procédure d’incident APT](incident-cle-apt.md).
2. **Auditer.** Passez en revue les exécutions des workflows, les modifications de `.github/workflows/`, les accès au dépôt et les publications récentes. Ne continuez qu’une fois l’origine de la fuite connue et corrigée.
3. **Préparer la version corrective.** Créez une nouvelle clé active hors ligne. Dans `packaging/update-signing-keys.pub`, remplacez la clé compromise par sa partie publique et gardez la clé de secours. Augmentez la version, puis fusionnez.
4. **Rétablir la signature.** Une fois `prod` rétabli, décider avec William si la clé de secours peut signer le candidat correctif par la chaîne normale. Les installations qui connaissent déjà cette clé pourront vérifier le candidat. Une réinstallation est nécessaire pour les installations sans clé intacte en commun.
5. **Essayer puis promouvoir le candidat.** La chaîne vérifie le run push de `main` et signe dans `prod`. Vérifiez la version corrective dans `test` avant sa promotion. [Procédure de promotion](distribution.md#promouvoir-en-stable)
6. **Prévenir les utilisateurs** par un canal indépendant du serveur de téléchargement. Tant qu’une installation accepte la clé compromise, un attaquant qui contrôle ce que sert le serveur peut fournir une mise à jour signée avec cette clé.
7. **Activer la nouvelle clé.** Une fois la version corrective largement installée, chargez la nouvelle clé active dans `prod`. Les versions qui ne connaissent pas encore cette clé devront être réinstallées.

Si les deux clés sont perdues ou compromises, seule une réinstallation rétablit la confiance.

## Format du manifeste

`packaging/sign-updates.sh` produit `manifest.json` (`schema`, `product`, `version`, `artifacts`) et le signe avec chaque archive. Les programmes déjà installés liront toujours cette adresse : un changement incompatible doit être publié sous un autre nom, à côté de l’ancien.
