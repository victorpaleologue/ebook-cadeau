# En cas d'incident

Une page à avoir **imprimée** : le jour venu, le serveur ne répondra peut-être pas.

**Toujours, dans cet ordre** : 1. noter l'heure et ce que l'on voit ; 2. arrêter ce qui fait du mal ; 3. prévenir ;
4. réparer ; 5. écrire ce qui s'est passé, sous une semaine. Ne rien effacer : copier d'abord.

| Qui | Contact |
|---|---|
| Exploitant, seconde personne | [À COMPLÉTER] |
| Hébergeur, bureau d'enregistrement du domaine | [À COMPLÉTER] |
| Revendeurs : contact « urgence » de leur fiche | [À COMPLÉTER] |
| Avocat, assureur (délai de déclaration : lire le contrat) | [À COMPLÉTER] |

Des données de personnes ont pu fuir, disparaître ou être modifiées ? Ouvrir **tout de suite**
[VIOLATION-DE-DONNEES.md](VIOLATION-DE-DONNEES.md) : l'heure où on l'apprend compte.

Dans ce document, `ebc …` veut dire : `sudo -u ebc EBC_DATA_DIR=/var/lib/ebc-server ebc-server …`

## Le service ne répond plus

1. `systemctl status ebc-server caddy`, `journalctl -u ebc-server -n 50`, `df -h`, `timedatectl`.
2. Il refuse de démarrer ? **Le message dit pourquoi et quoi faire.** Les cas : données utilisées par un autre
   processus ; `db.json` manquant ou abîmé (restaurer, plus bas) ; clé des codes différente (remettre l'ancienne dans
   `code-secret-previous`) ; arrêt de plus d'un jour (`ebc accept-gap`, **après** avoir vérifié l'horloge et que les
   données sont les bonnes).
3. Disque plein : le service répond `503` et ne perd rien. Faire de la place ; ne jamais effacer dans
   `/var/lib/ebc-server`.
4. Plus d'une heure ouvrée : prévenir les revendeurs. Ils ont les codes et peuvent servir leurs clients eux-mêmes.

## Restaurer

1. **Arrêter** : `systemctl stop ebc-server`. **Mettre de côté**, sans rien effacer :
   `mv /var/lib/ebc-server /var/lib/ebc-server.incident`.
2. Restaurer avec **le journal le plus récent que l'on ait** (l'ancien répertoire, sinon `server-log.tar.age`) :
   ```sh
   restore.sh server-….tar.age clé-privée.txt /var/lib/ebc-server /var/lib/ebc-server.incident
   chown -R ebc:ebc /var/lib/ebc-server
   ```
   Le service rejoue ce que la sauvegarde ne connaît pas : annulations, suspensions, blocages et leur urgence,
   couvertures retirées, prénoms effacés, présentations. **Un code annulé ne revit pas.**
3. `EBC_CODE_SECRET_FILE=… EBC_PARTNERS=… ebc check` dit ce que contiennent les données et ce qui empêcherait le
   démarrage. Puis `systemctl start ebc-server`.
4. Le journal technique donne deux listes : les cadeaux **perdus** (créés après la sauvegarde : leur revendeur doit les
   recréer) et ceux **à réémettre**. Les envoyer aux revendeurs concernés.
5. **Sans journal plus récent que la sauvegarde, des codes remboursés fonctionnent de nouveau**, un titre retiré
   en urgence est de nouveau remis, et des prénoms effacés sur demande sont revenus. Le service ne peut pas le savoir.
   Avant de rouvrir : couper Caddy ; reposer les blocages (`/etc/ebc-blocklist`) ; demander à chaque revendeur de
   comparer la liste de ses cadeaux avec ses remboursements et d'annuler de nouveau ; refaire les effacements demandés ;
   `ebc accept-gap`.
6. L'étagère : `restore.sh shelf-….tar.age clé-privée.txt /var/lib/ebc-shelf`, `ebc-shelf check`. Si des livres
   déposés depuis manquent dans la base, **leurs fichiers ne sont pas effacés** au démarrage : le journal technique le
   dit, `ebc-shelf orphans` les liste. Relire `/moderation` : les décisions prises depuis la sauvegarde ont disparu.

