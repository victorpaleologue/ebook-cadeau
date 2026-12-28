# eBook Cadeau — étude de droit français

> **Document de travail pour préparer la consultation d'un avocat ; ne constitue pas un conseil juridique.**
> Rédigé le 27 décembre 2026. Aucun avocat n'a relu ce texte. Les contrats réels des éditeurs,
> des distributeurs numériques et des revendeurs ne sont pas publics et n'ont pas été lus.
>
> **Mise à jour du même jour** : les constats sur le code (marque **[CODE]**, tableau B, parties D et E) ont été refaits
> sur la version 0.4 du service (`docs/api.md`), après le remaniement du cœur et de l'étagère. L'analyse juridique n'a pas
> changé. Les renvois `fichier:ligne` valent pour cette date et se décalent à chaque modification.
>
> **Depuis, version 0.5 (28 décembre 2026)** : sont corrigés la mention « Usage unique » (§ 8.4), la page « Vos données » et
> sa mention sur la carte (§ 6), l'absence de terme pour la fiche et le journal, la commande de l'exploitant pour un seul
> cadeau ou une couverture, l'interrupteur des fichiers de licence, et l'export de l'étagère. Les passages marqués
> **[CODE]** décrivent la version 0.4 ; l'état à jour est dans [le mode d'emploi des contrats](contrats/00-LISEZ-MOI.md).

## 0. Méthode, sources et limites

**Objet.** Dire ce qu'il faut, en droit français, pour qu'un éditeur, un distributeur numérique ou
un revendeur accepte le dispositif « eBook Cadeau » en faisant le moins de choses possible, sans
rien affirmer de faux. L'étude couvre les deux services du projet :

- **le cœur** (`crates/ebc-server`) : émet les codes, compose la carte, affiche la page du cadeau,
  renvoie l'appareil du bénéficiaire vers le partenaire ; il ne stocke aucun livre ;
- **les partenaires** : un **revendeur** de livres numériques (il vend, détient ses licences, ses
  protections, et délivre le fichier ou l'inscrit au compte du bénéficiaire), ou **l'étagère**
  (`crates/ebc-shelf`), service d'hébergement distinct où un auteur ou un éditeur dépose ses
  propres fichiers.

**Marquage des affirmations.**

| Marque | Sens |
|---|---|
| **[S]** | lu à la source pendant cette étude (EUR-Lex pour les règlements, directives et arrêts de la CJUE ; cnil.fr) |
| **[E]** | extrait de moteur de recherche ou source secondaire (cabinets, presse professionnelle, sites publics), non relu sur le texte officiel |
| **[M]** | de mémoire, non vérifié pendant cette étude |
| **(analyse)** | raisonnement propre à cette étude ; aucune autorité ne le confirme |
| **[CODE]** | constaté dans le dépôt, avec fichier et ligne |

**Limite principale.** Légifrance n'a pas pu être consulté (contrôle anti-robot, non contourné).
**Tous les numéros d'articles de lois et de codes français cités ci-dessous sont donc [E] ou [M]** et
doivent être relus sur Légifrance avant tout usage. Les textes européens cités [S] ont été lus en
français sur EUR-Lex ; pour la directive 2011/83/UE c'est la **version initiale** qui a été lue, non
la version consolidée (modifiée par les directives 2019/2161 et 2023/2673). Les arrêts *Svensson*
(C-466/12) et *GS Media* (C-160/15) n'ont pas pu être chargés : ils sont cités [M].

**Degré de certitude.** Élevé = texte clair ou jurisprudence constante. Moyen = lecture raisonnable,
non tranchée. Faible = question ouverte, à soumettre à un avocat.

## 0 bis. Synthèse

1. **Le modèle « revendeur » est juridiquement le plus simple.** Le revendeur vend une unité de plus,
   au prix public fixé par l'éditeur, et accomplit lui-même la première mise à disposition au profit
   du bénéficiaire. Il n'y a ni revente, ni transfert d'un exemplaire déjà acquis, donc aucune question
   d'épuisement. Le cœur n'accomplit pas d'acte sur le fichier **sauf dans un cas** : l'envoi vers
   une liseuse par courriel (« Send to Kindle »), où le fichier transite par sa mémoire (§ 2.4).
2. **Ce que personne ne peut affirmer sans lire les contrats** : qu'une vente « à offrir » entre dans
   les droits que chaque revendeur tient de chaque éditeur ou distributeur. C'est probable pour une
   remise sur le compte du bénéficiaire ; c'est moins sûr pour la remise « au porteur » d'un fichier
   sans compte (`partner_file`). La garantie doit venir du revendeur, par écrit.
3. **L'éditeur n'a, en principe, rien à signer** pour le texte du livre. Il n'a quelque chose à
   faire que s'il veut **sa couverture imprimée** sur la carte : une autorisation écrite, parce que
   l'impression d'une couverture sur un objet est une reproduction que le contrat de l'illustrateur
   ou du photographe ne couvre pas forcément. La carte typographique (titre et nom de l'auteur
   composés en texte) permet de s'en passer.
4. **Le prix unique du livre numérique n'est pas touché** tant que le livre est payé au prix public
   et que la carte imprimée n'est pas offerte gratuitement par le revendeur (risque de « vente à
   prime »). Le PDF à imprimer chez soi, gratuit, est à risque faible.
