> **Modèle de travail, non relu par un avocat. Ne pas signer en l'état.**

# Annexe « Sécurité »

État au **27 décembre 2026**. Le service **n'est pas en production** : la première colonne décrit ce que
fait le logiciel, pas une exploitation réelle. Une nouvelle version, datée, est remise avant l'ouverture
puis à chaque changement important.

**« Avant l'ouverture »** : condition de l'article 1 du [contrat](03-contrat-partenaire-revendeur.md) ; aucun
Cadeau réel tant que ce n'est pas fait et montré au Revendeur.

| Sujet | Présent dans le logiciel | Prévu | Absent aujourd'hui |
|---|---|---|---|
| **Fichiers des livres** | Aucun stockage ni dépôt de livre dans le service central ; l'appareil est renvoyé vers un lien du Revendeur, sur ses seuls serveurs déclarés | Mode courriel désactivable par Revendeur et fermé par défaut (avant l'ouverture) | Contrôle de ce que devient un fichier après téléchargement : personne ne peut l'offrir sans DRM |
| **Protection des livres** | Aucune fonction de retrait de DRM ou de marquage | — | Le service central ne pose ni ne vérifie de marquage : c'est le rôle du Revendeur |
| **Codes** | 12 lettres dont 11 tirées au hasard (47,5 bits) ; empreinte à clé dans la base ; essais limités par réseau et au total | Alerte en cas d'essais massifs | Lien entre la Carte et une personne : le Code est au porteur |
| **Recalcul des Codes** | Le service peut recalculer le Code d'un Cadeau avec sa clé secrète, pour imprimer la Carte. Base **et** clé réunies donneraient donc les Codes valables | Clé conservée à part de la base et des sauvegardes ; rotation de la clé sans invalider les Cartes (avant l'ouverture) | — |
| **Téléchargements** | Plafond unique par Cadeau ; accès de 15 minutes, réutilisable pendant ce temps ; le Revendeur peut refuser chaque demande | Plafond de 1 à 10 fixé par le Revendeur (5 par défaut) ; réémission qui ferme aussi les accès ouverts (avant l'ouverture) | — |
| **Échanges avec le Revendeur** | Demandes signées et datées (cinq minutes), à usage unique pour celles qui modifient quelque chose, avec un secret partagé | Clé de signature propre à chaque Revendeur ; HTTPS exigé partout, sauf essai local (avant l'ouverture) | — |
| **Chiffrement en transit** | Délégué à un serveur placé devant l'application | Configuration HTTPS documentée et essayée (avant l'ouverture) | Pas encore de déploiement |
| **Chiffrement au repos** | — | Disque et sauvegardes chiffrés, clés gardées ailleurs (avant l'ouverture) | Le logiciel ne chiffre pas lui-même sa base |
| **Données personnelles** | Ni compte, ni cookie, ni traceur pour le Bénéficiaire ; prénoms et message effacés 12 mois après la première réclamation et à l'annulation ; adresse de liseuse non conservée ; codes retirés des journaux de l'application | Effacement à 24 mois si jamais réclamé ; purge à heure fixe ; effacement du fichier de la Carte ; effacement sur opposition sans annuler ; notice du Bénéficiaire (avant l'ouverture) | — |
| **Cloisonnement** | Un Revendeur n'accède qu'à ses propres Cadeaux ; c'est testé | Export et blocage par titre avec le même cloisonnement | Base séparée par Revendeur : la base est commune |
| **Accès administrateur** | Aucune interface d'administration sur le service central | Accès par clé, second facteur, liste nominative, deux personnes (avant l'ouverture) | — |
| **Traçabilité** | Dates, statut et nombre de téléchargements par Cadeau | Journal des actions (création, réémission, annulation, blocage), copié à part | Journal infalsifiable à ce jour |
| **Sauvegarde et reprise** | Base écrite de façon à résister à l'arrêt du programme | Sauvegarde chiffrée au moins quotidienne, trente jours, essai de restauration consigné (avant l'ouverture), puis chaque trimestre | Aucune sauvegarde ni reprise éprouvée à ce jour |
| **Surveillance** | Adresse de contrôle de fonctionnement | Alertes sur l'arrêt, le disque, les erreurs et les certificats (avant l'ouverture) | Aucune surveillance ; pas d'astreinte la nuit ni le week-end |
| **Développement** | Logiciel public ; langage protégeant la mémoire ; environ 1 930 tests automatisés à la dernière publication ; vérification des licences et des failles connues des dépendances | Mise à jour des dépendances et contrôle quotidien actif (avant l'ouverture) ; versions signées | Relecture par une équipe distincte |
| **Audit** | Revues internes automatisées | Correction de leurs constats ; test d'intrusion par un tiers [date À COMPLÉTER] | **Aucun audit par un tiers. Aucune certification.** |
| **Hébergement** | — | Union européenne, hébergeur [À COMPLÉTER] (avant l'ouverture) | Aucun hébergeur choisi |
| **Incidents** | — | Procédure écrite, alerte du Revendeur sous 48 heures en cas de violation de données, canal de signalement de failles (avant l'ouverture) | Procédure écrite à ce jour |
| **Accessibilité des pages** | Fonctionnent sans JavaScript ; code à saisir en alternative au QR code | Audit d'accessibilité [date À COMPLÉTER] | Aucun audit ; aucune conformité annoncée |

## Engagements qui accompagnent ce tableau

1. L'Exploitant ne présente jamais une mesure « prévue » comme présente.
2. Avant l'ouverture, il communique au Revendeur, à titre confidentiel, les défauts de sécurité importants
   qu'il connaît et n'a pas corrigés, avec leur date de correction.
3. Il corrige un défaut grave dès qu'il le peut et au plus tard sous [proposition : sept jours], ou suspend
   la fonction concernée.
4. Le Revendeur protège ses clés, son serveur de fichiers et les Codes qu'il conserve ; il n'enregistre pas
   l'adresse de provenance (« Referer ») sur ce serveur, car certaines liseuses y inscrivent le Code.

---

## Notes de rédaction

- Ce tableau vient de la lecture de la documentation du projet (`docs/OVERVIEW.md`, `docs/api.md`,
  `docs/STATUS.md`) et de l'étude juridique, non d'un contrôle sur une installation en service. Les tests
  n'ont pas été relancés pour l'écrire.
- Sécurité du traitement : RGPD, art. 32, relu sur cnil.fr le 27 décembre 2026.
- Phrases à ne pas employer : « conforme », « certifié », « audité », « hébergé en France », « chiffré »,
  « nous ne gardons qu'une empreinte du code » (sans la ligne sur le recalcul).
- L'étagère est un autre service, avec d'autres données ; elle n'est pas décrite ici. Voir le
  [document 07](07-conditions-etagere.md).