**Exercice** (chaque trimestre, sur une autre machine, sans réseau) : restaurer la dernière archive, `ebc-server check`,
noter le nombre de cadeaux, l'heure de début et de fin.

## Une clé est perdue ou volée

| Clé | Faire, dans l'heure |
|---|---|
| **Clé des codes** (`code-secret`), seule | Elle ne donne rien sans la base. `ebc-server genkey`, l'ancienne dans `code-secret-previous`, redémarrer : les cartes marchent toujours |
| **Clé des codes et base** (ou sauvegarde lisible) | Tous les codes sont connus. Arrêter Caddy. Changer la clé. Faire **réémettre par chaque revendeur les cadeaux non utilisés** et réimprimer les cartes. C'est une violation de données (prénoms, messages) |
| **Secret d'un revendeur** | `new_gifts = false` pour lui, redémarrer. Nouveau secret des deux côtés. Dans le journal, depuis la fuite : `gift.created`, `gift.reissued`, `gift.cancelled`, **`gift.code_read`, `gift.card_read`** (les codes lus) ; réémettre ceux qui ne sont pas de lui. Proposer la clé Ed25519 |
| **`partners.toml` entier** | La même chose pour tous. Celui qui l'a peut aussi demander des fichiers aux revendeurs en se faisant passer pour nous : **les prévenir d'abord** |
| **Clé privée des sauvegardes** | Les archives volées sont lisibles : violation de données. Nouvelle clé `age` ; effacer les anciennes archives une fois une nouvelle faite |
| **Clé des sauvegardes perdue** | Les archives ne servent plus à rien : nouvelle clé et sauvegarde immédiates |
| **Accès au serveur** (SSH, compte de l'hébergeur) | Couper l'accès, copier disque et journaux, tout considérer comme lu : les quatre premières lignes |
| **Boîte de l'exploitant de l'étagère** | Elle ouvre la modération : changer son mot de passe, `EBC_SHELF_OPERATOR_EMAIL` si besoin, relire `/moderation` |
| **Un secret publié par erreur** (dépôt, courriel) | Le considérer comme volé, même retiré aussitôt |

Les clés d'un revendeur ne se changent qu'au redémarrage. Sans fuite, changement sans coupure en trois étapes :
`docs/api.md` §4.1.

## Un titre, une couverture ou un cadeau à retirer

1. **Vérifier qui demande** : rappeler au numéro public de l'éditeur, ne pas répondre au seul courriel reçu. Noter
   l'heure, la demande, la vérification.
2. | Demande | Commande |
   |---|---|
   | Ne plus vendre un titre, ou un éditeur | une ligne `978…` ou `978-2-07*` dans `/etc/ebc-blocklist` ; relue en une minute |
   | Urgent (décision de justice, droits perdus, contenu illicite) | `978… urgent` : les cadeaux vendus et les sessions ouvertes s'arrêtent aussi |
   | Un seul cadeau | `ebc suspend g_…` ; `ebc resume g_…` |
   | Une couverture | `ebc withdraw-cover 978…`, ou `g_…` pour un cadeau sans ISBN |
3. **Limites, à dire** : un cadeau créé sans ISBN n'est arrêté par aucun blocage ; un lien déjà donné par le revendeur à
   un appareil sert jusqu'à sa fin ; un fichier téléchargé et une carte imprimée ne se rappellent pas.
4. Prévenir les revendeurs le jour même ; répondre au demandeur avec l'heure de l'effet. Le journal des opérations la
   garde.

## Quelqu'un essaie des codes, ou inonde le service

- Les limites par réseau et au total tiennent seules ; les pages `429` en sont le signe. Ne pas les relever.
- Bloquer les réseaux dans le pare-feu, à partir du journal de Caddy (adresses IP seulement).
- Formulaire de signalement plein : `ebc notices`, puis `ebc remove-notice n_…` pour le bruit. L'adresse de contact
  s'affiche en attendant.

## L'horloge était fausse

Rien n'a été effacé par erreur : les effacements attendent sept jours. Remettre l'heure (`timedatectl set-ntp yes`),
redémarrer. Une ligne `ERROR` « the clock jumped » reste normale pendant ce temps.