5. **Données personnelles** : en mode revendeur, le cœur est sous-traitant du revendeur (contrat de
   l'article 28 du RGPD à signer) et responsable de ses propres journaux de sécurité. Le code efface
   désormais les prénoms et le message, cadeau réclamé ou non, et affiche une page « Vos données ». Restent
   trois manques : cette page est incomplète et la carte ne la mentionne pas (article 14) ; une partie de la
   fiche du cadeau et le journal des opérations ne sont jamais effacés ; aucune procédure écrite de violation.
6. **Étagère** : c'est un hébergeur au sens du DSA, très probablement pas une « plateforme en ligne ».
   Le décret n° 2021-1362 **n'oblige pas à collecter** l'identité : il oblige à **conserver** ce que
   l'on collecte. Le code ne demande plus ni téléphone, ni date et lieu de naissance. Détail champ par
   champ au § 7.5.
7. **Consommation** : le revendeur doit recueillir, auprès de l'acheteur, l'accord exprès et la
   renonciation au droit de rétractation avant de délivrer le code ; à défaut l'acheteur peut se
   rétracter pendant quatorze jours même après que le bénéficiaire a téléchargé le livre.
8. **Continuité** : l'adresse imprimée sur chaque carte est celle du cœur. Si le cœur disparaît,
   toutes les cartes en circulation cessent de fonctionner. C'est le premier risque qu'un revendeur
   ou un éditeur lucide soulèvera ; la réponse est contractuelle et technique (§ 10.5).

---

## 1. Qualification de l'opération et autorisations

### 1.1 Ce que vend le revendeur

| Hypothèse | Appréciation | Certitude |
|---|---|---|
| Vente d'un exemplaire avec transfert de propriété | Non. La fourniture d'un livre numérique par téléchargement pour un usage permanent est une communication au public (mise à disposition), non une distribution d'exemplaire : CJUE, gde ch., 19 déc. 2019, *Tom Kabinet*, C-263/18, dispositif **[S]** | Élevée |
| Licence « transférable » acquise par l'acheteur puis cédée au bénéficiaire | Non, et il ne faut pas le présenter ainsi. L'acheteur ne reçoit jamais de copie ; rien n'est transféré d'une personne à une autre | Élevée (analyse) |
| Contrat de fourniture de contenu numérique conclu par l'acheteur **au profit d'un tiers** | Oui. L'acheteur paie ; le revendeur s'engage à fournir le contenu à la personne qui présentera le code. C'est une stipulation pour autrui (C. civ., art. 1205 à 1209 **[M]**) : le bénéficiaire tient un droit direct contre le revendeur ; la stipulation est révocable tant que le bénéficiaire ne l'a pas acceptée **[M]** | Moyenne à élevée (analyse ; aucune décision connue sur un livre numérique offert) |
| « Bon » (au sens de la TVA) | Le code peut être un bon à usage unique (§ 9). Cette qualification fiscale ne change pas la qualification civile | Moyenne |

**Conséquences pratiques.**

- Pour l'éditeur et l'auteur, **une vente à offrir est une vente à l'unité de plus**, au prix public,
  déclarée comme les autres. Elle n'ouvre aucun mode d'exploitation nouveau du texte (analyse,
  certitude moyenne à élevée).
- La licence d'utilisation est accordée **à celui qui réclame le livre**, aux conditions du revendeur.
  Les conditions générales du revendeur doivent le dire ; la plupart visent aujourd'hui « l'acheteur »
  ou « le client » **[M]**.
- Le code est un titre **au porteur** : celui qui tient la carte obtient le livre. Ni le cœur ni,
  en mode `partner_file`, le revendeur ne connaissent l'identité du bénéficiaire **[CODE]**
  (`docs/api.md` § 2 « Claim semantics » et § 4.5).

### 1.2 Le contrat d'édition (auteur ↔ éditeur)

- **Texte.** CPI, art. L132-17-1 à L132-17-8 **[M]**, issus de l'ordonnance n° 2014-1348 du
  12 novembre 2014 **[M]**, à la suite de l'accord-cadre du 21 mars 2013 entre le Conseil permanent
  des écrivains et le Syndicat national de l'édition **[M]** ; code des usages étendu par arrêté du
  10 décembre 2014 **[M]**. Points utiles : partie distincte du contrat pour le numérique ;
  obligation de publication et d'exploitation permanente et suivie sous forme numérique ;
  rémunération de l'auteur sur les recettes de la commercialisation numérique **[M]**.
- **Application.** Une vente à offrir au prix public produit la même recette qu'une vente ordinaire.
  L'auteur est rémunéré de la même façon. Aucun avenant au contrat d'édition n'est nécessaire pour
  le **texte** (analyse, certitude moyenne à élevée).
- **Réserve.** La règle de délimitation des cessions (CPI, art. L131-3 **[M]** : chaque droit cédé est
  délimité quant à son étendue, sa destination, son lieu et sa durée) joue pour la **couverture**
  (§ 4), pas pour la vente du texte.
- **Mesure attendue.** Auteur : aucune. Éditeur : aucune pour le texte.

### 1.3 Le contrat entre l'éditeur (ou son distributeur numérique) et le revendeur

**Ce qui existe en France** **[M]**, confirmé en termes généraux par des sources professionnelles **[E]**
(Syndicat de la librairie française, guide « Vendre des livres numériques » ; SNE, « Diffuser un livre
numérique » ; Livres Hebdo) :

| Schéma | Qui est le vendeur à l'égard de l'acheteur | Marge de manœuvre du revendeur |
|---|---|---|
| **Mandat** (C. civ., art. 1984 et s.) | L'éditeur ; le revendeur vend au nom et pour le compte de l'éditeur | Étroite : « le mandataire ne peut rien faire au-delà de ce qui est porté dans son mandat » (C. civ., art. 1989 **[M]**) |
| **Commission** (C. com., art. L132-1 **[M]**) | Le revendeur, en son nom mais pour le compte de l'éditeur | Définie par le contrat |
| **Achat-revente** avec remise | Le revendeur | La plus large, dans les limites de la licence accordée |

Dans les trois cas le prix public est fixé par l'éditeur (§ 3). Les conditions faites aux revendeurs
par les distributeurs numériques (Eden Livres, Immatériel, Numilog, les plates-formes des groupes)
**ne sont pas publiques** ; aucune n'a été lue. Tout ce qui suit est donc une grille de lecture, pas
un constat.

**Une vente « à offrir » excède-t-elle les droits habituels du revendeur ?**

| Point à vérifier dans le contrat | Pourquoi | Cas `reseller_redirect` (compte du bénéficiaire) | Cas `partner_file` (fichier au porteur) |
|---|---|---|---|
| Définition du « client » ou de l'« utilisateur final » | Si le contrat exige que le payeur soit l'utilisateur, le cadeau en sort | Probablement conforme : une vente, un compte, une protection attachée au compte | Même question |
| Mode de protection imposé (DRM, tatouage, données inscrites) | Le tatouage doit souvent identifier « l'acheteur » **[M]** | Inchangé | Le tatouage porte la référence de commande, pas l'identité du lecteur : à faire accepter |
| Nombre de téléchargements et d'appareils | Limites contractuelles fréquentes **[M]** | Celles du compte | Le code peut être présenté **5 fois** par défaut, de 1 à 10 au choix ; chaque présentation ouvre 15 minutes et au plus deux liens du revendeur **[CODE]** (`crates/ebc-server/src/config.rs:57`, `:568-571` ; `src/service.rs:1343-1351`). Le revendeur peut refuser chaque demande et décide combien de fois son lien sert ; le cœur ne peut pas garantir un seul appareil. Cinq réémissions possibles, qui remettent le compte à zéro |
| Remise à une personne non identifiée | Certains contrats exigent un compte client | Sans objet | **Point sensible** : aucun compte, la carte fait foi |
| Territoire | Droits acquis par territoire | Contrôle du compte par le revendeur | Aucun contrôle géographique au moment de la remise |
| Opérations promotionnelles soumises à accord préalable | Une offre « cadeau » peut y être assimilée | À vérifier | À vérifier |
| Date de déclaration de la vente | Achat ou réclamation ? | À fixer : à l'achat | Idem |
| Titre retiré de la vente entre l'achat et la réclamation | Le code déjà vendu doit rester honoré | À prévoir | À prévoir |

**Appréciation** (analyse). Pour une remise sur le compte du bénéficiaire, la vente à offrir est
vraisemblablement dans le périmètre ordinaire : c'est ce que pratiquent déjà plusieurs librairies en
ligne (les études du dépôt citent Amazon.fr et Decitre ; non revérifié ici ; une recherche du
27 déc. 2026 n'a rien trouvé de probant pour Fnac/Kobo ni 7switch **[E]**). Pour la remise d'un fichier
au porteur, **on ne peut pas présumer l'accord** : c'est une modalité de délivrance différente de
celle que la plupart des contrats décrivent. Certitude : moyenne dans le premier cas, faible dans le second.

### 1.4 Quelle autorisation, de qui, sous quelle forme minimale

| Situation | Autorisation nécessaire | Forme minimale | Peut-on se contenter d'un « opt-out » ? |
|---|---|---|---|
| Le contrat du revendeur couvre déjà la vente à un tiers bénéficiaire | Aucune nouvelle | Le revendeur le **déclare et le garantit** au cœur (clause du contrat cœur ↔ revendeur) | Sans objet |
| Le contrat est muet | Prudence : accord du distributeur numérique, qui agit pour ses éditeurs dans la limite de ses propres pouvoirs | **Lettre ou courriel d'accord d'une page**, visant le mode de remise, la protection, le territoire et la date de déclaration des ventes | **Non comme source de droit** : le silence ne vaut pas acceptation (C. civ., art. 1120 **[M]**). Une lettre d'information avec faculté d'exclure des titres n'est valable que si aucun droit nouveau n'est nécessaire ; elle sert alors de courtoisie et de preuve de bonne foi |
| Le contrat interdit ou encadre (accord préalable pour les opérations spéciales) | Accord exprès | Avenant ou lettre contresignée | Non |
| Revendeur mandataire | Accord du mandant sur toute modalité non décrite au mandat (C. civ., art. 1989) | Écrit | Non |
| Couverture imprimée sur la carte | Autorisation distincte de l'éditeur (§ 4) | Clause ou lettre ; peut être jointe à la précédente | Non |
| Étagère : l'auteur ou l'éditeur dépose son propre fichier | Aucune d'un tiers, s'il détient bien les droits numériques | Déclaration de droits horodatée, déjà recueillie **[CODE]** (`crates/ebc-shelf/src/service/upload.rs:299-306`) | Sans objet |

**Mesure attendue de chacun.**

- **Revendeur** : relire ses contrats (ou interroger son distributeur) ; garantir par écrit au cœur
  qu'il est autorisé pour chaque titre envoyé à l'API ; adapter ses conditions générales (le
  licencié est celui qui réclame ; sort du code non réclamé).
- **Distributeur numérique** : une réponse écrite, une fois, pour tout son catalogue ou avec une
  liste d'exclusions.
- **Éditeur** : rien pour le texte, sauf si son contrat de distribution réserve son accord.
- **Cœur** : ne jamais affirmer que « les contrats le permettent » ; exiger la garantie du revendeur ;
  offrir un moyen technique d'exclure un titre et d'annuler un cadeau (présents : blocage par ISBN ou
  préfixe, `docs/api.md` § 4.9 ; annulation et suspension, § 4.2 **[CODE]**). Un cadeau créé sans ISBN
  échappe au blocage.

---

## 2. Droit d'auteur : actes accomplis et responsabilité de chacun

### 2.1 Règles

- **Droits patrimoniaux** : représentation (CPI, art. L122-2) et reproduction (art. L122-3) ;
  toute exploitation sans consentement est illicite (art. L122-4) **[M]**. Directive 2001/29/CE,
  art. 2 et 3 **[M]**.
- **Pas d'épuisement pour le livre numérique.** *Tom Kabinet*, C-263/18 : « La fourniture au public
  par téléchargement, pour un usage permanent, d'un livre électronique relève de la notion de
  "communication au public" » **[S]**. La Cour relève que l'épuisement ne se pose pas pour les
  services en ligne (considérant 29 de la directive, cité au point reproduit dans l'arrêt) **[S]**,
  et tient compte du nombre de personnes pouvant accéder à l'œuvre successivement ainsi que de
  l'absence de mesure technique garantissant qu'une seule copie est utilisée **[S]** (points relatifs
  au « public », vers la fin de l'arrêt ; numéros de points non relevés).
- **Liens.** *Svensson*, C-466/12, 13 févr. 2014 : un lien vers une œuvre librement accessible avec
  l'autorisation du titulaire ne touche pas un public nouveau **[M]**. *GS Media*, C-160/15,
  8 sept. 2016 : un lien vers un contenu publié sans autorisation est une communication au public si
  celui qui le pose savait ou devait savoir ; la connaissance est présumée lorsqu'il agit dans un
  but lucratif **[M]**. *VG Bild-Kunst*, C-392/19, 9 mars 2021 : est une communication au public
  l'incorporation d'une œuvre par transclusion « lorsque cette incorporation contourne des mesures
  de protection […] adoptées ou imposées par ce titulaire » **[S]**.
- **Exploitant d'un service en ligne.** *YouTube et Cyando*, C-682/18 et C-683/18, 22 juin 2021 :
  l'exploitant d'une plate-forme de partage ou d'hébergement « n'effectue pas une "communication au
  public" […] à moins qu'il ne contribue, au-delà de la simple mise à disposition de la plateforme, à
  donner au public accès à de tels contenus en violation du droit d'auteur » ; tel est le cas s'il a
  concrètement connaissance d'une mise à disposition illicite et ne la retire pas promptement, s'il
  ne met pas en œuvre « les mesures techniques appropriées qu'il est permis d'attendre d'un opérateur
  normalement diligent » alors qu'il sait que son service est utilisé ainsi, ou s'il fournit « des
  outils destinés spécifiquement au partage illicite » ou promeut ce partage **[S]**. L'exonération
  d'hébergeur est une question **distincte** : elle vaut « pourvu que cet exploitant ne joue pas un
  rôle actif de nature à lui conférer une connaissance ou un contrôle des contenus » **[S]**.
- **Textes français d'appoint** **[M]** : CPI, art. L335-2-1 (édition ou mise à disposition d'un
  logiciel « manifestement destiné à la mise à disposition du public non autorisée » d'œuvres ;
  trois ans et 300 000 €) ; art. L336-1 (mesures ordonnées par le juge lorsqu'un logiciel est
  principalement utilisé pour la mise à disposition illicite) ; art. L336-2 (le juge peut ordonner
  « toutes mesures propres à prévenir ou à faire cesser » une atteinte « à l'encontre de toute
  personne susceptible de contribuer à y remédier », **sans faute de cette personne**) ; complicité
  par fourniture de moyens (C. pén., art. 121-7), qui suppose l'intention.

### 2.2 Application au revendeur

Le revendeur accomplit la reproduction (copie tatouée ou licence DRM) et la mise à disposition. Il
agit dans les limites de sa licence. S'il les dépasse, il est contrefacteur ; le cœur n'en devient
pas pour autant l'auteur de l'acte. Certitude : élevée.

### 2.3 Application au cœur — redirection vers le partenaire

Le cœur reçoit le code, demande au partenaire un lien de téléchargement de courte durée par une
requête signée, puis redirige l'appareil vers ce lien, sans suivre lui-même de redirection ni
relayer le fichier **[CODE]** (`crates/ebc-server/src/service.rs:1234-1297`, `:1313-1366` ; `docs/api.md` § 4.5).

- Le lien n'est pas un lien vers un contenu librement accessible : c'est un accès **restreint**,
  ouvert **par le partenaire lui-même** pour chaque réclamation. Il n'y a pas de contournement
  d'une mesure de protection au sens de *VG Bild-Kunst* : la mesure (lien signé, éphémère) est
  mise en œuvre conformément à la volonté de celui qui la gère (analyse).
- Lorsque le partenaire est autorisé, il n'y a aucune atteinte ; la question d'un acte propre du
  cœur ne se pose pas. Certitude : élevée.
- Lorsque le partenaire **n'est pas** autorisé (revendeur hors licence, déposant de l'étagère qui a
  menti), le cœur est un intermédiaire à but lucratif qui connaît le titre (il compose la carte avec
  le titre, l'auteur et l'ISBN). La logique de *GS Media* (présomption de connaissance du lien posé
  dans un but lucratif) et celle de *Cyando* (diligences attendues) peuvent lui être opposées
  (analyse, certitude faible : aucune décision ne porte sur un tel montage).
  **Parades réelles** : garantie contractuelle du partenaire ; agrément des partenaires un par un
  (aucune création de cadeau sans signature d'un partenaire enregistré **[CODE]**,
  `crates/ebc-server/src/routes/partner.rs:89-140`) ; suspension réversible ou annulation d'un code sur
  notification ; conservation des preuves (journal chaîné, signature propre au partenaire en option).
- **Injonction sans faute** (CPI, art. L336-2) : un ayant droit peut demander au juge d'ordonner au
  cœur de désactiver des codes, même si le cœur n'a rien à se reprocher. Le cœur doit donc pouvoir
  exécuter vite. Il le peut **par titre** (`EBC_BLOCKLIST`, relue chaque minute, `crates/ebc-server/src/state.rs:231-240`
  **[CODE]**) ; **pour un cadeau précis ou sans ISBN, il doit passer par le partenaire**, faute de commande propre.

### 2.4 Application au cœur — l'envoi vers une liseuse par courriel

**Point à ne pas passer sous silence.** Pour « Send to Kindle », le cœur télécharge lui-même le
fichier depuis le lien du partenaire, le garde en mémoire (50 Mo au plus par défaut), le joint à un
courriel et l'envoie ; rien n'est écrit sur disque **[CODE]** (`crates/ebc-server/src/service.rs:1371-1421`,
`crates/ebc-server/src/routes/recipient.rs:601-717`, `docs/api.md` § 4.5). Ce mode est fermé par défaut et s'ouvre
partenaire par partenaire (`crates/ebc-server/src/config.rs:56`, `src/routes/recipient.rs:226-231` **[CODE]**).

- Le cœur accomplit alors une **reproduction provisoire** et une **transmission**. L'exception de
  reproduction provisoire (CPI, art. L122-5, 6° **[M]** ; directive 2001/29, art. 5 § 1) vise la copie
  transitoire, partie intégrante d'un procédé technique, permettant une transmission entre tiers par
  un intermédiaire, sans valeur économique propre. Elle est plausible ici, non certaine (analyse).
- Le régime du « simple transport » (DSA, art. 4 **[S]** : transmission d'informations fournies par un
  destinataire du service, sans en être à l'origine, sans sélectionner le destinataire ni modifier
  l'information) est également plausible ; il n'a pas été conçu pour ce cas (analyse).
- **Mesure attendue.** Le contrat cœur ↔ revendeur doit **autoriser expressément** le cœur à agir
  comme prestataire technique de remise pour ce mode, pour des fichiers sans DRM seulement, sans
  conversion ni modification, et le revendeur doit vérifier que sa propre licence admet un tel
  prestataire. À défaut, le mode reste fermé pour ce revendeur. Le fichier passe aussi par le
  relais SMTP du cœur et par les serveurs du fabricant de la liseuse.
- **Conséquence sur le discours** : « le cœur ne stocke jamais de livre » est exact ; « le cœur ne
  voit jamais le fichier » est **faux** dès que ce mode est actif (§ D).

### 2.5 Application au cœur — la couverture et la carte

Le cœur **compose lui-même** la carte et y reproduit la couverture fournie par le partenaire
**[CODE]** (`crates/ebc-server/src/routes/partner.rs:403`, `crates/ebc-server/src/card/composer.rs:84-92`, `:145-154`).
Il la montre aussi en vignette dans le catalogue servi à certaines liseuses, **sans vérifier la base de droits
déclarée** (`crates/ebc-server/src/routes/files.rs:273-293` **[CODE]**).
C'est un acte de reproduction accompli par le cœur, pour le compte du partenaire. Le cœur n'est pas
ici un hébergeur passif : l'exonération de l'article 6 du DSA ne couvre pas ce qu'il fabrique
lui-même (analyse, certitude moyenne à élevée ; même conclusion que `docs/research/07`). Voir § 4.

### 2.6 Application à l'étagère

L'étagère stocke des fichiers à la demande des déposants : c'est un hébergeur (§ 7). Elle ne
communique pas elle-même au public si elle ne contribue pas, au-delà du stockage, à une mise à
disposition illicite (*Cyando* **[S]**). Les éléments favorables constatés dans le code : aucun
catalogue ni recherche ; déclaration de droits obligatoire ; refus des fichiers sous DRM ; liste de
blocage par empreinte, ISBN et préfixe ; mécanisme de notification ; suspension des récidivistes ; texte
des pages qui exclut le dépôt d'un livre acheté ; **examen par une personne, avant tout cadeau, des dépôts dont
l'ISBN n'est pas confirmé, qui portent une trace connue de librairie ou qui sont hébergés par un autre compte**
**[CODE]** (`crates/ebc-shelf/README.md`, « Uploads » et « Legal duties » ; `crates/ebc-shelf/src/service/upload.rs:149-184`,
`:201` ; `crates/ebc-shelf/src/service/notices.rs:217`, `:350`).
Élément défavorable : l'étagère connaît le titre et l'ISBN de chaque fichier ; pour un titre du
commerce déposé par quelqu'un qui n'en est manifestement pas l'éditeur, l'ignorance sera difficile à
plaider (analyse) ; l'examen rend même cette connaissance certaine. Il doit donc être fait sérieusement. Ses limites :
aucun registre officiel des préfixes n'est consulté ; les traces de librairie sont un indice, non essayé sur de vrais
fichiers et muet sur les PDF ; en mode `own`, le déposant s'examine lui-même.

### 2.7 Mesures attendues

| Acteur | Mesure |
|---|---|
| Cœur | Garantie écrite de chaque partenaire ; agrément individuel ; annulation sur notification ; autorisation expresse pour l'envoi par courriel ; ne décrire nulle part le service comme un moyen de « transmettre », « prêter » ou « revendre » un livre acheté |
| Revendeur | Rester dans sa licence ; vérifier que le recours à un prestataire technique de remise est permis |
| Étagère | Voir § 7 ; vérifier qui dépose et rapprocher l'ISBN d'un registre de ses titulaires avant d'inviter des inconnus en mode `multi` |
| Éditeur | Aucune. Il dispose d'un formulaire de notification sur l'étagère et sur le cœur |

---

## 3. Prix unique du livre numérique

### 3.1 Règles

Loi n° 2011-590 du 26 mai 2011 relative au prix du livre numérique :

- art. 2 : l'éditeur établi en France fixe un prix de vente au public pour toute offre à l'unité ou
  groupée ; ce prix peut différer selon le contenu de l'offre et ses modalités d'accès ou d'usage **[M]** ;
- art. 3 : « Le prix de vente […] s'impose aux personnes proposant des offres de livres numériques
  aux acheteurs situés en France » **[E]** (texte confirmé par extrait ; le ministère de la Culture
  précise : quel que soit le lieu d'établissement du vendeur **[E]**) ;
- art. 4 : les ventes à primes de livres numériques ne sont permises que si elles sont proposées par
  l'éditeur, simultanément et dans les mêmes conditions, à l'ensemble des revendeurs **[M]**
  (texte non retrouvé pendant cette étude ; à lire sur Légifrance) ;
- art. 5 : la remise commerciale de l'éditeur tient compte de la qualité des services rendus par le
  détaillant **[M]** ;
- décret n° 2011-1499 du 10 novembre 2011 (définition du contenu de l'offre, des modalités d'accès
  et d'usage) **[M]** ; décret n° 2012-146 du 30 janvier 2012 (contravention de 3ᵉ classe) **[M]**.

**Il n'existe pas, pour le livre numérique, de rabais de 5 %** : le prix est à la fois plancher et
plafond **[M]**.

**Médiateur du livre** : institué par la loi n° 2014-344 du 17 mars 2014 **[M]** ; conciliation
préalable aux actions fondées sur les lois de 1981 et 2011 ; la loi n° 2021-1901 du 30 décembre 2021
a inscrit cette conciliation dans la loi de 2011 **[E]**. Seul avis trouvé sur le numérique : celui du
9 février 2015 sur les abonnements à accès illimité **[E]**. **Aucune position connue** du médiateur,
du ministère ou d'un juge sur un cadeau, une carte ou un emballage accompagnant un livre numérique.

**Loi « Darcos »** n° 2021-1901 et arrêté du 4 avril 2023 : frais de livraison minimaux de 3 € pour
les commandes de **livres imprimés neufs** de moins de 35 € ; validée, selon les études du dépôt, par
la CJUE (C-366/24, 18 déc. 2025) puis le Conseil d'État (13 mai 2026) **[E, repris de `docs/research/09` § 5.4, non relu]**.

### 3.2 Application

| Question | Réponse | Certitude |
|---|---|---|
| Le fait d'offrir change-t-il le prix dû ? | Non. L'acheteur paie le prix public ; la loi ne s'intéresse pas à l'identité du lecteur | Élevée |
| La commission du cœur, payée par le revendeur | Sans effet sur le prix public ; c'est une charge du revendeur, prélevée sur sa marge | Élevée |
| PDF de la carte, gratuit, à imprimer chez soi | Présentation du code délivré, sans valeur marchande propre ; comparable à un emballage cadeau | Moyenne (analyse) ; risque faible |
| Carte **imprimée et postée gratuitement** par le revendeur | Objet de valeur remis gratuitement à l'occasion de la vente : risque de **vente à prime** (art. 4), sauf offre de l'éditeur à tous les revendeurs | Moyenne ; risque moyen à élevé |
| Carte imprimée **payante**, en option, ligne distincte, à un prix au moins égal à son coût | Prestation distincte demandée par l'acheteur ; une prime est gratuite par définition | Moyenne ; risque faible |
| Carte payante **obligatoire** pour pouvoir offrir | L'acheteur paierait plus que le prix public pour obtenir le livre : à éviter ; garder une voie gratuite | Moyenne |
| Remise, bon de réduction, points de fidélité imputés sur le livre | Interdit | Élevée |
| Frais de port de la carte | La loi Darcos vise les livres imprimés ; la carte n'est pas un livre. Port libre | Élevée |
| L'éditeur veut un prix « offre cadeau » différent | Il le peut (art. 2), à condition que ce prix s'impose à tous | Moyenne |
| Étagère : un auteur donne des codes | Pas de vente, donc pas de prix à respecter. S'il **vend**, il est éditeur au sens de la loi et doit pratiquer partout le même prix | Moyenne |

### 3.3 Mesures attendues

- **Revendeur** : ligne « livre » au prix public, intangible ; carte imprimée en option non précochée,
  facturée à part, au-dessus de son coût ; aucune promotion sur la ligne « livre ».
- **Cœur** : ne jamais vendre le livre ; facturer son service au revendeur ; ne pas proposer au
  revendeur une carte imprimée « offerte » sans l'alerter sur l'article 4.
- **Éditeur** : rien. S'il souhaite que la carte imprimée soit offerte, il doit le proposer lui-même
  à tous ses revendeurs dans les mêmes conditions.
- **À soumettre à un avocat ou au médiateur du livre** : la qualification du PDF gratuit et celle
  d'une carte payante vendue en dessous de son coût.

---

## 4. La couverture imprimée sur la carte

### 4.1 Règles

- Une couverture réunit souvent plusieurs œuvres : illustration ou photographie, création graphique,
  parfois un lettrage. Leurs auteurs (illustrateur, photographe, graphiste, agence d'images) cèdent à
  l'éditeur des droits **délimités** (CPI, art. L131-3 **[M]**) : en pratique la couverture du livre
  et la promotion du livre ; les licences d'agences d'images sont souvent plus étroites encore **[M]**.
- Droit moral (CPI, art. L121-1 **[M]**) : paternité (crédit) et respect de l'œuvre (pas de
  recadrage, de retouche, de prolongement sur le dos sans accord). Perpétuel, inaliénable.
- Imprimer la couverture sur une carte est une **reproduction sur un support nouveau** (art. L122-3).
  L'exception de courte citation ne couvre pas la reproduction intégrale d'une œuvre graphique **[M]**.
- Titres : CPI, art. L112-4 **[M]** — le titre original est protégé comme l'œuvre ; même sans
  originalité, nul ne peut l'utiliser pour individualiser une œuvre du même genre dans des conditions
  créant une confusion.
- Marques : l'usage d'une marque comme **référence nécessaire** pour désigner le produit du titulaire
  est admis s'il est conforme aux usages honnêtes (CPI, art. L713-6 **[M]**). Le logo est un signe
  figuratif et souvent une œuvre : il n'entre pas dans cette tolérance.

### 4.2 Application

| Élément imprimé | Autorisation nécessaire ? | Certitude |
|---|---|---|
| **Titre** du livre, pour désigner ce livre | Non. On ne reprend pas le titre pour une autre œuvre ; on nomme l'œuvre offerte | Élevée |
| **Nom de l'auteur**, pour désigner l'auteur de ce livre | Non | Élevée |
| **Nom de l'éditeur** en texte (« publié par … ») | Non, s'il n'est suggéré aucun partenariat et qu'aucun logo n'est repris | Moyenne à élevée |
| **Logo** de l'éditeur ou de la collection | Oui | Élevée |
| **Couverture** (image) | **Oui.** De l'éditeur, qui doit lui-même vérifier qu'il tient de l'illustrateur, du photographe ou de l'agence le droit de l'autoriser | Élevée sur le principe ; moyenne sur l'étendue de ce que l'éditeur peut déjà autoriser |
| Couverture, au titre de la « promotion du livre » sans autre autorisation | Soutenable (la carte accompagne une vente du livre) mais **non sûr** : la carte est un objet remis à un client, pas une publicité ; les contrats d'illustration visent rarement ce support | Faible à moyenne |
| **Texte de quatrième de couverture**, résumé | Oui (œuvre protégée) ; ne pas l'imprimer par défaut | Élevée |
| Mise en page imitant une collection reconnaissable (maquette, couleurs, filets) | À proscrire : risque de parasitisme (C. civ., art. 1240) et d'atteinte à la marque | Moyenne |

**La carte typographique** (titre et auteur composés dans des polices libres, dos de 10 mm composé
de même) est donc la solution qui **ne demande rien à personne**. C'est le comportement par défaut
du logiciel : sans base de droits déclarée, la couverture n'est pas transmise au compositeur
**[CODE]** (`crates/ebc-server/src/card/composer.rs:84-92`, `:145-151`). Sa limite : elle ne doit pas
singer la maquette d'une collection.

### 4.3 Forme minimale de l'autorisation « couverture »

Une clause ou une lettre d'une page, de l'éditeur (ou du distributeur s'il en a le pouvoir), disant :
(1) l'éditeur autorise la reproduction de la couverture, sans modification ni recadrage, avec le
crédit qu'il indique, sur une carte accompagnant la vente du livre numérique, imprimée par
l'acheteur ou par un imprimeur ; (2) il déclare détenir ce droit pour les titres concernés ou
fournit la liste des titres exclus ; (3) durée, territoire, retrait possible titre par titre.
Les moyens techniques correspondants existent : base de droits (`cover_rights`), crédit imprimé (`cover_credit`,
200 caractères) et retrait par ISBN (`docs/api.md` § 4.2 et § 4.9 **[CODE]**), tous à la main du revendeur.

### 4.4 Mesures attendues

| Acteur | Mesure |
|---|---|
| Éditeur | **Seulement s'il veut sa couverture sur la carte** : l'autorisation ci-dessus, après vérification de sa propre chaîne de droits. Sinon : rien |
| Revendeur | Ne transmettre une couverture qu'avec une base de droits ; la déclarer à l'API |
| Cœur | Carte typographique par défaut ; pas de recadrage ; crédit imprimé ; retrait sur demande ; aucun logo ni maquette de collection |
| Illustrateur, photographe | Aucune ; leur protection est l'obligation faite à l'éditeur de vérifier |

---

## 5. Mesures techniques de protection et tatouage

### 5.1 Règles

- CPI, art. L331-5 **[M]** : protection des « mesures techniques efficaces » destinées à empêcher ou
  limiter les utilisations non autorisées. Art. L331-11 **[M]** : protection des informations sous
  forme électronique relatives au régime des droits — catégorie dont relève un tatouage numérique.
- Sanctions : art. L335-3-1 (atteinte à une mesure technique : 3 750 € ; fourniture de moyens : six
  mois et 30 000 €) et art. L335-3-2 (suppression ou modification d'une information sur le régime des
  droits) **[M ; montants concordants avec la vérification interne de `docs/research/09`]**.
- La régulation des mesures techniques relève de l'ARCOM depuis la fusion du CSA et de la HADOPI
  (loi n° 2021-1382 du 25 octobre 2021) **[M]** ; la numérotation des articles L331-5 et suivants a
  été remaniée à cette occasion et **doit être relue**.

### 5.2 Application

| Acteur | Situation | Mesure attendue |
|---|---|---|
| Cœur | Ne pose, ne lit, ne retire aucune protection. En redirection, il ne voit pas le fichier. En envoi par courriel, il transmet le fichier à l'identique après contrôle de taille et d'empreinte | S'interdire par contrat toute conversion ou modification du fichier ; n'offrir l'envoi par courriel que pour des fichiers sans DRM |
| Revendeur | Pose le DRM ou le tatouage, au moment de la réclamation (`docs/api.md` § 4.5, « Watermarks ») | Vérifier que la protection exigée par l'éditeur est bien appliquée à la copie remise au bénéficiaire |
| Étagère | Refuse les fichiers sous DRM (Adobe, LCP, PDF chiffré) **[CODE]** (README, « Uploads ») ; n'en ajoute pas ; sert le fichier à l'identique, sauf si le déposant demande, livre par livre, que chaque EPUB porte le numéro de son cadeau (`crates/ebc-shelf/src/service/links.rs:105-144`) | Ne pas présenter ce numéro comme une protection ; il désigne un cadeau, non une personne |
| Éditeur | — | Aucune |

### 5.3 Données de l'acheteur dans le tatouage

- Un tatouage qui contient un nom, une adresse électronique ou un numéro de commande est une
  **donnée personnelle** (identification directe ou indirecte : RGPD, art. 4, point 1 **[M]**).
- Dans un cadeau, le fichier est utilisé par le bénéficiaire mais marqué au nom ou à la commande de
  **l'acheteur**. Si le fichier fuit, c'est l'acheteur qui est désigné alors qu'il n'a jamais détenu
  la copie. C'est un problème de loyauté et d'exactitude (RGPD, art. 5 § 1, a) et d) **[M]**) et un
  risque civil pour l'acheteur (analyse).
- **Mesures** : le revendeur informe l'acheteur, avant la commande, de ce qui sera inscrit dans le
  fichier ; il inscrit de préférence un **identifiant de cadeau** opaque plutôt que le nom de
  l'acheteur ; il ne présume pas que le détenteur de la copie est l'acheteur. Le cœur ne transmet au
  revendeur que l'identifiant du cadeau, la référence de commande, le numéro de la présentation et l'heure —
  jamais l'identité du bénéficiaire, qu'il ignore **[CODE]** (`docs/api.md` § 4.5). Il ne pose aucune marque et ne
  vérifie pas que le revendeur en pose une.
- Le tatouage n'empêche pas la copie ; il dissuade. Ne pas le présenter comme une protection
  équivalente à un DRM.

---

## 6. RGPD et loi Informatique et Libertés

### 6.1 Qualification des rôles

**Règles.** Responsable du traitement : celui qui détermine les finalités et les moyens (RGPD,
art. 4, point 7 **[M]**). Sous-traitant : celui qui traite pour le compte du responsable, sur
instruction documentée, en vertu d'un contrat écrit (art. 28 § 3 et § 9 **[S]**). Le sous-traitant
qui détermine lui-même finalités et moyens « est considéré comme un responsable du traitement pour
ce qui concerne ce traitement » (art. 28 § 10 **[S]**). Responsables conjoints : ceux qui
« déterminent conjointement les finalités et les moyens » ; ils répartissent leurs obligations par
un accord dont les grandes lignes sont mises à la disposition des personnes, lesquelles peuvent agir
contre chacun (art. 26 **[S]**). La CJUE a une conception large de la responsabilité conjointe
(*Wirtschaftsakademie*, C-210/16 ; *Fashion ID*, C-40/17) **[M]**.

| Traitement | Revendeur | Cœur | Certitude |
|---|---|---|---|
| Création du cadeau, composition de la carte, page du cadeau, remise (prénoms, message, titre, référence de commande) | **Responsable** : il décide d'offrir cette option à ses clients et choisit le cœur | **Sous-traitant** | Moyenne à élevée, si le contrat est conforme à la réalité |
| Commande d'impression (nom et adresse postale du destinataire) | Responsable | Sous-traitant ; l'imprimeur est sous-traitant ultérieur (art. 28 § 2 et § 4 **[S]**) | Idem |
| Journaux de sécurité, limitation de débit, lutte contre la fraude aux codes | — | **Responsable** pour son propre compte | Élevée |
| Facturation, gestion des contacts du revendeur | Responsable des siens | Responsable des siens | Élevée |
| Statistiques d'usage que le cœur ferait pour lui-même | — | Responsable ; s'il réutilise des données de cadeaux à ses propres fins, il sort du rôle de sous-traitant | Élevée |

**Ce qui fragilise la qualification de sous-traitant** (analyse) : le cœur fixe lui-même les durées
par défaut, la présentation des pages, les modes de remise ; les pages sont à son nom et sur son
domaine ; le bénéficiaire n'a de rapport qu'avec lui avant d'être renvoyé au revendeur. Un service
standard peut rester sous-traitant si le client en accepte les caractéristiques et garde la décision
sur les finalités (lignes directrices 07/2020 du CEPD **[M]**), mais une autorité pourrait retenir
une **responsabilité conjointe**. Il faut choisir et l'écrire ; le choix prudent est : sous-traitance,
avec une liste limitative des traitements que le cœur fait pour son propre compte.

**Mode étagère.** L'exploitant de l'étagère est responsable des données des déposants et des
notifiants. Pour les prénoms et le message saisis par un déposant professionnel, l'étagère agit pour
le compte de celui-ci et le cœur est sous-traitant ultérieur ; si le cœur et l'étagère ont le même
exploitant, celui-ci cumule les rôles (analyse, certitude moyenne).

### 6.2 Contenu du contrat de sous-traitance (art. 28 § 3 **[S]**)

Le contrat définit l'objet, la durée, la nature et la finalité du traitement, le type de données et
les catégories de personnes, et prévoit que le sous-traitant : a) ne traite que sur instruction
documentée, y compris pour les transferts hors de l'Union ; b) impose la confidentialité aux
personnes autorisées ; c) prend les mesures de l'article 32 ; d) ne recrute un autre sous-traitant
qu'avec autorisation écrite, spécifique ou générale, et lui impose les mêmes obligations ; e) aide le
responsable à répondre aux demandes des personnes ; f) l'aide pour les articles 32 à 36 (sécurité,
violations, analyse d'impact) ; g) supprime ou restitue les données en fin de prestation ; h) met à
disposition les informations nécessaires et permet les audits ; il signale toute instruction qu'il
estime illicite. Forme écrite, y compris électronique (§ 9).

**À préparer par le cœur, pour que le revendeur n'ait qu'à signer** : une annexe décrivant les
données (prénoms, message, titre, ISBN, référence de commande, adresse postale en cas d'impression),
les durées, la liste des sous-traitants ultérieurs (hébergeur, relais de courriel, imprimeur) avec
leur pays, les mesures de sécurité, le délai d'alerte en cas de violation, la procédure de
restitution. Les clauses contractuelles types de la Commission pour l'article 28 peuvent servir de
base (art. 28 § 6 et § 7 **[S]**).

### 6.3 Information des personnes

- **Acheteur** : informé par le revendeur lors de la commande (art. 13 **[M]**), y compris de
  l'existence du cœur comme destinataire.
- **Bénéficiaire** : ses données (prénom, éventuellement adresse postale) ne sont pas collectées
  auprès de lui. L'article 14 impose de l'informer, au plus tard lors de la première communication
  avec lui (§ 3, b) **[M pour ce paragraphe]**). Les exceptions de l'article 14 § 5 (la personne
  dispose déjà des informations ; information impossible ou efforts disproportionnés) **[S]** ne
  sont pas nécessaires ici : la **page du cadeau** est la première communication et peut porter
  l'information ; la carte peut porter une ligne et l'adresse de la notice.
