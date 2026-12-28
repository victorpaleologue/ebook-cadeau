# Installer eBook Cadeau

Un kit minimal pour **un serveur Linux** avec `systemd` : le service central (`ebc-server`) et, si l'on en a
besoin, l'étagère (`ebc-shelf`). **Rien n'est en production** : ce kit a été essayé sur une machine de
développement par `deploy/test.sh`, sans TLS, sans vrai nom de domaine et sans vrai hébergeur (voir « Ce qui n'a
pas été essayé »). Il ne décide rien à la place du propriétaire : les
[questions ouvertes](../docs/juridique/contrats/00-LISEZ-MOI.md) restent les siennes.

| Fichier | |
|---|---|
| `systemd/ebc-server.service`, `ebc-shelf.service` | les deux services, cloisonnés, secrets transmis par `LoadCredential` |
| `systemd/ebc-backup.*`, `ebc-log-copy.*` | sauvegarde chiffrée chaque nuit ; copie du journal toutes les cinq minutes |
| `Caddyfile` | TLS, tailles et durées limitées, journaux sans adresse de page, adresse du visiteur |
| `backup.sh`, `restore.sh` | sauvegarder, restaurer dans un répertoire neuf |
| `*.example` | réglages à copier dans `/etc/ebc/` |
| `test.sh` | l'essai complet sur cette machine |
| [INCIDENTS.md](INCIDENTS.md) | restaurer, clé perdue ou volée, titre à retirer, attaque, panne |
| [VIOLATION-DE-DONNEES.md](VIOLATION-DE-DONNEES.md) | RGPD : les 72 heures |

## Avant de commencer

