> **Modèle de travail, non relu par un avocat. Ne pas signer en l'état.**

# Annexe « Sécurité »

État au **28 décembre 2026**, version 0.5 du service. Le service **n'est pas en production et n'est installé nulle
part** : la première colonne décrit ce que fait le logiciel, pas une exploitation réelle. Une nouvelle version, datée,
est remise avant l'ouverture puis à chaque changement important.

**« Avant l'ouverture »** : condition de l'article 1 du [contrat](03-contrat-partenaire-revendeur.md) ; aucun
Cadeau réel tant que ce n'est pas fait et montré au Revendeur.

| Sujet | Présent dans le logiciel | Prévu | Absent aujourd'hui |
|---|---|---|---|
| **Fichiers des livres** | Aucun stockage ni dépôt de livre dans le service central ; l'appareil est renvoyé vers un lien du Revendeur, sur ses seuls serveurs déclarés. Mode fichier, envoi par courriel et fichiers de licence fermés par défaut, ouverts Revendeur par Revendeur ; le courriel passe par la mémoire, jamais par le disque | — | Contrôle de ce que devient un fichier après téléchargement : personne ne peut l'offrir sans DRM |
| **Protection des livres** | Aucune fonction de retrait de DRM ou de marquage | — | Le service central ne pose ni ne vérifie de marquage : c'est le rôle du Revendeur |
| **Codes** | 12 lettres dont 11 tirées au hasard (47,5 bits) ; empreinte à clé dans la base ; essais limités par réseau et au total | Alerte en cas d'essais massifs | Lien entre la Carte et une personne : le Code est au porteur |
| **Recalcul des Codes** | Le service peut recalculer le Code d'un Cadeau avec sa clé secrète, pour imprimer la Carte ou le redonner au Revendeur. Base **et** clé réunies donneraient donc les Codes valables. La clé peut être remplacée sans invalider les Cartes : l'ancienne reste acceptée | Clé conservée à part de la base et des sauvegardes, copie hors ligne (avant l'ouverture) | — |
| **Téléchargements** | De 1 à 10 présentations par Code, 5 par défaut ; chacune ouvre 15 minutes, pendant lesquelles **au plus deux liens** sont obtenus du Revendeur, qui peut refuser. Réémission limitée à cinq, qui éteint l'ancien Code, les accès ouverts et les demandes en cours | — | **Aucune garantie qu'un seul appareil se serve de ces liens**, ni du nombre de fois que chacun sert : c'est le Revendeur qui le décide. Aucun contrôle d'identité ni de pays |
| **Échanges avec le Revendeur** | Demandes signées, datées et à usage unique ; une clé par usage. Clé de signature propre au Revendeur en option (Ed25519) : le secret partagé ne suffit alors plus pour commander en son nom. Secrets remplacés sans interruption. Signature vérifiée avant de lire l'envoi ; demandes limitées par Revendeur. HTTPS exigé, secrets faibles ou publiés dans le projet refusés, adresses privées refusées | Clé propre au Revendeur recommandée à tous | Dans l'autre sens (service vers Revendeur), toujours un secret partagé. Un changement de clé demande un redémarrage. Protocole non relu par un spécialiste extérieur |
| **Chiffrement en transit** | Délégué à un serveur placé devant l'application, qui ne parle que HTTP | Configuration fournie (`deploy/`) à installer et à essayer en HTTPS (avant l'ouverture) | Pas de déploiement ; la configuration n'a été essayée que sans HTTPS, en développement |
| **Chiffrement au repos** | Fichiers lisibles par le seul compte du service | Disque et sauvegardes chiffrés, clés gardées ailleurs (avant l'ouverture) | Le logiciel ne chiffre pas lui-même sa base |
| **Données personnelles** | Ni compte, ni cookie, ni traceur pour le Bénéficiaire. Prénoms et message effacés 12 mois après la première réclamation, 24 mois après la création sinon, aussitôt à l'annulation ou sur demande. Tâche chaque minute, avec un report de sept jours si l'horloge saute, service en marche ou arrêté. Référence de commande, fiche et journal effacés à terme (annexe Données personnelles, § 3). Notice complète, citée sur la Carte. Adresses de liseuse et postales non enregistrées ; Codes retirés des journaux de l'application | Relecture de la notice (avant l'ouverture) | Terme pour un Cadeau sans date limite que personne n'utilise |
| **Arrêt d'un titre** | Blocage par ISBN ou préfixe, par le Revendeur ou par l'Exploitant, ordinaire ou urgent ; suspension réversible d'un Cadeau et retrait d'une couverture, par le Revendeur ou par l'Exploitant. Un blocage urgent ferme aussi les accès ouverts, dans la minute | Procédure de retrait et contrôle du demandeur (avant l'ouverture) | **Un Cadeau sans ISBN échappe au blocage** ; il faut le suspendre seul. Un lien que le Revendeur a déjà donné à un appareil sert jusqu'à sa fin |
| **Cloisonnement** | Un Revendeur n'accède qu'à ses propres Cadeaux, états et blocages ; c'est testé | — | Base séparée par Revendeur : la base est commune |
| **Accès administrateur** | Aucune interface d'administration sur le service central : fichiers de réglage et commandes sur le serveur | Accès par clé, second facteur, liste nominative, deux personnes (avant l'ouverture) | — |
| **Traçabilité** | Journal des créations, présentations, réémissions, suspensions, annulations, blocages, lectures d'un Code ou d'une Carte, exports, signalements et actes de l'Exploitant, chaque ligne liée à la précédente ; le Revendeur reçoit la dernière empreinte avec chaque état, et sur demande l'extrait qui le concerne. Gardé six ans par défaut. Il ne contient ni nom, ni Code, ni adresse | Copie du journal à part, au fil de l'eau (avant l'ouverture) | Horodatage par un tiers : qui tient le serveur peut réécrire ce que personne n'a comparé |
| **Sauvegarde et reprise** | Écritures résistant à une coupure ; une base ancienne remise en place rejoue le journal, pour qu'un Code annulé ne revive pas et qu'un blocage urgent le reste ; scripts de sauvegarde chiffrée et de restauration, avec leur essai ; refus de démarrer sur des données manquantes, abîmées ou trop vieilles | Sauvegarde chiffrée au moins quotidienne, trente jours, essai de restauration consigné (avant l'ouverture), puis chaque trimestre | **Aucune sauvegarde en service** : la restauration n'a été éprouvée qu'en développement. Sans copie récente du journal, un Code annulé après la sauvegarde revivrait |
| **Reprise par le Revendeur** | État exportable, Codes redonnés un par un, redirection des Cartes vers une page du Revendeur ou d'un repreneur ; message et contact client si le Revendeur ne remet plus | Essai complet avec un Revendeur (avant l'ouverture) | Rien de cela ne fonctionne si l'adresse imprimée est perdue : voir l'article 18 du contrat |
| **Surveillance** | Adresse de contrôle de fonctionnement ; alertes écrites dans le journal technique | Alertes sur l'arrêt, le disque, les erreurs et les certificats (avant l'ouverture) | Aucune surveillance ; pas d'astreinte la nuit ni le week-end |
| **Développement** | Logiciel public ; langage protégeant la mémoire ; 2 107 tests automatisés réussis au 28 décembre 2026 ; vérification des licences et des failles connues des dépendances | Mise à jour des dépendances et contrôle quotidien actif (avant l'ouverture) ; versions signées | Relecture par une équipe distincte ; outils de contrôle externes désignés par une étiquette, non par une empreinte |
| **Audit** | Revues internes, en partie automatisées, par ceux qui font le logiciel | Test d'intrusion par un tiers [date À COMPLÉTER] | **Aucun audit par un tiers. Aucune certification.** Résumé public des revues internes et des limites : `docs/security/README.md` |
| **Hébergement** | — | Union européenne, hébergeur [À COMPLÉTER] (avant l'ouverture) | Aucun hébergeur choisi |
| **Capacité** | Limites par Revendeur et par jour | Essai de charge (avant l'ouverture) | Prévu pour des milliers de Cadeaux, non des millions ; un seul serveur, sans secours automatique |
| **Incidents** | Formulaire public de signalement de contenus. Procédures écrites : incident, clé volée, retrait, violation de données (`deploy/`) | Noms et contacts à y porter, essai de la procédure, adresse de signalement de failles (avant l'ouverture) | Exercice réel à ce jour |
| **Accessibilité des pages** | Fonctionnent sans JavaScript ; code à saisir en alternative au QR code | Audit d'accessibilité [date À COMPLÉTER] | Aucun audit ; aucune conformité annoncée |

## Engagements qui accompagnent ce tableau

1. L'Exploitant ne présente jamais une mesure « prévue » comme présente.
2. Avant l'ouverture, il communique au Revendeur, à titre confidentiel, les défauts de sécurité importants
   qu'il connaît et n'a pas corrigés, avec leur date de correction.
3. Il corrige un défaut grave dès qu'il le peut et au plus tard sous [proposition : sept jours], ou suspend
   la fonction concernée.
4. Le Revendeur protège ses clés, son serveur de fichiers et les Codes qu'il conserve ; il donne des liens courts,
   impossibles à deviner, et décide combien de fois chacun sert ; il n'enregistre pas l'adresse de provenance
   (« Referer ») sur ce serveur, car certaines liseuses y inscrivent le Code.

---

## Notes de rédaction

- Ce tableau vient de la lecture du code (`crates/ebc-server`, `crates/ebc-partner`) et de sa documentation
  (`crates/ebc-server/README.md`, `docs/api.md`, `docs/STATUS.md`), non d'un contrôle sur une installation en service.
  Les tests ont été relancés sur cette version ; ils ne remplacent pas un essai sur une installation réelle.
- **Essais de codes.** Les limites ralentissent un attaquant, elles ne le bloquent pas absolument ; le README du
  composant chiffre ce qui reste possible à qui disposerait de très nombreux réseaux. Le dire à qui le demande.
- Sécurité du traitement : RGPD, art. 32, relu sur cnil.fr le 27 décembre 2026.
- Phrases à ne pas employer : « conforme », « certifié », « audité », « hébergé en France », « chiffré »,
  « sauvegardé », « journal infalsifiable », « un seul téléchargement », « nous ne gardons qu'une empreinte du code »
  (sans la ligne sur le recalcul).
- L'étagère est un autre service, avec d'autres données ; elle n'est pas décrite ici. Voir le
  [document 07](07-conditions-etagere.md).