- **Constat** : chaque page de cadeau renvoie vers une page « Vos données » qui nomme le revendeur comme
  responsable, son contact, les finalités, les durées et les droits **[CODE]**
  (`crates/ebc-server/src/pages.rs:467` ; `src/routes/legal.rs:44-89` ; `src/legal.rs:46-140`). **À compléter** : adresse
  du responsable et délégué éventuel, référence de commande et sa durée, destinataires, prestataires. La carte
  imprimée n'en porte pas la mention. Texte non relu par un avocat.
- Base juridique (analyse) : exécution du contrat pour l'acheteur (art. 6 § 1, b) ; intérêt légitime
  de l'acheteur et du revendeur à remettre le cadeau, pour le bénéficiaire (art. 6 § 1, f). Aucun
  consentement n'est nécessaire, donc aucune case à cocher ; le droit d'opposition doit être ouvert.

### 6.4 Durées de conservation

Chemins sans préfixe : relatifs à `crates/ebc-server/`.

| Donnée | Durée dans le code | Appréciation |
|---|---|---|
| Prénoms et message d'un cadeau réclamé | Supprimés 12 mois après la première réclamation **[CODE]** (`crates/ebc-server/src/config.rs:549` ; `src/store.rs:302-307`, `:677-682`) | Défendable ; à justifier dans le registre (réaffichage de la page lors d'un nouveau téléchargement). Une durée plus courte serait plus facile à défendre |
| Cadeau **jamais réclamé** | Prénoms et message supprimés 24 mois après la création ; le code reste valable **[CODE]** (`src/config.rs:550` ; `src/store.rs:305`) | Corrigé. Durée à justifier dans le registre |
| Cadeau annulé ou expiré | Prénoms et message supprimés aussitôt à l'annulation, 30 jours après l'expiration ; couverture effacée de même **[CODE]** (`src/service.rs:759-787` ; `src/store.rs:692-698`) | Correct |
| Opposition ou demande d'effacement | Suppression immédiate sans annuler le cadeau **[CODE]** (`src/service.rs:822-845`) ; pas de correction d'un prénom | Correct pour l'effacement et l'opposition ; la rectification se fait en effaçant ou en recréant le cadeau |
| Carte (PDF) envoyée pour l'impression | Supprimée quand l'imprimeur accepte, sinon à 30 jours **[CODE]** (`src/config.rs:551` ; `src/store.rs:670-676`) | Correct |
| Référence de commande | Supprimée 730 jours après l'annulation, l'expiration, l'épuisement du code ou l'ajout à un compte **[CODE]** (`src/config.rs:552` ; `src/store.rs:290-297`, `:685-691`) ; sans terme tant que le code sert | Durée à choisir : deux ans est un réglage par défaut, plus court que l'engagement de cinq ans proposé au revendeur |
| Reste de la fiche (numéro, ISBN, dates, statut, prix, empreintes) et journal des opérations | **Jamais effacés par le logiciel** **[CODE]** (`src/store.rs:656-703` ; `src/audit.rs:5-9`) | Données pseudonymes tant qu'un tiers peut les relier : **fixer un terme** (RGPD, art. 5 § 1, e) **[M]**) |
| Effacements à date fixe après un saut d'horloge ou un arrêt de plus de deux jours | Reportés de sept jours ; les pages cessent d'afficher les prénoms à l'échéance **[CODE]** (`src/store.rs:446-451`, `:627-647` ; `src/service.rs:735-740`) | Précaution défendable, à écrire dans le registre et l'annexe |
| Signalements reçus par le cœur | Effacés après 12 mois **[CODE]** (`src/store.rs:453`, `:663`) | À motiver ; l'étagère garde les siens cinq ans |
| Adresses de courriel d'envoi vers une liseuse | Non conservées ; la date d'envoi reste un jour dans la fiche (`src/store.rs:669`), puis au journal **[CODE]** | Correct |
| Référence de compte communiquée par le revendeur | Conservée sous forme d'empreinte à clé **[CODE]** (`src/routes/partner.rs:692-699`) | Correct ; sans terme, comme le reste de la fiche |
| Journaux techniques | Chemins expurgés des codes et jetons ; chaîne de requête non journalisée ; pas d'adresse IP **[CODE]** (`src/routes/mod.rs:112-119`, `:126-145`) | Le serveur placé devant l'application tient les siens. Fixer une durée : la CNIL recommande « une durée comprise entre six mois et un an » pour la journalisation, jusqu'à trois ans « dans les cas les plus courants » lorsqu'un contrôle interne le justifie **[S]** (cnil.fr, recommandation relative aux mesures de journalisation) |
| Étagère | Voir § 7.5 | — |