- [ ] L'exploitant est immatriculé et assuré ; les contrats sont relus (`docs/juridique/contrats`).
- [ ] Hébergeur choisi, contrat de sous-traitance signé, **disque chiffré** (LUKS ou celui de l'hébergeur).
- [ ] Un nom de domaine court, en lettres, **payé d'avance** : il est imprimé sur les cartes.
- [ ] Une **autre** machine, hors ligne, pour les clés.
- [ ] Une seconde personne sait où sont les clés et ce document.
- [ ] La protection de la branche `main`, les alertes de sécurité et le signalement privé de failles sont activés
  sur GitHub ([SECURITY.md](../SECURITY.md)).

## Premier démarrage

1. **Horloge.** `timedatectl` doit dire « System clock synchronized: yes ». Une horloge fausse fait refuser les
   demandes signées et retarde de sept jours les effacements.
2. **Comptes et répertoires.**
   ```sh
   useradd --system --home-dir /var/lib/ebc-server --shell /usr/sbin/nologin ebc
   install -d -m 0700 /etc/ebc && install -d -m 0700 /var/backups/ebc
   ```
3. **Programmes**, compilés depuis une version précise du dépôt, puis copiés :
   `cargo build --release --locked -p ebc-server` ; `install -m 0755 target/release/ebc-server /usr/local/bin/` ;
   `install -m 0755 deploy/backup.sh /usr/local/sbin/ebc-backup`.
4. **Clés**, sur la machine hors ligne :
   - `ebc-server genkey` → `/etc/ebc/code-secret` (mode 0600, à root). **En garder une copie hors ligne** : sans
     elle, toutes les cartes imprimées sont mortes. **Jamais avec les sauvegardes** : réunies, elles donnent tous les
     codes.
   - `ebc-server genkey` pour chaque revendeur → `/etc/ebc/partners.toml` (0600). Mieux : sa clé Ed25519, dont il
     n'envoie que la moitié publique (`public_key`).
   - `age-keygen` pour les sauvegardes : la clé **privée** reste hors du serveur ; la publique va dans `backup.env`.
5. **Réglages** : copier les `.example` dans `/etc/ebc/`, sans ce suffixe, et les remplir ; créer la liste de blocage,
   vide : `install -m 0644 /dev/null /etc/ebc-blocklist` (hors de `/etc/ebc`, que le service ne peut pas lire). Dans
   `partners.toml`, n'ouvrir `partner_file`, `send_to_device` et `reseller_licence` que si la fiche du contrat le dit.
6. **Données** : `install -d -o ebc -g ebc -m 0700 /var/lib/ebc-server` puis, **une seule fois**,
   `sudo -u ebc EBC_DATA_DIR=/var/lib/ebc-server ebc-server init`.
7. **Services** : copier `systemd/*` dans `/etc/systemd/system/`, `systemctl daemon-reload`, puis
   `systemctl enable --now ebc-server ebc-backup.timer ebc-log-copy.timer`.
8. **Serveur frontal** : adapter `Caddyfile`, `caddy validate`, recharger. Vérifier de l'extérieur : `https` partout,
   ports 8080 et 8104 fermés, `GET /healthz` = `ok`.
9. **Relire le journal du démarrage** : `journalctl -u ebc-server -p warning`. Chaque avertissement demande une
   réponse ; aucune ligne `ERROR` ne doit rester. Celle qui parle de `EBC_TRUST_PROXY` signifie que dix codes faux
   bloqueraient tout le monde.
10. **Journaux de Caddy** : ouvrir une page de carte, puis vérifier que le code n'est ni dans
    `/var/log/caddy/*.log` ni dans `journalctl -u caddy`.
11. **Sauvegarde et restauration** : lancer `systemctl start ebc-backup`, copier l'archive sur la machine qui a la clé
    privée, la restaurer et la vérifier (INCIDENTS.md, « Exercice »). **Noter la date et la durée** : l'article 1 du
    contrat en demande la preuve.
12. **Alertes** branchées sur `https://…/healthz` toutes les minutes, l'espace disque, l'échec d'`ebc-backup`, les
    lignes `ERROR`, l'expiration du certificat. Quelqu'un les reçoit.
13. **Essai complet** avec le revendeur : vente, carte imprimée, scan, code tapé sur une vraie liseuse, réémission,
    annulation, blocage de l'ISBN.

### L'étagère, en plus

Compte `ebc-shelf` et répertoire `/var/lib/ebc-shelf` ; `ebc-shelf genkey` donne ses trois clés ; son entrée dans
`partners.toml` a `partner_file = true` et `redirect_hosts` = son nom d'hôte ; `EBC_SHELF_INIT=1` au premier
démarrage seulement. Mode `multi` : quelqu'un lit les dépôts et les signalements **chaque jour ouvré**.

## Chaque jour, chaque mois

- Chaque jour ouvré : signalements (`sudo -u ebc EBC_DATA_DIR=/var/lib/ebc-server ebc-server notices`, page
  `/moderation` de l'étagère), alertes, courriel de contact.
- Chaque semaine : mises à jour du système ; alertes de dépendances du dépôt.
- Chaque mois : exemplaire du dépôt de continuité (contrat, article 18) ; `ebc-server verify-log`.
- Chaque trimestre : exercice de restauration, consigné.

## Décisions du propriétaire que le kit suppose

| Réglage | Valeur du kit | Question de [00-LISEZ-MOI](../docs/juridique/contrats/00-LISEZ-MOI.md) |
|---|---|---|
| Date limite des codes (`valid_days`, envoyé par le revendeur) | aucune | 2 |
| Référence de commande (`EBC_RETENTION_ORDER_REF_DAYS`) | 730 jours après la fin du cadeau, et jamais avant la fin de sa validité | 11 |
| Journal des opérations et fiches closes (`EBC_RETENTION_LOG_DAYS`) | 2 190 jours | 12 |
| Journal du serveur frontal (`EBC_ACCESS_LOG_DAYS`, `Caddyfile`) | 180 jours, dit sur la page « Vos données » | — |
| Sauvegardes (`EBC_BACKUP_DAYS`) | 30 jours | — |
| Astreinte fin décembre | aucune | 6 |

## Ce qui n'a pas été essayé

TLS et certificats, `systemd` en marche (les unités sont seulement vérifiées par `systemd-analyze`), un visiteur en
IPv6 derrière Caddy, un vrai relais de courriel, la copie hors site, un serveur chargé, une version de Caddy autre que
2.6.2. À faire au premier démarrage, avant tout cadeau réel.
