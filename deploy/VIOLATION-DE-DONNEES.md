# Violation de données personnelles : les 72 heures

*Aide-mémoire non relu par un avocat. RGPD, articles 33 et 34 ; [annexe Données
personnelles](../docs/juridique/contrats/04-annexe-rgpd-article-28.md), § 4.*

Une violation, c'est aussi une **perte** ou une **modification**, pas seulement une fuite.

**Deux rôles, deux délais.**

| Données | Qui est responsable | Ce que fait l'exploitant |
|---|---|---|
| Cadeaux des revendeurs : prénoms, messages, références de commande | **Le revendeur** | Le prévenir **dans les meilleurs délais, 48 heures au plus** (contrat). C'est lui qui notifie la CNIL, dans les 72 heures où *il* l'apprend, et décide d'informer les personnes |
| Signalements reçus, journaux de sécurité, contacts des revendeurs ; comptes et fichiers de l'étagère | **L'exploitant** | Notifier la CNIL lui-même, **dans les 72 heures** après en avoir pris connaissance, sauf risque improbable pour les personnes ; dire pourquoi si c'est plus tard |

## Heure par heure

**Heure 0 — on l'apprend.** Date et heure : ____________ Par qui : ____________

- [ ] Arrêter la fuite ([INCIDENTS.md](INCIDENTS.md)). Copier les journaux et le disque **avant** de réparer.
- [ ] Ouvrir la fiche ci-dessous. Appeler la seconde personne, l'avocat, l'assureur.

**Avant 24 heures — comprendre assez pour prévenir.**

- [ ] Quelles données : `ebc-server check` (nombre de cadeaux) ; les prénoms et messages de moins de 12 ou 24 mois ;
      l'étagère (identités, adresses, courriels). Les adresses de liseuse et postales ne sont pas enregistrées.
- [ ] Combien de personnes, à peu près ; depuis quand ; des mineurs peut-être (des cadeaux).
- [ ] Les données étaient-elles chiffrées, et la clé est-elle restée à part ?
- [ ] Les codes : la base **et** la clé des codes ? Alors n'importe qui peut prendre les livres.

**Avant 48 heures — prévenir chaque revendeur touché**, même sans tout savoir : nature, personnes et données en nombre
approximatif, conséquences probables, mesures prises, contact ; puis compléter.

- [ ] Envoyé à ____________ le ____________ à ______ (contact « juridique et données » de la fiche)

**Avant 72 heures — la CNIL**, pour ce dont l'exploitant est responsable : téléservice de notification sur cnil.fr. Une
notification incomplète se complète ; une notification tardive s'explique.

- [ ] Notifié le ____________ à ______ n° ____________ — ou décision motivée de ne pas notifier : ____________

**Sans délai si le risque est élevé — les personnes** (article 34). L'exploitant ne connaît pas l'adresse des
bénéficiaires : le revendeur prévient les acheteurs ; un message peut être affiché sur le site. Les déposants de
l'étagère se préviennent par courriel.

## Fiche (registre des violations, article 33 § 5 : à garder même si rien n'est notifié)

| | |
|---|---|
| Ce qui s'est passé, quand, comment on l'a su | |
| Données et personnes, nombre approximatif | |
| Conséquences probables | |
| Mesures prises, et prévues | |
| Qui a été prévenu, quand | |
| Pourquoi la CNIL ou les personnes n'ont pas été prévenues | |
| Ce qui change pour que cela ne recommence pas | |

## Après

- [ ] Clés changées (INCIDENTS.md) ; effacements demandés par des personnes refaits si une sauvegarde a été remise.
- [ ] Compte rendu écrit aux revendeurs sous une semaine ; faille corrigée et annoncée ([SECURITY.md](../SECURITY.md)).