### 6.5 Ce que révèle le choix d'un livre

Un titre associé à un prénom, parfois à une adresse postale, peut révéler par déduction la santé, la
religion, les opinions politiques ou l'orientation sexuelle. La CJUE retient que des données
permettant de déduire une information sensible relèvent de l'article 9 (C-184/20, 1ᵉʳ août 2022 ;
C-252/21, 4 juillet 2023) **[M]**. La portée de cette jurisprudence pour un libraire n'est pas
tranchée ; la CNIL ne traite pas, à notre connaissance, tout fichier de librairie comme un traitement
de données sensibles **[M]**. Certitude : faible.

**Mesures proportionnées** : aucun profilage ni statistique par titre et par personne ; aucun usage
publicitaire ; prénoms plutôt que noms complets ; page du cadeau accessible au seul porteur du code ;
pli fermé pour l'envoi postal ; durées courtes ; mention dans le registre. Le cœur ne pose ni
cookie ni traceur sur les pages du cadeau (`docs/OVERVIEW.md` § 2) ; l'étagère pose un cookie de
session et un cookie de langue, exemptés de consentement car strictement nécessaires (loi du
6 janvier 1978, art. 82 **[M]**).

### 6.6 Sécurité (art. 32), violations (art. 33 et 34), registre (art. 30)

| Obligation | État | Reste à faire |
|---|---|---|
| Mesures techniques appropriées (art. 32 **[M]**) | Codes conservés sous forme d'empreinte HMAC **[CODE]** (`crates/ebc-server/src/codes.rs:13`) ; demandes des partenaires signées et à usage unique, clé propre en option (`crates/ebc-partner/src/message.rs`, `crates/ebc-server/src/routes/partner.rs:89-140`) ; limitation de débit (`src/rate.rs`) ; journaux expurgés ; hôtes de redirection en liste fermée, HTTPS exigé (`src/config.rs:131-150`) ; journal des opérations chaîné (`src/audit.rs`) ; refus de démarrer sur des données abîmées ou anciennes (`src/state.rs:249-285`) | Chiffrement du disque et des sauvegardes (hors code) ; gestion des secrets ; plan de continuité ; examen par un tiers. **Précision honnête** : le cœur conserve un aléa (`code_nonce`) qui lui permet de **recalculer le code en clair** avec son secret (`src/store.rs:123-126`, `src/service.rs:748-753`) : dire « seule une empreinte est conservée » sans cette précision serait inexact |
| Notification à la CNIL sous 72 heures « si possible », sauf absence de risque (art. 33 § 1 **[S]**) ; le sous-traitant alerte le responsable « dans les meilleurs délais » (art. 33 § 2 **[M]**) | Aucune procédure écrite | Procédure, modèle de notification, délai contractuel d'alerte du revendeur (24 à 48 h), registre des violations (art. 33 § 5) |
| Communication aux personnes en cas de risque élevé (art. 34 **[M]**) | Le cœur n'a aucun moyen de joindre un bénéficiaire (ni courriel ni compte) | Prévoir la communication par le revendeur (qui connaît l'acheteur) et, à défaut, une communication publique (art. 34 § 3, c) |
| Registre (art. 30) | Modèle pour l'étagère dans son README ; rien pour le cœur | Deux registres pour le cœur : responsable (§ 1) et sous-traitant (§ 2). La dérogation des entreprises de moins de 250 personnes ne joue pas pour un traitement qui « n'est pas occasionnel » (art. 30 § 5 **[S]**). Un allègement de ce seuil a été proposé au niveau européen en 2025 ; son adoption n'a pas été vérifiée **[M]** |
| Délégué à la protection des données (art. 37) | — | Vraisemblablement non obligatoire à cette échelle (analyse) |
| Analyse d'impact (art. 35) | — | Vraisemblablement non obligatoire ; consigner le raisonnement, à cause du § 6.5 |
| Transferts hors de l'Union | Hébergement prévu dans l'Union (README de l'étagère) | Vérifier le relais de courriel ; l'envoi vers une liseuse adresse un courriel au fabricant, à la demande du bénéficiaire |

### 6.7 Mesures attendues

| Acteur | Mesure |
|---|---|
| Cœur | Contrat de sous-traitance prêt à signer avec ses annexes (modèle rédigé) ; notice du bénéficiaire à compléter et ligne sur la carte ; terme pour la fiche et le journal ; registres ; procédure de violation ; contrats avec l'hébergeur, le relais de courriel, l'imprimeur |
| Revendeur | Signer le contrat ; compléter sa propre information de l'acheteur ; inscrire le cœur dans son registre |
| Étagère | Registre (modèle présent) ; information des déposants et des notifiants ; § 7.5 |
| Éditeur | **Aucune** : il ne reçoit ni ne fournit de donnée personnelle par ce dispositif |

---

## 7. Hébergement : l'étagère (et, pour partie, le cœur)

### 7.1 Règlement (UE) 2022/2065 (DSA) — ce qui s'applique à qui

| Article | Contenu | S'applique à |
|---|---|---|
| 4 **[S]** | « Simple transport » : pas de responsabilité pour les informations transmises si le fournisseur n'est pas à l'origine de la transmission, ne sélectionne pas le destinataire, ne modifie pas l'information | Éventuellement le cœur pour l'envoi par courriel (§ 2.4) |
| 6 **[S]** | Hébergement : pas de responsabilité pour les informations stockées à la demande d'un destinataire si le fournisseur n'a pas effectivement connaissance du contenu illicite ou agit promptement pour le retirer ; l'exonération ne joue pas si le destinataire agit sous l'autorité ou le contrôle du fournisseur (§ 2) ; les injonctions restent possibles (§ 4) | Étagère ; cœur pour ce qu'il stocke à la demande d'un partenaire sans y toucher |
| 11 et 12 **[S]** | Point de contact unique pour les autorités, et pour les destinataires du service ; informations publiques, tenues à jour ; langues indiquées | Tous les services intermédiaires : étagère **et** cœur |
| 13 **[S]** | Représentant légal pour les fournisseurs non établis dans l'Union | Sans objet (exploitant français) |
| 14 **[S]** | Conditions générales décrivant les restrictions et la modération ; application diligente, objective et proportionnée | Étagère **et** cœur |
| 15 **[S]** | Rapport annuel de transparence ; **ne s'applique pas aux micro et petites entreprises** (§ 2) | Exempté tant que l'exploitant emploie moins de 50 personnes et réalise au plus 10 M€ (recommandation 2003/361/CE **[M]**) |
| 16 **[S]** | Mécanisme de notification électronique, facile d'accès ; éléments du § 2 (explication étayée, emplacement exact, nom et courriel du notifiant, déclaration de bonne foi) ; la notification suffisamment précise vaut connaissance effective lorsqu'elle permet d'identifier l'illicéité « sans examen juridique détaillé » (§ 3) ; accusé de réception (§ 4) ; décision notifiée avec voies de recours (§ 5) ; traitement « en temps opportun, de manière diligente, non arbitraire et objective » (§ 6) | Tous les hébergeurs |
| 17 **[S]** | Exposé des motifs au destinataire dont le contenu est retiré ou le compte suspendu ; il mentionne les voies de recours « notamment, **le cas échéant**, par l'intermédiaire de mécanismes internes de traitement des réclamations, d'un règlement extrajudiciaire des litiges et d'un recours juridictionnel » (§ 3, f) | Tous les hébergeurs |
| 18 **[S]** | Signalement aux autorités d'un soupçon d'infraction pénale menaçant la vie ou la sécurité des personnes | Tous les hébergeurs ; très improbable ici |
| 19 **[S]** | La section 3 (art. 20 à 28), « à l'exception de son article 24, paragraphe 3, ne s'applique pas aux fournisseurs de plateformes en ligne qui peuvent être qualifiés de microentreprises ou de petites entreprises » | — |
| 20 à 28 | Réclamations internes, règlement extrajudiciaire, signaleurs de confiance, mesures contre les abus, transparence, etc. | **Plateformes en ligne seulement** |
| 29 **[S]** | Exclusion des micro et petites entreprises pour la section 4 (places de marché) | Sans objet |

### 7.2 Hébergeur simple ou « plateforme en ligne » ?

Définitions **[S]** : la plateforme en ligne est un service d'hébergement qui, à la demande d'un
destinataire, stocke **et diffuse au public** des informations (art. 3, i) ; la diffusion au public
est « le fait de mettre des informations à la disposition d'un nombre potentiellement illimité de
tiers, à la demande du destinataire du service ayant fourni ces informations » (art. 3, k). Le
considérant 14 précise qu'elle suppose de rendre l'information « facilement accessible aux
destinataires du service en général sans que le destinataire du service ayant fourni l'information
ait à intervenir » **[S]**.

**Application à l'étagère** (analyse). Aucun catalogue, aucune recherche, aucune page publique de
livre, pages non indexées ; un fichier n'est servi que par un lien de cinq minutes obtenu avec un
code que le déposant a lui-même remis à quelqu'un **[CODE]** (README de l'étagère, « Not a platform »). Le déposant « intervient » pour chaque bénéficiaire. L'étagère est donc **très
probablement un hébergeur simple**. Certitude : moyenne à élevée ; aucune décision sur un service de
ce type. Deux remarques honnêtes :

- un déposant peut créer 50 cadeaux par demande, 200 par jour et 2 000 par livre, et publier lui-même les
  codes : l'usage peut devenir une diffusion publique sans que l'architecture change ;
- **même requalifiée en plateforme**, l'étagère resterait exemptée de la section 3 tant que son
  exploitant est une micro ou petite entreprise (art. 19 **[S]**), sauf l'obligation de communiquer
  sur demande le nombre de destinataires actifs (art. 24 § 3).

**Conséquence sur le code.** La procédure de réclamation interne « art. 20 » est une bonne pratique
non obligatoire. L'exposé des motifs ne cite plus que la réclamation et le juge **[CODE]**
(`crates/ebc-shelf/src/text.rs:709-717`) : l'organisme extrajudiciaire de l'article 21, réservé aux plateformes en
ligne, n'y figure plus, ce qui est exact pour un simple hébergeur.

**Mode `own`.** Un auteur ou un éditeur qui héberge **ses propres** fichiers n'est pas hébergeur de
ces fichiers : il en est le fournisseur. Les articles 6 et 16 à 18 ne trouvent pas à s'appliquer à
son propre contenu ; restent ses mentions légales (analyse, certitude élevée). **Si l'exploitant fait fonctionner
l'étagère pour un seul auteur**, il est hébergeur : le mode `own` ne convient pas, puisque le déposant y jugerait
ses propres signalements ; il faut le mode `multi` avec une seule adresse invitée (README de l'étagère).

### 7.3 Le cœur est-il hébergeur ?

Il ne stocke aucun livre. Il stocke, à la demande des partenaires, des fiches de cadeaux, des
messages, des images de couverture et des PDF de cartes. Pour ces éléments il fournit un service
d'hébergement au sens de l'article 6 (analyse) et doit donc : un point de contact, des conditions générales
et un mécanisme de notification conforme à l'article 16, tous trois présents sous forme de **brouillons**
**[CODE]** (`crates/ebc-server/src/routes/legal.rs:92`, `:177`, `:219` ; textes dans `src/legal.rs`) ; et un exposé
des motifs au partenaire dont un cadeau est annulé, que **rien n'outille** : examiner, décider, répondre et
motiver reste un travail à faire à la main (`crates/ebc-server/README.md`, « Legal pages »). L'exonération ne couvre pas
la carte qu'il compose lui-même (§ 2.5).

### 7.4 LCEN, dans sa rédaction issue de la loi n° 2024-449 du 21 mai 2024 (SREN)

- La loi SREN a réécrit l'article 6 de la loi n° 2004-575 : le régime de responsabilité renvoie
  désormais au règlement (UE) 2022/2065 **[E]** ; l'ancien III de l'article 6 (mentions légales) a été
  **abrogé** et son contenu déplacé à l'**article 1-1** (sanction à l'article 1-2), avec l'ajout de
  l'identité et de l'adresse de la personne qui stocke les données **[E]** ; l'obligation de détenir
  et conserver les données d'identification des créateurs de contenus figure désormais au **V de
  l'article 6** **[E]** (numérotation à relire sur Légifrance).
- **Correction portée** : le code et la documentation de l'étagère renvoient maintenant à l'article 1-1 et au V de
  l'article 6 **[CODE]** (`crates/ebc-shelf/src/pages.rs:1063`, `src/config.rs:89`, `src/store.rs:62`, README) ;
  `docs/research/09` n'a pas été revérifié. La numérotation reste à lire sur Légifrance.
- **ARCOM** : coordinateur pour les services numériques en France (loi SREN) ; la DGCCRF et la CNIL
  sont les autres autorités compétentes **[M]**. Un hébergeur n'a **aucune déclaration préalable** à
  faire auprès de l'ARCOM **[M]** ; il doit seulement publier son point de contact (art. 11) et
  répondre aux injonctions (art. 9 et 10). L'ARCOM est aussi l'autorité de contrôle de
  l'accessibilité des livres numériques (§ 11.2) **[E]**.

### 7.5 Identification des déposants : décret n° 2021-1362 du 20 octobre 2021 comparé au code

**Sources.** Le texte intégral n'a pas pu être lu. Sont **[E]** : l'article 2 pour les adresses
postales, les numéros de téléphone et le délai de cinq ans ; l'article 5 (identifiant de la connexion
à l'origine de la communication ; types de protocoles ; un an) ; l'article 8 (« Les données
mentionnées aux articles 2 à 6 ne doivent être conservées que dans la mesure où elles sont
collectées par les personnes mentionnées aux 1 et 2 du I de l'article 6 » lorsqu'elles fournissent
leur service) ; la décision du Conseil d'État du 30 juin 2023, n° 459724, qui en déduit que
fournisseurs et hébergeurs « ne sont tenus de conserver que les données qu'ils sont amenés à
collecter dans le cadre de leur activité ». Le reste de la liste est **[M]**.

Chemins du tableau et des durées qui suivent : relatifs à `crates/ebc-shelf/`.

**Point décisif** **[E]** : le décret **n'impose pas de collecter** telle ou telle donnée ; il impose
de **conserver**, pendant la durée fixée, celles que l'hébergeur collecte. Il n'impose pas davantage
de vérifier une pièce d'identité **[M]**.

| Donnée visée par le décret | Durée | Dans le code de l'étagère | Verdict |
|---|---|---|---|
| Art. 2, 1° — nom et prénom, **date et lieu de naissance**, ou raison sociale ; pour une personne morale, nom, prénom, date et lieu de naissance de la personne agissant en son nom **[M]** | 5 ans après la fin du contrat **[E]** | `name` (obligatoire), `representative` (nom seul) ; **ni date ni lieu de naissance** (`src/store.rs:66-78` ; `src/routes/account.rs:82-101`) | **Juste.** La naissance n'est pas exigée à la collecte ; le code ne la demande plus. D'anciennes copies de données peuvent en contenir : à détruire |
| Art. 2, 2° — adresse(s) postale(s) associée(s) **[E]** | 5 ans **[E]** | `postal_address` obligatoire | **Juste** quant à la conservation. La collecte obligatoire ne résulte pas du décret ; elle se justifie par l'identification d'un déposant professionnel et la preuve de la déclaration de droits (à écrire dans le registre) |
| Art. 2, 3° — adresse(s) de courrier électronique **[M]** | 5 ans | `Account.email`, vérifiée par lien de connexion (`src/store.rs`, struct `Account`) | **Juste** |
| Art. 2, 4° — numéro(s) de téléphone **[E]** | 5 ans **[E]** | Non demandé | **Sans objet** : ce qui n'est pas collecté n'a pas à être conservé |
| Art. 3 — identifiant utilisé ; pseudonymes ; données permettant de vérifier ou de modifier le mot de passe **[M]** | 1 an après la fin du contrat ou la clôture du compte **[M]** | Identifiant de compte ; pas de pseudonyme ; pas de mot de passe (lien par courriel) | **Sans objet** pour l'essentiel ; l'identifiant est conservé au-delà (non personnel une fois l'identité effacée) |
| Art. 4 — informations de paiement (type, référence, montant, date, heure, lieu) **[M]** | 1 an **[M]** | Aucun paiement | **Sans objet** ; à ajouter si l'étagère devient payante |
| Art. 5 — pour chaque opération de création de contenu : identifiant de la connexion à l'origine de la communication ; types de protocoles utilisés **[E]** | 1 an à compter de la connexion **[E]** | Adresse IP, **port source** et **protocole**, pour dépôt, modification, suppression, cadeau, annulation, réémission et identité (`src/store.rs:616-634` ; `src/service/mod.rs:104-123`) ; effacés à 365 jours (`src/config.rs:77` ; `src/service/upkeep.rs:133-140`) | **Juste.** Dépend du serveur placé devant l'étagère : il doit transmettre l'adresse **et** le port (`EBC_SHELF_TRUST_PROXY`, `src/routes/mod.rs:392-416`) ; sinon le port est inconnu |
| Opérations de création : création initiale, **modification** du contenu ou de données liées, suppression **[M]** ; identifiant du contenu, nature de l'opération, date et heure, identifiant de l'auteur **[M]** | 1 an | Compte, identifiant du contenu, opération, heure : présents | **Juste.** Titre, auteur et ISBN ne se modifient pas après le dépôt ; le seul réglage modifiable (numéro de cadeau dans les copies) est journalisé (`src/service/upload.rs:478-486`) |
| Fin du contrat | — | L'identité est effacée 1 826 jours après la **clôture** ou le bannissement (`src/config.rs:76` ; `src/service/upkeep.rs:201-216`). Un compte sans connexion depuis deux ans est clos après un avertissement (`src/service/upkeep.rs:237-278`) | Durée **juste**. **Reste un trou** : la clôture n'a lieu que si **tous** les cadeaux du compte ont été annulés (`:247`) ; un cadeau épuisé suffit à garder l'identité sans terme |
| Journal de création après effacement de l'adresse IP | — | Conservé jusqu'à 5 ans (`src/service/upkeep.rs:141-143`) | Non exigé par le décret ; défendable comme preuve (prescription de cinq ans, C. civ., art. 2224 **[M]**) ; à écrire dans le registre |

**Autres durées de l'étagère** : notifications et décisions cinq ans, déclarations de droits cinq ans
après suppression, preuve de remise cinq ans, pseudonyme réseau des téléchargements 180 jours, prénom du
bénéficiaire un an **[CODE]** (`src/config.rs:73-87`). Aucune n'est fixée par un texte ; cinq ans s'appuie sur la
prescription civile. Une notification jamais décidée n'est pas effacée (`src/service/upkeep.rs:188-197`). Les 180 jours
sont dans la fourchette de la CNIL **[S]**.

**Accès.** Ces données ne sont communiquées que sur réquisition de l'autorité judiciaire ou dans les
cas prévus par la loi **[M]** ; elles doivent être protégées en conséquence (le répertoire de données
de l'étagère contient identités et déclarations, non chiffrées ; il ne contient plus les codes des cadeaux,
README « Gift codes are not kept »). Le compte de l'exploitant, qui voit tout, n'a **pas de second facteur**.

### 7.6 Mesures attendues

| Acteur | Mesure |
|---|---|
| Étagère | Fait : références, champs retirés, port et protocole, comptes inactifs, article 21. Reste : clôture des comptes dont les cadeaux sont épuisés ; second facteur ; quelqu'un pour lire les notifications chaque jour ; faire relire conditions générales, mentions légales et exposé des motifs |
| Cœur | Faire relire les conditions et le formulaire existants ; renseigner l'exploitant et le point de contact ; procédure de suspension ou d'annulation sur notification, avec réponse au notifiant et exposé des motifs au partenaire |
| Revendeur | Aucune au titre de l'hébergement (il n'est pas hébergé ; il est vendeur) |
| Éditeur | Aucune. S'il constate un dépôt ou un cadeau illicite : le formulaire `/signaler` de l'étagère ou du cœur |

---

## 8. Droit de la consommation

Le **vendeur** est le revendeur ; toutes les obligations ci-dessous pèsent sur lui. Le cœur n'est
vendeur que s'il vend lui-même une carte à un consommateur. Le **consommateur** est l'acheteur, non
le bénéficiaire.

### 8.1 Rétractation lorsque l'acheteur n'est pas le bénéficiaire

**Règles.**

- Délai de quatorze jours pour les contrats à distance (C. conso., art. L221-18 **[M]**).
- Exception : fourniture d'un contenu numérique sans support matériel dont l'exécution a commencé
  avant la fin du délai, avec **l'accord préalable exprès** du consommateur et **la reconnaissance
  qu'il perd son droit** (directive 2011/83/UE, art. 16, m) **[S, version initiale]** ; C. conso.,
  art. L221-28, 13° **[E]**). Depuis la transposition de la directive 2019/2161, s'y ajoute, pour les
  contrats payants, la **confirmation** de cet accord par le professionnel sur support durable
  (art. L221-13) **[E]**.
- Le professionnel s'acquitte de son obligation de fourniture lorsque « le contenu numérique, **ou
  tout moyen approprié pour accéder au contenu numérique ou le télécharger**, est rendu disponible ou
  accessible pour le consommateur » (directive (UE) 2019/770, art. 5 § 2, a) **[S]**).
- Sans accord et reconnaissance valables, le consommateur qui se rétracte ne doit rien pour le
  contenu déjà fourni (directive 2011/83, art. 14 § 4, b) **[M]**).

**Application** (analyse).

| Situation | Conséquence | Certitude |
|---|---|---|
| L'acheteur a donné accord et reconnaissance, confirmés ; le code lui a été délivré | Le code est le « moyen d'accès » : l'exécution a commencé à sa délivrance ; le droit de rétractation est perdu dès ce moment, que le bénéficiaire ait ou non réclamé le livre | Moyenne (lecture du texte ; pas de décision sur un code offert) |
| Aucun accord recueilli | L'acheteur peut se rétracter pendant quatorze jours, **même si le bénéficiaire a déjà téléchargé le livre**, et doit être remboursé intégralement | Élevée |
| Accord demandé au **bénéficiaire** au moment de la réclamation | Inopérant : le bénéficiaire n'est pas le consommateur partie au contrat | Élevée |
| Geste commercial : remboursement tant que le code n'est pas réclamé | Permis ; à présenter comme un engagement contractuel, pas comme le droit légal | Élevée |
| Carte imprimée personnalisée (prénoms, message) | Bien « nettement personnalisé » : exclu du droit de rétractation (art. L221-28, 3° **[M]**) | Moyenne à élevée |

**Fonctionnalité de rétractation en ligne.** Directive (UE) 2023/2673, nouvel article 11 bis de la
directive 2011/83 : pour les contrats à distance conclus au moyen d'une interface en ligne, une
fonction portant la mention « renoncer au contrat ici » ou une formule analogue, disponible pendant
tout le délai, suivie d'une fonction « confirmer la rétractation » et d'un accusé de réception sur
support durable ; application à partir du **19 juin 2026** **[S]**. Transposition française :
ordonnance n° 2026-2 du 5 janvier 2026 et décret n° 2026-3, modifiant l'article L221-21 du code de
la consommation, en vigueur le 19 juin 2026 **[E]**. Elle s'impose au **revendeur** pour ses ventes
ouvrant droit à rétractation ; elle est sans objet pour une vente où le droit a été valablement
écarté, mais le revendeur vend d'autres choses.

### 8.2 Conformité du contenu numérique

C. conso., art. L224-25-1 et suivants (ordonnance n° 2021-1247 du 29 septembre 2021 transposant la
directive 2019/770) **[M pour la numérotation]** : obligation de fourniture, garantie légale de
conformité, mises à jour. Débiteur : le revendeur. Le bénéficiaire, tiers au contrat, tient de la
stipulation pour autrui une action directe en exécution (C. civ., art. 1206 **[M]**) ; le bénéfice
de la garantie légale de conformité pour un tiers non contractant n'est pas tranché (certitude faible).

**Effet sur le cœur** : une panne du cœur, c'est un défaut de fourniture **du revendeur** envers son
client. Le contrat cœur ↔ revendeur doit donc comporter un engagement de disponibilité et une voie
de secours (§ 10.5).

### 8.3 Information précontractuelle

Par le revendeur (C. conso., art. L111-1 et L221-5 **[M]**) : fonctionnalités du contenu, mesures de
protection, compatibilité et interopérabilité (formats, liseuses, nécessité d'un compte chez le
revendeur en mode `reseller_redirect`) ; prix total ; absence de droit de rétractation et conditions ;
**durée de validité du code** ; caractère au porteur de la carte (qui la détient obtient le livre) ;
ce qui se passe en cas de perte (réémission du code : `docs/api.md` § 4.2 **[CODE]**) ; territoire.
Tout paiement supplémentaire exige un consentement exprès, sans case précochée (directive 2011/83,
art. 22 **[S]**) : la carte imprimée payante ne peut pas être présélectionnée.

### 8.4 Durée de validité du code et clauses abusives

- Aucun texte français ne fixe une durée minimale pour un code donnant droit à un bien numérique
  déterminé **[M]**. La prescription de droit commun est de cinq ans (C. civ., art. 2224 **[M]**).
- Une clause qui éteindrait après quelques mois un droit entièrement payé, sans contrepartie, risque
  d'être jugée abusive (C. conso., art. L212-1 ; listes des art. R212-1 et R212-2 **[M]**).
  Certitude : moyenne.
- **Position prudente** : pas d'expiration, ou cinq ans au moins, annoncée avant l'achat et imprimée
  sur la carte. Le cœur n'impose aucune expiration par défaut ; le revendeur peut en fixer une, de 1 à 3 660
  jours, imprimée sur la carte et affichée sur la page **[CODE]** (`crates/ebc-server/src/service.rs:505-522`). Cela doit
  être concilié avec la limitation de conservation des données (§ 6.4) : le code reste valable après l'effacement
  des prénoms et du message.
- **La carte porte aussi les mots « Usage unique »** **[CODE]** (`crates/ebc-card/src/inside.rs:330`,
  `crates/ebc-i18n/src/strings/fr.rs`), alors qu'un code sert cinq fois par défaut en mode fichier : information
  inexacte à corriger avant l'ouverture de ce mode (C. conso., art. L111-1 et L121-2 **[M]**).
- Si un titre est retiré de la vente avant la réclamation : le revendeur reste tenu ; prévoir dans
  son contrat avec l'éditeur le droit d'honorer les codes déjà vendus, sinon remboursement.

### 8.5 Mesures attendues

| Acteur | Mesure |
|---|---|
| Revendeur | Recueil et confirmation de l'accord et de la reconnaissance **auprès de l'acheteur** ; information précontractuelle complète ; fonctionnalité de rétractation en ligne ; médiateur de la consommation ; politique écrite pour les codes non réclamés |
| Cœur | Annulation d'un code et affichage de la durée de validité (présents) ; corriger la mention « Usage unique » ; engagement de disponibilité |
| Éditeur | Aucune |

---

## 9. TVA et facturation

### 9.1 Règles

- **Livre numérique** : taux réduit de 5,5 % (CGI, art. 278-0 bis **[M]**), comme le livre imprimé.
- **Carte** : objet de papeterie ou prestation ; taux normal de 20 % lorsqu'elle est vendue à part **[M]**.
  Lorsqu'un élément est l'accessoire d'une opération principale, il en suit le régime ; lorsque des
  éléments forment une opération unique sans accessoire, le taux le plus élevé peut s'appliquer à
  l'ensemble (CGI, art. 257 ter et 278-0 **[M]**).
- **Bons** (CGI, art. 256 ter ; BOFiP BOI-TVA-CHAMP-10-10-40-50) : un bon à usage unique est celui
  dont le lieu de la livraison ou de la prestation et la TVA due sont connus à l'émission ; chaque
  transfert à titre onéreux d'un tel bon par un assujetti agissant en son nom est regardé comme la
  livraison ou la prestation elle-même ; la TVA est exigible dès ce transfert **[E]**.
- **Facturation électronique** : depuis le 1ᵉʳ septembre 2026, toutes les entreprises assujetties
  doivent pouvoir **recevoir** des factures électroniques par une plateforme agréée ; l'obligation
  d'**émettre** s'applique depuis la même date aux grandes entreprises et aux entreprises de taille
  intermédiaire, et à compter du 1ᵉʳ septembre 2027 aux PME et microentreprises **[E]**.

### 9.2 Application

| Question | Réponse | Certitude |
|---|---|---|
| Le code pour un titre déterminé, vendu à un acheteur en France | Vraisemblablement un bon à usage unique : lieu et taux connus à l'émission. TVA à 5,5 % due à la vente du code ; la remise du livre n'est pas une seconde opération | Moyenne ; à confirmer par l'expert-comptable |
| Bénéficiaire résidant dans un autre État | Le preneur est l'acheteur ; mais si le lieu de consommation n'est plus certain à l'émission, la qualification de bon à usage unique se discute. Par défaut : acheteur et utilisation en France | Faible |
| Carte gratuite à imprimer chez soi | Pas de prix, pas de TVA propre | Élevée |
| Carte imprimée payante | Ligne distincte à 20 %, port compris ou séparé | Moyenne à élevée |
| Pack « livre + carte » à prix unique obligatoire | À éviter : risque sur le taux **et** sur le prix unique (§ 3) | Moyenne |
| **Qui facture quoi** | Revendeur → acheteur : le livre (5,5 %) et, le cas échéant, la carte (20 %). Cœur → revendeur : une prestation de services (20 %), par cadeau ou par abonnement. Imprimeur → cœur ou revendeur selon le contrat | Élevée |
| Le cœur dans la chaîne des bons | **Il ne doit jamais vendre ou transférer le code en son propre nom** : il deviendrait réputé fournir le livre | Élevée |
| Étagère | Elle ne vend rien au bénéficiaire. Si l'hébergement devient payant : prestation à 20 % au déposant | Élevée |
| Facturation électronique | Le cœur doit avoir désigné une plateforme agréée de réception **dès maintenant** (dès son immatriculation) et émettre ses factures au revendeur sous forme électronique au plus tard le 1ᵉʳ septembre 2027 | Moyenne (calendrier **[E]**) |

**Mesure attendue.** Revendeur : deux lignes, deux taux. Cœur : une note de position TVA validée par
un expert-comptable avant la première facture ; plateforme agréée. Éditeur : aucune.

---

## 10. Contrats entre professionnels

### 10.1 Clauses limitatives de responsabilité

- C. civ., art. 1170 : est réputée non écrite la clause qui prive de sa substance l'obligation
  essentielle du débiteur **[M]**. Pour le cœur, l'obligation essentielle est de **faire fonctionner
  les codes émis** : un plafond de responsabilité est licite, une exclusion totale pour
  l'indisponibilité des codes ne le serait pas (analyse).
- C. civ., art. 1171 : dans un contrat d'adhésion, la clause non négociable qui crée un déséquilibre
  significatif est réputée non écrite ; l'appréciation ne porte ni sur l'objet principal ni sur
  l'adéquation du prix **[M]**. Les conditions générales du cœur, proposées sans négociation à de
  petits revendeurs ou aux déposants de l'étagère, sont des contrats d'adhésion.
- La faute lourde ou dolosive écarte toute limitation (C. civ., art. 1231-3 **[M]**).
- Aucune clause ne limite la responsabilité à l'égard des **personnes concernées** (RGPD, art. 82 **[M]**).

### 10.2 Déséquilibre significatif et rupture brutale

C. com., art. L442-1, I, 2° (soumettre l'autre partie à des obligations créant un déséquilibre
significatif) et II (rupture brutale d'une relation commerciale établie sans préavis écrit suffisant ;
le préavis de dix-huit mois met à l'abri) **[M]**. Dans les faits, c'est le cœur, petite structure,
qui sera la partie faible face à un grand revendeur ; l'inverse vaut face à un auteur sur l'étagère.

### 10.3 Délais de paiement

C. com., art. L441-10 : à défaut d'accord, trente jours après l'exécution ; plafond conventionnel de
soixante jours à compter de la facture ou quarante-cinq jours fin de mois ; pénalités de retard et
indemnité forfaitaire de 40 € **[M]**. Les délais dérogatoires du secteur du livre concernent les
achats de livres, non une prestation de services comme celle du cœur **[M]**.

### 10.4 Garanties et assurance

| Garantie | Donnée par | Contenu |
|---|---|---|
| Garantie d'éviction sur les contenus | Le revendeur au cœur ; le déposant à l'étagère | Titularité ou autorisation pour chaque titre et chaque couverture ; prise en charge des réclamations de tiers |
| Garantie d'éviction sur le service | Le cœur au revendeur | Logiciel, polices (sous licence libre SIL OFL, `docs/OVERVIEW.md`), profils colorimétriques, textes |
| Conformité réglementaire | Chacun pour sa part | RGPD, DSA, consommation |
| Assurance | Cœur et étagère | Responsabilité civile professionnelle couvrant la propriété intellectuelle, et cyber. **Aucune police n'est souscrite : ne pas l'annoncer** |

### 10.5 Sort des cadeaux en cours : fin de contrat, défaillance, procédure collective

**Le fait à dire clairement.** Chaque carte imprimée porte l'adresse et le QR code du **cœur**
(`{PUBLIC_URL}/k/{CODE}`, `docs/api.md` § 1 **[CODE]**). Si le cœur cesse son activité ou perd son nom
de domaine, **toutes les cartes en circulation deviennent inutilisables**, alors que le revendeur
reste tenu envers ses clients.

| Événement | Droit applicable | Ce qu'il faut prévoir |
|---|---|---|
| Fin normale du contrat cœur ↔ revendeur | Liberté contractuelle | **Période d'extinction** : les codes émis restent servis pendant toute leur durée de validité, ou sont transférés |
| Réversibilité | Liberté contractuelle | Le revendeur reçoit le code en clair à la création (`201 {"code": …}`, `docs/api.md` § 4.2 **[CODE]**) : **il doit le conserver** ; il peut alors honorer lui-même tout cadeau par son service client. Export des fiches (JSON, CSV) et renvoi de ses cartes vers son site (`successor_url`) existent (`docs/api.md` § 4.8 et § 6.1 **[CODE]**), **mais seulement tant que le cœur ou son domaine fonctionne** |
| Défaillance technique durable du cœur | Inexécution ; C. civ., art. 1217 et s. **[M]** | Engagement de disponibilité ; plan de reprise ; le logiciel est public, ce qui rend la reprise par un tiers matériellement possible |
| Procédure collective du **cœur** | C. com., art. L622-13 (sauvegarde, redressement) et L641-11-1 (liquidation) : poursuite des contrats en cours au choix de l'administrateur ou du liquidateur ; la clause de résiliation du seul fait de l'ouverture est sans effet **[M]** | Séquestre du nom de domaine et des secrets permettant de vérifier les codes auprès d'un tiers ; droit du revendeur de reprendre le service de ses propres cadeaux. **Efficacité en liquidation à faire valider** |
| Procédure collective du **revendeur** | Idem | Les acheteurs sont des créanciers chirographaires ; le cœur n'a pas d'obligation envers le bénéficiaire, mais l'adresse imprimée est la sienne : la page dit que le revendeur ne remet plus le livre et donne son contact, et les codes peuvent être renvoyés vers un repreneur **[CODE]** (`unavailable`, `customer_contact`, `successor_url`, `docs/api.md` § 6.1) |
| Fin du contrat de distribution revendeur ↔ éditeur | Contrat de distribution | Clause, dans ce contrat, autorisant la remise des codes déjà vendus |
| Fermeture de l'étagère | DSA, art. 14 ; conditions générales | Préavis aux déposants ; restitution des fichiers (à la main : pas d'export) ; annulation des codes. La reprise par une autre étagère n'est **pas** prévue par le logiciel |

### 10.6 Mesures attendues

| Acteur | Mesure |
|---|---|
| Cœur | Contrat type court : objet, garanties réciproques, disponibilité, plafond de responsabilité raisonnable (non applicable aux données personnelles ni à la faute lourde), extinction, réversibilité, séquestre, annexe RGPD ; assurance |
| Revendeur | Conserver les codes ; signer ; vérifier la clause « codes vendus » dans son contrat de distribution |
| Éditeur | Aucune |

---

## 11. Autres sujets qu'un éditeur soulèvera

### 11.1 Dépôt légal

Code du patrimoine, art. L131-1 et suivants **[M]** ; la loi n° 2021-1901 a étendu le dépôt légal aux
documents numériques, son décret d'application étant encore « anticipé » par la BnF dans son rapport
d'activité 2025 **[E]** ; la BnF indique en 2026 que l'éditeur n'a aucune démarche à faire pour ses
publications numériques, collectées au titre du dépôt légal de l'internet **[E]**. Le dispositif
eBook Cadeau ne publie aucun livre : **il ne crée aucune obligation de dépôt** pour l'éditeur. La
carte est un imprimé de circonstance, hors du champ du dépôt légal (travaux dits de ville) **[M]**.
Certitude : moyenne (décret non lu).

### 11.2 Accessibilité

- Directive (UE) 2019/882 : les livres numériques et le commerce électronique sont des services
  visés (art. 2 § 2, e et f) **[S]** ; « les microentreprises qui proposent des services sont
  exonérées » des exigences d'accessibilité (art. 4 § 5) **[S]**.
- France : loi n° 2023-171 du 9 mars 2023, art. 16 ; C. conso., art. L412-13 ; décret n° 2023-931 ;
  application depuis le **28 juin 2025** pour les livres numériques publiés depuis cette date, et au
  28 juin 2030 pour le fonds antérieur ; contrôle par l'ARCOM ; exemption possible pour charge
  disproportionnée, à déclarer **[E]**.
- **Application.** L'accessibilité du **fichier** est l'affaire de l'éditeur et celle de la boutique
  l'affaire du revendeur ; le dispositif n'y change rien. Mais les pages du cadeau font partie du
  parcours d'achat du revendeur : un revendeur non exempté exigera qu'elles soient conformes
  (norme EN 301 549 **[M]**). Le cœur, s'il est une microentreprise, est exonéré pour son propre
  compte mais pas dispensé de fait. **Aucun audit d'accessibilité n'a été réalisé** : ne pas annoncer
  de conformité. Atouts réels : pages sans JavaScript, code saisissable à côté du QR code.
- Une mesure technique de protection ne doit pas bloquer les fonctions d'accessibilité
  (annexe I de la directive **[M]**) : le tatouage ne pose pas ce problème.

### 11.3 Territoires et droits étrangers

Les droits numériques sont acquis par territoire et par langue. En mode compte, le revendeur
contrôle le pays du bénéficiaire comme pour tout client. En mode fichier au porteur, **aucun contrôle
de territoire n'a lieu à la remise**. Mesure : le revendeur n'ouvre l'option que pour les titres dont
il a les droits dans les pays où il vend, et l'indique à l'acheteur ; le contrat le garantit.
Le prix unique vise les acheteurs situés en France (§ 3).

### 11.4 Prêt numérique en bibliothèque — à ne pas confondre

Le cadeau n'est pas un prêt : il confère un usage permanent à une personne, contre le prix public
d'une vente à l'unité. Le prêt numérique en bibliothèque relève de licences spécifiques et d'une
jurisprudence propre (CJUE, *VOB*, C-174/15) **[M]**. Aucun vocabulaire de « prêt », de « partage » ou
de « seconde main » ne doit apparaître ; le code de l'étagère contient déjà un test en ce sens
(README, « Purpose and wording ») **[CODE]**.

### 11.5 Intelligence artificielle et fouille de textes

CPI, art. L122-5-3 (ordonnance n° 2021-1518 du 24 novembre 2021) : la fouille de textes et de données
est permise sur des œuvres accessibles licitement, sauf opposition du titulaire exprimée par des
procédés lisibles par machine pour les contenus en ligne **[M]**. Le cœur ne détient aucun texte de
livre ; l'étagère détient des fichiers non accessibles au public. **Engagement à prendre par
écrit** : aucune utilisation des fichiers, couvertures, métadonnées et messages pour entraîner ou
alimenter un système d'intelligence artificielle, aucune fouille, aucune cession à un tiers à cette
fin. Le composant de recherche de couvertures respecte déjà `robots.txt` et les réserves de fouille
(`docs/OVERVIEW.md` § 3.1, `ebc-covers`) **[CODE, non revérifié ligne à ligne]**.

### 11.6 Divers

- **Paiement** : le cœur n'encaisse jamais le prix d'un livre pour le compte d'un éditeur ou d'un
  auteur ; il n'entre donc pas dans la réglementation des services de paiement (analyse).
- **Mentions légales** du cœur et de l'étagère : LCEN, art. 1-1 **[E]** ; à remplir lors de la
  constitution de la société (l'étagère affiche « [à compléter] » **[CODE]**).
- **Langue française** (loi du 4 août 1994) : présente par défaut.
- **Carte imprimée vendue** : marquages relatifs au tri et à la responsabilité élargie du producteur,
  sécurité générale des produits — traités dans `docs/research/09` § 11, non réexaminés ici.

---

## B. Tableau des mesures attendues

Abréviations : C = cœur, R = revendeur, É = étagère, Éd = éditeur. « Fait » renvoie au code, relu le 27 décembre
2026 (version 0.4) ; un point marqué « fait » reste à configurer, à essayer sur une installation réelle et à faire
relire. Aucun service n'est installé. Chemins relatifs à `crates/`.

| # | Obligation | Texte | Qui | Déjà fait dans le code ? | Reste à faire | Par qui |
|---|---|---|---|---|---|---|
| 1 | Être autorisé à vendre « à offrir » chaque titre | Contrat de distribution ; C. civ. 1989 ; CPI L122-4 | R | Non (hors code). Le mode fichier est fermé par défaut et s'ouvre partenaire par partenaire — `ebc-server/src/config.rs:50-67`, `src/service.rs:565-572` | Relecture des contrats ; garantie écrite au cœur | R |
| 2 | N'émettre des codes que pour des partenaires agréés | Diligence (*Cyando*) | C | **Oui** : demandes signées, à usage unique, clé propre en option — `ebc-server/src/routes/partner.rs:89-140`, `ebc-partner/src/message.rs` ; aucune création sans partenaire (`docs/api.md` § 3) | Procédure d'agrément ; signature du contrat type | C |
| 3 | Pouvoir arrêter un code ou un titre sur notification ou injonction | CPI L336-2 ; DSA art. 6 | C, É | **Oui** pour le partenaire : annulation, suspension réversible, blocage par ISBN ou préfixe, ordinaire et urgent — `ebc-server/src/service.rs:759`, `:791`, `src/routes/partner.rs:860`. **Partiel pour l'exploitant** : par titre seulement — `src/blocklist.rs`, `src/state.rs:231-240` ; son blocage urgent ne ferme pas un lien déjà obtenu (`src/service.rs:1319-1335`) ; un cadeau sans ISBN y échappe. Étagère : `ebc-shelf/src/service/notices.rs:350`, `:445` | Procédure écrite, délai cible ; commande de l'exploitant pour un seul cadeau ; exiger l'ISBN | C, É |
| 4 | Autorisation pour l'envoi par courriel vers une liseuse | CPI L122-3, L122-5 6° | C, R | **Oui** : fermé par défaut, ouvert par partenaire, refusable par cadeau — `ebc-server/src/config.rs:56`, `src/routes/recipient.rs:226-231` ; fichier en mémoire seulement — `src/service.rs:1371-1421` | Clause expresse (rédigée, à signer) | C, R |
| 5 | Prix public intangible ; carte imprimée en option payante | Loi 2011-590 art. 3 et 4 | R | Hors code | Paramétrage de la boutique | R |
| 6 | Couverture : n'imprimer qu'avec une base de droits ; crédit ; retrait | CPI L122-4, L121-1 | C, R, **Éd (facultatif)** | **Oui** : `ebc-server/src/card/composer.rs:84-92`, `:145-154` ; déclaration et crédit à l'envoi `src/routes/partner.rs:403` ; retrait par le partenaire `src/routes/partner.rs:1003`. **Écart** : la vignette des liseuses ne vérifie pas la base de droits — `src/routes/files.rs:273-293` | Lettre d'autorisation type ; l'éditeur ne la signe que s'il veut sa couverture ; retrait à la main de l'exploitant | C rédige ; Éd signe s'il le souhaite |
| 7 | Pas de logo, pas de maquette de collection, pas de 4ᵉ de couverture | CPI L713-2 ; C. civ. 1240 | C | Carte typographique par défaut (`docs/OVERVIEW.md` § 5) | Règle écrite pour les gabarits | C |
| 8 | Ne pas altérer les protections ; pas de conversion | CPI L331-5, L331-11, L335-3-1, L335-3-2 | C, É | **Oui** : le cœur ne relaie pas (`ebc-server/src/service.rs:1313-1366`) ; l'étagère sert à l'identique, sauf numéro de cadeau demandé par le déposant — `ebc-shelf/src/service/links.rs:105-144` | Clause contractuelle | C |
| 9 | Informer l'acheteur du contenu du tatouage ; préférer un identifiant de cadeau | RGPD art. 5, 13 | R | Hors code. Le cœur ne marque rien ; il donne au revendeur le numéro du cadeau et celui de la présentation (`docs/api.md` § 4.5) | Texte d'information | R |
| 10 | Contrat de sous-traitance | RGPD art. 28 | C, R | Non ; modèle rédigé | Relecture, signature, liste des prestataires | C rédige ; R signe |
| 11 | Information du bénéficiaire | RGPD art. 14 | R (responsable), C (exécution) | **Partiel** : page « Vos données » liée depuis chaque cadeau — `ebc-server/src/pages.rs:467`, `src/routes/legal.rs:44` ; brouillon incomplet | Compléter la page ; mention sur la carte ; relecture | C |
| 12 | Limitation de la conservation | RGPD art. 5 § 1 e | C | **Oui pour les prénoms et le message**, cadeau réclamé ou non, et pour la carte, la couverture et la référence de commande — `ebc-server/src/config.rs:548-552`, `src/store.rs:656-703`. **Non** pour le reste de la fiche et le journal des opérations | Fixer et programmer un terme ; choisir la durée de la référence de commande | C |
| 13 | Sécurité | RGPD art. 32 | C, É | **Oui pour l'applicatif** : empreinte HMAC des codes `ebc-server/src/codes.rs:13` ; journaux expurgés `src/routes/mod.rs:112-145` ; hôtes en liste fermée et HTTPS exigé `src/config.rs:131-150` ; journal chaîné `src/audit.rs:102-160` ; l'étagère ne garde pas les codes (README) | Chiffrement au repos, sauvegardes, secrets, test d'intrusion ; second facteur de l'exploitant de l'étagère | C, É |
| 14 | Notification des violations | RGPD art. 33, 34 | R (responsable), C | Non | Procédure, modèle, registre des violations | C |
| 15 | Registre des traitements | RGPD art. 30 | C, R, É | Modèle pour l'étagère (README) ; rien pour le cœur | Registres responsable et sous-traitant | C, É |
| 16 | Durée de journalisation | Recommandation CNIL | C, É | Étagère : 180 jours — `ebc-shelf/src/config.rs:80` ; le cœur n'écrit pas d'adresse IP | Régler les journaux du serveur placé devant ; mettre la page « Vos données » en accord | C |
| 17 | Points de contact | DSA art. 11, 12 | C, É | **Oui** : `ebc-shelf/src/pages.rs:1088` ; cœur `ebc-server/src/pages.rs:103-104`, `:194` | Renseigner les adresses | C, É |
| 18 | Conditions générales décrivant la modération | DSA art. 14 | C, É | Brouillons des deux côtés — `ebc-shelf/src/pages.rs:1033` ; `ebc-server/src/routes/legal.rs:92` | Relecture | C, É |
| 19 | Mécanisme de notification | DSA art. 16 | É, C | **Oui** des deux côtés — `ebc-shelf/src/service/notices.rs:217` ; `ebc-server/src/routes/legal.rs:177`, `:219` | Quelqu'un pour les lire chaque jour | C, É |
| 20 | Exposé des motifs | DSA art. 17 | É, C | Étagère : **oui** — `ebc-shelf/src/service/notices.rs:591`, texte `src/text.rs:709` (article 21 retiré). Cœur : **aucun outil** | Modèle et procédure pour le cœur ; relecture | É, C |
| 21 | Réclamation interne | DSA art. 20 (plateformes) | — | Étagère : fait par bonne pratique, sans connexion, par lien signé — `ebc-shelf/src/service/notices.rs:185-192`, `:666`, `:713` | Rien d'obligatoire | — |
| 22 | Rapport de transparence | DSA art. 15 | — | Sans objet (micro ou petite entreprise) | Rien | — |
| 23 | Conservation des données d'identification | LCEN art. 6 V ; décret 2021-1362 | É | **Oui** (§ 7.5) — `ebc-shelf/src/store.rs:66-78`, `:616-634` ; `src/service/upkeep.rs:123-216` ; `src/config.rs:73-87` ; ni naissance ni téléphone ; port et protocole | Clôture des comptes dont les cadeaux sont épuisés (`src/service/upkeep.rs:247`) ; relire le décret | É |
| 24 | Mentions légales | LCEN art. 1-1 | C, É | Gabarits — `ebc-shelf/src/pages.rs:1064` ; cœur : exploitant affiché sur `/conditions` s'il est renseigné (`ebc-server/src/routes/legal.rs:99-102`) ; **directeur de la publication et hébergeur n'y figurent pas** | Compléter à la constitution de la société | C, É |
| 25 | Contrôle des dépôts | Diligence (*Cyando*) | É | **Oui** : type, DRM, déclaration, blocage, quotas — `ebc-shelf/src/service/upload.rs:201-377` ; examen par une personne si l'ISBN n'est pas confirmé, si une trace de librairie est trouvée ou si un autre compte a le même livre — `:149-184` | Registre des titulaires d'ISBN, identité du déposant (non réalisés) ; essai de la détection sur de vrais fichiers | É |
| 26 | Rétractation : accord, reconnaissance, confirmation ; fonction en ligne | C. conso. L221-28 13°, L221-13, L221-21 | R | Hors code | Parcours de commande (textes proposés) | R |
| 27 | Information précontractuelle ; validité du code | C. conso. L111-1, L221-5, L212-1 | R, C | Date limite facultative, imprimée et affichée — `ebc-server/src/service.rs:505-522`, `ebc-card/src/inside.rs:332-338`. **Mais la carte porte « Usage unique »** (`ebc-card/src/inside.rs:330`), inexact en mode fichier | Corriger la carte ; décider d'une date limite | R ; C pour la carte |
| 28 | Fourniture et conformité | C. conso. L224-25-1 et s. | R ; C par contrat | Réémission, cinq fois au plus — `ebc-server/src/service.rs:848-925` ; page et contact si le revendeur ne remet pas — `src/service.rs:1068-1080`, `src/pages.rs:365-376` | Engagement de disponibilité | C |
| 29 | TVA : deux lignes, deux taux ; cœur hors de la chaîne des bons | CGI 278-0 bis, 256 ter | R, C | Hors code | Note de position ; plateforme agréée de facturation | C, R |
| 30 | Extinction, réversibilité, séquestre | C. civ. 1170 ; C. com. L622-13 | C, R | Code remis à la création ; état exportable `ebc-server/src/routes/statement.rs:133`, `:170` ; codes redonnés un par un `src/routes/partner.rs:780` ; renvoi vers le revendeur ou un repreneur `src/service.rs:1084-1093` | Séquestre du domaine et des secrets ; page de reprise ; essai ; le revendeur conserve les codes | C, R |
| 31 | Assurance RC professionnelle et cyber | Usage | C, É | Non | Souscrire | C, É |
| 32 | Accessibilité des pages du cadeau | C. conso. L412-13 (par le revendeur) | R ; C par contrat | Pages sans JavaScript ; **aucun audit** | Audit EN 301 549 | C |
| 33 | Pas d'usage pour l'IA ni de fouille | CPI L122-5-3 | C, É | Aucun traitement de ce type dans le code ; l'étagère envoie l'en-tête `tdm-reservation` (`ebc-shelf/src/routes/mod.rs:41`, `:180`) | Engagement écrit (rédigé) | C, É |

**Colonne « éditeur ».** Une seule ligne le concerne, et elle est facultative : la ligne 6.
Honnêtement, il faut ajouter deux choses qu'il peut **vouloir** faire sans y être tenu : répondre à
son distributeur si celui-ci l'interroge (ligne 1), et vérifier sa propre chaîne de droits avant
d'autoriser l'impression d'une couverture.

---

## C. Le chemin de moindre effort

### C.1 Éditeur

| Ce qu'il doit faire | Pourquoi on ne peut pas descendre en dessous |
|---|---|
| **Rien**, si la carte est typographique et si son revendeur est déjà autorisé à vendre à un tiers bénéficiaire | Le texte est vendu au prix public par un revendeur sous licence ; nommer le livre n'exige pas d'autorisation |
| **Une lettre d'une page** s'il veut sa couverture sur la carte | Reproduire une image sur un nouvel objet est un acte soumis à autorisation ; lui seul sait ce que l'illustrateur ou l'agence lui a cédé |
| **Une réponse à son distributeur** si le contrat de distribution est muet ou réserve son accord | Un mandataire ne peut excéder son mandat ; le silence ne vaut pas accord |

### C.2 Distributeur numérique

| Ce qu'il doit faire | Pourquoi |
|---|---|
| **Une réponse écrite unique** : la vente au profit d'un tiers bénéficiaire est-elle couverte, dans quel mode de remise, avec quelles exclusions | Il est le seul à connaître les conditions faites aux revendeurs et ses pouvoirs à l'égard des éditeurs |
| Éventuellement transmettre un indicateur d'exclusion par titre | Certains titres ont des droits plus étroits |

### C.3 Revendeur

| Ce qu'il doit faire | Pourquoi on ne peut pas descendre en dessous |
|---|---|
| Garantir par écrit qu'il est autorisé | Le cœur ne peut pas le vérifier ; c'est la clé de voûte |
| Signer un contrat court et son annexe de sous-traitance (documents fournis par le cœur) | RGPD, art. 28 : le contrat écrit est obligatoire |
| Adapter trois textes : conditions générales (licencié = celui qui réclame), information précontractuelle, recueil de l'accord écartant la rétractation | Ces obligations pèsent sur le vendeur et ne se délèguent pas |
| Facturer le livre au prix public et la carte imprimée à part | Loi de 2011 ; TVA |
| Intégrer l'API, envoyer l'ISBN et **conserver les codes** | Technique ; retraits ; continuité |
| En mode fichier : fixer la durée et le nombre d'usages de ses liens, poser le marquage | Le cœur limite les liens, pas ce que chacun permet |
| Mode compte plutôt que fichier au porteur, si ses contrats exigent un compte ou un tatouage nominatif | Limite de sa propre licence |

### C.4 Ce que le cœur prend à sa charge pour que les autres n'aient presque rien à faire

Contrat type et annexes (modèles rédigés, non relus) ; lettres types (distributeur, couverture) ; notice du
bénéficiaire ; registres ; procédures de notification et de violation ; carte typographique par
défaut ; annulation et réémission ; engagement de disponibilité, extinction, réversibilité et
séquestre ; assurance.

---

## D. Ce qu'on peut dire à un éditeur, et ce qu'on ne peut pas dire

### D.1 Affirmations permises (vraies aujourd'hui, vérifiables dans le dépôt)

*Vraies **du logiciel**, non d'un service en fonctionnement : il n'est installé nulle part. Le dire en même temps.*

1. « Le service central ne **stocke** aucun fichier de livre ; le fichier est délivré par votre
   revendeur, sous ses protections habituelles. »
2. « Chaque cadeau est une **vente à l'unité de plus**, au prix public que vous avez fixé, déclarée
   par votre revendeur. »
3. « Aucune fonction ne permet de transmettre ou de revendre un exemplaire déjà acheté : en mode
   revendeur il n'y a aucun dépôt de fichier ; sur l'étagère, le déposant doit déclarer ses droits et
   les conditions interdisent le dépôt d'un livre acheté. » (Une déclaration peut être fausse : ne pas
   dire « impossible ».)
4. « Sans autorisation de votre part, la carte ne reproduit **pas** votre couverture : elle compose
   le titre et le nom de l'auteur en texte. »
5. « Seul un partenaire enregistré peut créer un cadeau ; un code peut être annulé ou suspendu à tout moment et
   cesse alors de fonctionner ; un titre ou tout un préfixe d'ISBN peut être bloqué. » (Ajouter : « un livre déjà
   téléchargé ne se rappelle pas, et un cadeau créé sans ISBN n'est pas trouvé par le blocage ».)
6. « Le bénéficiaire n'a besoin ni d'un compte ni d'une adresse électronique chez nous ; nous ne
   connaissons de lui que le prénom saisi par l'acheteur (et son adresse postale si une carte lui est
   expédiée) ; l'adresse saisie pour un envoi vers une liseuse n'est pas conservée ; prénoms et
   message sont effacés douze mois après la première réclamation, vingt-quatre mois après la création si
   personne ne réclame, et aussitôt sur demande ou à l'annulation. » (Un incident d'horloge ou un long arrêt peut
   retarder de sept jours les deux premiers. Ne pas dire « toutes les données » : une fiche sans nom subsiste.)
7. « Le logiciel est public : vous pouvez faire vérifier ce que nous affirmons. »
8. « Pour les fichiers déposés par des auteurs sur l'étagère, un formulaire de notification existe ;
   un dépôt reconnu illicite n'est plus remis, ses codes sont suspendus et le même fichier est bloqué ; quand la
   décision ne peut plus être contestée, le fichier est effacé et ses codes annulés. » (L'ISBN n'est bloqué que si
   celui qui décide le choisit ; un fichier modifié échappe au blocage.)
9. « Nous n'utilisons aucun contenu pour entraîner un système d'intelligence artificielle. »
   (Vrai dans le code ; à transformer en engagement contractuel.)
10. « Le téléchargement sans compte et l'envoi par courriel vers une liseuse sont **fermés par défaut** ; ils ne
    s'ouvrent que revendeur par revendeur. »
11. « Sans compte, le code peut être présenté cinq fois par défaut, dix au plus ; chaque présentation ouvre quinze
    minutes et au plus deux liens de votre revendeur. » (Ajouter aussitôt : « nous ne pouvons pas garantir qu'un seul
    appareil s'en serve, et c'est le revendeur qui décide combien de fois son lien sert ».)
12. « Votre revendeur peut exporter l'état de ses cadeaux, à rapprocher de ses relevés. » (Ce n'est pas une
    certification.)
13. « Ce document n'a pas été validé par un avocat. » (À dire spontanément.)

### D.2 Affirmations interdites

| Affirmation | Pourquoi |
|---|---|
| « Vous n'avez rien à faire » (sans réserve) | Faux si la couverture est voulue, ou si le contrat de distribution réserve l'accord de l'éditeur |
| « Vos contrats le permettent déjà » / « c'est couvert par le mandat » | Invérifiable : aucun contrat n'a été lu |
| « Le service ne voit jamais le fichier » | Faux dès que l'envoi par courriel vers une liseuse est actif (§ 2.4) |
| « Nous ne conservons qu'une empreinte du code » (sans précision) | Incomplet : le cœur peut recalculer le code et le redonner au partenaire ; le titulaire d'un compte de l'étagère peut l'afficher |
| « Une seule personne », « un seul appareil » ou « un seul exemplaire » | Faux en mode fichier : la carte est au porteur, cinq présentations par défaut, deux liens chacune, et cinq réémissions possibles. En mode compte, c'est le revendeur qui le garantit |
| « Nos copies sont marquées », « nous retrouvons l'auteur d'une fuite » | Le cœur ne marque rien et ne vérifie pas que le revendeur marque. Sur l'étagère, le numéro de cadeau est facultatif, réservé aux EPUB, facile à enlever, et ne désigne personne |
| « Un même cadeau donne toujours la même licence » | Devoir du revendeur, que le cœur ne vérifie pas |
| « État certifié des ventes », « toutes les ventes sont déclarées » | Le cœur ne voit ni paiement ni relevé ; il répète les prix qu'on lui donne |
| « Nous pouvons bloquer n'importe quel cadeau » | Un cadeau sans ISBN échappe au blocage par titre ; l'exploitant n'a pas de commande pour un seul cadeau |
| « Journal infalsifiable » | Chaîné, donc vérifiable par qui a gardé une empreinte ; réécrivable par qui tient le serveur si personne ne compare |
| « Protégé par DRM » (en général) | Dépend du revendeur ; l'étagère refuse les fichiers sous DRM ; un tatouage n'empêche pas la copie |
| « Conforme au RGPD », « conforme au DSA », « conforme à la loi sur le prix unique » | Prématuré : notice incomplète, registres absents, contrats et conditions générales à l'état de brouillons ; aucune relecture d'avocat ; aucune position du médiateur du livre |
| « Validé par un avocat », « validé par le SNE, le médiateur du livre, la CNIL, l'ARCOM » | Faux |
| « Nous sommes un simple hébergeur, sans responsabilité » | Faux pour la carte que le cœur compose ; l'exonération d'hébergeur est conditionnelle |
| « L'étagère vérifie les droits des déposants » | Faux : elle recueille une **déclaration**, applique des contrôles automatiques et fait examiner certains dépôts ; ni l'identité ni le titulaire de l'ISBN ne sont vérifiés à une source officielle |
| « Vos cartes fonctionneront toujours » | Faux : le renvoi vers le revendeur suppose que le service ou son domaine vive encore ; ni séquestre ni domaine payé d'avance ne sont en place |
| « Assuré », « hébergé en France », « sauvegardé », « audité », « accessible » | Aucune société constituée, aucune police, aucun hébergeur choisi, aucune sauvegarde, aucun audit |
| « Pris en compte immédiatement » (changement de réglage d'un partenaire) | Un redémarrage est nécessaire ; seuls les blocages, suspensions et annulations agissent tout de suite |
| « Déjà utilisé par… », « compatible avec telle enseigne » | Aucun partenaire réel ; les boutiques de démonstration sont fictives |
| « La carte gratuite ne pose aucun problème de prix unique » | Vrai seulement, et avec une certitude moyenne, pour le PDF à imprimer chez soi |
| « Sans risque » | Jamais |

---

## E. Corrections apportées aux études antérieures du dépôt

| Document | Ce qui y est écrit | Correction | État au 27 décembre 2026 |
|---|---|---|---|
| `docs/research/09` § 1.4 et § 7.1 | L'acheteur garde son droit de rétractation « jusqu'au téléchargement » sauf renonciation | Deux cas à distinguer : avec accord, reconnaissance et confirmation, le droit est perdu dès que le **moyen d'accès** (le code) est délivré à l'acheteur (directive 2019/770, art. 5 § 2, a **[S]** ; analyse) ; sans eux, il subsiste quatorze jours **même après** le téléchargement par le bénéficiaire | À corriger |
| `docs/research/factcheck/legal-gifting-commerce.md`, n° 17 | Texte français de transposition de la directive 2023/2673 « non identifié » | Ordonnance n° 2026-2 du 5 janvier 2026 et décret n° 2026-3 ; art. L221-21 C. conso. ; en vigueur le 19 juin 2026 **[E]** | À corriger |
| `docs/research/09` § 2.6 ; README et code de l'étagère | « LCEN art. 6 II » (identification) et « art. 6 III » (mentions légales) | Depuis la loi SREN du 21 mai 2024 : identification au **V de l'article 6**, mentions légales à l'**article 1-1** **[E]** | **Corrigé** dans le code et le README ; l'étude 09 renvoie à « l'article 6 après 2024 » sans précision |
| README de l'étagère, « Legal duties » | La liste des champs (naissance, téléphone, paiement) serait peut-être obligatoire | Le décret oblige à **conserver ce qui est collecté**, non à collecter (art. 8 ; CE, 30 juin 2023, n° 459724) **[E]** | **Corrigé** : champs retirés du code |
| README et code de l'étagère, exposé des motifs | Voies de recours : réclamation interne, organisme de l'article 21, juge | L'article 21 ne concerne que les plateformes en ligne | **Corrigé** (`ebc-shelf/src/text.rs:709`) |
| README de l'étagère, « Retention », notifications six ans | « proposal » | Aucun fondement identifié pour six ans ; cinq ans (C. civ., art. 2224) ou motivation | **Corrigé** : cinq ans ; `docs/STATUS.md` parle encore de six ans |
| `docs/OVERVIEW.md` § 5 | « codes stored only as hashes » ; « names and message deleted … 30 days after a cancellation » | Le code est recalculable (`ebc-server/src/store.rs:123-126`) ; à l'annulation, l'effacement est immédiat ; 24 mois pour un cadeau jamais réclamé | À corriger dans le § 5 ; `docs/api.md` § 2 est exact |
| `docs/OVERVIEW.md` § 1 (étagère) | Un signalement fondé « deletes the file, cancels every gift … blocklists the hash and ISBN » | Suspension d'abord, effacement et annulation quand la décision est définitive ; ISBN bloqué seulement si l'exploitant le choisit (`ebc-shelf/src/service/notices.rs:445-557`, `:809`) | À corriger |
| README de l'étagère, « Retention », compte inactif | Clos après deux ans « unless one of its cards can still be used » | Le code garde ouvert tout compte qui a un cadeau **non annulé**, même épuisé (`ebc-shelf/src/service/upkeep.rs:247`) | À corriger, code ou texte |
| README du cœur, « The event log » | Une ligne pour chaque blocage | Vrai pour le partenaire ; les blocages posés par l'exploitant dans `EBC_BLOCKLIST` ne sont pas journalisés (`ebc-server/src/state.rs:231-240`) | À corriger, code ou texte |
| Carte imprimée, sept langues | « Usage unique » | Inexact en mode fichier (§ 8.4) | À corriger dans le code |
| `docs/research/09` § 4.4 | Le cœur « performs no copyright-relevant act » sur le livre | Vrai en redirection ; **inexact pour l'envoi par courriel**, où le cœur reproduit provisoirement et transmet le fichier (`ebc-server/src/service.rs:1371-1421`) | À corriger ; ce mode est désormais fermé par défaut |
| `docs/research/09` § 2.6 | DSA : rapport de transparence non exigé des micro et petites entreprises **[M]** | Confirmé **[S]** (art. 15 § 2) ; de même l'exemption de la section 3 (art. 19), sauf art. 24 § 3 | — |
| `docs/research/09` § 4.2 | Un revendeur qui offre déjà l'option « has presumably cleared it » | Présomption sans preuve ; à ne pas reprendre devant un éditeur | À corriger |

Non contredit par cette étude : l'analyse de *Tom Kabinet* et de *Cyando* (dispositifs relus **[S]**),
l'interdiction de déposer un livre acheté, la préférence pour une carte imprimée payante en option.

---

## F. À soumettre impérativement à un avocat (et à un expert-comptable)

1. **Lecture d'un contrat réel** de distribution numérique (mandat et achat-revente) : la vente au
   profit d'un tiers bénéficiaire, en mode compte et en mode fichier au porteur.
2. **Prix unique** : PDF gratuit, carte payante en dessous de son coût, carte offerte par l'éditeur ;
   opportunité d'interroger le médiateur du livre.
3. **Couverture** : portée d'une cession « promotion du livre » pour une carte ; rédaction de la
   lettre d'autorisation ; règle de crédit.
4. **Envoi par courriel vers une liseuse** : exception de reproduction provisoire, « simple
   transport », ou clause d'autorisation — et faut-il conserver ce mode.
5. **Qualification RGPD** du cœur (sous-traitant ou responsable conjoint) et rédaction du contrat ;
   durées choisies (24 mois sans réclamation ; deux ou cinq ans pour la référence de commande) ; terme de la
   fiche pseudonyme et du journal des opérations ; portée de l'article 9 pour les titres.
6. **Décret n° 2021-1362** : relecture du texte intégral (articles 3, 4, 6 et 7 cités de mémoire) ;
   durée de clôture des comptes inactifs ; numérotation LCEN après la loi SREN.
7. **Statut de l'étagère** (hébergeur simple) et conditions générales, mentions légales, exposé des motifs.
8. **Rétractation** : moment du commencement d'exécution lorsque le code est remis à l'acheteur ;
   texte du recueil de l'accord ; ordonnance n° 2026-2.
9. **Continuité** : efficacité d'un séquestre de nom de domaine et de secrets en cas de liquidation
   judiciaire du cœur ; clauses d'extinction et de réversibilité.
10. **Clauses limitatives** et contrat d'adhésion (C. civ., art. 1170 et 1171) ; assurance.
11. **Expert-comptable** : bon à usage unique, taux de la carte, bénéficiaire à l'étranger,
    facturation électronique, franchise en base.

---

## G. Sources consultées pendant cette étude

**Lues à la source [S]** (EUR-Lex, version française, `https://eur-lex.europa.eu/legal-content/FR/TXT/HTML/?uri=CELEX:…`) :
règlement (UE) 2022/2065 (`32022R2065`) — art. 3, 4, 6, 11 à 19, 29, considérant 14 ;
règlement (UE) 2016/679 (`32016R0679`) — art. 14 § 5, 26, 28, 30 § 5, 33 § 1 ;
directive (UE) 2023/2673 (`32023L2673`) — art. 11 bis inséré, dates d'application ;
directive 2011/83/UE, version initiale (`32011L0083`) — art. 16 m), 22 ;
directive (UE) 2019/770 (`32019L0770`) — art. 5 ;
directive (UE) 2019/882 (`32019L0882`) — art. 2 § 2, 4 § 5 ;
CJUE, C-263/18 *Tom Kabinet* (`62018CJ0263`) ; C-392/19 *VG Bild-Kunst* (`62019CJ0392`) ;
C-682/18 et C-683/18 *YouTube et Cyando* (`62018CJ0682`).
CNIL : `https://www.cnil.fr/fr/la-cnil-publie-une-recommandation-relative-aux-mesures-de-journalisation` ;
`https://www.cnil.fr/fr/securite-tracer-les-operations`.

**Extraits de recherche et sources secondaires [E]** (non relus sur le texte officiel) :
Légifrance, pages du décret n° 2021-1362 (art. 2, 5, 8) et décision CE n° 459724, via extraits de moteur ;
Lexing Avocats, « Décrets sur la conservation des données de connexion » ; Le Monde du droit ;
cabinets et guides sur la LCEN après la loi SREN (art. 1-1, art. 6 V) ;
Village de la justice et autres, ordonnance n° 2026-2 et décret n° 2026-3 ;
ministère de la Culture, « Prix du livre » ; WIPO Lex (loi n° 2011-590) ;
BOFiP, BOI-TVA-CHAMP-10-10-40-50 (bons) ;
economie.gouv.fr et entreprendre.service-public.gouv.fr (facturation électronique) ;
BnF, rapport d'activité 2025 et document d'information 2026 sur le dépôt légal ;
ARCOM, « Accessibilité du livre » ; ActuaLitté ; Syndicat de la librairie française, guide « Vendre des
livres numériques » ; SNE, « Diffuser un livre numérique ».

**Non consultables depuis cette session** : legifrance.gouv.fr, conseil-etat.fr.
Les arrêts C-466/12 et C-160/15 n'ont pas pu être chargés.
