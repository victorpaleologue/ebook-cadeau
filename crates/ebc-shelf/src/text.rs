//! The shelf's own strings, in the seven supported locales (fr, en, de, es, it, nl, pt).
//!
//! Same rules as the core's: a gift is *a book*, never a balance; French says *vous*.
//! Written by one author, **not reviewed by native speakers**; the legal wording (terms,
//! statements of reasons) is a **draft not reviewed by counsel**. Placeholders (`{name}`)
//! are filled by [`sf`]; values are escaped by the templates, not here.

use ebc_model::Locale;

macro_rules! strings {
    ($( $(#[$doc:meta])* $name:ident => [$fr:expr, $en:expr, $de:expr, $es:expr, $it:expr, $nl:expr, $pt:expr $(,)?]; )+) => {
        /// A shelf message.
        #[derive(Debug, Clone, Copy, PartialEq, Eq)]
        pub(crate) enum S {
            $( $(#[$doc])* $name, )+
        }

        impl S {
            /// Every message (for the completeness test).
            #[cfg(test)]
            pub(crate) const ALL: &'static [S] = &[ $( S::$name, )+ ];

            /// The translations in the order fr, en, de, es, it, nl, pt.
            const fn texts(self) -> [&'static str; 7] {
                match self {
                    $( S::$name => [$fr, $en, $de, $es, $it, $nl, $pt], )+
                }
            }
        }
    };
}

/// The text of `msg` in `locale`.
pub(crate) fn s(locale: Locale, msg: S) -> &'static str {
    let index = Locale::ALL.iter().position(|l| *l == locale).unwrap_or(0);
    msg.texts()[index]
}

/// [`s`] with `{name}` placeholders replaced.
pub(crate) fn sf(locale: Locale, msg: S, args: &[(&str, &str)]) -> String {
    let mut text = s(locale, msg).to_owned();
    for (name, value) in args {
        text = text.replace(&format!("{{{name}}}"), value);
    }
    text
}

strings! {
    // ----- chrome -----
    /// Navigation: account.
    NavAccount => ["Mon compte", "My account", "Mein Konto", "Mi cuenta", "Il mio account", "Mijn account", "A minha conta"];
    /// Navigation: sign in.
    NavSignIn => ["Se connecter", "Sign in", "Anmelden", "Iniciar sesión", "Accedi", "Inloggen", "Iniciar sessão"];
    /// Button: sign out.
    NavSignOut => ["Se déconnecter", "Sign out", "Abmelden", "Cerrar sesión", "Esci", "Uitloggen", "Terminar sessão"];
    /// Navigation: notice form.
    NavNotice => ["Signaler un contenu", "Report content", "Inhalt melden", "Denunciar un contenido", "Segnala un contenuto", "Inhoud melden", "Denunciar um conteúdo"];
    /// Navigation: terms.
    NavTerms => ["Conditions", "Terms", "Bedingungen", "Condiciones", "Condizioni", "Voorwaarden", "Condições"];
    /// Navigation: legal notice.
    NavLegal => ["Mentions légales", "Legal notice", "Impressum", "Aviso legal", "Note legali", "Colofon", "Informação legal"];
    /// Navigation: contact point.
    NavContact => ["Contact", "Contact", "Kontakt", "Contacto", "Contatti", "Contact", "Contacto"];
    /// Navigation: moderation.
    NavModeration => ["Modération", "Moderation", "Moderation", "Moderación", "Moderazione", "Moderatie", "Moderação"];
    /// Banner of the legal templates.
    Draft => [
        "Brouillon — texte non relu par un avocat.",
        "Draft — not reviewed by counsel.",
        "Entwurf — nicht anwaltlich geprüft.",
        "Borrador — no revisado por un abogado.",
        "Bozza — non rivista da un avvocato.",
        "Concept — niet door een jurist nagelezen.",
        "Rascunho — não revisto por um advogado.",
    ];
    /// Marks optional fields.
    Optional => ["(facultatif)", "(optional)", "(optional)", "(opcional)", "(facoltativo)", "(optioneel)", "(opcional)"];
    /// Generic save button.
    Save => ["Enregistrer", "Save", "Speichern", "Guardar", "Salva", "Opslaan", "Guardar"];
    /// 404.
    NotFound => ["Page introuvable.", "Page not found.", "Seite nicht gefunden.", "Página no encontrada.", "Pagina non trovata.", "Pagina niet gevonden.", "Página não encontrada."];
    /// 403.
    Forbidden => ["Accès refusé.", "Access denied.", "Zugriff verweigert.", "Acceso denegado.", "Accesso negato.", "Toegang geweigerd.", "Acesso recusado."];
    /// 500.
    ServerError => [
        "Une erreur est survenue. Réessayez dans un instant.",
        "Something went wrong. Please try again in a moment.",
        "Ein Fehler ist aufgetreten. Bitte gleich noch einmal versuchen.",
        "Se ha producido un error. Inténtalo de nuevo en un momento.",
        "Si è verificato un errore. Riprova tra un momento.",
        "Er ging iets mis. Probeer het zo opnieuw.",
        "Ocorreu um erro. Tente novamente dentro de momentos.",
    ];
    /// 429.
    TooMany => [
        "Trop de demandes. Réessayez dans {minutes} minutes.",
        "Too many requests. Try again in {minutes} minutes.",
        "Zu viele Anfragen. Bitte in {minutes} Minuten erneut versuchen.",
        "Demasiadas solicitudes. Inténtalo de nuevo dentro de {minutes} minutos.",
        "Troppe richieste. Riprova tra {minutes} minuti.",
        "Te veel verzoeken. Probeer het over {minutes} minuten opnieuw.",
        "Demasiados pedidos. Tente novamente dentro de {minutes} minutos.",
    ];
    /// Stale form token.
    BadForm => [
        "Ce formulaire a expiré. Rechargez la page et recommencez.",
        "This form has expired. Reload the page and try again.",
        "Dieses Formular ist abgelaufen. Seite neu laden und erneut versuchen.",
        "Este formulario ha caducado. Recarga la página y vuelve a intentarlo.",
        "Questo modulo è scaduto. Ricarica la pagina e riprova.",
        "Dit formulier is verlopen. Laad de pagina opnieuw en probeer het nog eens.",
        "Este formulário expirou. Recarregue a página e tente novamente.",
    ];
    /// Size in megabytes.
    Megabytes => ["{n} Mo", "{n} MB", "{n} MB", "{n} MB", "{n} MB", "{n} MB", "{n} MB"];
    /// Size in kilobytes.
    Kilobytes => ["{n} ko", "{n} kB", "{n} kB", "{n} kB", "{n} kB", "{n} kB", "{n} kB"];

    // ----- home -----
    /// Home: what the shelf is.
    HomeIntro => [
        "Ce rayonnage héberge des livres numériques que leurs ayants droit offrent avec une carte eBook Cadeau. Il n’a ni catalogue ni recherche\u{a0}: un livre n’est remis qu’à qui détient une carte.",
        "This shelf hosts eBooks that their rights holders give with an eBook Cadeau card. It has no catalogue and no search: a book is only delivered to whoever holds a card.",
        "Dieses Regal beherbergt E-Books, die ihre Rechteinhaber mit einer eBook-Cadeau-Karte verschenken. Es gibt keinen Katalog und keine Suche: Ein Buch erhält nur, wer eine Karte besitzt.",
        "Esta estantería aloja libros electrónicos que sus titulares de derechos regalan con una tarjeta eBook Cadeau. No tiene catálogo ni buscador: un libro solo se entrega a quien tiene una tarjeta.",
        "Questo scaffale ospita libri digitali che i titolari dei diritti regalano con un biglietto eBook Cadeau. Non ha catalogo né ricerca: un libro viene consegnato solo a chi possiede un biglietto.",
        "Deze plank bewaart e-books die hun rechthebbenden cadeau doen met een eBook Cadeau-kaart. Er is geen catalogus en geen zoekfunctie: een boek gaat alleen naar wie een kaart heeft.",
        "Esta estante aloja livros digitais que os titulares dos direitos oferecem com um cartão eBook Cadeau. Não tem catálogo nem pesquisa: um livro só é entregue a quem tem um cartão.",
    ];
    /// Home, `own` mode.
    HomeOwn => [
        "Il est tenu par son auteur ou son éditeur, pour ses propres livres.",
        "It is run by its author or publisher, for their own books.",
        "Es wird von seiner Autorin oder seinem Verlag für die eigenen Bücher betrieben.",
        "La gestiona su autor o su editorial, para sus propios libros.",
        "È gestito dal suo autore o editore, per i propri libri.",
        "Het wordt beheerd door de auteur of uitgever, voor de eigen boeken.",
        "É gerida pelo seu autor ou editor, para os seus próprios livros.",
    ];
    /// Home, `multi` mode.
    HomeMulti => [
        "Autrices, auteurs, éditeurs et diffuseurs autorisés y hébergent leurs livres et les offrent, sur invitation de la personne qui le tient.",
        "Authors, publishers and authorised distributors host their books here and give them, by invitation of the person who runs it.",
        "Autorinnen, Autoren, Verlage und zugelassene Vertriebe bewahren hier ihre Bücher auf und verschenken sie, auf Einladung der Person, die das Regal führt.",
        "Autoras, autores, editoriales y distribuidores autorizados alojan aquí sus libros y los regalan, por invitación de quien lo gestiona.",
        "Autrici, autori, editori e distributori autorizzati ospitano qui i loro libri e li regalano, su invito di chi lo gestisce.",
        "Auteurs, uitgevers en erkende distributeurs bewaren hier hun boeken en geven ze cadeau, op uitnodiging van wie de plank beheert.",
        "Autoras, autores, editoras e distribuidores autorizados alojam aqui os seus livros e oferecem-nos, por convite de quem o gere.",
    ];
    /// The purchased-book warning (research 09 §3.3 item 1, implication 2).
    NotPurchases => [
        "Un livre acheté dans une librairie numérique ne peut pas être déposé ici\u{a0}: c’est une licence personnelle. Pour l’offrir, utilisez l’option cadeau de la librairie.",
        "A book bought from an eBook store cannot be uploaded here: it is a personal licence. To give it, use the store’s gift option.",
        "Ein in einem E-Book-Shop gekauftes Buch kann hier nicht hochgeladen werden: Es ist eine persönliche Lizenz. Zum Verschenken die Geschenkoption des Shops nutzen.",
        "Un libro comprado en una librería digital no puede subirse aquí: es una licencia personal. Para regalarlo, usa la opción de regalo de la librería.",
        "Un libro acquistato in una libreria digitale non può essere caricato qui: è una licenza personale. Per regalarlo, usa l’opzione regalo della libreria.",
        "Een boek dat je in een e-bookwinkel kocht, kan hier niet worden geüpload: het is een persoonlijke licentie. Gebruik de cadeauoptie van de winkel om het te geven.",
        "Um livro comprado numa livraria digital não pode ser carregado aqui: é uma licença pessoal. Para o oferecer, use a opção de oferta da livraria.",
    ];
    /// Home: for recipients.
    HomeRecipient => [
        "Vous avez reçu une carte\u{a0}? Ouvrez l’adresse imprimée dessus et tapez son code\u{a0}: ce n’est pas ici.",
        "Did you receive a card? Open the address printed on it and type its code: it is not here.",
        "Sie haben eine Karte bekommen? Öffnen Sie die darauf gedruckte Adresse und geben Sie den Code ein – nicht hier.",
        "¿Has recibido una tarjeta? Abre la dirección impresa en ella y escribe su código: no es aquí.",
        "Hai ricevuto un biglietto? Apri l’indirizzo stampato e digita il codice: non è qui.",
        "Een kaart gekregen? Open het adres dat erop staat en typ de code: dat is niet hier.",
        "Recebeu um cartão? Abra o endereço nele impresso e escreva o código: não é aqui.",
    ];

    // ----- sign-in -----
    /// Sign-in title.
    SignInTitle => ["Connexion", "Sign in", "Anmeldung", "Iniciar sesión", "Accesso", "Inloggen", "Iniciar sessão"];
    /// Sign-in explanation.
    SignInIntro => [
        "Nous vous envoyons un lien de connexion par e-mail. Il est valable {minutes} minutes et ne sert qu’une fois. Il n’y a pas de mot de passe.",
        "We send you a sign-in link by e-mail. It is valid for {minutes} minutes and works once. There is no password.",
        "Wir senden Ihnen einen Anmeldelink per E-Mail. Er gilt {minutes} Minuten und nur einmal. Es gibt kein Passwort.",
        "Te enviamos un enlace de acceso por correo. Es válido {minutes} minutos y sirve una sola vez. No hay contraseña.",
        "Ti inviamo un link di accesso via e-mail. È valido {minutes} minuti e funziona una sola volta. Non c’è password.",
        "We sturen je een inloglink per e-mail. Die is {minutes} minuten geldig en werkt één keer. Er is geen wachtwoord.",
        "Enviamos-lhe uma ligação de acesso por e-mail. É válida durante {minutes} minutos e só funciona uma vez. Não há palavra-passe.",
    ];
    /// E-mail field.
    EmailLabel => ["Adresse e-mail", "E-mail address", "E-Mail-Adresse", "Correo electrónico", "Indirizzo e-mail", "E-mailadres", "Endereço de e-mail"];
    /// Button: send the link.
    SendLink => ["Recevoir le lien", "Send me the link", "Link zusenden", "Recibir el enlace", "Ricevi il link", "Stuur me de link", "Receber a ligação"];
    /// After asking for a link.
    LinkSentTitle => ["Vérifiez votre messagerie", "Check your mailbox", "Bitte Postfach prüfen", "Revisa tu correo", "Controlla la posta", "Kijk in je mailbox", "Verifique o seu e-mail"];
    /// After asking for a link (no account enumeration).
    LinkSent => [
        "Si cette adresse peut se connecter ici, un lien vient de lui être envoyé. Il expire dans {minutes} minutes.",
        "If this address may sign in here, a link has just been sent to it. It expires in {minutes} minutes.",
        "Falls sich diese Adresse hier anmelden darf, wurde gerade ein Link an sie gesendet. Er läuft in {minutes} Minuten ab.",
        "Si esta dirección puede iniciar sesión aquí, se le acaba de enviar un enlace. Caduca en {minutes} minutos.",
        "Se questo indirizzo può accedere qui, gli è appena stato inviato un link. Scade tra {minutes} minuti.",
        "Als dit adres hier mag inloggen, is er net een link naartoe gestuurd. Die verloopt over {minutes} minuten.",
        "Se este endereço puder iniciar sessão aqui, acabou de lhe ser enviada uma ligação. Expira dentro de {minutes} minutos.",
    ];
    /// `own` mode: sign-up closed.
    SignupClosed => [
        "Ce rayonnage n’ouvre pas de compte\u{a0}: il est tenu par une seule personne pour ses propres livres.",
        "This shelf does not open accounts: one person runs it for their own books.",
        "Dieses Regal eröffnet keine Konten: Eine einzelne Person betreibt es für ihre eigenen Bücher.",
        "Esta estantería no abre cuentas: la gestiona una sola persona para sus propios libros.",
        "Questo scaffale non apre account: lo gestisce una sola persona per i propri libri.",
        "Deze plank opent geen accounts: één persoon beheert haar voor de eigen boeken.",
        "Esta estante não abre contas: é gerida por uma única pessoa para os seus próprios livros.",
    ];
    /// Bad e-mail address.
    InvalidEmail => ["Cette adresse e-mail n’est pas valable.", "This e-mail address is not valid.", "Diese E-Mail-Adresse ist ungültig.", "Esta dirección de correo no es válida.", "Questo indirizzo e-mail non è valido.", "Dit e-mailadres is ongeldig.", "Este endereço de e-mail não é válido."];
    /// Mail could not be sent.
    MailFailed => [
        "Le message n’a pas pu être envoyé. Réessayez plus tard.",
        "The message could not be sent. Please try again later.",
        "Die Nachricht konnte nicht gesendet werden. Bitte später erneut versuchen.",
        "No se ha podido enviar el mensaje. Inténtalo más tarde.",
        "Non è stato possibile inviare il messaggio. Riprova più tardi.",
        "Het bericht kon niet worden verzonden. Probeer het later opnieuw.",
        "Não foi possível enviar a mensagem. Tente novamente mais tarde.",
    ];
    /// Confirmation page of a sign-in link.
    ConfirmIntro => [
        "Appuyez sur le bouton pour vous connecter avec {email}.",
        "Press the button to sign in as {email}.",
        "Drücken Sie die Schaltfläche, um sich als {email} anzumelden.",
        "Pulsa el botón para iniciar sesión como {email}.",
        "Premi il pulsante per accedere come {email}.",
        "Druk op de knop om in te loggen als {email}.",
        "Carregue no botão para iniciar sessão como {email}.",
    ];
    /// Button: confirm sign-in.
    ConfirmButton => ["Me connecter", "Sign me in", "Anmelden", "Entrar", "Entra", "Inloggen", "Entrar"];
    /// Link used or expired.
    LinkInvalid => [
        "Ce lien de connexion n’est plus valable (déjà utilisé ou expiré). Demandez-en un nouveau.",
        "This sign-in link is no longer valid (already used or expired). Ask for a new one.",
        "Dieser Anmeldelink ist nicht mehr gültig (bereits benutzt oder abgelaufen). Fordern Sie einen neuen an.",
        "Este enlace de acceso ya no es válido (usado o caducado). Pide uno nuevo.",
        "Questo link di accesso non è più valido (già usato o scaduto). Richiedine uno nuovo.",
        "Deze inloglink is niet meer geldig (al gebruikt of verlopen). Vraag een nieuwe aan.",
        "Esta ligação de acesso já não é válida (já usada ou expirada). Peça uma nova.",
    ];
    /// Sign-in mail subject.
    MailLoginSubject => ["Votre lien de connexion — {shelf}", "Your sign-in link — {shelf}", "Ihr Anmeldelink — {shelf}", "Tu enlace de acceso — {shelf}", "Il tuo link di accesso — {shelf}", "Je inloglink — {shelf}", "A sua ligação de acesso — {shelf}"];
    /// Sign-in mail body.
    MailLoginBody => [
        "Bonjour,\n\nPour vous connecter à {shelf}, ouvrez ce lien (valable {minutes} minutes, une seule fois)\u{a0}:\n\n{link}\n\nSi vous n’avez rien demandé, ignorez ce message\u{a0}: rien ne se passera.\n",
        "Hello,\n\nTo sign in to {shelf}, open this link (valid for {minutes} minutes, once):\n\n{link}\n\nIf you did not ask for it, ignore this message: nothing will happen.\n",
        "Guten Tag,\n\num sich bei {shelf} anzumelden, öffnen Sie diesen Link ({minutes} Minuten gültig, nur einmal):\n\n{link}\n\nFalls Sie nichts angefordert haben, ignorieren Sie diese Nachricht.\n",
        "Hola:\n\nPara entrar en {shelf}, abre este enlace (válido {minutes} minutos, una sola vez):\n\n{link}\n\nSi no lo has pedido, ignora este mensaje.\n",
        "Buongiorno,\n\nper accedere a {shelf}, apri questo link (valido {minutes} minuti, una sola volta):\n\n{link}\n\nSe non l’hai richiesto, ignora questo messaggio.\n",
        "Hallo,\n\nOpen deze link om in te loggen bij {shelf} ({minutes} minuten geldig, één keer):\n\n{link}\n\nHeb je niets aangevraagd? Negeer dit bericht dan.\n",
        "Olá,\n\nPara entrar em {shelf}, abra esta ligação (válida durante {minutes} minutos, uma só vez):\n\n{link}\n\nSe não pediu nada, ignore esta mensagem.\n",
    ];

    // ----- account -----
    /// Account: who is signed in.
    SignedInAs => ["Connecté avec {email}", "Signed in as {email}", "Angemeldet als {email}", "Sesión iniciada como {email}", "Accesso effettuato come {email}", "Ingelogd als {email}", "Sessão iniciada como {email}"];
    /// Identity missing.
    IdentityMissing => [
        "Avant de déposer un livre, complétez votre identification\u{a0}: l’hébergeur doit pouvoir identifier qui met un contenu en ligne.",
        "Before uploading a book, complete your identification: the host must be able to identify who puts content online.",
        "Bevor Sie ein Buch hochladen, vervollständigen Sie bitte Ihre Angaben: Der Hoster muss feststellen können, wer Inhalte veröffentlicht.",
        "Antes de subir un libro, completa tu identificación: el alojador debe poder identificar a quien publica un contenido.",
        "Prima di caricare un libro, completa la tua identificazione: l’hosting deve poter identificare chi pubblica un contenuto.",
        "Vul eerst je identificatie in voordat je een boek uploadt: de hostingdienst moet kunnen nagaan wie inhoud online zet.",
        "Antes de carregar um livro, complete a sua identificação: o alojamento tem de poder identificar quem publica um conteúdo.",
    ];
    /// Link to the identity form.
    CompleteIdentity => ["Compléter mon identification", "Complete my identification", "Angaben vervollständigen", "Completar mi identificación", "Completa la mia identificazione", "Mijn identificatie invullen", "Completar a minha identificação"];
    /// Link to edit the identity.
    EditIdentity => ["Modifier mon identification", "Edit my identification", "Angaben ändern", "Modificar mi identificación", "Modifica la mia identificazione", "Mijn identificatie wijzigen", "Alterar a minha identificação"];
    /// Suspended account.
    Suspended => [
        "Votre compte est suspendu\u{a0}: vous ne pouvez plus déposer de livre ni créer de cadeau. Les décisions et les voies de recours sont ci-dessous.",
        "Your account is suspended: you can no longer upload books or create gifts. The decisions and how to contest them are below.",
        "Ihr Konto ist gesperrt: Sie können keine Bücher mehr hochladen und keine Geschenke anlegen. Die Entscheidungen und Rechtsbehelfe stehen unten.",
        "Tu cuenta está suspendida: ya no puedes subir libros ni crear regalos. Las decisiones y las vías de recurso están abajo.",
        "Il tuo account è sospeso: non puoi più caricare libri né creare regali. Le decisioni e i mezzi di ricorso sono qui sotto.",
        "Je account is geschorst: je kunt geen boeken meer uploaden en geen cadeaus maken. De beslissingen en bezwaarmogelijkheden staan hieronder.",
        "A sua conta está suspensa: já não pode carregar livros nem criar ofertas. As decisões e as vias de recurso estão abaixo.",
    ];
    /// My books heading.
    MyBooks => ["Mes livres", "My books", "Meine Bücher", "Mis libros", "I miei libri", "Mijn boeken", "Os meus livros"];
    /// No book yet.
    NoBooks => ["Aucun livre pour l’instant.", "No books yet.", "Noch keine Bücher.", "Todavía no hay libros.", "Ancora nessun libro.", "Nog geen boeken.", "Ainda não há livros."];
    /// Upload link / title.
    UploadBook => ["Déposer un livre", "Upload a book", "Buch hochladen", "Subir un libro", "Carica un libro", "Boek uploaden", "Carregar um livro"];
    /// Decisions heading.
    Decisions => ["Décisions me concernant", "Decisions about me", "Entscheidungen zu meinem Konto", "Decisiones que me afectan", "Decisioni che mi riguardano", "Beslissingen over mij", "Decisões que me dizem respeito"];
    /// Storage used.
    StorageUsed => ["Espace utilisé\u{a0}: {used} sur {quota}.", "Storage used: {used} of {quota}.", "Belegter Speicher: {used} von {quota}.", "Espacio usado: {used} de {quota}.", "Spazio usato: {used} su {quota}.", "Gebruikte opslag: {used} van {quota}.", "Espaço usado: {used} de {quota}."];
    /// Close account heading/button.
    CloseAccount => ["Fermer mon compte", "Close my account", "Konto schließen", "Cerrar mi cuenta", "Chiudi il mio account", "Mijn account sluiten", "Encerrar a minha conta"];
    /// Close account explanation.
    CloseAccountHelp => [
        "Vos livres sont effacés et leurs cadeaux annulés\u{a0}: leurs codes ne fonctionneront plus. Vos données d’identification sont conservées pendant la durée légale, puis effacées.",
        "Your books are erased and their gifts cancelled: their codes will stop working. Your identification data is kept for the legal period, then erased.",
        "Ihre Bücher werden gelöscht und ihre Geschenke storniert: Die Codes funktionieren dann nicht mehr. Ihre Identifikationsdaten werden für die gesetzliche Frist aufbewahrt und danach gelöscht.",
        "Tus libros se borran y sus regalos se anulan: sus códigos dejarán de funcionar. Tus datos de identificación se conservan durante el plazo legal y después se borran.",
        "I tuoi libri vengono cancellati e i loro regali annullati: i codici smetteranno di funzionare. I dati di identificazione sono conservati per il periodo di legge, poi cancellati.",
        "Je boeken worden gewist en hun cadeaus geannuleerd: de codes werken dan niet meer. Je identificatiegegevens worden de wettelijke termijn bewaard en daarna gewist.",
        "Os seus livros são apagados e as ofertas anuladas: os códigos deixam de funcionar. Os seus dados de identificação são conservados durante o prazo legal e depois apagados.",
    ];
    /// Close account confirmation checkbox.
    CloseConfirm => ["Je confirme la fermeture de mon compte", "I confirm closing my account", "Ich bestätige die Schließung meines Kontos", "Confirmo el cierre de mi cuenta", "Confermo la chiusura del mio account", "Ik bevestig het sluiten van mijn account", "Confirmo o encerramento da minha conta"];
    /// After closing.
    AccountClosed => ["Votre compte est fermé.", "Your account is closed.", "Ihr Konto ist geschlossen.", "Tu cuenta está cerrada.", "Il tuo account è chiuso.", "Je account is gesloten.", "A sua conta está encerrada."];

    // ----- identity -----
    /// Identity title.
    IdentityTitle => ["Identification", "Identification", "Identifikation", "Identificación", "Identificazione", "Identificatie", "Identificação"];
    /// Identity explanation.
    IdentityIntro => [
        "Ces informations ne sont jamais publiées. Elles permettent d’identifier qui met un contenu en ligne et de prouver la déclaration de droits. La loi oblige l’hébergeur à conserver celles qu’il recueille (LCEN, art. 6, V\u{a0}; décret n° 2021-1362). Nous ne demandons ni téléphone, ni date de naissance.",
        "This information is never published. It identifies who puts content online and supports the rights declaration. French law obliges a host to keep what it collects (LCEN, art. 6, V; décret n° 2021-1362). We ask for neither a telephone number nor a date of birth.",
        "Diese Angaben werden nie veröffentlicht. Sie zeigen, wer einen Inhalt online stellt, und belegen die Rechteerklärung. Das französische Recht verpflichtet Hoster, aufzubewahren, was sie erheben (LCEN, Art. 6, V; décret n° 2021-1362). Wir fragen weder nach Telefon noch nach Geburtsdatum.",
        "Estos datos no se publican nunca. Permiten identificar a quien pone un contenido en línea y probar la declaración de derechos. La ley francesa obliga al alojador a conservar los que recoge (LCEN, art. 6, V; décret n° 2021-1362). No pedimos ni teléfono ni fecha de nacimiento.",
        "Queste informazioni non vengono mai pubblicate. Permettono di identificare chi mette online un contenuto e di provare la dichiarazione dei diritti. La legge francese obbliga l’hosting a conservare quelle che raccoglie (LCEN, art. 6, V; décret n° 2021-1362). Non chiediamo né telefono né data di nascita.",
        "Deze gegevens worden nooit gepubliceerd. Ze tonen wie iets online zet en ondersteunen de rechtenverklaring. De Franse wet verplicht een host te bewaren wat hij verzamelt (LCEN, art. 6, V; décret n° 2021-1362). We vragen geen telefoonnummer en geen geboortedatum.",
        "Estas informações nunca são publicadas. Permitem identificar quem coloca um conteúdo em linha e provar a declaração de direitos. A lei francesa obriga o alojamento a conservar as que recolhe (LCEN, art. 6, V; décret n° 2021-1362). Não pedimos telefone nem data de nascimento.",
    ];
    /// Person or organisation.
    KindLegend => ["Vous êtes", "You are", "Sie sind", "Eres", "Sei", "Je bent", "É"];
    /// Natural person.
    KindPerson => ["une personne", "a person", "eine Person", "una persona", "una persona", "een persoon", "uma pessoa"];
    /// Organisation.
    KindOrganisation => ["une entreprise ou une association", "a company or an association", "ein Unternehmen oder ein Verein", "una empresa o una asociación", "un’impresa o un’associazione", "een bedrijf of vereniging", "uma empresa ou associação"];
    /// Name.
    NameLabel => ["Nom et prénom, ou raison sociale", "Full name, or company name", "Vor- und Nachname oder Firmenname", "Nombre y apellidos, o razón social", "Nome e cognome, o ragione sociale", "Voor- en achternaam, of bedrijfsnaam", "Nome completo, ou denominação social"];
    /// Representative.
    RepresentativeLabel => ["Pour une entreprise\u{a0}: la personne qui agit pour elle", "For a company: the person acting for it", "Für ein Unternehmen: die handelnde Person", "Para una empresa: la persona que actúa en su nombre", "Per un’impresa: la persona che agisce per essa", "Voor een bedrijf: de persoon die namens het bedrijf handelt", "Para uma empresa: a pessoa que age em seu nome"];
    /// Address.
    AddressLabel => ["Adresse postale", "Postal address", "Postanschrift", "Dirección postal", "Indirizzo postale", "Postadres", "Morada"];
    /// Identity form error.
    IdentityInvalid => [
        "Indiquez au moins le nom et l’adresse postale (et, pour une entreprise, la personne qui agit pour elle).",
        "Give at least the name and the postal address (and, for a company, the person acting for it).",
        "Geben Sie mindestens Name und Postanschrift an (und bei einem Unternehmen die handelnde Person).",
        "Indica al menos el nombre y la dirección postal (y, para una empresa, la persona que actúa en su nombre).",
        "Indica almeno nome e indirizzo postale (e, per un’impresa, la persona che agisce per essa).",
        "Vul ten minste naam en postadres in (en, voor een bedrijf, wie namens het bedrijf handelt).",
        "Indique pelo menos o nome e a morada (e, para uma empresa, a pessoa que age em seu nome).",
    ];

    // ----- upload -----
    /// Upload limits.
    UploadLimits => ["EPUB ou PDF sans DRM, {max} au plus.", "EPUB or PDF without DRM, {max} at most.", "EPUB oder PDF ohne DRM, höchstens {max}.", "EPUB o PDF sin DRM, {max} como máximo.", "EPUB o PDF senza DRM, al massimo {max}.", "EPUB of pdf zonder DRM, hoogstens {max}.", "EPUB ou PDF sem DRM, {max} no máximo."];
    /// File field.
    FileLabel => ["Fichier", "File", "Datei", "Archivo", "File", "Bestand", "Ficheiro"];
    /// Title field.
    TitleLabel => ["Titre", "Title", "Titel", "Título", "Titolo", "Titel", "Título"];
    /// Author field.
    AuthorLabel => ["Autrice ou auteur", "Author", "Autor/in", "Autor o autora", "Autore o autrice", "Auteur", "Autor ou autora"];
    /// ISBN field.
    IsbnLabel => ["ISBN du livre numérique", "ISBN of the eBook", "ISBN des E-Books", "ISBN del libro electrónico", "ISBN del libro digitale", "ISBN van het e-book", "ISBN do livro digital"];
    /// Language field.
    LanguageLabel => ["Langue du livre (fr, en…)", "Language of the book (fr, en…)", "Sprache des Buches (fr, en…)", "Idioma del libro (fr, en…)", "Lingua del libro (fr, en…)", "Taal van het boek (fr, en…)", "Língua do livro (fr, en…)"];
    /// Basis legend.
    BasisLegend => ["Sur quelle base pouvez-vous diffuser ce fichier\u{a0}?", "On what basis may you distribute this file?", "Auf welcher Grundlage dürfen Sie diese Datei verbreiten?", "¿Con qué base puedes difundir este archivo?", "Su quale base puoi diffondere questo file?", "Op welke grond mag je dit bestand verspreiden?", "Com que base pode difundir este ficheiro?"];
    /// Own work.
    BasisOwnWork => [
        "J’en suis l’auteur ou l’éditeur et je détiens les droits numériques",
        "I am its author or publisher and hold the digital rights",
        "Ich bin Autor/in oder Verlag und halte die digitalen Rechte",
        "Soy su autor o editorial y tengo los derechos digitales",
        "Ne sono l’autore o l’editore e detengo i diritti digitali",
        "Ik ben de auteur of uitgever en heb de digitale rechten",
        "Sou o autor ou editor e detenho os direitos digitais",
    ];
    /// Public domain.
    BasisPublicDomain => ["L’œuvre est dans le domaine public en France", "The work is in the public domain in France", "Das Werk ist in Frankreich gemeinfrei", "La obra es de dominio público en Francia", "L’opera è di pubblico dominio in Francia", "Het werk is in Frankrijk publiek domein", "A obra está no domínio público em França"];
    /// Open licence.
    BasisOpenLicence => ["L’œuvre est sous licence libre", "The work is under an open licence", "Das Werk steht unter einer freien Lizenz", "La obra tiene una licencia libre", "L’opera è sotto licenza libera", "Het werk valt onder een open licentie", "A obra tem uma licença livre"];
    /// Licensed distributor.
    BasisLicensedDistributor => ["Je suis diffuseur autorisé par l’ayant droit", "I am a distributor licensed by the rights holder", "Ich bin vom Rechteinhaber autorisierter Vertrieb", "Soy distribuidor autorizado por el titular de los derechos", "Sono distributore autorizzato dal titolare dei diritti", "Ik ben distributeur met toestemming van de rechthebbende", "Sou distribuidor autorizado pelo titular dos direitos"];
    /// Public domain: death year.
    DeathYearLabel => [
        "Domaine public\u{a0}: année de décès de l’autrice ou de l’auteur (et du traducteur, s’il y en a un)",
        "Public domain: year the author died (and the translator, if any)",
        "Gemeinfrei: Todesjahr des Autors (und ggf. des Übersetzers)",
        "Dominio público: año de fallecimiento del autor (y del traductor, si lo hay)",
        "Pubblico dominio: anno di morte dell’autore (e del traduttore, se c’è)",
        "Publiek domein: sterfjaar van de auteur (en van de vertaler, als die er is)",
        "Domínio público: ano da morte do autor (e do tradutor, se houver)",
    ];
    /// Open licence choice.
    LicenceLabel => ["Licence libre", "Open licence", "Freie Lizenz", "Licencia libre", "Licenza libera", "Open licentie", "Licença livre"];
    /// Licensed distributor details.
    LicensorLabel => [
        "Diffuseur\u{a0}: ayant droit et référence du contrat",
        "Distributor: rights holder and contract reference",
        "Vertrieb: Rechteinhaber und Vertragsreferenz",
        "Distribuidor: titular de los derechos y referencia del contrato",
        "Distributore: titolare dei diritti e riferimento del contratto",
        "Distributeur: rechthebbende en contractreferentie",
        "Distribuidor: titular dos direitos e referência do contrato",
    ];
    /// The declaration (version: see `routes::books::DECLARATION_VERSION`).
    DeclarationText => [
        "Je déclare sur l’honneur détenir les droits nécessaires pour héberger ce fichier et le remettre à toute personne qui détient une carte cadeau que je crée. Ce n’est pas un livre acheté en librairie. J’accorde à l’hébergeur une licence limitée à cet hébergement et à cette remise. Je sais qu’une fausse déclaration entraîne le retrait du livre et la suspension de mon compte.",
        "I declare on my honour that I hold the rights needed to host this file and deliver it to anyone holding a gift card I create. It is not a book bought from a store. I grant the host a licence limited to this hosting and delivery. I know that a false declaration leads to the book’s removal and my account’s suspension.",
        "Ich erkläre, die nötigen Rechte zu besitzen, um diese Datei hosten und an jede Person ausliefern zu lassen, die eine von mir erstellte Geschenkkarte besitzt. Es ist kein im Handel gekauftes Buch. Ich räume dem Hoster eine auf dieses Hosting und diese Auslieferung beschränkte Lizenz ein. Mir ist bekannt, dass eine falsche Erklärung zur Entfernung des Buches und zur Sperrung meines Kontos führt.",
        "Declaro bajo mi responsabilidad que tengo los derechos necesarios para alojar este archivo y entregarlo a quien tenga una tarjeta regalo que yo cree. No es un libro comprado en una librería. Concedo al alojador una licencia limitada a este alojamiento y entrega. Sé que una declaración falsa conlleva la retirada del libro y la suspensión de mi cuenta.",
        "Dichiaro sul mio onore di detenere i diritti necessari per ospitare questo file e consegnarlo a chiunque possieda un biglietto regalo da me creato. Non è un libro acquistato in libreria. Concedo all’hosting una licenza limitata a questo hosting e a questa consegna. So che una dichiarazione falsa comporta la rimozione del libro e la sospensione del mio account.",
        "Ik verklaar op erewoord dat ik de rechten heb om dit bestand te laten bewaren en te laten bezorgen aan iedereen die een cadeaukaart heeft die ik maak. Het is geen gekocht boek. Ik geef de hostingdienst een licentie die beperkt is tot dit bewaren en bezorgen. Ik weet dat een valse verklaring leidt tot verwijdering van het boek en schorsing van mijn account.",
        "Declaro sob compromisso de honra que detenho os direitos necessários para alojar este ficheiro e entregá-lo a quem tiver um cartão de oferta criado por mim. Não é um livro comprado numa livraria. Concedo ao alojamento uma licença limitada a este alojamento e entrega. Sei que uma declaração falsa leva à remoção do livro e à suspensão da minha conta.",
    ];
    /// Upload button.
    UploadButton => ["Déposer", "Upload", "Hochladen", "Subir", "Carica", "Uploaden", "Carregar"];
    /// No file.
    ErrNoFile => ["Choisissez un fichier.", "Choose a file.", "Wählen Sie eine Datei.", "Elige un archivo.", "Scegli un file.", "Kies een bestand.", "Escolha um ficheiro."];
    /// File too large.
    ErrTooLarge => ["Le fichier dépasse {max}.", "The file is larger than {max}.", "Die Datei ist größer als {max}.", "El archivo supera {max}.", "Il file supera {max}.", "Het bestand is groter dan {max}.", "O ficheiro excede {max}."];
    /// Not EPUB/PDF.
    ErrType => ["Seuls les fichiers EPUB et PDF sont acceptés.", "Only EPUB and PDF files are accepted.", "Nur EPUB- und PDF-Dateien werden angenommen.", "Solo se aceptan archivos EPUB y PDF.", "Sono accettati solo file EPUB e PDF.", "Alleen EPUB- en pdf-bestanden worden aanvaard.", "Só são aceites ficheiros EPUB e PDF."];
    /// Damaged EPUB.
    ErrDamaged => [
        "Ce fichier EPUB est endommagé, ou sa fiche de métadonnées ne peut pas être lue.",
        "This EPUB file is damaged, or its metadata cannot be read.",
        "Diese EPUB-Datei ist beschädigt, oder ihre Metadaten sind nicht lesbar.",
        "Este archivo EPUB está dañado o sus metadatos no se pueden leer.",
        "Questo file EPUB è danneggiato o i suoi metadati non sono leggibili.",
        "Dit EPUB-bestand is beschadigd, of de metagegevens zijn niet leesbaar.",
        "Este ficheiro EPUB está danificado ou os seus metadados não podem ser lidos.",
    ];
    /// DRM refused.
    ErrDrm => [
        "Ce fichier est protégé par DRM\u{a0}: il ne peut pas être hébergé. Un livre acheté s’offre avec l’option cadeau de la librairie.",
        "This file is protected by DRM: it cannot be hosted. A bought book is given with the store’s gift option.",
        "Diese Datei ist DRM-geschützt und kann nicht gehostet werden. Ein gekauftes Buch verschenkt man über die Geschenkoption des Shops.",
        "Este archivo está protegido con DRM: no puede alojarse. Un libro comprado se regala con la opción de regalo de la librería.",
        "Questo file è protetto da DRM: non può essere ospitato. Un libro acquistato si regala con l’opzione regalo della libreria.",
        "Dit bestand is met DRM beveiligd en kan niet worden bewaard. Een gekocht boek geef je met de cadeauoptie van de winkel.",
        "Este ficheiro está protegido por DRM: não pode ser alojado. Um livro comprado oferece-se com a opção de oferta da livraria.",
    ];
    /// Declaration missing.
    ErrDeclaration => ["Choisissez une base de droits et cochez la déclaration.", "Choose a rights basis and tick the declaration.", "Wählen Sie eine Rechtegrundlage und bestätigen Sie die Erklärung.", "Elige una base de derechos y marca la declaración.", "Scegli una base dei diritti e spunta la dichiarazione.", "Kies een rechtsgrond en vink de verklaring aan.", "Escolha uma base de direitos e assinale a declaração."];
    /// Title/author missing.
    ErrTitle => ["Indiquez le titre et l’autrice ou l’auteur.", "Give the title and the author.", "Geben Sie Titel und Autor/in an.", "Indica el título y el autor.", "Indica titolo e autore.", "Vul titel en auteur in.", "Indique o título e o autor."];
    /// Bad ISBN.
    ErrIsbn => ["Cet ISBN n’est pas valable.", "This ISBN is not valid.", "Diese ISBN ist ungültig.", "Este ISBN no es válido.", "Questo ISBN non è valido.", "Dit ISBN is ongeldig.", "Este ISBN não é válido."];
    /// Blocked hash.
    ErrBlockedFile => [
        "Ce fichier a été retiré après un signalement\u{a0}: il ne peut pas être déposé à nouveau.",
        "This file was removed after a notice: it cannot be uploaded again.",
        "Diese Datei wurde nach einer Meldung entfernt und kann nicht erneut hochgeladen werden.",
        "Este archivo fue retirado tras una denuncia: no puede volver a subirse.",
        "Questo file è stato rimosso dopo una segnalazione: non può essere ricaricato.",
        "Dit bestand is na een melding verwijderd en kan niet opnieuw worden geüpload.",
        "Este ficheiro foi removido após uma denúncia: não pode ser carregado de novo.",
    ];
    /// Blocked ISBN.
    ErrBlockedIsbn => [
        "Ce livre (ISBN {isbn}) a été retiré après un signalement\u{a0}: il ne peut pas être déposé à nouveau.",
        "This book (ISBN {isbn}) was removed after a notice: it cannot be uploaded again.",
        "Dieses Buch (ISBN {isbn}) wurde nach einer Meldung entfernt und kann nicht erneut hochgeladen werden.",
        "Este libro (ISBN {isbn}) fue retirado tras una denuncia: no puede volver a subirse.",
        "Questo libro (ISBN {isbn}) è stato rimosso dopo una segnalazione: non può essere ricaricato.",
        "Dit boek (ISBN {isbn}) is na een melding verwijderd en kan niet opnieuw worden geüpload.",
        "Este livro (ISBN {isbn}) foi removido após uma denúncia: não pode ser carregado de novo.",
    ];
    /// Account quota.
    ErrQuotaAccount => ["Votre espace est plein ({quota}).", "Your storage is full ({quota}).", "Ihr Speicher ist voll ({quota}).", "Tu espacio está lleno ({quota}).", "Il tuo spazio è pieno ({quota}).", "Je opslag is vol ({quota}).", "O seu espaço está cheio ({quota})."];
    /// Global quota.
    ErrQuotaTotal => ["Le rayonnage est plein. Réessayez plus tard.", "The shelf is full. Please try again later.", "Das Regal ist voll. Bitte später erneut versuchen.", "La estantería está llena. Inténtalo más tarde.", "Lo scaffale è pieno. Riprova più tardi.", "De plank is vol. Probeer het later opnieuw.", "A estante está cheia. Tente mais tarde."];
    /// Public domain not proven.
    ErrNotPublicDomain => [
        "En France, une œuvre entre dans le domaine public le 1er janvier qui suit le 70e anniversaire de la mort de son auteur. Indiquez une année de décès antérieure à {year}.",
        "In France a work enters the public domain on the 1 January after the 70th anniversary of its author’s death. Give a year of death before {year}.",
        "In Frankreich wird ein Werk am 1. Januar nach dem 70. Todestag seines Autors gemeinfrei. Geben Sie ein Todesjahr vor {year} an.",
        "En Francia, una obra pasa al dominio público el 1 de enero siguiente al 70.º aniversario de la muerte de su autor. Indica un año de fallecimiento anterior a {year}.",
        "In Francia un’opera entra nel pubblico dominio il 1° gennaio successivo al 70° anniversario della morte dell’autore. Indica un anno di morte anteriore al {year}.",
        "In Frankrijk wordt een werk publiek domein op 1 januari na de 70e verjaardag van het overlijden van de auteur. Geef een sterfjaar vóór {year}.",
        "Em França, uma obra entra no domínio público a 1 de janeiro seguinte ao 70.º aniversário da morte do autor. Indique um ano de morte anterior a {year}.",
    ];
    /// Licence missing.
    ErrLicence => ["Choisissez la licence.", "Choose the licence.", "Wählen Sie die Lizenz.", "Elige la licencia.", "Scegli la licenza.", "Kies de licentie.", "Escolha a licença."];
    /// Licensor missing.
    ErrLicensor => ["Indiquez l’ayant droit et la référence du contrat.", "Give the rights holder and the contract reference.", "Geben Sie Rechteinhaber und Vertragsreferenz an.", "Indica el titular de los derechos y la referencia del contrato.", "Indica il titolare dei diritti e il riferimento del contratto.", "Vul de rechthebbende en de contractreferentie in.", "Indique o titular dos direitos e a referência do contrato."];
    /// Too many concurrent uploads.
    ErrBusy => ["Trop de dépôts en cours. Réessayez dans un instant.", "Too many uploads in progress. Try again in a moment.", "Zu viele laufende Uploads. Bitte gleich erneut versuchen.", "Demasiadas subidas en curso. Inténtalo en un momento.", "Troppi caricamenti in corso. Riprova tra un momento.", "Te veel uploads tegelijk. Probeer het zo opnieuw.", "Demasiados carregamentos em curso. Tente daqui a pouco."];
    /// Cannot upload (suspended / identity).
    ErrCannotUpload => ["Votre compte ne peut pas déposer de livre pour l’instant.", "Your account cannot upload books at the moment.", "Ihr Konto kann derzeit keine Bücher hochladen.", "Tu cuenta no puede subir libros por ahora.", "Il tuo account al momento non può caricare libri.", "Je account kan op dit moment geen boeken uploaden.", "A sua conta não pode carregar livros de momento."];

    // ----- book page -----
    /// Book file line.
    BookFile => ["Fichier\u{a0}: {name}, {size}, SHA-256 {hash}", "File: {name}, {size}, SHA-256 {hash}", "Datei: {name}, {size}, SHA-256 {hash}", "Archivo: {name}, {size}, SHA-256 {hash}", "File: {name}, {size}, SHA-256 {hash}", "Bestand: {name}, {size}, SHA-256 {hash}", "Ficheiro: {name}, {size}, SHA-256 {hash}"];
    /// Declaration line.
    BookDeclared => ["Déclaration du {date}\u{a0}: {basis}", "Declaration of {date}: {basis}", "Erklärung vom {date}: {basis}", "Declaración del {date}: {basis}", "Dichiarazione del {date}: {basis}", "Verklaring van {date}: {basis}", "Declaração de {date}: {basis}"];
    /// Removed book.
    BookRemoved => ["Ce livre n’est plus hébergé\u{a0}: {reason}.", "This book is no longer hosted: {reason}.", "Dieses Buch wird nicht mehr gehostet: {reason}.", "Este libro ya no está alojado: {reason}.", "Questo libro non è più ospitato: {reason}.", "Dit boek wordt niet meer bewaard: {reason}.", "Este livro já não está alojado: {reason}."];
    /// Removal reason: deleted.
    RemovedDeleted => ["supprimé par son ayant droit", "deleted by its rights holder", "vom Rechteinhaber gelöscht", "borrado por su titular", "cancellato dal titolare", "verwijderd door de rechthebbende", "apagado pelo titular"];
    /// Removal reason: takedown.
    RemovedTakenDown => [
        "retiré par décision de l’hébergeur",
        "removed by a decision of the host",
        "durch eine Entscheidung des Hosters entfernt",
        "retirado por decisión del alojador",
        "rimosso per decisione dell’hosting",
        "verwijderd door een beslissing van de host",
        "retirado por decisão do alojamento",
    ];
    /// Removal reason: expired.
    RemovedExpired => ["plus aucun cadeau actif", "no active gift any more", "kein aktives Geschenk mehr", "ya no hay regalos activos", "nessun regalo più attivo", "geen actief cadeau meer", "já não há ofertas ativas"];
    /// Removal reason: account closed.
    RemovedClosed => ["compte fermé", "account closed", "Konto geschlossen", "cuenta cerrada", "account chiuso", "account gesloten", "conta encerrada"];
    /// Gifts heading.
    Gifts => ["Cadeaux", "Gifts", "Geschenke", "Regalos", "Regali", "Cadeaus", "Ofertas"];
    /// No gift.
    NoGifts => ["Aucun cadeau pour l’instant.", "No gifts yet.", "Noch keine Geschenke.", "Todavía no hay regalos.", "Ancora nessun regalo.", "Nog geen cadeaus.", "Ainda não há ofertas."];
    /// New gifts heading.
    NewGifts => ["Créer des cadeaux", "Create gifts", "Geschenke anlegen", "Crear regalos", "Crea regali", "Cadeaus maken", "Criar ofertas"];
    /// Count field.
    CountLabel => ["Nombre de cartes (1 à {max})", "Number of cards (1 to {max})", "Anzahl Karten (1 bis {max})", "Número de tarjetas (1 a {max})", "Numero di biglietti (da 1 a {max})", "Aantal kaarten (1 tot {max})", "Número de cartões (1 a {max})"];
    /// Giver field.
    GiverLabel => ["De la part de", "From", "Von", "De parte de", "Da parte di", "Van", "Da parte de"];
    /// Recipient field.
    RecipientLabel => ["Pour", "To", "Für", "Para", "Per", "Voor", "Para"];
    /// Message field.
    MessageLabel => ["Message", "Message", "Nachricht", "Mensaje", "Messaggio", "Bericht", "Mensagem"];
    /// Card language.
    CardLanguageLabel => ["Langue de la carte", "Language of the card", "Sprache der Karte", "Idioma de la tarjeta", "Lingua del biglietto", "Taal van de kaart", "Língua do cartão"];
    /// Reveal date.
    RevealLabel => ["À ouvrir à partir du (AAAA-MM-JJ)", "To be opened from (YYYY-MM-DD)", "Zu öffnen ab (JJJJ-MM-TT)", "Para abrir a partir del (AAAA-MM-DD)", "Da aprire dal (AAAA-MM-GG)", "Te openen vanaf (JJJJ-MM-DD)", "Para abrir a partir de (AAAA-MM-DD)"];
    /// Create button.
    CreateGifts => ["Créer", "Create", "Anlegen", "Crear", "Crea", "Maken", "Criar"];
    /// Code label.
    CodeLabel => ["Code", "Code", "Code", "Código", "Codice", "Code", "Código"];
    /// Gift live.
    GiftLive => ["actif", "active", "aktiv", "activo", "attivo", "actief", "ativo"];
    /// Gift pending.
    GiftPending => ["en attente du service eBook Cadeau", "waiting for the eBook Cadeau service", "wartet auf den eBook-Cadeau-Dienst", "a la espera del servicio eBook Cadeau", "in attesa del servizio eBook Cadeau", "wacht op de eBook Cadeau-dienst", "à espera do serviço eBook Cadeau"];
    /// Gift cancelled.
    GiftCancelled => ["annulé", "cancelled", "storniert", "anulado", "annullato", "geannuleerd", "anulado"];
    /// Deliveries.
    Deliveries => ["remis {n} fois", "delivered {n} times", "{n}-mal ausgeliefert", "entregado {n} veces", "consegnato {n} volte", "{n} keer bezorgd", "entregue {n} vezes"];
    /// Card for home printing.
    CardHome => ["Carte à imprimer (A4)", "Card to print (A4)", "Karte zum Drucken (A4)", "Tarjeta para imprimir (A4)", "Biglietto da stampare (A4)", "Kaart om te printen (A4)", "Cartão para imprimir (A4)"];
    /// Card for printers.
    CardPro => ["Carte pour imprimeur", "Card for a printer", "Karte für die Druckerei", "Tarjeta para imprenta", "Biglietto per tipografia", "Kaart voor de drukker", "Cartão para gráfica"];
    /// Designer link.
    Designer => ["Personnaliser dans le créateur de cartes", "Customise in the card designer", "Im Kartengestalter anpassen", "Personalizar en el creador de tarjetas", "Personalizza nel creatore di biglietti", "Aanpassen in de kaartontwerper", "Personalizar no criador de cartões"];
    /// Reissue button.
    Reissue => ["Nouveau code (carte perdue)", "New code (lost card)", "Neuer Code (Karte verloren)", "Nuevo código (tarjeta perdida)", "Nuovo codice (biglietto perso)", "Nieuwe code (kaart kwijt)", "Novo código (cartão perdido)"];
    /// Cancel button.
    CancelGift => ["Annuler ce cadeau", "Cancel this gift", "Dieses Geschenk stornieren", "Anular este regalo", "Annulla questo regalo", "Dit cadeau annuleren", "Anular esta oferta"];
    /// Forget button.
    ForgetGift => ["Effacer les prénoms et le message", "Erase the names and the message", "Namen und Nachricht löschen", "Borrar los nombres y el mensaje", "Cancella i nomi e il messaggio", "Namen en bericht wissen", "Apagar os nomes e a mensagem"];
    /// Export heading.
    ExportTitle => ["Vos données", "Your data", "Ihre Daten", "Tus datos", "I tuoi dati", "Je gegevens", "Os seus dados"];
    /// What the export holds.
    ExportHelp => [
        "Compte, identité, livres, déclarations, cadeaux, remises et décisions, dans un fichier JSON. Les fichiers des livres et les codes des cartes n’y sont pas.",
        "Account, identity, books, declarations, gifts, deliveries and decisions, in one JSON file. The book files and the codes of the cards are not in it.",
        "Konto, Identität, Bücher, Erklärungen, Geschenke, Auslieferungen und Entscheidungen in einer JSON-Datei. Die Buchdateien und die Codes der Karten sind nicht enthalten.",
        "Cuenta, identidad, libros, declaraciones, regalos, entregas y decisiones, en un archivo JSON. No incluye los archivos de los libros ni los códigos de las tarjetas.",
        "Account, identità, libri, dichiarazioni, regali, consegne e decisioni, in un file JSON. Non contiene i file dei libri né i codici dei biglietti.",
        "Account, identiteit, boeken, verklaringen, cadeaus, leveringen en beslissingen in één JSON-bestand. De boekbestanden en de codes van de kaarten zitten er niet in.",
        "Conta, identidade, livros, declarações, ofertas, entregas e decisões, num ficheiro JSON. Não inclui os ficheiros dos livros nem os códigos dos cartões.",
    ];
    /// Export link.
    ExportLink => ["Télécharger mes données", "Download my data", "Meine Daten herunterladen", "Descargar mis datos", "Scarica i miei dati", "Mijn gegevens downloaden", "Descarregar os meus dados"];
    /// Retry button.
    Retry => ["Réessayer", "Try again", "Erneut versuchen", "Reintentar", "Riprova", "Opnieuw proberen", "Tentar novamente"];
    /// Delete book.
    DeleteBook => ["Supprimer ce livre", "Delete this book", "Dieses Buch löschen", "Borrar este libro", "Cancella questo libro", "Dit boek verwijderen", "Apagar este livro"];
    /// Delete book explanation.
    DeleteBookHelp => [
        "Le fichier est effacé et tous ses cadeaux sont annulés\u{a0}: leurs codes ne fonctionneront plus.",
        "The file is erased and all its gifts are cancelled: their codes will stop working.",
        "Die Datei wird gelöscht und alle Geschenke storniert: Die Codes funktionieren dann nicht mehr.",
        "El archivo se borra y todos sus regalos se anulan: sus códigos dejarán de funcionar.",
        "Il file viene cancellato e tutti i suoi regali annullati: i codici smetteranno di funzionare.",
        "Het bestand wordt gewist en alle cadeaus worden geannuleerd: de codes werken dan niet meer.",
        "O ficheiro é apagado e todas as ofertas anuladas: os códigos deixam de funcionar.",
    ];
    /// Gift form error.
    ErrGiftForm => [
        "Vérifiez le nombre de cartes (1 à {max}), la langue et la date (AAAA-MM-JJ). Les textes ont des longueurs limitées.",
        "Check the number of cards (1 to {max}), the language and the date (YYYY-MM-DD). Texts have limited lengths.",
        "Prüfen Sie Anzahl der Karten (1 bis {max}), Sprache und Datum (JJJJ-MM-TT). Die Texte sind in der Länge begrenzt.",
        "Revisa el número de tarjetas (1 a {max}), el idioma y la fecha (AAAA-MM-DD). Los textos tienen una longitud limitada.",
        "Controlla il numero di biglietti (da 1 a {max}), la lingua e la data (AAAA-MM-GG). I testi hanno una lunghezza limitata.",
        "Controleer het aantal kaarten (1 tot {max}), de taal en de datum (JJJJ-MM-DD). Teksten hebben een beperkte lengte.",
        "Verifique o número de cartões (1 a {max}), a língua e a data (AAAA-MM-DD). Os textos têm um comprimento limitado.",
    ];
    /// Core failure.
    ErrCore => [
        "Le service eBook Cadeau n’a pas répondu ({detail}). Ce qui n’a pas abouti reste en attente\u{a0}: réessayez plus tard.",
        "The eBook Cadeau service did not answer ({detail}). What did not go through stays pending: try again later.",
        "Der eBook-Cadeau-Dienst hat nicht geantwortet ({detail}). Was nicht durchging, bleibt offen: Bitte später erneut versuchen.",
        "El servicio eBook Cadeau no ha respondido ({detail}). Lo que no se completó queda pendiente: inténtalo más tarde.",
        "Il servizio eBook Cadeau non ha risposto ({detail}). Ciò che non è andato a buon fine resta in sospeso: riprova più tardi.",
        "De eBook Cadeau-dienst antwoordde niet ({detail}). Wat niet lukte, blijft openstaan: probeer het later opnieuw.",
        "O serviço eBook Cadeau não respondeu ({detail}). O que não foi concluído fica pendente: tente mais tarde.",
    ];

    // ----- notices -----
    /// Notice form title.
    NoticeTitle => ["Signaler un contenu illicite", "Report illegal content", "Rechtswidrige Inhalte melden", "Denunciar un contenido ilícito", "Segnala un contenuto illecito", "Illegale inhoud melden", "Denunciar um conteúdo ilícito"];
    /// Notice form explanation.
    NoticeIntro => [
        "Ce formulaire suit l’article 16 du règlement européen sur les services numériques (DSA). Aucun compte n’est nécessaire. La personne qui tient ce rayonnage est prévenue aussitôt et décide avec diligence.",
        "This form follows article 16 of the EU Digital Services Act (DSA). No account is needed. The person who runs this shelf is told at once and decides diligently.",
        "Dieses Formular folgt Artikel 16 des Gesetzes über digitale Dienste (DSA). Ein Konto ist nicht nötig. Die Person, die dieses Regal führt, wird sofort benachrichtigt und entscheidet sorgfältig.",
        "Este formulario sigue el artículo 16 del Reglamento europeo de Servicios Digitales (DSA). No hace falta cuenta. Se avisa enseguida a quien gestiona este estante, que decide con diligencia.",
        "Questo modulo segue l’articolo 16 del regolamento europeo sui servizi digitali (DSA). Non serve un account. Chi gestisce questo scaffale viene avvisato subito e decide con diligenza.",
        "Dit formulier volgt artikel 16 van de Europese digitaledienstenverordening (DSA). Een account is niet nodig. Wie deze plank beheert, krijgt meteen bericht en beslist zorgvuldig.",
        "Este formulário segue o artigo 16.º do Regulamento dos Serviços Digitais (DSA). Não é necessária conta. A pessoa que gere esta estante é avisada de imediato e decide com diligência.",
    ];
    /// Category legend.
    CategoryLegend => ["Nature du contenu", "Kind of content", "Art des Inhalts", "Tipo de contenido", "Tipo di contenuto", "Soort inhoud", "Tipo de conteúdo"];
    /// Copyright.
    CategoryCopyright => ["atteinte au droit d’auteur ou aux droits voisins", "infringement of copyright or related rights", "Verletzung des Urheberrechts oder verwandter Schutzrechte", "infracción de los derechos de autor o afines", "violazione del diritto d’autore o dei diritti connessi", "inbreuk op het auteursrecht of naburige rechten", "violação dos direitos de autor ou conexos"];
    /// Other illegal content.
    CategoryOther => ["autre contenu illicite", "other illegal content", "sonstiger rechtswidriger Inhalt", "otro contenido ilícito", "altro contenuto illecito", "andere illegale inhoud", "outro conteúdo ilícito"];
    /// Location field.
    LocationLabel => [
        "Où se trouve le contenu\u{a0}? Adresse exacte (URL), identifiant du livre ou du cadeau, ou code imprimé sur une carte\u{a0}; indiquez aussi le titre et l’autrice ou l’auteur",
        "Where is the content? Exact address (URL), book or gift identifier, or the code printed on a card; please add the title and author",
        "Wo befindet sich der Inhalt? Genaue Adresse (URL), Kennung des Buches oder Geschenks oder der Code auf einer Karte; bitte nennen Sie auch Titel und Autor",
        "¿Dónde está el contenido? Dirección exacta (URL), identificador del libro o del regalo, o código impreso en una tarjeta; indica también el título y el autor",
        "Dove si trova il contenuto? Indirizzo esatto (URL), identificativo del libro o del regalo, o codice stampato su un biglietto; indica anche titolo e autore",
        "Waar staat de inhoud? Exact adres (URL), nummer van het boek of cadeau, of de code op een kaart; vermeld ook titel en auteur",
        "Onde está o conteúdo? Endereço exato (URL), identificador do livro ou da oferta, ou código impresso num cartão; indique também o título e o autor",
    ];
    /// Explanation field.
    ExplanationLabel => ["Pourquoi ce contenu est-il illicite\u{a0}? Donnez des motifs précis", "Why is this content illegal? Give precise reasons", "Warum ist dieser Inhalt rechtswidrig? Bitte genau begründen", "¿Por qué es ilícito este contenido? Da motivos precisos", "Perché questo contenuto è illecito? Indica motivi precisi", "Waarom is deze inhoud illegaal? Geef precieze redenen", "Porque é ilícito este conteúdo? Indique motivos precisos"];
    /// Notifier's name.
    NotifierNameLabel => ["Votre nom", "Your name", "Ihr Name", "Tu nombre", "Il tuo nome", "Je naam", "O seu nome"];
    /// Exception of art. 16(2)(c).
    ExceptionLabel => [
        "Mon signalement concerne une infraction visée aux articles 3 à 7 de la directive 2011/93/UE (abus sexuels sur enfants)\u{a0}: nom et e-mail facultatifs",
        "My notice concerns an offence under Articles 3 to 7 of Directive 2011/93/EU (child sexual abuse): name and e-mail optional",
        "Meine Meldung betrifft eine Straftat nach Art. 3 bis 7 der Richtlinie 2011/93/EU (sexueller Missbrauch von Kindern): Name und E-Mail freiwillig",
        "Mi denuncia se refiere a un delito de los artículos 3 a 7 de la Directiva 2011/93/UE (abusos sexuales a menores): nombre y correo opcionales",
        "La mia segnalazione riguarda un reato di cui agli articoli da 3 a 7 della direttiva 2011/93/UE (abusi sessuali su minori): nome ed e-mail facoltativi",
        "Mijn melding betreft een strafbaar feit uit artikel 3 tot 7 van Richtlijn 2011/93/EU (seksueel misbruik van kinderen): naam en e-mail optioneel",
        "A minha denúncia diz respeito a uma infração dos artigos 3.º a 7.º da Diretiva 2011/93/UE (abuso sexual de crianças): nome e e-mail facultativos",
    ];
    /// Good-faith statement.
    GoodFaithLabel => [
        "Je déclare de bonne foi que les informations et allégations de ce signalement sont exactes et complètes.",
        "I declare in good faith that the information and allegations in this notice are accurate and complete.",
        "Ich erkläre in gutem Glauben, dass die Angaben und Behauptungen dieser Meldung richtig und vollständig sind.",
        "Declaro de buena fe que la información y las alegaciones de esta denuncia son exactas y completas.",
        "Dichiaro in buona fede che le informazioni e le affermazioni di questa segnalazione sono esatte e complete.",
        "Ik verklaar te goeder trouw dat de gegevens en beweringen in deze melding juist en volledig zijn.",
        "Declaro de boa-fé que as informações e alegações desta denúncia são exatas e completas.",
    ];
    /// Send button.
    SendNotice => ["Envoyer le signalement", "Send the notice", "Meldung senden", "Enviar la denuncia", "Invia la segnalazione", "Melding versturen", "Enviar a denúncia"];
    /// Notice form error.
    NoticeErr => [
        "Remplissez la localisation et l’explication, votre nom et votre e-mail (sauf l’exception ci-dessous), et cochez la déclaration de bonne foi.",
        "Fill in the location and the explanation, your name and e-mail (unless the exception below applies), and tick the good-faith statement.",
        "Füllen Sie Ort und Begründung, Ihren Namen und Ihre E-Mail (außer bei der Ausnahme unten) aus und bestätigen Sie die Erklärung in gutem Glauben.",
        "Rellena la ubicación y la explicación, tu nombre y correo (salvo la excepción de abajo) y marca la declaración de buena fe.",
        "Compila posizione e spiegazione, nome ed e-mail (salvo l’eccezione qui sotto) e spunta la dichiarazione di buona fede.",
        "Vul de plaats en de uitleg in, je naam en e-mail (behalve bij de uitzondering hieronder), en vink de verklaring te goeder trouw aan.",
        "Preencha a localização e a explicação, o seu nome e e-mail (salvo a exceção abaixo) e assinale a declaração de boa-fé.",
    ];
    /// Notice received title.
    NoticeReceivedTitle => ["Signalement reçu", "Notice received", "Meldung erhalten", "Denuncia recibida", "Segnalazione ricevuta", "Melding ontvangen", "Denúncia recebida"];
    /// Notice received.
    NoticeReceived => [
        "Votre signalement est enregistré sous la référence {id}. Gardez-la\u{a0}: nous vous écrirons quand une décision sera prise.",
        "Your notice is recorded under the reference {id}. Keep it: we will write to you when a decision is made.",
        "Ihre Meldung ist unter dem Zeichen {id} erfasst. Bewahren Sie es auf: Wir schreiben Ihnen, sobald entschieden ist.",
        "Tu notificación está registrada con la referencia {id}. Guárdala: te escribiremos cuando se tome una decisión.",
        "La tua segnalazione è registrata con il riferimento {id}. Conservalo: ti scriveremo quando sarà presa una decisione.",
        "Uw melding is geregistreerd onder nummer {id}. Bewaar het: we schrijven u zodra er een beslissing is.",
        "A sua notificação está registada com a referência {id}. Guarde-a: escrever-lhe-emos quando houver uma decisão.",
    ];
    /// Acknowledgement subject.
    MailNoticeAckSubject => ["Signalement {id} reçu — {shelf}", "Notice {id} received — {shelf}", "Meldung {id} erhalten — {shelf}", "Denuncia {id} recibida — {shelf}", "Segnalazione {id} ricevuta — {shelf}", "Melding {id} ontvangen — {shelf}", "Denúncia {id} recebida — {shelf}"];
    /// Acknowledgement body.
    MailNoticeAckBody => [
        "Bonjour,\n\n{shelf} a bien reçu, le {date}, un signalement enregistré sous la référence {id}, avec votre adresse.\n\nUne personne l’examine\u{a0}; nous vous informerons de la décision et des voies de recours.\nSi vous n’avez rien signalé, ignorez ce message.\n",
        "Hello,\n\nOn {date}, {shelf} received a notice recorded under the reference {id}, with your address.\n\nA person is examining it; we will tell you the decision and the means of redress.\nIf you reported nothing, ignore this message.\n",
        "Guten Tag,\n\nam {date} ist bei {shelf} eine Meldung mit Ihrer Adresse eingegangen; sie trägt das Zeichen {id}.\n\nEine Person prüft sie; wir teilen Ihnen die Entscheidung und die Rechtsbehelfe mit.\nWenn Sie nichts gemeldet haben, ignorieren Sie diese Nachricht.\n",
        "Hola:\n\nEl {date}, {shelf} recibió una notificación con tu dirección, registrada con la referencia {id}.\n\nUna persona la examina; te informaremos de la decisión y de las vías de recurso.\nSi no has notificado nada, ignora este mensaje.\n",
        "Buongiorno,\n\nil {date} {shelf} ha ricevuto una segnalazione con il tuo indirizzo, registrata con il riferimento {id}.\n\nUna persona la sta esaminando; ti comunicheremo la decisione e i mezzi di ricorso.\nSe non hai segnalato nulla, ignora questo messaggio.\n",
        "Hallo,\n\nOp {date} heeft {shelf} een melding met uw adres ontvangen, geregistreerd onder nummer {id}.\n\nEen persoon bekijkt ze; we laten u de beslissing en de rechtsmiddelen weten.\nHebt u niets gemeld, negeer dan dit bericht.\n",
        "Olá,\n\nEm {date}, {shelf} recebeu uma notificação com o seu endereço, registada com a referência {id}.\n\nUma pessoa está a examiná-la; informá-lo-emos da decisão e das vias de recurso.\nSe não notificou nada, ignore esta mensagem.\n",
    ];
    /// Decision subject (to the notifier).
    MailNoticeDecisionSubject => ["Décision sur le signalement {id} — {shelf}", "Decision on notice {id} — {shelf}", "Entscheidung zur Meldung {id} — {shelf}", "Decisión sobre la denuncia {id} — {shelf}", "Decisione sulla segnalazione {id} — {shelf}", "Beslissing over melding {id} — {shelf}", "Decisão sobre a denúncia {id} — {shelf}"];
    /// Upheld (to the notifier).
    MailNoticeUpheld => [
        "Bonjour,\n\nÀ la suite de votre signalement {id}, le contenu n’est plus remis à personne et ses cartes ne fonctionnent plus. Le fichier est hors d’accès\u{a0}; il est effacé dès que la décision ne peut plus être contestée. Ce même fichier ne peut plus être déposé ici\u{a0}; un fichier modifié pourrait l’être, n’hésitez pas à nous le signaler.\n",
        "Hello,\n\nFollowing your notice {id}, the content is no longer delivered to anybody and its cards no longer work. The file is out of reach; it is erased as soon as the decision can no longer be contested. The same file can no longer be uploaded here; a modified one could be, and we invite you to report it.\n",
        "Guten Tag,\n\naufgrund Ihrer Meldung {id} wird der Inhalt niemandem mehr übergeben, und seine Karten funktionieren nicht mehr. Die Datei ist nicht mehr zugänglich; sie wird gelöscht, sobald die Entscheidung nicht mehr angefochten werden kann. Dieselbe Datei kann hier nicht mehr hochgeladen werden; bei einer veränderten Datei wäre es möglich, bitte melden Sie sie uns dann.\n",
        "Hola:\n\nTras tu notificación {id}, el contenido ya no se entrega a nadie y sus tarjetas han dejado de funcionar. El archivo está fuera de acceso; se borra en cuanto la decisión ya no pueda impugnarse. Ese mismo archivo ya no se puede subir aquí; uno modificado podría subirse, y te invitamos a notificarlo.\n",
        "Buongiorno,\n\nin seguito alla tua segnalazione {id}, il contenuto non viene più consegnato a nessuno e i suoi biglietti non funzionano più. Il file non è accessibile; viene cancellato appena la decisione non può più essere contestata. Lo stesso file non può più essere caricato qui; uno modificato potrebbe esserlo, e ti invitiamo a segnalarlo.\n",
        "Hallo,\n\nNaar aanleiding van uw melding {id} wordt de inhoud aan niemand meer bezorgd en werken de kaarten niet meer. Het bestand is ontoegankelijk; het wordt gewist zodra de beslissing niet meer kan worden aangevochten. Hetzelfde bestand kan hier niet meer worden geüpload; een gewijzigd bestand wel, en we vragen u dat dan te melden.\n",
        "Olá,\n\nNa sequência da sua notificação {id}, o conteúdo já não é entregue a ninguém e os seus cartões deixaram de funcionar. O ficheiro está fora de acesso; é apagado assim que a decisão já não possa ser contestada. Esse mesmo ficheiro já não pode ser carregado aqui; um ficheiro alterado poderia sê-lo, e convidamo-lo a notificá-lo.\n",
    ];
    /// Rejected (to the notifier).
    MailNoticeRejected => [
        "Bonjour,\n\nNous n’avons pas retiré le contenu visé par votre signalement {id}.\nMotifs\u{a0}: {reason}\n",
        "Hello,\n\nWe did not remove the content of your notice {id}.\nReasons: {reason}\n",
        "Guten Tag,\n\nwir haben den Inhalt Ihrer Meldung {id} nicht entfernt.\nGründe: {reason}\n",
        "Hola:\n\nNo hemos retirado el contenido de tu denuncia {id}.\nMotivos: {reason}\n",
        "Buongiorno,\n\nnon abbiamo rimosso il contenuto della tua segnalazione {id}.\nMotivi: {reason}\n",
        "Hallo,\n\nWe hebben de inhoud van je melding {id} niet verwijderd.\nRedenen: {reason}\n",
        "Olá,\n\nNão removemos o conteúdo da sua denúncia {id}.\nMotivos: {reason}\n",
    ];
    /// Redress for the notifier.
    MailNotifierRedress => [
        "\nVous pouvez contester cette décision en répondant à ce message, ou saisir le juge.\n",
        "\nYou can contest this decision by replying to this message, or go to court.\n",
        "\nSie können diese Entscheidung durch eine Antwort auf diese Nachricht anfechten oder das Gericht anrufen.\n",
        "\nPuedes impugnar esta decisión respondiendo a este mensaje o acudir a los tribunales.\n",
        "\nPuoi contestare questa decisione rispondendo a questo messaggio o rivolgerti al giudice.\n",
        "\nU kunt deze beslissing aanvechten door op dit bericht te antwoorden, of naar de rechter stappen.\n",
        "\nPode contestar esta decisão respondendo a esta mensagem ou recorrer ao tribunal.\n",
    ];
    /// Statement of reasons subject.
    MailSorSubject => ["Décision concernant votre livre « {title} » — {shelf}", "Decision about your book “{title}” — {shelf}", "Entscheidung zu Ihrem Buch „{title}“ — {shelf}", "Decisión sobre tu libro «{title}» — {shelf}", "Decisione sul tuo libro «{title}» — {shelf}", "Beslissing over je boek ‘{title}’ — {shelf}", "Decisão sobre o seu livro «{title}» — {shelf}"];
    /// Statement of reasons body (DSA art. 17).
    MailSorBody => [
        "Bonjour,\n\nExposé des motifs (règlement sur les services numériques, art. 17).\n\nDécision\u{a0}: votre livre «\u{a0}{title}\u{a0}» ({book}) n’est plus remis par {shelf} depuis le {date}. {effect}\nFaits et circonstances\u{a0}: {facts} {statement}\nFondement\u{a0}: {ground}\nMoyens automatisés\u{a0}: aucun pour décider\u{a0}; la décision a été prise par une personne.\n{false}\nVoies de recours\u{a0}:\n- une réclamation auprès de nous, dans les {days} jours suivant ce message, sans avoir à vous connecter\u{a0}: {link}\n- le juge.\nCe lien vaut signature\u{a0}: ne le transmettez pas.\n",
        "Hello,\n\nStatement of reasons (Digital Services Act, art. 17).\n\nDecision: your book “{title}” ({book}) has not been delivered by {shelf} since {date}. {effect}\nFacts and circumstances: {facts} {statement}\nGround: {ground}\nAutomated means: none to decide; the decision was taken by a person.\n{false}\nRedress:\n- a complaint to us, within {days} days of this message, without signing in: {link}\n- the courts.\nWhoever holds this link can complain in your name: do not pass it on.\n",
        "Guten Tag,\n\nBegründung (Gesetz über digitale Dienste, Art. 17).\n\nEntscheidung: Ihr Buch „{title}“ ({book}) wird von {shelf} seit dem {date} nicht mehr übergeben. {effect}\nTatsachen und Umstände: {facts} {statement}\nGrundlage: {ground}\nAutomatisierte Mittel: keine bei der Entscheidung; sie wurde von einer Person getroffen.\n{false}\nRechtsbehelfe:\n- eine Beschwerde bei uns, innerhalb von {days} Tagen nach dieser Nachricht, ohne Anmeldung: {link}\n- das Gericht.\nWer diesen Link hat, kann sich in Ihrem Namen beschweren: Geben Sie ihn nicht weiter.\n",
        "Hola:\n\nExposición de motivos (Reglamento de Servicios Digitales, art. 17).\n\nDecisión: tu libro «{title}» ({book}) ya no lo entrega {shelf} desde el {date}. {effect}\nHechos y circunstancias: {facts} {statement}\nFundamento: {ground}\nMedios automatizados: ninguno para decidir; la decisión la tomó una persona.\n{false}\nVías de recurso:\n- una reclamación ante nosotros, en los {days} días siguientes a este mensaje, sin iniciar sesión: {link}\n- los tribunales.\nQuien tenga este enlace puede reclamar en tu nombre: no lo reenvíes.\n",
        "Buongiorno,\n\nMotivazione (regolamento sui servizi digitali, art. 17).\n\nDecisione: il tuo libro «{title}» ({book}) non viene più consegnato da {shelf} dal {date}. {effect}\nFatti e circostanze: {facts} {statement}\nFondamento: {ground}\nStrumenti automatizzati: nessuno per decidere; la decisione è stata presa da una persona.\n{false}\nMezzi di ricorso:\n- un reclamo presso di noi, entro {days} giorni da questo messaggio, senza accedere: {link}\n- il giudice.\nChi ha questo link può reclamare a tuo nome: non inoltrarlo.\n",
        "Hallo,\n\nMotivering (digitaledienstenverordening, art. 17).\n\nBeslissing: uw boek “{title}” ({book}) wordt sinds {date} niet meer bezorgd door {shelf}. {effect}\nFeiten en omstandigheden: {facts} {statement}\nGrond: {ground}\nGeautomatiseerde middelen: geen bij de beslissing; die is door een persoon genomen.\n{false}\nRechtsmiddelen:\n- een klacht bij ons, binnen {days} dagen na dit bericht, zonder in te loggen: {link}\n- de rechter.\nWie deze link heeft, kan in uw naam klagen: geef hem niet door.\n",
        "Olá,\n\nExposição de motivos (Regulamento dos Serviços Digitais, art. 17.º).\n\nDecisão: o seu livro «{title}» ({book}) já não é entregue por {shelf} desde {date}. {effect}\nFactos e circunstâncias: {facts} {statement}\nFundamento: {ground}\nMeios automatizados: nenhum para decidir; a decisão foi tomada por uma pessoa.\n{false}\nVias de recurso:\n- uma reclamação junto de nós, nos {days} dias seguintes a esta mensagem, sem iniciar sessão: {link}\n- o tribunal.\nQuem tiver esta ligação pode reclamar em seu nome: não a transmita.\n",
    ];
    /// Ground: copyright.
    GroundCopyright => [
        "atteinte au droit d’auteur (Code de la propriété intellectuelle, art. L122-4)\u{a0}; conditions d’utilisation, « Qui peut déposer quoi ».",
        "copyright infringement (French Intellectual Property Code, Art. L122-4); terms of use, “Who may upload what”.",
        "Urheberrechtsverletzung (franz. Gesetzbuch über geistiges Eigentum, Art. L122-4); Nutzungsbedingungen, „Wer was hochladen darf“.",
        "infracción de derechos de autor (Código de la propiedad intelectual francés, art. L122-4); condiciones de uso, «Quién puede subir qué».",
        "violazione del diritto d’autore (Codice francese della proprietà intellettuale, art. L122-4); condizioni d’uso, «Chi può caricare cosa».",
        "inbreuk op het auteursrecht (Franse wet op de intellectuele eigendom, art. L122-4); gebruiksvoorwaarden, ‘Wie mag wat uploaden’.",
        "violação de direitos de autor (Código francês da propriedade intelectual, art. L122-4); condições de utilização, «Quem pode carregar o quê».",
    ];
    /// Ground: other.
    GroundOther => ["contenu illicite\u{a0}; conditions d’utilisation.", "illegal content; terms of use.", "rechtswidriger Inhalt; Nutzungsbedingungen.", "contenido ilícito; condiciones de uso.", "contenuto illecito; condizioni d’uso.", "illegale inhoud; gebruiksvoorwaarden.", "conteúdo ilícito; condições de utilização."];
    /// False declaration noted.
    FalseDeclaration => ["La déclaration de droits faite au dépôt était inexacte.\n", "The rights declaration made at upload was false.\n", "Die beim Hochladen abgegebene Rechteerklärung war falsch.\n", "La declaración de derechos hecha al subir el archivo era falsa.\n", "La dichiarazione dei diritti fatta al caricamento era falsa.\n", "De rechtenverklaring bij het uploaden was onjuist.\n", "A declaração de direitos feita no carregamento era falsa.\n"];
    /// Suspension (repeat-infringer policy).
    MailSuspended => [
        "\nVotre compte est suspendu en application de notre politique envers les contrevenants répétés ({upheld} signalement(s) fondé(s), {false} fausse(s) déclaration(s))\u{a0}: vous ne pouvez plus déposer de livre ni créer de cadeau. Les cadeaux de vos autres livres continuent de fonctionner. Cette suspension peut être contestée par les mêmes voies.\n",
        "\nYour account is suspended under our repeat-infringer policy ({upheld} upheld notice(s), {false} false declaration(s)): you can no longer upload books or create gifts. Gifts of your other books keep working. The suspension can be contested the same ways.\n",
        "\nIhr Konto ist nach unserer Richtlinie zu Wiederholungstätern gesperrt ({upheld} begründete Meldung(en), {false} falsche Erklärung(en)): Sie können keine Bücher mehr hochladen und keine Geschenke anlegen. Geschenke Ihrer anderen Bücher funktionieren weiter. Die Sperre kann auf denselben Wegen angefochten werden.\n",
        "\nTu cuenta queda suspendida según nuestra política de infractores reincidentes ({upheld} denuncia(s) fundada(s), {false} declaración(es) falsa(s)): ya no puedes subir libros ni crear regalos. Los regalos de tus otros libros siguen funcionando. La suspensión puede impugnarse por las mismas vías.\n",
        "\nIl tuo account è sospeso in base alla nostra politica sui trasgressori recidivi ({upheld} segnalazione/i fondata/e, {false} dichiarazione/i falsa/e): non puoi più caricare libri né creare regali. I regali degli altri tuoi libri continuano a funzionare. La sospensione può essere contestata con gli stessi mezzi.\n",
        "\nJe account is geschorst volgens ons beleid voor herhaalde inbreuk ({upheld} gegronde melding(en), {false} valse verklaring(en)): je kunt geen boeken meer uploaden of cadeaus maken. Cadeaus van je andere boeken blijven werken. De schorsing kan op dezelfde manieren worden aangevochten.\n",
        "\nA sua conta está suspensa ao abrigo da nossa política para infratores reincidentes ({upheld} denúncia(s) procedente(s), {false} declaração(ões) falsa(s)): já não pode carregar livros nem criar ofertas. As ofertas dos seus outros livros continuam a funcionar. A suspensão pode ser contestada pelas mesmas vias.\n",
    ];

    // ----- decisions and appeals -----
    /// Decision page title.
    DecisionTitle => ["Décision {id}", "Decision {id}", "Entscheidung {id}", "Decisión {id}", "Decisione {id}", "Beslissing {id}", "Decisão {id}"];
    /// Decision summary.
    DecisionUpheld => [
        "Livre «\u{a0}{title}\u{a0}» retiré le {date} par décision de l’hébergeur.",
        "Book “{title}” removed on {date} by a decision of the host.",
        "Buch „{title}“ am {date} durch eine Entscheidung des Hosters entfernt.",
        "Libro «{title}» retirado el {date} por decisión del alojador.",
        "Libro «{title}» rimosso il {date} per decisione dell’hosting.",
        "Boek “{title}” verwijderd op {date} door een beslissing van de host.",
        "Livro «{title}» retirado em {date} por decisão do alojamento.",
    ];
    /// Reasons.
    Reasons => ["Motifs\u{a0}: {statement}", "Reasons: {statement}", "Gründe: {statement}", "Motivos: {statement}", "Motivi: {statement}", "Redenen: {statement}", "Motivos: {statement}"];
    /// Appeal intro.
    AppealIntro => [
        "Vous pouvez contester cette décision jusqu’au {date}. Expliquez pourquoi elle devrait être annulée\u{a0}; une personne réexaminera le dossier.",
        "You can contest this decision until {date}. Explain why it should be reversed; a person will review the case.",
        "Sie können diese Entscheidung bis zum {date} anfechten. Erklären Sie, warum sie aufgehoben werden sollte; ein Mensch prüft den Fall erneut.",
        "Puedes impugnar esta decisión hasta el {date}. Explica por qué debería anularse; una persona revisará el caso.",
        "Puoi contestare questa decisione fino al {date}. Spiega perché dovrebbe essere annullata; una persona riesaminerà il caso.",
        "Je kunt deze beslissing tot {date} aanvechten. Leg uit waarom ze moet worden herzien; een persoon bekijkt de zaak opnieuw.",
        "Pode contestar esta decisão até {date}. Explique porque deve ser anulada; uma pessoa reexaminará o caso.",
    ];
    /// Appeal field.
    AppealLabel => ["Vos arguments", "Your arguments", "Ihre Begründung", "Tus argumentos", "I tuoi argomenti", "Je argumenten", "Os seus argumentos"];
    /// Appeal button.
    SendAppeal => ["Contester", "Contest", "Anfechten", "Impugnar", "Contesta", "Aanvechten", "Contestar"];
    /// Appeal filed.
    AppealFiled => ["Réclamation envoyée le {date}\u{a0}; en cours d’examen.", "Complaint sent on {date}; under review.", "Beschwerde am {date} gesendet; wird geprüft.", "Reclamación enviada el {date}; en examen.", "Reclamo inviato il {date}; in esame.", "Klacht verstuurd op {date}; in behandeling.", "Reclamação enviada em {date}; em análise."];
    /// Appeal granted.
    AppealGranted => ["Réclamation acceptée le {date}\u{a0}: {answer}", "Complaint upheld on {date}: {answer}", "Beschwerde am {date} stattgegeben: {answer}", "Reclamación aceptada el {date}: {answer}", "Reclamo accolto il {date}: {answer}", "Klacht gegrond verklaard op {date}: {answer}", "Reclamação aceite em {date}: {answer}"];
    /// Appeal dismissed.
    AppealDismissed => ["Réclamation rejetée le {date}\u{a0}: {answer}", "Complaint dismissed on {date}: {answer}", "Beschwerde am {date} abgewiesen: {answer}", "Reclamación rechazada el {date}: {answer}", "Reclamo respinto il {date}: {answer}", "Klacht afgewezen op {date}: {answer}", "Reclamação rejeitada em {date}: {answer}"];
    /// Appeal window over.
    AppealClosed => ["Le délai de réclamation est écoulé.", "The time to complain has passed.", "Die Beschwerdefrist ist abgelaufen.", "El plazo de reclamación ha vencido.", "Il termine per il reclamo è scaduto.", "De termijn voor een klacht is verstreken.", "O prazo de reclamação terminou."];
    /// Appeal outcome subject.
    MailAppealSubject => ["Réponse à votre réclamation — {shelf}", "Answer to your complaint — {shelf}", "Antwort auf Ihre Beschwerde — {shelf}", "Respuesta a tu reclamación — {shelf}", "Risposta al tuo reclamo — {shelf}", "Antwoord op je klacht — {shelf}", "Resposta à sua reclamação — {shelf}"];
    /// Appeal granted body.
    MailAppealGranted => [
        "Bonjour,\n\nVotre réclamation est acceptée\u{a0}: la décision {notice} est annulée pour vos livres et ne compte plus dans notre politique envers les contrevenants répétés. {answer}\nSi le fichier existait encore, le livre et ses cartes fonctionnent de nouveau\u{a0}; sinon, vous pouvez le déposer à nouveau.\n",
        "Hello,\n\nYour complaint is granted: decision {notice} is cancelled for your books and no longer counts in our repeat-infringer policy. {answer}\nIf the file still existed, the book and its cards work again; otherwise you can upload it again.\n",
        "Guten Tag,\n\nIhrer Beschwerde wird stattgegeben: Die Entscheidung {notice} ist für Ihre Bücher aufgehoben und zählt nicht mehr in unserer Regelung für Wiederholungstäter. {answer}\nWar die Datei noch vorhanden, funktionieren das Buch und seine Karten wieder; sonst können Sie es erneut hochladen.\n",
        "Hola:\n\nTu reclamación ha sido aceptada: la decisión {notice} queda anulada para tus libros y ya no cuenta en nuestra política de infractores reincidentes. {answer}\nSi el archivo aún existía, el libro y sus tarjetas vuelven a funcionar; si no, puedes subirlo de nuevo.\n",
        "Buongiorno,\n\nil tuo reclamo è accolto: la decisione {notice} è annullata per i tuoi libri e non conta più nella nostra politica sui recidivi. {answer}\nSe il file esisteva ancora, il libro e i suoi biglietti funzionano di nuovo; altrimenti puoi caricarlo di nuovo.\n",
        "Hallo,\n\nUw klacht is gegrond: beslissing {notice} is voor uw boeken ingetrokken en telt niet meer mee in ons beleid tegen herhaalde inbreuken. {answer}\nBestond het bestand nog, dan werken het boek en de kaarten weer; anders kunt u het opnieuw uploaden.\n",
        "Olá,\n\nA sua reclamação foi aceite: a decisão {notice} é anulada para os seus livros e já não conta na nossa política para infratores reincidentes. {answer}\nSe o ficheiro ainda existia, o livro e os seus cartões voltam a funcionar; caso contrário, pode carregá-lo de novo.\n",
    ];
    /// Appeal dismissed body.
    MailAppealDismissed => [
        "Bonjour,\n\nVotre réclamation contre la décision {notice} est rejetée\u{a0}: {answer}\nLe fichier est maintenant effacé et ses cartes sont annulées. Vous pouvez encore saisir le juge.\n",
        "Hello,\n\nYour complaint against decision {notice} is dismissed: {answer}\nThe file is now erased and its cards are cancelled. You can still go to court.\n",
        "Guten Tag,\n\nIhre Beschwerde gegen die Entscheidung {notice} wird zurückgewiesen: {answer}\nDie Datei ist nun gelöscht, und ihre Karten sind storniert. Sie können noch das Gericht anrufen.\n",
        "Hola:\n\nTu reclamación contra la decisión {notice} ha sido desestimada: {answer}\nEl archivo queda borrado y sus tarjetas, anuladas. Aún puedes acudir a los tribunales.\n",
        "Buongiorno,\n\nil tuo reclamo contro la decisione {notice} è respinto: {answer}\nIl file è ora cancellato e i suoi biglietti sono annullati. Puoi ancora rivolgerti al giudice.\n",
        "Hallo,\n\nUw klacht tegen beslissing {notice} is afgewezen: {answer}\nHet bestand is nu gewist en de kaarten zijn geannuleerd. U kunt nog naar de rechter stappen.\n",
        "Olá,\n\nA sua reclamação contra a decisão {notice} foi rejeitada: {answer}\nO ficheiro está agora apagado e os seus cartões, anulados. Ainda pode recorrer ao tribunal.\n",
    ];

    // ----- moderation -----
    /// Open notices.
    OpenNotices => ["Signalements à traiter", "Notices to handle", "Offene Meldungen", "Denuncias pendientes", "Segnalazioni da trattare", "Te behandelen meldingen", "Denúncias por tratar"];
    /// None open.
    NothingOpen => ["Rien en attente.", "Nothing pending.", "Nichts offen.", "Nada pendiente.", "Niente in sospeso.", "Niets openstaand.", "Nada pendente."];
    /// Open appeals.
    OpenAppeals => ["Réclamations à traiter", "Complaints to handle", "Offene Beschwerden", "Reclamaciones pendientes", "Reclami da trattare", "Te behandelen klachten", "Reclamações por tratar"];
    /// Closed notices.
    ClosedNotices => ["Décisions prises", "Decisions taken", "Getroffene Entscheidungen", "Decisiones tomadas", "Decisioni prese", "Genomen beslissingen", "Decisões tomadas"];
    /// Blocklist heading.
    Blocklist => ["Liste de blocage", "Blocklist", "Sperrliste", "Lista de bloqueo", "Lista di blocco", "Blokkeerlijst", "Lista de bloqueio"];
    /// Received on.
    ReceivedOn => ["reçu le {date}", "received on {date}", "erhalten am {date}", "recibida el {date}", "ricevuta il {date}", "ontvangen op {date}", "recebida em {date}"];
    /// Location.
    LocationIs => ["Localisation\u{a0}: {location}", "Location: {location}", "Ort: {location}", "Ubicación: {location}", "Posizione: {location}", "Plaats: {location}", "Localização: {location}"];
    /// Resolved book.
    ResolvedTo => ["Livre concerné\u{a0}: « {title} » ({id})", "Book concerned: “{title}” ({id})", "Betroffenes Buch: „{title}“ ({id})", "Libro afectado: «{title}» ({id})", "Libro interessato: «{title}» ({id})", "Betrokken boek: ‘{title}’ ({id})", "Livro em causa: «{title}» ({id})"];
    /// Unresolved.
    Unresolved => [
        "Le livre n’a pas pu être identifié automatiquement\u{a0}: indiquez son identifiant.",
        "The book could not be identified automatically: give its identifier.",
        "Das Buch konnte nicht automatisch ermittelt werden: Geben Sie seine Kennung an.",
        "No se ha podido identificar el libro automáticamente: indica su identificador.",
        "Il libro non è stato identificato automaticamente: indica il suo identificativo.",
        "Het boek kon niet automatisch worden gevonden: geef het kenmerk op.",
        "Não foi possível identificar o livro automaticamente: indique o identificador.",
    ];
    /// Book id field.
    BookIdLabel => ["Identifiant du livre (b_…)", "Book identifier (b_…)", "Buchkennung (b_…)", "Identificador del libro (b_…)", "Identificativo del libro (b_…)", "Kenmerk van het boek (b_…)", "Identificador do livro (b_…)"];
    /// Notifier line.
    NotifierIs => ["Signalé par\u{a0}: {name} <{email}>", "Reported by: {name} <{email}>", "Gemeldet von: {name} <{email}>", "Denunciado por: {name} <{email}>", "Segnalato da: {name} <{email}>", "Gemeld door: {name} <{email}>", "Denunciado por: {name} <{email}>"];
    /// Notifier anonymous (exception).
    NotifierException => ["Signalé sous l’exception de l’article 16(2)(c)", "Reported under the Article 16(2)(c) exception", "Gemeldet unter der Ausnahme des Art. 16 Abs. 2 Buchst. c", "Denunciado con la excepción del artículo 16(2)(c)", "Segnalato con l’eccezione dell’articolo 16(2)(c)", "Gemeld onder de uitzondering van artikel 16(2)(c)", "Denunciado ao abrigo da exceção do artigo 16.º, n.º 2, alínea c)"];
    /// Uploader line.
    UploaderIs => ["Déposant\u{a0}: {name}, {address} — {email}", "Uploader: {name}, {address} — {email}", "Hochgeladen von: {name}, {address} — {email}", "Depositante: {name}, {address} — {email}", "Caricato da: {name}, {address} — {email}", "Geüpload door: {name}, {address} — {email}", "Depositante: {name}, {address} — {email}"];
    /// Decision legend.
    DecisionLegend => ["Décision", "Decision", "Entscheidung", "Decisión", "Decisione", "Beslissing", "Decisão"];
    /// Uphold.
    Uphold => ["Retirer le contenu", "Remove the content", "Inhalt entfernen", "Retirar el contenido", "Rimuovi il contenuto", "Inhoud verwijderen", "Remover o conteúdo"];
    /// Reject.
    Reject => ["Ne pas retirer", "Do not remove", "Nicht entfernen", "No retirar", "Non rimuovere", "Niet verwijderen", "Não remover"];
    /// Statement field.
    StatementLabel => [
        "Motifs (faits et raisons\u{a0}; envoyés au déposant, ou au notifiant en cas de refus)",
        "Reasons (facts and grounds; sent to the uploader, or to the notifier if not removed)",
        "Begründung (Sachverhalt und Gründe; geht an den Uploader bzw. bei Ablehnung an den Melder)",
        "Motivos (hechos y razones; se envían al depositante, o al denunciante si no se retira)",
        "Motivi (fatti e ragioni; inviati a chi ha caricato, o al segnalante se non si rimuove)",
        "Motivering (feiten en gronden; naar de uploader, of naar de melder als niets wordt verwijderd)",
        "Motivos (factos e razões; enviados ao depositante, ou ao denunciante se não for removido)",
    ];
    /// False declaration checkbox.
    FalseDeclLabel => ["La déclaration de droits était fausse", "The rights declaration was false", "Die Rechteerklärung war falsch", "La declaración de derechos era falsa", "La dichiarazione dei diritti era falsa", "De rechtenverklaring was onjuist", "A declaração de direitos era falsa"];
    /// Decide button.
    Decide => ["Enregistrer la décision", "Record the decision", "Entscheidung speichern", "Registrar la decisión", "Registra la decisione", "Beslissing opslaan", "Registar a decisão"];
    /// Decision form error.
    ErrDecision => [
        "Choisissez une décision et rédigez les motifs\u{a0}; pour un retrait, le livre doit être identifié et encore en ligne.",
        "Choose a decision and write the reasons; to remove, the book must be identified and still online.",
        "Wählen Sie eine Entscheidung und schreiben Sie die Gründe; zum Entfernen muss das Buch ermittelt und noch online sein.",
        "Elige una decisión y redacta los motivos; para retirar, el libro debe estar identificado y aún en línea.",
        "Scegli una decisione e scrivi i motivi; per rimuovere, il libro deve essere identificato e ancora online.",
        "Kies een beslissing en schrijf de motivering; om te verwijderen moet het boek bekend en nog online zijn.",
        "Escolha uma decisão e escreva os motivos; para remover, o livro tem de estar identificado e ainda em linha.",
    ];
    /// Grant appeal.
    GrantAppeal => ["Accepter la réclamation", "Uphold the complaint", "Beschwerde stattgeben", "Aceptar la reclamación", "Accogli il reclamo", "Klacht gegrond verklaren", "Aceitar a reclamação"];
    /// Dismiss appeal.
    DismissAppeal => ["Rejeter la réclamation", "Dismiss the complaint", "Beschwerde abweisen", "Rechazar la reclamación", "Respingi il reclamo", "Klacht afwijzen", "Rejeitar a reclamação"];
    /// Answer field.
    AnswerLabel => ["Réponse motivée", "Reasoned answer", "Begründete Antwort", "Respuesta motivada", "Risposta motivata", "Gemotiveerd antwoord", "Resposta fundamentada"];
    /// Suspended accounts heading.
    SuspendedAccounts => ["Comptes suspendus", "Suspended accounts", "Gesperrte Konten", "Cuentas suspendidas", "Account sospesi", "Geschorste accounts", "Contas suspensas"];

    // ----- legal pages -----
    /// Terms title.
    TermsTitle => ["Conditions d’utilisation", "Terms of use", "Nutzungsbedingungen", "Condiciones de uso", "Condizioni d’uso", "Gebruiksvoorwaarden", "Condições de utilização"];
    /// Terms: what.
    TermsWhatHead => ["Ce que fait ce rayonnage", "What this shelf does", "Was dieses Regal tut", "Qué hace esta estantería", "Cosa fa questo scaffale", "Wat deze plank doet", "O que faz esta estante"];
    /// Terms: what (text).
    TermsWhat => [
        "Il conserve des fichiers EPUB ou PDF déposés par leurs ayants droit et les remet à qui détient une carte eBook Cadeau créée par le déposant\u{a0}: le service eBook Cadeau demande pour chaque réclamation un lien de téléchargement de courte durée. Le fichier est remis sans modification, sauf si le déposant demande que chaque exemplaire porte l’identifiant de son cadeau. Il n’y a ni catalogue, ni recherche, ni page publique de livre\u{a0}; quiconque détient la carte peut télécharger le livre, dans la limite fixée par le service eBook Cadeau. Rien n’est vendu ici. Les fichiers ne servent ni à la fouille de textes et de données, ni à l’entraînement de systèmes d’intelligence artificielle.",
        "It keeps EPUB or PDF files uploaded by their rights holders and delivers them to whoever holds an eBook Cadeau card made by the uploader: for each claim, the eBook Cadeau service asks for a short-lived download link. The file is delivered unchanged, unless the uploader asks for each copy to carry the identifier of its gift. There is no catalogue, no search and no public book page; anyone holding the card can download the book, within the limit set by the eBook Cadeau service. Nothing is sold here. The files are used neither for text and data mining nor to train artificial intelligence systems.",
        "Es bewahrt EPUB- oder PDF-Dateien auf, die ihre Rechteinhaber hochgeladen haben, und übergibt sie jeder Person, die eine vom Hochladenden erstellte eBook-Cadeau-Karte besitzt: Der Dienst eBook Cadeau fordert bei jeder Einlösung einen kurzlebigen Download-Link an. Die Datei wird unverändert übergeben, es sei denn, der Hochladende möchte, dass jedes Exemplar die Kennung seines Geschenks trägt. Es gibt keinen Katalog, keine Suche und keine öffentliche Buchseite; wer die Karte besitzt, kann das Buch im Rahmen des vom Dienst eBook Cadeau gesetzten Limits herunterladen. Hier wird nichts verkauft. Die Dateien dienen weder dem Text- und Data-Mining noch dem Training von Systemen künstlicher Intelligenz.",
        "Conserva archivos EPUB o PDF subidos por sus titulares de derechos y los entrega a quien tenga una tarjeta eBook Cadeau creada por quien los subió: para cada canje, el servicio eBook Cadeau pide un enlace de descarga de corta duración. El archivo se entrega sin modificaciones, salvo que quien lo subió pida que cada ejemplar lleve el identificador de su regalo. No hay catálogo, ni búsqueda, ni página pública de libro; quien tenga la tarjeta puede descargar el libro, dentro del límite fijado por el servicio eBook Cadeau. Aquí no se vende nada. Los archivos no se usan para la minería de textos y datos ni para entrenar sistemas de inteligencia artificial.",
        "Conserva file EPUB o PDF caricati dai loro titolari dei diritti e li consegna a chi possiede un biglietto eBook Cadeau creato da chi li ha caricati: per ogni riscatto il servizio eBook Cadeau chiede un link di download di breve durata. Il file è consegnato senza modifiche, a meno che chi lo carica chieda che ogni copia porti l’identificativo del suo regalo. Non c’è né catalogo, né ricerca, né pagina pubblica del libro; chi possiede il biglietto può scaricare il libro, nel limite fissato dal servizio eBook Cadeau. Qui non si vende nulla. I file non servono né all’estrazione di testo e dati né all’addestramento di sistemi di intelligenza artificiale.",
        "Ze bewaart EPUB- of PDF-bestanden die door hun rechthebbenden zijn geüpload en bezorgt ze aan wie een door de uploader gemaakte eBook Cadeau-kaart heeft: de dienst eBook Cadeau vraagt bij elke inwisseling een kortlevende downloadlink. Het bestand wordt ongewijzigd bezorgd, tenzij de uploader vraagt dat elk exemplaar het nummer van zijn cadeau draagt. Er is geen catalogus, geen zoekfunctie en geen openbare boekpagina; wie de kaart heeft, kan het boek downloaden binnen de limiet van de dienst eBook Cadeau. Hier wordt niets verkocht. De bestanden dienen niet voor tekst- en datamining en niet om systemen voor kunstmatige intelligentie te trainen.",
        "Conserva ficheiros EPUB ou PDF carregados pelos seus titulares de direitos e entrega-os a quem tiver um cartão eBook Cadeau criado por quem os carregou: em cada resgate, o serviço eBook Cadeau pede uma ligação de transferência de curta duração. O ficheiro é entregue sem alterações, salvo se quem o carregou pedir que cada exemplar leve o identificador da sua oferta. Não há catálogo, nem pesquisa, nem página pública de livro; quem tiver o cartão pode transferir o livro, dentro do limite fixado pelo serviço eBook Cadeau. Nada é vendido aqui. Os ficheiros não servem para prospeção de textos e dados nem para treinar sistemas de inteligência artificial.",
    ];
    /// Terms: who.
    TermsWhoHead => ["Qui peut déposer quoi", "Who may upload what", "Wer was hochladen darf", "Quién puede subir qué", "Chi può caricare cosa", "Wie mag wat uploaden", "Quem pode carregar o quê"];
    /// Terms: who (text).
    TermsWho => [
        "Seuls les ayants droit déposent\u{a0}: l’auteur ou l’éditeur qui détient les droits numériques, une œuvre du domaine public en France, une œuvre sous licence libre (CC0, CC BY, CC BY-SA, et les variantes NC et ND pour un usage non commercial), ou un diffuseur autorisé par l’ayant droit. Chaque dépôt porte une déclaration de droits, horodatée et liée au compte, à son identification et à l’empreinte du fichier. Un livre acheté dans une librairie, avec ou sans DRM, ne peut jamais être déposé.",
        "Only rights holders upload: the author or publisher holding the digital rights, a work in the public domain in France, a work under an open licence (CC0, CC BY, CC BY-SA, and the NC and ND variants for non-commercial use), or a distributor licensed by the rights holder. Every upload carries a rights declaration, time-stamped and tied to the account, its identification and the file’s fingerprint. A book bought from a store, with or without DRM, can never be uploaded.",
        "Hochladen dürfen nur Rechteinhaber: Autor/in oder Verlag mit den digitalen Rechten, ein in Frankreich gemeinfreies Werk, ein Werk unter freier Lizenz (CC0, CC BY, CC BY-SA sowie NC- und ND-Varianten für nicht kommerzielle Nutzung) oder ein vom Rechteinhaber autorisierter Vertrieb. Jeder Upload trägt eine Rechteerklärung mit Zeitstempel, verknüpft mit Konto, Identifikation und Fingerabdruck der Datei. Ein im Handel gekauftes Buch, mit oder ohne DRM, darf nie hochgeladen werden.",
        "Solo suben archivos los titulares de derechos: el autor o la editorial con los derechos digitales, una obra de dominio público en Francia, una obra con licencia libre (CC0, CC BY, CC BY-SA y las variantes NC y ND para uso no comercial) o un distribuidor autorizado por el titular. Cada subida lleva una declaración de derechos con fecha y hora, vinculada a la cuenta, a su identificación y a la huella del archivo. Un libro comprado en una librería, con o sin DRM, nunca puede subirse.",
        "Caricano solo i titolari dei diritti: l’autore o l’editore con i diritti digitali, un’opera di pubblico dominio in Francia, un’opera sotto licenza libera (CC0, CC BY, CC BY-SA e le varianti NC e ND per uso non commerciale) o un distributore autorizzato dal titolare. Ogni caricamento reca una dichiarazione dei diritti con data e ora, legata all’account, alla sua identificazione e all’impronta del file. Un libro acquistato in libreria, con o senza DRM, non può mai essere caricato.",
        "Alleen rechthebbenden uploaden: de auteur of uitgever met de digitale rechten, een werk dat in Frankrijk publiek domein is, een werk onder een open licentie (CC0, CC BY, CC BY-SA, en de NC- en ND-varianten voor niet-commercieel gebruik), of een distributeur met toestemming van de rechthebbende. Elke upload draagt een rechtenverklaring met tijdstempel, gekoppeld aan het account, de identificatie en de vingerafdruk van het bestand. Een gekocht boek, met of zonder DRM, mag nooit worden geüpload.",
        "Só os titulares dos direitos carregam: o autor ou editor com os direitos digitais, uma obra no domínio público em França, uma obra sob licença livre (CC0, CC BY, CC BY-SA e as variantes NC e ND para uso não comercial) ou um distribuidor autorizado pelo titular. Cada carregamento leva uma declaração de direitos com data e hora, ligada à conta, à sua identificação e à impressão digital do ficheiro. Um livro comprado numa livraria, com ou sem DRM, nunca pode ser carregado.",
    ];
    /// Terms: checks.
    TermsChecksHead => ["Contrôles au dépôt", "Checks at upload", "Prüfungen beim Hochladen", "Controles al subir", "Controlli al caricamento", "Controles bij het uploaden", "Controlos no carregamento"];
    /// Terms: checks (text).
    TermsChecks => [
        "Le type du fichier est reconnu d’après son contenu\u{a0}; les fichiers protégés par DRM (Adobe, Readium LCP, chiffrement autre que l’obscurcissement des polices) et les PDF chiffrés sont refusés\u{a0}; la taille est limitée à {max} par fichier, avec un espace limité par compte\u{a0}; l’empreinte SHA-256 et les ISBN (déclaré et inscrits dans le fichier) sont comparés à la liste de blocage\u{a0}: seuls le fichier identique et l’ISBN exact sont reconnus. Un dépôt est mis en attente d’une vérification par une personne lorsque son ISBN n’est pas celui du déposant, lorsqu’il porte une trace de librairie connue, lorsque le même livre est hébergé par un autre compte, ou pour un premier dépôt. Ces contrôles n’attrapent que les cas évidents\u{a0}: la déclaration, la vérification et les signalements restent le vrai garde-fou.",
        "The file type is recognised from its content; files protected by DRM (Adobe, Readium LCP, encryption other than font obfuscation) and encrypted PDFs are refused; the size is limited to {max} per file, with limited space per account; the SHA-256 hash and the ISBNs (declared and written in the file) are compared with the blocklist: only the identical file and the exact ISBN are recognised. An upload waits for a review by a person when its ISBN is not the uploader’s, when it carries a known bookshop trace, when another account hosts the same book, or when it is a first upload. These checks only catch obvious cases: the declaration, the review and notices remain the real safeguard.",
        "Der Dateityp wird am Inhalt erkannt; durch DRM geschützte Dateien (Adobe, Readium LCP, andere Verschlüsselung als Schriftverschleierung) und verschlüsselte PDFs werden abgelehnt; die Größe ist auf {max} pro Datei begrenzt, der Platz pro Konto ist beschränkt; der SHA-256-Hash und die ISBNs (angegeben und in der Datei) werden mit der Sperrliste verglichen: Nur die identische Datei und die exakte ISBN werden erkannt. Ein Upload wartet auf die Prüfung durch eine Person, wenn seine ISBN nicht dem Hochladenden gehört, wenn er eine bekannte Buchhandelsspur trägt, wenn ein anderes Konto dasselbe Buch aufbewahrt oder wenn es der erste ist. Diese Prüfungen erfassen nur offensichtliche Fälle: Erklärung, Prüfung und Meldungen bleiben der eigentliche Schutz.",
        "El tipo del archivo se reconoce por su contenido; se rechazan los archivos protegidos con DRM (Adobe, Readium LCP, cifrado distinto de la ofuscación de fuentes) y los PDF cifrados; el tamaño está limitado a {max} por archivo, con espacio limitado por cuenta; la huella SHA-256 y los ISBN (declarado e inscritos en el archivo) se comparan con la lista de bloqueo: solo se reconocen el archivo idéntico y el ISBN exacto. Una subida espera la revisión de una persona cuando su ISBN no es de quien la sube, cuando lleva un rastro conocido de librería, cuando otra cuenta aloja el mismo libro o cuando es la primera. Estos controles solo detectan los casos evidentes: la declaración, la revisión y las notificaciones siguen siendo la verdadera garantía.",
        "Il tipo del file è riconosciuto dal contenuto; i file protetti da DRM (Adobe, Readium LCP, cifratura diversa dall’offuscamento dei font) e i PDF cifrati sono rifiutati; la dimensione è limitata a {max} per file, con spazio limitato per account; l’impronta SHA-256 e gli ISBN (dichiarato e scritti nel file) sono confrontati con la lista di blocco: si riconoscono solo il file identico e l’ISBN esatto. Un caricamento attende la verifica di una persona quando il suo ISBN non è di chi carica, quando porta una traccia nota di libreria, quando un altro account ospita lo stesso libro o quando è il primo. Questi controlli colgono solo i casi evidenti: la dichiarazione, la verifica e le segnalazioni restano la vera garanzia.",
        "Het bestandstype wordt aan de inhoud herkend; bestanden met DRM (Adobe, Readium LCP, andere versleuteling dan lettertype-obfuscatie) en versleutelde pdf’s worden geweigerd; de grootte is beperkt tot {max} per bestand, met beperkte ruimte per account; de SHA-256-hash en de ISBN’s (opgegeven en in het bestand) worden met de blokkeerlijst vergeleken: alleen het identieke bestand en het exacte ISBN worden herkend. Een upload wacht op controle door een persoon als het ISBN niet van de uploader is, als er een bekend spoor van een boekwinkel in zit, als een ander account hetzelfde boek bewaart of als het de eerste is. Deze controles vangen alleen duidelijke gevallen: de verklaring, de controle en meldingen blijven de echte waarborg.",
        "O tipo do ficheiro é reconhecido pelo conteúdo; são recusados os ficheiros protegidos por DRM (Adobe, Readium LCP, cifragem diferente da ofuscação de tipos de letra) e os PDF cifrados; o tamanho está limitado a {max} por ficheiro, com espaço limitado por conta; a impressão SHA-256 e os ISBN (declarado e inscritos no ficheiro) são comparados com a lista de bloqueio: só são reconhecidos o ficheiro idêntico e o ISBN exato. Um carregamento aguarda a verificação de uma pessoa quando o ISBN não é de quem o carrega, quando tem um vestígio conhecido de livraria, quando outra conta aloja o mesmo livro ou quando é o primeiro. Estes controlos só detetam casos evidentes: a declaração, a verificação e as notificações continuam a ser a verdadeira garantia.",
    ];
    /// Terms: moderation.
    TermsModerationHead => ["Signalements, décisions et recours", "Notices, decisions and redress", "Meldungen, Entscheidungen und Rechtsbehelfe", "Denuncias, decisiones y recursos", "Segnalazioni, decisioni e ricorsi", "Meldingen, beslissingen en bezwaar", "Denúncias, decisões e recursos"];
    /// Terms: moderation (text).
    TermsModeration => [
        "Chacun peut signaler un contenu illicite avec le formulaire de signalement, sans compte. La personne qui tient ce rayonnage est prévenue aussitôt et décide avec diligence, sans décision automatisée. Si le signalement est fondé, le livre n’est plus remis dès la décision, ses cartes sont suspendues et l’empreinte de son fichier est bloquée\u{a0}; l’ISBN l’est aussi si la décision le prévoit. Le déposant reçoit un exposé des motifs et peut former une réclamation dans les {days} jours avec le lien de ce message, même si son compte est suspendu ou fermé, ou saisir le juge\u{a0}; le notifiant est informé de la décision. Une réclamation acceptée rétablit le livre et ses cartes. Quand la décision ne peut plus être contestée, le fichier est effacé et les cartes sont annulées. Un contenu manifestement illicite peut être effacé tout de suite.",
        "Anyone can report illegal content with the notice form, without an account. The person who runs this shelf is told at once and decides diligently, without automated decisions. If the notice is upheld, the book is no longer delivered from the moment of the decision, its cards are suspended and the hash of its file is blocked; its ISBN too if the decision says so. The uploader receives a statement of reasons and can complain within {days} days with the link in that message, even if the account is suspended or closed, or go to court; the notifier is told the decision. A successful complaint restores the book and its cards. When the decision can no longer be contested, the file is erased and the cards are cancelled. Manifestly illegal content can be erased at once.",
        "Jede Person kann rechtswidrige Inhalte ohne Konto über das Meldeformular melden. Wer dieses Regal führt, wird sofort benachrichtigt und entscheidet sorgfältig, ohne automatisierte Entscheidung. Ist die Meldung begründet, wird das Buch ab der Entscheidung nicht mehr übergeben, seine Karten werden ausgesetzt und der Hash seiner Datei wird gesperrt; die ISBN ebenfalls, wenn die Entscheidung es vorsieht. Der Hochladende erhält eine Begründung und kann sich binnen {days} Tagen mit dem Link dieser Nachricht beschweren, auch bei gesperrtem oder geschlossenem Konto, oder das Gericht anrufen; die meldende Person erfährt die Entscheidung. Eine erfolgreiche Beschwerde stellt das Buch und seine Karten wieder her. Kann die Entscheidung nicht mehr angefochten werden, wird die Datei gelöscht und die Karten werden storniert. Offensichtlich rechtswidrige Inhalte können sofort gelöscht werden.",
        "Cualquiera puede notificar un contenido ilícito con el formulario, sin cuenta. Se avisa enseguida a quien gestiona este estante, que decide con diligencia y sin decisiones automatizadas. Si la notificación está fundada, el libro deja de entregarse desde la decisión, sus tarjetas quedan suspendidas y se bloquea la huella de su archivo; también el ISBN si la decisión lo prevé. Quien lo subió recibe una exposición de motivos y puede reclamar en {days} días con el enlace de ese mensaje, aunque su cuenta esté suspendida o cerrada, o acudir a los tribunales; se informa de la decisión a quien notificó. Una reclamación aceptada restablece el libro y sus tarjetas. Cuando la decisión ya no puede impugnarse, el archivo se borra y las tarjetas se anulan. Un contenido manifiestamente ilícito puede borrarse de inmediato.",
        "Chiunque può segnalare un contenuto illecito con il modulo, senza account. Chi gestisce questo scaffale viene avvisato subito e decide con diligenza, senza decisioni automatizzate. Se la segnalazione è fondata, il libro non viene più consegnato dal momento della decisione, i suoi biglietti sono sospesi e l’impronta del suo file è bloccata; anche l’ISBN, se la decisione lo prevede. Chi ha caricato il libro riceve una motivazione e può reclamare entro {days} giorni con il link di quel messaggio, anche se l’account è sospeso o chiuso, o rivolgersi al giudice; chi ha segnalato è informato della decisione. Un reclamo accolto ripristina il libro e i suoi biglietti. Quando la decisione non può più essere contestata, il file è cancellato e i biglietti sono annullati. Un contenuto manifestamente illecito può essere cancellato subito.",
        "Iedereen kan illegale inhoud melden met het formulier, zonder account. Wie deze plank beheert, krijgt meteen bericht en beslist zorgvuldig, zonder geautomatiseerde beslissing. Is de melding gegrond, dan wordt het boek vanaf de beslissing niet meer bezorgd, worden de kaarten opgeschort en wordt de hash van het bestand geblokkeerd; ook het ISBN als de beslissing dat bepaalt. De uploader krijgt een motivering en kan binnen {days} dagen klagen met de link in dat bericht, ook als het account geschorst of gesloten is, of naar de rechter stappen; de melder hoort de beslissing. Een geslaagde klacht herstelt het boek en de kaarten. Kan de beslissing niet meer worden aangevochten, dan wordt het bestand gewist en worden de kaarten geannuleerd. Kennelijk illegale inhoud kan meteen worden gewist.",
        "Qualquer pessoa pode notificar um conteúdo ilícito com o formulário, sem conta. Quem gere esta estante é avisado de imediato e decide com diligência, sem decisões automatizadas. Se a notificação for fundada, o livro deixa de ser entregue a partir da decisão, os seus cartões ficam suspensos e a impressão do ficheiro é bloqueada; também o ISBN, se a decisão o previr. Quem o carregou recebe uma exposição de motivos e pode reclamar em {days} dias com a ligação dessa mensagem, mesmo com a conta suspensa ou encerrada, ou recorrer ao tribunal; quem notificou é informado da decisão. Uma reclamação aceite repõe o livro e os seus cartões. Quando a decisão já não pode ser contestada, o ficheiro é apagado e os cartões são anulados. Um conteúdo manifestamente ilícito pode ser apagado de imediato.",
    ];
    /// Terms: repeat infringers.
    TermsRepeatHead => ["Contrevenants répétés", "Repeat infringers", "Wiederholungstäter", "Infractores reincidentes", "Trasgressori recidivi", "Herhaalde inbreuk", "Infratores reincidentes"];
    /// Terms: repeat infringers (text).
    TermsRepeat => [
        "Un compte est suspendu après {upheld} signalement(s) fondé(s) ou {false} fausse(s) déclaration(s) de droits\u{a0}: il ne peut plus déposer ni créer de cadeau. Une décision annulée sur réclamation ne compte plus. En cas de récidive après suspension, le compte est fermé.",
        "An account is suspended after {upheld} upheld notice(s) or {false} false rights declaration(s): it can no longer upload or create gifts. A decision reversed on complaint no longer counts. On recurrence after suspension, the account is closed.",
        "Ein Konto wird nach {upheld} begründeten Meldung(en) oder {false} falschen Rechteerklärung(en) gesperrt: Es kann nichts mehr hochladen und keine Geschenke anlegen. Eine auf Beschwerde aufgehobene Entscheidung zählt nicht mehr. Bei Wiederholung nach der Sperre wird das Konto geschlossen.",
        "Una cuenta se suspende tras {upheld} denuncia(s) fundada(s) o {false} declaración(es) de derechos falsa(s): ya no puede subir ni crear regalos. Una decisión anulada tras reclamación deja de contar. En caso de reincidencia tras la suspensión, la cuenta se cierra.",
        "Un account è sospeso dopo {upheld} segnalazione/i fondata/e o {false} dichiarazione/i dei diritti falsa/e: non può più caricare né creare regali. Una decisione annullata su reclamo non conta più. In caso di recidiva dopo la sospensione, l’account è chiuso.",
        "Een account wordt geschorst na {upheld} gegronde melding(en) of {false} valse rechtenverklaring(en): het kan dan niets meer uploaden of cadeaus maken. Een na klacht herroepen beslissing telt niet meer. Bij herhaling na de schorsing wordt het account gesloten.",
        "Uma conta é suspensa após {upheld} denúncia(s) procedente(s) ou {false} declaração(ões) de direitos falsa(s): deixa de poder carregar ou criar ofertas. Uma decisão anulada por reclamação deixa de contar. Em caso de reincidência após a suspensão, a conta é encerrada.",
    ];
    /// Terms: personal data.
    TermsDataHead => ["Données personnelles", "Personal data", "Personenbezogene Daten", "Datos personales", "Dati personali", "Persoonsgegevens", "Dados pessoais"];
    /// Terms: personal data (text).
    TermsData => [
        "Comptes\u{a0}: adresse e-mail vérifiée et données d’identification, conservées tant que le compte existe puis {identity} jours\u{a0}; un compte sans connexion depuis {inactive} jours et sans cadeau utilisable est fermé après un avertissement. Pour chaque dépôt, modification, suppression et création de cadeau\u{a0}: adresse IP, port et protocole, {connection} jours. Déclarations de droits\u{a0}: {declaration} jours après l’effacement du fichier. Signalements et décisions\u{a0}: {notices} jours\u{a0}; les codes de cartes y sont masqués. Cadeaux\u{a0}: le prénom du bénéficiaire est gardé ici {recipient} jours, le message et le nom de qui offre sont transmis au service eBook Cadeau sans être gardés ici, le code n’est jamais gardé ici. Remises\u{a0}: aucun nom ni adresse IP\u{a0}; un pseudonyme du réseau client, {security} jours. Fichiers\u{a0}: effacés à la suppression du livre, à la fermeture du compte, quand une décision de retrait est définitive, ou {idle} jours après l’annulation du dernier cadeau. Aucun traceur\u{a0}; des cookies seulement pour la session, le formulaire de connexion et la langue. Durées à confirmer avec un conseil.",
        "Accounts: verified e-mail address and identification data, kept while the account exists, then for {identity} days; an account without a sign-in for {inactive} days and without a usable gift is closed after a warning. For each upload, change, deletion and gift creation: IP address, port and protocol, {connection} days. Rights declarations: {declaration} days after the file is erased. Notices and decisions: {notices} days; card codes are masked in them. Gifts: the recipient’s first name is kept here for {recipient} days, the message and the giver’s name are passed to the eBook Cadeau service and not kept here, the code is never kept here. Deliveries: no name or IP address; a pseudonym of the client network, {security} days. Files: erased when the book is deleted, when the account is closed, when a removal decision is final, or {idle} days after the last gift is cancelled. No trackers; cookies only for the session, the sign-in form and the language. Periods to be confirmed with counsel.",
        "Konten: bestätigte E-Mail-Adresse und Identifikationsdaten, aufbewahrt, solange das Konto besteht, danach {identity} Tage; ein Konto ohne Anmeldung seit {inactive} Tagen und ohne einlösbares Geschenk wird nach einer Warnung geschlossen. Für jeden Upload, jede Änderung, Löschung und Geschenkerstellung: IP-Adresse, Port und Protokoll, {connection} Tage. Rechteerklärungen: {declaration} Tage nach der Löschung der Datei. Meldungen und Entscheidungen: {notices} Tage; Kartencodes sind darin maskiert. Geschenke: Der Vorname der beschenkten Person bleibt hier {recipient} Tage, die Nachricht und der Name der schenkenden Person gehen an den Dienst eBook Cadeau und bleiben nicht hier, der Code wird hier nie aufbewahrt. Übergaben: kein Name, keine IP-Adresse; ein Pseudonym des Client-Netzes, {security} Tage. Dateien: gelöscht beim Löschen des Buches, beim Schließen des Kontos, wenn eine Entfernungsentscheidung endgültig ist oder {idle} Tage nach Stornierung des letzten Geschenks. Keine Tracker; Cookies nur für die Sitzung, das Anmeldeformular und die Sprache. Fristen anwaltlich zu bestätigen.",
        "Cuentas: dirección de correo verificada y datos de identificación, conservados mientras exista la cuenta y después {identity} días; una cuenta sin inicio de sesión desde hace {inactive} días y sin regalo utilizable se cierra tras un aviso. Para cada subida, modificación, eliminación y creación de regalo: dirección IP, puerto y protocolo, {connection} días. Declaraciones de derechos: {declaration} días tras borrar el archivo. Notificaciones y decisiones: {notices} días; los códigos de tarjetas se enmascaran. Regalos: el nombre de quien recibe se guarda aquí {recipient} días, el mensaje y el nombre de quien regala se transmiten al servicio eBook Cadeau sin guardarse aquí, el código nunca se guarda aquí. Entregas: ni nombre ni dirección IP; un seudónimo de la red del cliente, {security} días. Archivos: borrados al eliminar el libro, al cerrar la cuenta, cuando una decisión de retirada es definitiva o {idle} días después de anular el último regalo. Sin rastreadores; cookies solo para la sesión, el formulario de acceso y el idioma. Plazos por confirmar con un abogado.",
        "Account: indirizzo e-mail verificato e dati di identificazione, conservati finché l’account esiste e poi {identity} giorni; un account senza accessi da {inactive} giorni e senza regali utilizzabili viene chiuso dopo un avviso. Per ogni caricamento, modifica, eliminazione e creazione di regalo: indirizzo IP, porta e protocollo, {connection} giorni. Dichiarazioni dei diritti: {declaration} giorni dopo la cancellazione del file. Segnalazioni e decisioni: {notices} giorni; i codici dei biglietti vi sono mascherati. Regali: il nome di chi riceve è conservato qui {recipient} giorni, il messaggio e il nome di chi regala sono trasmessi al servizio eBook Cadeau senza essere conservati qui, il codice non è mai conservato qui. Consegne: nessun nome né indirizzo IP; uno pseudonimo della rete del client, {security} giorni. File: cancellati quando il libro è eliminato, l’account è chiuso, una decisione di rimozione è definitiva o {idle} giorni dopo l’annullamento dell’ultimo regalo. Nessun tracciatore; cookie solo per la sessione, il modulo di accesso e la lingua. Durate da confermare con un legale.",
        "Accounts: bevestigd e-mailadres en identificatiegegevens, bewaard zolang het account bestaat en daarna {identity} dagen; een account waarop {inactive} dagen niet is ingelogd en zonder bruikbaar cadeau wordt na een waarschuwing gesloten. Voor elke upload, wijziging, verwijdering en aanmaak van een cadeau: IP-adres, poort en protocol, {connection} dagen. Rechtenverklaringen: {declaration} dagen na het wissen van het bestand. Meldingen en beslissingen: {notices} dagen; kaartcodes worden erin gemaskeerd. Cadeaus: de voornaam van de ontvanger blijft hier {recipient} dagen, het bericht en de naam van de gever gaan naar de dienst eBook Cadeau en blijven niet hier, de code wordt hier nooit bewaard. Bezorgingen: geen naam of IP-adres; een pseudoniem van het netwerk van de client, {security} dagen. Bestanden: gewist als het boek wordt verwijderd, het account wordt gesloten, een verwijderingsbeslissing definitief is, of {idle} dagen na annulering van het laatste cadeau. Geen trackers; cookies alleen voor de sessie, het inlogformulier en de taal. Termijnen te bevestigen met een jurist.",
        "Contas: endereço de e-mail verificado e dados de identificação, conservados enquanto a conta existir e depois {identity} dias; uma conta sem início de sessão há {inactive} dias e sem oferta utilizável é encerrada após um aviso. Para cada carregamento, alteração, eliminação e criação de oferta: endereço IP, porta e protocolo, {connection} dias. Declarações de direitos: {declaration} dias após apagar o ficheiro. Notificações e decisões: {notices} dias; os códigos dos cartões são aí mascarados. Ofertas: o nome de quem recebe é guardado aqui {recipient} dias, a mensagem e o nome de quem oferece são transmitidos ao serviço eBook Cadeau sem serem guardados aqui, o código nunca é guardado aqui. Entregas: nenhum nome nem endereço IP; um pseudónimo da rede do cliente, {security} dias. Ficheiros: apagados quando o livro é eliminado, a conta é encerrada, uma decisão de retirada é definitiva ou {idle} dias após a anulação da última oferta. Sem rastreadores; cookies apenas para a sessão, o formulário de acesso e o idioma. Prazos a confirmar com um advogado.",
    ];
    /// Legal notice title.
    LegalTitle => ["Mentions légales", "Legal notice", "Impressum", "Aviso legal", "Note legali", "Colofon", "Informação legal"];
    /// Operator heading.
    LegalOperator => ["Éditeur du service", "Service operator", "Betreiber", "Responsable del servicio", "Gestore del servizio", "Exploitant van de dienst", "Responsável pelo serviço"];
    /// Director of publication.
    LegalDirector => ["Directeur ou directrice de la publication", "Director of publication", "Verantwortlich für den Inhalt", "Director de la publicación", "Direttore della pubblicazione", "Verantwoordelijke uitgever", "Diretor da publicação"];
    /// Host heading.
    LegalHost => ["Hébergeur", "Host", "Hosting-Anbieter", "Proveedor de alojamiento", "Fornitore di hosting", "Hostingprovider", "Fornecedor de alojamento"];
    /// To complete.
    ToComplete => ["[à compléter]", "[to be completed]", "[zu ergänzen]", "[por completar]", "[da completare]", "[aan te vullen]", "[a completar]"];
    /// Contact title.
    ContactTitle => ["Point de contact", "Point of contact", "Kontaktstelle", "Punto de contacto", "Punto di contatto", "Contactpunt", "Ponto de contacto"];
    /// Contact text.
    ContactText => [
        "Point de contact unique pour les autorités des États membres, la Commission et le comité européen des services numériques (DSA, art. 11) et pour les destinataires du service (art. 12)\u{a0}: {email}. Langues\u{a0}: français, anglais.",
        "Single point of contact for Member States’ authorities, the Commission and the European Board for Digital Services (DSA Art. 11) and for recipients of the service (Art. 12): {email}. Languages: French, English.",
        "Zentrale Kontaktstelle für Behörden der Mitgliedstaaten, die Kommission und das Europäische Gremium für digitale Dienste (DSA Art. 11) sowie für Nutzer des Dienstes (Art. 12): {email}. Sprachen: Französisch, Englisch.",
        "Punto de contacto único para las autoridades de los Estados miembros, la Comisión y la Junta Europea de Servicios Digitales (DSA, art. 11) y para los destinatarios del servicio (art. 12): {email}. Idiomas: francés, inglés.",
        "Punto di contatto unico per le autorità degli Stati membri, la Commissione e il comitato europeo per i servizi digitali (DSA, art. 11) e per i destinatari del servizio (art. 12): {email}. Lingue: francese, inglese.",
        "Centraal contactpunt voor de autoriteiten van de lidstaten, de Commissie en de Europese raad voor digitale diensten (DSA art. 11) en voor afnemers van de dienst (art. 12): {email}. Talen: Frans, Engels.",
        "Ponto de contacto único para as autoridades dos Estados-Membros, a Comissão e o Comité Europeu dos Serviços Digitais (DSA, art. 11) e para os destinatários do serviço (art. 12): {email}. Línguas: francês, inglês.",
    ];
    /// Contact missing.
    ContactMissing => ["Le point de contact n’est pas encore configuré.", "The point of contact is not configured yet.", "Die Kontaktstelle ist noch nicht eingerichtet.", "El punto de contacto aún no está configurado.", "Il punto di contatto non è ancora configurato.", "Het contactpunt is nog niet ingesteld.", "O ponto de contacto ainda não está configurado."];
    // ----- review, codes, marks, decisions, internal mails -----
    /// Removal: the account was banned.
    RemovedBanned => [
        "compte fermé par décision de l’hébergeur",
        "account closed by a decision of the host",
        "Konto durch eine Entscheidung des Hosters geschlossen",
        "cuenta cerrada por decisión del alojador",
        "account chiuso per decisione dell’hosting",
        "account gesloten door een beslissing van de host",
        "conta encerrada por decisão do alojamento",
    ];
    /// Gift state: suspended by a decision.
    GiftSuspended => [
        "suspendu",
        "suspended",
        "ausgesetzt",
        "suspendido",
        "sospeso",
        "opgeschort",
        "suspenso",
    ];
    /// Statement of reasons: what a reversible decision does.
    EffectSuspended => [
        "Ses cartes sont suspendues et le fichier est hors d’accès\u{a0}; il sera effacé et les cartes annulées quand la décision ne pourra plus être contestée, et tout sera rétabli si votre réclamation aboutit. Ce même fichier ne peut plus être déposé.",
        "Its cards are suspended and the file is out of reach; the file will be erased and the cards cancelled when the decision can no longer be contested, and everything is restored if your complaint succeeds. The same file can no longer be uploaded.",
        "Seine Karten sind ausgesetzt, und die Datei ist nicht mehr zugänglich; sie wird gelöscht und die Karten werden storniert, sobald die Entscheidung nicht mehr angefochten werden kann. Hat Ihre Beschwerde Erfolg, wird alles wiederhergestellt. Dieselbe Datei kann nicht mehr hochgeladen werden.",
        "Sus tarjetas quedan suspendidas y el archivo, fuera de acceso; el archivo se borrará y las tarjetas se anularán cuando la decisión ya no pueda impugnarse, y todo se restablecerá si tu reclamación prospera. Ese mismo archivo ya no se puede subir.",
        "I suoi biglietti sono sospesi e il file non è accessibile; il file sarà cancellato e i biglietti annullati quando la decisione non potrà più essere contestata, e tutto sarà ripristinato se il tuo reclamo viene accolto. Lo stesso file non può più essere caricato.",
        "De kaarten zijn opgeschort en het bestand is ontoegankelijk; het bestand wordt gewist en de kaarten geannuleerd wanneer de beslissing niet meer kan worden aangevochten, en alles wordt hersteld als uw klacht slaagt. Hetzelfde bestand kan niet meer worden geüpload.",
        "Os seus cartões estão suspensos e o ficheiro fora de acesso; o ficheiro será apagado e os cartões anulados quando a decisão já não puder ser contestada, e tudo será reposto se a sua reclamação for aceite. Esse mesmo ficheiro já não pode ser carregado.",
    ];
    /// Statement of reasons: what an immediate erasure does.
    EffectErased => [
        "Le fichier a été effacé immédiatement et ses cartes sont annulées\u{a0}; une réclamation acceptée ne pourra pas les rétablir, mais permettra un nouveau dépôt. Ce même fichier ne peut plus être déposé.",
        "The file was erased at once and its cards are cancelled; a successful complaint cannot bring them back, but will allow a new upload. The same file can no longer be uploaded.",
        "Die Datei wurde sofort gelöscht, und ihre Karten sind storniert; eine erfolgreiche Beschwerde kann sie nicht zurückholen, erlaubt aber ein neues Hochladen. Dieselbe Datei kann nicht mehr hochgeladen werden.",
        "El archivo se borró de inmediato y sus tarjetas están anuladas; una reclamación aceptada no podrá recuperarlos, pero permitirá subirlo de nuevo. Ese mismo archivo ya no se puede subir.",
        "Il file è stato cancellato subito e i suoi biglietti sono annullati; un reclamo accolto non potrà ripristinarli, ma permetterà un nuovo caricamento. Lo stesso file non può più essere caricato.",
        "Het bestand is meteen gewist en de kaarten zijn geannuleerd; een geslaagde klacht kan ze niet terugbrengen, maar laat wel een nieuwe upload toe. Hetzelfde bestand kan niet meer worden geüpload.",
        "O ficheiro foi apagado de imediato e os seus cartões estão anulados; uma reclamação aceite não os poderá repor, mas permitirá um novo carregamento. Esse mesmo ficheiro já não pode ser carregado.",
    ];
    /// Statement of reasons: the decision follows a notice.
    FactsNotice => [
        "signalement {notice} reçu le {received}.",
        "notice {notice} received on {received}.",
        "Meldung {notice}, eingegangen am {received}.",
        "notificación {notice} recibida el {received}.",
        "segnalazione {notice} ricevuta il {received}.",
        "melding {notice}, ontvangen op {received}.",
        "notificação {notice} recebida em {received}.",
    ];
    /// Statement of reasons: the decision follows a review of the upload.
    FactsReview => [
        "vérification du dépôt par la personne qui tient ce rayonnage.",
        "review of the upload by the person who runs this shelf.",
        "Prüfung des Uploads durch die Person, die dieses Regal führt.",
        "revisión de la subida por la persona que gestiona este estante.",
        "verifica del caricamento da parte di chi gestisce questo scaffale.",
        "controle van de upload door wie deze plank beheert.",
        "verificação do carregamento por quem gere esta estante.",
    ];
    /// Appended when the account is closed for recurrence.
    MailBanned => [
        "\nVotre compte est fermé\u{a0}: c’est une récidive après suspension ({upheld} signalement(s) fondé(s), {false} fausse(s) déclaration(s)). Vos autres livres ne sont plus remis et leurs cartes sont suspendues, aux mêmes conditions. La réclamation ci-dessus vaut aussi contre cette fermeture.\n",
        "\nYour account is closed: this is a recurrence after a suspension ({upheld} upheld notice(s), {false} false declaration(s)). Your other books are no longer delivered and their cards are suspended, on the same terms. The complaint above also covers this closure.\n",
        "\nIhr Konto ist geschlossen: Es handelt sich um einen Rückfall nach einer Sperrung ({upheld} begründete Meldung(en), {false} falsche Erklärung(en)). Ihre anderen Bücher werden nicht mehr übergeben, ihre Karten sind unter denselben Bedingungen ausgesetzt. Die obige Beschwerde gilt auch für diese Schließung.\n",
        "\nTu cuenta queda cerrada: es una reincidencia tras una suspensión ({upheld} notificación(es) fundada(s), {false} declaración(es) falsa(s)). Tus otros libros ya no se entregan y sus tarjetas quedan suspendidas, en las mismas condiciones. La reclamación anterior vale también contra este cierre.\n",
        "\nIl tuo account è chiuso: è una recidiva dopo una sospensione ({upheld} segnalazione/i fondata/e, {false} dichiarazione/i falsa/e). Gli altri tuoi libri non vengono più consegnati e i loro biglietti sono sospesi, alle stesse condizioni. Il reclamo qui sopra vale anche contro questa chiusura.\n",
        "\nUw account is gesloten: dit is een herhaling na een schorsing ({upheld} gegronde melding(en), {false} valse verklaring(en)). Uw andere boeken worden niet meer bezorgd en hun kaarten zijn opgeschort, onder dezelfde voorwaarden. De klacht hierboven geldt ook tegen deze sluiting.\n",
        "\nA sua conta está encerrada: trata-se de uma reincidência após suspensão ({upheld} notificação(ões) fundada(s), {false} declaração(ões) falsa(s)). Os seus outros livros já não são entregues e os cartões ficam suspensos, nas mesmas condições. A reclamação acima vale também contra este encerramento.\n",
    ];
    /// Status of a book waiting for a review.
    BookHeld => [
        "En attente de vérification\u{a0}: une personne examine ce dépôt avant que vous puissiez l’offrir.",
        "Waiting for a review: a person examines this upload before you can give it.",
        "Wartet auf Prüfung: Eine Person sieht sich diesen Upload an, bevor Sie das Buch verschenken können.",
        "Pendiente de revisión: una persona examina esta subida antes de que puedas regalarla.",
        "In attesa di verifica: una persona esamina questo caricamento prima che tu possa regalarlo.",
        "Wacht op controle: een persoon bekijkt deze upload voordat u het boek cadeau kunt geven.",
        "A aguardar verificação: uma pessoa examina este carregamento antes de o poder oferecer.",
    ];
    /// Reason of a review: a foreign ISBN.
    HeldIsbn => [
        "l’ISBN {isbn} porte un préfixe d’éditeur qui n’est pas confirmé comme le vôtre",
        "ISBN {isbn} has a publisher prefix that is not confirmed as yours",
        "die ISBN {isbn} hat ein Verlagspräfix, das nicht als Ihres bestätigt ist",
        "el ISBN {isbn} lleva un prefijo editorial que no está confirmado como tuyo",
        "l’ISBN {isbn} ha un prefisso editoriale non confermato come tuo",
        "ISBN {isbn} heeft een uitgeversprefix dat niet als het uwe is bevestigd",
        "o ISBN {isbn} tem um prefixo de editora que não está confirmado como seu",
    ];
    /// Reason of a review: a possible retailer trace.
    HeldMark => [
        "le fichier porte peut-être une trace de librairie ({kind}, dans {entry})\u{a0}; c’est un indice, qui peut être trompeur",
        "the file may carry a bookshop trace ({kind}, in {entry}); this is a clue and can be wrong",
        "die Datei trägt möglicherweise eine Buchhandelsspur ({kind}, in {entry}); das ist ein Hinweis und kann täuschen",
        "el archivo quizá lleva un rastro de librería ({kind}, en {entry}); es un indicio y puede ser erróneo",
        "il file porta forse una traccia di libreria ({kind}, in {entry}); è un indizio e può ingannare",
        "het bestand bevat misschien een spoor van een boekwinkel ({kind}, in {entry}); dat is een aanwijzing en kan onjuist zijn",
        "o ficheiro tem talvez um vestígio de livraria ({kind}, em {entry}); é um indício e pode estar errado",
    ];
    /// Reason of a review: licensed distributor.
    HeldDistributor => [
        "vous déposez pour le compte d’un ayant droit\u{a0}: le contrat est à vérifier",
        "you upload on behalf of a rights holder: the contract is to be checked",
        "Sie laden im Auftrag eines Rechteinhabers hoch: Der Vertrag ist zu prüfen",
        "subes en nombre de un titular de derechos: hay que comprobar el contrato",
        "carichi per conto di un titolare dei diritti: il contratto è da verificare",
        "u uploadt namens een rechthebbende: het contract moet worden gecontroleerd",
        "carrega em nome de um titular de direitos: o contrato tem de ser verificado",
    ];
    /// Reason of a review: first upload.
    HeldFirst => [
        "c’est le premier dépôt de ce compte",
        "this is the first upload of this account",
        "es ist der erste Upload dieses Kontos",
        "es la primera subida de esta cuenta",
        "è il primo caricamento di questo account",
        "dit is de eerste upload van dit account",
        "é o primeiro carregamento desta conta",
    ];
    /// Reason of a review shown to the operator: another account hosts the book.
    HeldElsewhere => [
        "un autre compte héberge le même fichier ou le même ISBN\u{a0}: {book}",
        "another account hosts the same file or ISBN: {book}",
        "ein anderes Konto bewahrt dieselbe Datei oder ISBN auf: {book}",
        "otra cuenta aloja el mismo archivo o ISBN: {book}",
        "un altro account ospita lo stesso file o ISBN: {book}",
        "een ander account bewaart hetzelfde bestand of ISBN: {book}",
        "outra conta aloja o mesmo ficheiro ou ISBN: {book}",
    ];
    /// The same reason, shown to the uploader.
    HeldOther => [
        "un autre point demande une vérification",
        "another point needs a check",
        "ein weiterer Punkt muss geprüft werden",
        "otro punto requiere una comprobación",
        "un altro punto richiede una verifica",
        "een ander punt moet worden gecontroleerd",
        "outro ponto exige uma verificação",
    ];
    /// Moderation: books held for review.
    OpenReviews => [
        "Dépôts à vérifier",
        "Uploads to review",
        "Zu prüfende Uploads",
        "Subidas por revisar",
        "Caricamenti da verificare",
        "Te controleren uploads",
        "Carregamentos a verificar",
    ];
    /// Heading of the review form.
    ReviewHead => [
        "Vérifier ce dépôt",
        "Review this upload",
        "Diesen Upload prüfen",
        "Revisar esta subida",
        "Verificare questo caricamento",
        "Deze upload controleren",
        "Verificar este carregamento",
    ];
    /// Help of the review form.
    ReviewHelp => [
        "Vérifiez les droits auprès du déposant avant d’accepter. Un refus retire le livre et lui envoie vos motifs, qu’il peut contester. Si ce livre est le vôtre, vous confirmez ici, sous votre responsabilité, que l’ISBN et les droits sont bien à vous.",
        "Check the rights with the uploader before accepting. A refusal removes the book and sends them your reasons, which they can contest. If the book is yours, you confirm here, under your own responsibility, that the ISBN and the rights are yours.",
        "Prüfen Sie die Rechte beim Hochladenden, bevor Sie zustimmen. Eine Ablehnung entfernt das Buch und sendet ihm Ihre Gründe, die er anfechten kann. Ist es Ihr eigenes Buch, bestätigen Sie hier auf eigene Verantwortung, dass ISBN und Rechte Ihnen gehören.",
        "Comprueba los derechos con quien subió el libro antes de aceptar. Un rechazo retira el libro y le envía tus motivos, que puede impugnar. Si el libro es tuyo, confirmas aquí, bajo tu responsabilidad, que el ISBN y los derechos son tuyos.",
        "Verifica i diritti con chi ha caricato il libro prima di accettare. Un rifiuto rimuove il libro e gli invia i tuoi motivi, che può contestare. Se il libro è tuo, confermi qui, sotto la tua responsabilità, che l’ISBN e i diritti sono tuoi.",
        "Controleer de rechten bij de uploader voordat u aanvaardt. Een weigering verwijdert het boek en stuurt hem uw redenen, die hij kan aanvechten. Is het uw eigen boek, dan bevestigt u hier op eigen verantwoordelijkheid dat ISBN en rechten van u zijn.",
        "Verifique os direitos com quem carregou antes de aceitar. Uma recusa retira o livro e envia-lhe os seus motivos, que podem ser contestados. Se o livro for seu, confirma aqui, sob sua responsabilidade, que o ISBN e os direitos são seus.",
    ];
    /// Review form: remember a prefix.
    OwnPrefix => [
        "Le préfixe {prefix} appartient à ce déposant\u{a0}: ne plus vérifier ses ISBN",
        "The prefix {prefix} belongs to this uploader: do not check its ISBNs again",
        "Das Präfix {prefix} gehört diesem Hochladenden: seine ISBNs nicht mehr prüfen",
        "El prefijo {prefix} pertenece a esta persona: no volver a revisar sus ISBN",
        "Il prefisso {prefix} appartiene a chi ha caricato: non verificare più i suoi ISBN",
        "Het prefix {prefix} is van deze uploader: zijn ISBN’s niet meer controleren",
        "O prefixo {prefix} pertence a quem carregou: não voltar a verificar os seus ISBN",
    ];
    /// Review form: accept.
    ApproveReview => [
        "Accepter ce dépôt",
        "Accept this upload",
        "Upload annehmen",
        "Aceptar esta subida",
        "Accettare questo caricamento",
        "Deze upload aanvaarden",
        "Aceitar este carregamento",
    ];
    /// Review form: refuse.
    RefuseReview => [
        "Refuser et retirer",
        "Refuse and remove",
        "Ablehnen und entfernen",
        "Rechazar y retirar",
        "Rifiutare e rimuovere",
        "Weigeren en verwijderen",
        "Recusar e retirar",
    ];
    /// Title of the page that shows codes.
    IssuedTitle => [
        "Codes des cadeaux",
        "Gift codes",
        "Geschenkcodes",
        "Códigos de regalo",
        "Codici regalo",
        "Cadeaucodes",
        "Códigos de oferta",
    ];
    /// What the page of codes is.
    IssuedIntro => [
        "Ce rayonnage ne garde pas ces codes\u{a0}: ils sont aussi sur les cartes, et vous pouvez les redemander ici tant que le cadeau est actif. Qui a le code a le livre.",
        "This shelf does not keep these codes: they are also on the cards, and you can ask for them again here while the gift is active. Whoever has the code has the book.",
        "Dieses Regal bewahrt die Codes nicht auf: Sie stehen auch auf den Karten, und Sie können sie hier erneut abrufen, solange das Geschenk aktiv ist. Wer den Code hat, hat das Buch.",
        "Este estante no guarda estos códigos: también están en las tarjetas y puedes volver a pedirlos aquí mientras el regalo esté activo. Quien tiene el código tiene el libro.",
        "Questo scaffale non conserva questi codici: sono anche sui biglietti e puoi richiederli di nuovo qui finché il regalo è attivo. Chi ha il codice ha il libro.",
        "Deze plank bewaart deze codes niet: ze staan ook op de kaarten en u kunt ze hier opnieuw opvragen zolang het cadeau actief is. Wie de code heeft, heeft het boek.",
        "Esta estante não guarda estes códigos: também estão nos cartões e pode voltar a pedi-los aqui enquanto a oferta estiver ativa. Quem tem o código tem o livro.",
    ];
    /// Shown after a reissue.
    IssuedOld => [
        "L’ancienne carte ne fonctionne plus.",
        "The old card no longer works.",
        "Die alte Karte funktioniert nicht mehr.",
        "La tarjeta anterior ya no funciona.",
        "Il vecchio biglietto non funziona più.",
        "De oude kaart werkt niet meer.",
        "O cartão antigo já não funciona.",
    ];
    /// Button: show the code of a gift.
    ShowCode => [
        "Afficher le code",
        "Show the code",
        "Code anzeigen",
        "Mostrar el código",
        "Mostra il codice",
        "Code tonen",
        "Mostrar o código",
    ];
    /// Link back to the book.
    BackToBook => [
        "Retour au livre",
        "Back to the book",
        "Zurück zum Buch",
        "Volver al libro",
        "Torna al libro",
        "Terug naar het boek",
        "Voltar ao livro",
    ];
    /// Gift limits.
    ErrTooManyGifts => [
        "Limite atteinte\u{a0}: {day} cadeaux par jour et par compte, {book} cadeaux actifs par livre.",
        "Limit reached: {day} gifts a day per account, {book} active gifts per book.",
        "Limit erreicht: {day} Geschenke pro Tag und Konto, {book} aktive Geschenke pro Buch.",
        "Límite alcanzado: {day} regalos al día por cuenta, {book} regalos activos por libro.",
        "Limite raggiunto: {day} regali al giorno per account, {book} regali attivi per libro.",
        "Limiet bereikt: {day} cadeaus per dag per account, {book} actieve cadeaus per boek.",
        "Limite atingido: {day} ofertas por dia e por conta, {book} ofertas ativas por livro.",
    ];
    /// Per-gift mark: heading.
    MarkLegend => [
        "Identifier chaque exemplaire remis",
        "Identify each delivered copy",
        "Jedes übergebene Exemplar kennzeichnen",
        "Identificar cada ejemplar entregado",
        "Identificare ogni copia consegnata",
        "Elk bezorgd exemplaar herkenbaar maken",
        "Identificar cada exemplar entregue",
    ];
    /// Per-gift mark: explanation.
    MarkHelp => [
        "Chaque exemplaire EPUB porte alors l’identifiant de son cadeau, dans ses métadonnées et sur une dernière page visible. Aucun nom n’y figure. Cela aide à retrouver le cadeau d’où vient une copie\u{a0}; cela n’empêche pas la copie et s’efface facilement. Un PDF ou un EPUB signé est remis sans marque.",
        "Each EPUB copy then carries the identifier of its gift, in its metadata and on a visible last page. No name appears. It helps to find which gift a copy came from; it does not prevent copying and is easy to remove. A PDF or a signed EPUB is delivered without a mark.",
        "Jedes EPUB-Exemplar trägt dann die Kennung seines Geschenks, in den Metadaten und auf einer sichtbaren letzten Seite. Kein Name erscheint. Das hilft, das Geschenk zu finden, von dem eine Kopie stammt; es verhindert keine Kopien und lässt sich leicht entfernen. Ein PDF oder ein signiertes EPUB wird ohne Kennzeichnung übergeben.",
        "Cada ejemplar EPUB lleva entonces el identificador de su regalo, en sus metadatos y en una última página visible. No figura ningún nombre. Ayuda a encontrar el regalo del que procede una copia; no impide copiar y se quita con facilidad. Un PDF o un EPUB firmado se entrega sin marca.",
        "Ogni copia EPUB porta allora l’identificativo del suo regalo, nei metadati e su un’ultima pagina visibile. Non compare alcun nome. Aiuta a trovare il regalo da cui proviene una copia; non impedisce la copia e si toglie facilmente. Un PDF o un EPUB firmato è consegnato senza contrassegno.",
        "Elk EPUB-exemplaar draagt dan het nummer van zijn cadeau, in de metagegevens en op een zichtbare laatste pagina. Er staat geen naam in. Het helpt om het cadeau te vinden waar een kopie vandaan komt; het voorkomt geen kopiëren en is gemakkelijk te verwijderen. Een pdf of een ondertekende EPUB wordt zonder merk bezorgd.",
        "Cada exemplar EPUB leva então o identificador da sua oferta, nos metadados e numa última página visível. Não figura nenhum nome. Ajuda a encontrar a oferta de onde vem uma cópia; não impede a cópia e é fácil de remover. Um PDF ou um EPUB assinado é entregue sem marca.",
    ];
    /// Per-gift mark: on.
    MarkOnLabel => [
        "Marquer chaque exemplaire",
        "Mark each copy",
        "Jedes Exemplar kennzeichnen",
        "Marcar cada ejemplar",
        "Contrassegnare ogni copia",
        "Elk exemplaar merken",
        "Marcar cada exemplar",
    ];
    /// Per-gift mark: off.
    MarkOffLabel => [
        "Remettre le fichier sans le modifier",
        "Deliver the file unchanged",
        "Die Datei unverändert übergeben",
        "Entregar el archivo sin modificarlo",
        "Consegnare il file senza modificarlo",
        "Het bestand ongewijzigd bezorgen",
        "Entregar o ficheiro sem o alterar",
    ];
    /// Per-gift mark: the file cannot carry it.
    MarkImpossible => [
        "Ce fichier ne peut pas être marqué\u{a0}: il est remis sans modification.",
        "This file cannot be marked: it is delivered unchanged.",
        "Diese Datei kann nicht gekennzeichnet werden: Sie wird unverändert übergeben.",
        "Este archivo no se puede marcar: se entrega sin modificaciones.",
        "Questo file non può essere contrassegnato: è consegnato senza modifiche.",
        "Dit bestand kan niet worden gemerkt: het wordt ongewijzigd bezorgd.",
        "Este ficheiro não pode ser marcado: é entregue sem alterações.",
    ];
    /// The marked page: heading.
    MarkHeading => [
        "Exemplaire offert",
        "Gift copy",
        "Geschenkexemplar",
        "Ejemplar de regalo",
        "Copia in regalo",
        "Cadeau-exemplaar",
        "Exemplar de oferta",
    ];
    /// The marked page: identifier.
    MarkText => [
        "Ce livre a été offert avec eBook Cadeau. Identifiant du cadeau\u{a0}: {gift}",
        "This book was given with eBook Cadeau. Gift identifier: {gift}",
        "Dieses Buch wurde mit eBook Cadeau verschenkt. Kennung des Geschenks: {gift}",
        "Este libro se regaló con eBook Cadeau. Identificador del regalo: {gift}",
        "Questo libro è stato regalato con eBook Cadeau. Identificativo del regalo: {gift}",
        "Dit boek is cadeau gegeven met eBook Cadeau. Nummer van het cadeau: {gift}",
        "Este livro foi oferecido com eBook Cadeau. Identificador da oferta: {gift}",
    ];
    /// The marked page: what it is.
    MarkExplanation => [
        "Cet identifiant désigne un cadeau, pas une personne. Cette page a été ajoutée à la demande de l’ayant droit\u{a0}; le reste du livre est inchangé.",
        "This identifier names a gift, not a person. This page was added at the rights holder’s request; the rest of the book is unchanged.",
        "Diese Kennung bezeichnet ein Geschenk, keine Person. Diese Seite wurde auf Wunsch des Rechteinhabers hinzugefügt; der Rest des Buches ist unverändert.",
        "Este identificador designa un regalo, no a una persona. Esta página se añadió a petición del titular de los derechos; el resto del libro no ha cambiado.",
        "Questo identificativo indica un regalo, non una persona. Questa pagina è stata aggiunta su richiesta del titolare dei diritti; il resto del libro è invariato.",
        "Dit nummer verwijst naar een cadeau, niet naar een persoon. Deze pagina is toegevoegd op verzoek van de rechthebbende; de rest van het boek is ongewijzigd.",
        "Este identificador designa uma oferta, não uma pessoa. Esta página foi acrescentada a pedido do titular dos direitos; o resto do livro não foi alterado.",
    ];
    /// Decision form: other books concerned.
    OtherCopiesIntro => [
        "D’autres livres hébergés ont le même fichier ou le même ISBN. Ils ne sont pas retirés, sauf si vous les cochez\u{a0}: le même livre peut être licite chez son véritable ayant droit, et ce signalement peut viser une copie déposée pour lui nuire.",
        "Other hosted books have the same file or ISBN. They are not removed unless you tick them: the same book can be lawful with its real rights holder, and this notice may be about a copy uploaded to harm them.",
        "Andere aufbewahrte Bücher haben dieselbe Datei oder ISBN. Sie werden nur entfernt, wenn Sie sie ankreuzen: Dasselbe Buch kann bei seinem wahren Rechteinhaber rechtmäßig sein, und diese Meldung kann eine Kopie betreffen, die ihm schaden soll.",
        "Otros libros alojados tienen el mismo archivo o ISBN. No se retiran salvo que los marques: el mismo libro puede ser lícito para su verdadero titular, y esta notificación puede referirse a una copia subida para perjudicarlo.",
        "Altri libri ospitati hanno lo stesso file o ISBN. Non vengono rimossi a meno che tu li selezioni: lo stesso libro può essere lecito presso il suo vero titolare, e questa segnalazione può riguardare una copia caricata per danneggiarlo.",
        "Andere bewaarde boeken hebben hetzelfde bestand of ISBN. Ze worden niet verwijderd tenzij u ze aanvinkt: hetzelfde boek kan rechtmatig zijn bij de echte rechthebbende, en deze melding kan gaan over een kopie die hem moet schaden.",
        "Outros livros alojados têm o mesmo ficheiro ou ISBN. Não são retirados, salvo se os assinalar: o mesmo livro pode ser lícito junto do seu verdadeiro titular, e esta notificação pode visar uma cópia carregada para o prejudicar.",
    ];
    /// Decision form: one other book.
    OtherCopy => [
        "Retirer aussi «\u{a0}{title}\u{a0}» ({book}), déposé par {owner} le {date}, {gifts} cadeau(x) actif(s)",
        "Also remove “{title}” ({book}), uploaded by {owner} on {date}, {gifts} active gift(s)",
        "Auch „{title}“ ({book}) entfernen, hochgeladen von {owner} am {date}, {gifts} aktive(s) Geschenk(e)",
        "Retirar también «{title}» ({book}), subido por {owner} el {date}, {gifts} regalo(s) activo(s)",
        "Rimuovere anche «{title}» ({book}), caricato da {owner} il {date}, {gifts} regalo/i attivo/i",
        "Ook “{title}” ({book}) verwijderen, geüpload door {owner} op {date}, {gifts} actieve cadeau(s)",
        "Retirar também «{title}» ({book}), carregado por {owner} em {date}, {gifts} oferta(s) ativa(s)",
    ];
    /// Decision form: block an ISBN.
    BlockIsbnLabel => [
        "Bloquer aussi l’ISBN {isbn} pour les prochains dépôts",
        "Also block ISBN {isbn} for future uploads",
        "Auch die ISBN {isbn} für künftige Uploads sperren",
        "Bloquear también el ISBN {isbn} para las próximas subidas",
        "Bloccare anche l’ISBN {isbn} per i prossimi caricamenti",
        "Ook ISBN {isbn} blokkeren voor volgende uploads",
        "Bloquear também o ISBN {isbn} para os próximos carregamentos",
    ];
    /// Decision form: erase at once.
    EraseNowLabel => [
        "Effacer immédiatement (contenu manifestement illicite, décision de justice)\u{a0}: irréversible, même si une réclamation aboutit",
        "Erase at once (manifestly illegal content, court order): cannot be undone, even if a complaint succeeds",
        "Sofort löschen (offensichtlich rechtswidriger Inhalt, Gerichtsentscheidung): unumkehrbar, auch bei erfolgreicher Beschwerde",
        "Borrar de inmediato (contenido manifiestamente ilícito, decisión judicial): irreversible, aunque prospere una reclamación",
        "Cancellare subito (contenuto manifestamente illecito, decisione giudiziaria): irreversibile, anche se un reclamo è accolto",
        "Meteen wissen (kennelijk illegale inhoud, rechterlijke beslissing): onomkeerbaar, ook als een klacht slaagt",
        "Apagar de imediato (conteúdo manifestamente ilícito, decisão judicial): irreversível, mesmo que uma reclamação seja aceite",
    ];
    /// Blocklist: add an ISBN or a prefix.
    BlockAddLabel => [
        "Bloquer un ISBN, ou le préfixe d’un éditeur (978-2-07)",
        "Block an ISBN, or a publisher’s prefix (978-2-07)",
        "Eine ISBN oder ein Verlagspräfix (978-2-07) sperren",
        "Bloquear un ISBN o el prefijo de una editorial (978-2-07)",
        "Bloccare un ISBN o il prefisso di un editore (978-2-07)",
        "Een ISBN of het prefix van een uitgever (978-2-07) blokkeren",
        "Bloquear um ISBN ou o prefixo de uma editora (978-2-07)",
    ];
    /// Blocklist: add button.
    BlockAdd => [
        "Bloquer",
        "Block",
        "Sperren",
        "Bloquear",
        "Bloccare",
        "Blokkeren",
        "Bloquear",
    ];
    /// Blocklist: remove button.
    BlockRemove => [
        "Débloquer",
        "Unblock",
        "Entsperren",
        "Desbloquear",
        "Sbloccare",
        "Deblokkeren",
        "Desbloquear",
    ];
    /// Blocklist: the entry is not usable.
    ErrBlock => [
        "Indiquez un ISBN valable, ou un préfixe de 6 à 12 chiffres commençant par 978 ou 979.",
        "Give a valid ISBN, or a prefix of 6 to 12 digits starting with 978 or 979.",
        "Geben Sie eine gültige ISBN oder ein Präfix aus 6 bis 12 Ziffern an, das mit 978 oder 979 beginnt.",
        "Indica un ISBN válido o un prefijo de 6 a 12 cifras que empiece por 978 o 979.",
        "Indica un ISBN valido o un prefisso di 6-12 cifre che inizi con 978 o 979.",
        "Geef een geldig ISBN of een prefix van 6 tot 12 cijfers dat met 978 of 979 begint.",
        "Indique um ISBN válido ou um prefixo de 6 a 12 algarismos começado por 978 ou 979.",
    ];
    /// Moderation: what waits to be sent.
    Waiting => [
        "En attente d’envoi\u{a0}: {mails} message(s), dont {failed} abandonné(s)\u{a0}; {gifts} changement(s) à transmettre au service eBook Cadeau.",
        "Waiting to be sent: {mails} message(s), {failed} of them given up; {gifts} change(s) to pass to the eBook Cadeau service.",
        "Noch zu senden: {mails} Nachricht(en), davon {failed} aufgegeben; {gifts} Änderung(en) an den Dienst eBook Cadeau.",
        "Pendiente de envío: {mails} mensaje(s), de ellos {failed} abandonado(s); {gifts} cambio(s) por transmitir al servicio eBook Cadeau.",
        "In attesa di invio: {mails} messaggio/i, di cui {failed} abbandonato/i; {gifts} modifica/che da trasmettere al servizio eBook Cadeau.",
        "Nog te verzenden: {mails} bericht(en), waarvan {failed} opgegeven; {gifts} wijziging(en) door te geven aan de dienst eBook Cadeau.",
        "A aguardar envio: {mails} mensagem(ns), das quais {failed} abandonada(s); {gifts} alteração(ões) a transmitir ao serviço eBook Cadeau.",
    ];
    /// Account page of the operator: it cannot be closed.
    OperatorAccount => [
        "Ce compte tient le rayonnage et traite les signalements\u{a0}: il ne peut pas être fermé ici. Pour passer la main, changez l’adresse de l’exploitant dans la configuration.",
        "This account runs the shelf and handles notices: it cannot be closed here. To hand over, change the operator’s address in the configuration.",
        "Dieses Konto führt das Regal und bearbeitet Meldungen: Es kann hier nicht geschlossen werden. Zur Übergabe ändern Sie die Adresse des Betreibers in der Konfiguration.",
        "Esta cuenta gestiona el estante y trata las notificaciones: no se puede cerrar aquí. Para ceder el puesto, cambia la dirección del operador en la configuración.",
        "Questo account gestisce lo scaffale e tratta le segnalazioni: non può essere chiuso qui. Per passare la mano, cambia l’indirizzo del gestore nella configurazione.",
        "Dit account beheert de plank en behandelt meldingen: het kan hier niet worden gesloten. Om het over te dragen, wijzigt u het adres van de beheerder in de configuratie.",
        "Esta conta gere a estante e trata as notificações: não pode ser encerrada aqui. Para passar o testemunho, altere o endereço do operador na configuração.",
    ];
    /// A notice gave only a code, which cannot be read now.
    ErrCodeUnreadable => [
        "Le code d’une carte ne peut pas être lu en ce moment. Ajoutez le titre et l’autrice ou l’auteur du livre à la localisation, puis renvoyez le formulaire.",
        "A card’s code cannot be read at the moment. Add the title and author of the book to the location, then send the form again.",
        "Der Code einer Karte kann im Moment nicht gelesen werden. Ergänzen Sie Titel und Autor des Buches beim Fundort und senden Sie das Formular erneut.",
        "El código de una tarjeta no se puede leer en este momento. Añade el título y el autor del libro a la localización y vuelve a enviar el formulario.",
        "Il codice di un biglietto non può essere letto in questo momento. Aggiungi titolo e autore del libro alla posizione e invia di nuovo il modulo.",
        "De code van een kaart kan op dit moment niet worden gelezen. Voeg titel en auteur van het boek toe aan de locatie en verstuur het formulier opnieuw.",
        "O código de um cartão não pode ser lido neste momento. Acrescente o título e o autor do livro à localização e envie de novo o formulário.",
    ];
    /// Too many notices wait.
    ErrNoticeFull => [
        "Trop de signalements de ce type sont en attente. Indiquez l’adresse ou l’identifiant exact du livre, ou écrivez-nous\u{a0}: {email}",
        "Too many notices of this kind are waiting. Give the exact address or identifier of the book, or write to us: {email}",
        "Zu viele Meldungen dieser Art warten. Nennen Sie die genaue Adresse oder Kennung des Buches oder schreiben Sie uns: {email}",
        "Hay demasiadas notificaciones de este tipo en espera. Indica la dirección o el identificador exacto del libro, o escríbenos: {email}",
        "Troppe segnalazioni di questo tipo sono in attesa. Indica l’indirizzo o l’identificativo esatto del libro, oppure scrivici: {email}",
        "Er wachten te veel meldingen van dit type. Geef het exacte adres of nummer van het boek, of schrijf ons: {email}",
        "Há demasiadas notificações deste tipo em espera. Indique o endereço ou identificador exato do livro, ou escreva-nos: {email}",
    ];
    /// Mail to the operator: an upload to review.
    MailReviewSubject => [
        "Dépôt à vérifier {id} — {shelf}",
        "Upload to review {id} — {shelf}",
        "Upload zu prüfen {id} — {shelf}",
        "Subida por revisar {id} — {shelf}",
        "Caricamento da verificare {id} — {shelf}",
        "Upload te controleren {id} — {shelf}",
        "Carregamento a verificar {id} — {shelf}",
    ];
    /// Mail to the operator: an upload to review.
    MailReviewBody => [
        "Bonjour,\n\nUn dépôt attend votre vérification sur {shelf} ({id}). Il ne peut pas être offert avant votre décision.\n\n{link}\n",
        "Hello,\n\nAn upload is waiting for your review on {shelf} ({id}). It cannot be given before you decide.\n\n{link}\n",
        "Guten Tag,\n\nein Upload wartet auf Ihre Prüfung bei {shelf} ({id}). Er kann vor Ihrer Entscheidung nicht verschenkt werden.\n\n{link}\n",
        "Hola:\n\nUna subida espera tu revisión en {shelf} ({id}). No se puede regalar antes de tu decisión.\n\n{link}\n",
        "Buongiorno,\n\nun caricamento attende la tua verifica su {shelf} ({id}). Non può essere regalato prima della tua decisione.\n\n{link}\n",
        "Hallo,\n\nEen upload wacht op uw controle bij {shelf} ({id}). Het boek kan pas na uw beslissing cadeau worden gegeven.\n\n{link}\n",
        "Olá,\n\nUm carregamento aguarda a sua verificação em {shelf} ({id}). Não pode ser oferecido antes da sua decisão.\n\n{link}\n",
    ];
    /// Mail to the uploader: accepted.
    MailApprovedSubject => [
        "Votre livre «\u{a0}{title}\u{a0}» peut être offert — {shelf}",
        "Your book “{title}” can be given — {shelf}",
        "Ihr Buch „{title}“ kann verschenkt werden — {shelf}",
        "Tu libro «{title}» ya se puede regalar — {shelf}",
        "Il tuo libro «{title}» può essere regalato — {shelf}",
        "Uw boek “{title}” kan cadeau worden gegeven — {shelf}",
        "O seu livro «{title}» pode ser oferecido — {shelf}",
    ];
    /// Mail to the uploader: accepted.
    MailApprovedBody => [
        "Bonjour,\n\nVotre dépôt «\u{a0}{title}\u{a0}» sur {shelf} a été vérifié\u{a0}: vous pouvez maintenant créer des cadeaux.\n\n{link}\n",
        "Hello,\n\nYour upload “{title}” on {shelf} has been reviewed: you can now make gifts.\n\n{link}\n",
        "Guten Tag,\n\nIhr Upload „{title}“ bei {shelf} wurde geprüft: Sie können jetzt Geschenke erstellen.\n\n{link}\n",
        "Hola:\n\nTu subida «{title}» en {shelf} ha sido revisada: ya puedes crear regalos.\n\n{link}\n",
        "Buongiorno,\n\nil tuo caricamento «{title}» su {shelf} è stato verificato: ora puoi creare regali.\n\n{link}\n",
        "Hallo,\n\nUw upload “{title}” bij {shelf} is gecontroleerd: u kunt nu cadeaus maken.\n\n{link}\n",
        "Olá,\n\nO seu carregamento «{title}» em {shelf} foi verificado: já pode criar ofertas.\n\n{link}\n",
    ];
    /// Mail to the operator: a notice.
    MailNewNoticeSubject => [
        "Signalement à traiter {id} — {shelf}",
        "Notice to handle {id} — {shelf}",
        "Meldung zu bearbeiten {id} — {shelf}",
        "Notificación por tratar {id} — {shelf}",
        "Segnalazione da trattare {id} — {shelf}",
        "Melding te behandelen {id} — {shelf}",
        "Notificação a tratar {id} — {shelf}",
    ];
    /// Mail to the operator: a notice.
    MailNewNoticeBody => [
        "Bonjour,\n\nUn signalement ({id}) attend votre décision sur {shelf}. Un signalement précis vaut connaissance du contenu\u{a0}: examinez-le sans tarder. Le contenu reste remis tant que vous n’avez pas décidé.\n\n{link}\n",
        "Hello,\n\nA notice ({id}) is waiting for your decision on {shelf}. A precise notice counts as knowledge of the content: look at it without delay. The content keeps being delivered until you decide.\n\n{link}\n",
        "Guten Tag,\n\neine Meldung ({id}) wartet auf Ihre Entscheidung bei {shelf}. Eine genaue Meldung gilt als Kenntnis des Inhalts: Prüfen Sie sie unverzüglich. Der Inhalt wird bis zu Ihrer Entscheidung weiter übergeben.\n\n{link}\n",
        "Hola:\n\nUna notificación ({id}) espera tu decisión en {shelf}. Una notificación precisa equivale a conocer el contenido: examínala sin demora. El contenido sigue entregándose hasta que decidas.\n\n{link}\n",
        "Buongiorno,\n\nuna segnalazione ({id}) attende la tua decisione su {shelf}. Una segnalazione precisa equivale a conoscenza del contenuto: esaminala senza indugio. Il contenuto continua a essere consegnato finché non decidi.\n\n{link}\n",
        "Hallo,\n\nEen melding ({id}) wacht op uw beslissing bij {shelf}. Een nauwkeurige melding geldt als kennis van de inhoud: bekijk ze zonder uitstel. De inhoud wordt bezorgd tot u beslist.\n\n{link}\n",
        "Olá,\n\nUma notificação ({id}) aguarda a sua decisão em {shelf}. Uma notificação precisa equivale a conhecimento do conteúdo: examine-a sem demora. O conteúdo continua a ser entregue até à sua decisão.\n\n{link}\n",
    ];
    /// Mail to the operator: many notices.
    MailManyNoticesSubject => [
        "{id} autres signalements — {shelf}",
        "{id} more notices — {shelf}",
        "{id} weitere Meldungen — {shelf}",
        "{id} notificaciones más — {shelf}",
        "Altre {id} segnalazioni — {shelf}",
        "Nog {id} meldingen — {shelf}",
        "Mais {id} notificações — {shelf}",
    ];
    /// Mail to the operator: many notices.
    MailManyNoticesBody => [
        "Bonjour,\n\n{id} autres signalements sont arrivés en peu de temps sur {shelf}. Ils attendent votre décision\u{a0}:\n\n{link}\n",
        "Hello,\n\n{id} more notices arrived in a short time on {shelf}. They are waiting for your decision:\n\n{link}\n",
        "Guten Tag,\n\nin kurzer Zeit sind {id} weitere Meldungen bei {shelf} eingegangen. Sie warten auf Ihre Entscheidung:\n\n{link}\n",
        "Hola:\n\nHan llegado {id} notificaciones más en poco tiempo a {shelf}. Esperan tu decisión:\n\n{link}\n",
        "Buongiorno,\n\naltre {id} segnalazioni sono arrivate in poco tempo su {shelf}. Attendono la tua decisione:\n\n{link}\n",
        "Hallo,\n\nIn korte tijd kwamen er nog {id} meldingen binnen bij {shelf}. Ze wachten op uw beslissing:\n\n{link}\n",
        "Olá,\n\nChegaram mais {id} notificações em pouco tempo a {shelf}. Aguardam a sua decisão:\n\n{link}\n",
    ];
    /// Mail to the operator: a complaint.
    MailNewComplaintSubject => [
        "Réclamation contre la décision {id} — {shelf}",
        "Complaint against decision {id} — {shelf}",
        "Beschwerde gegen die Entscheidung {id} — {shelf}",
        "Reclamación contra la decisión {id} — {shelf}",
        "Reclamo contro la decisione {id} — {shelf}",
        "Klacht tegen beslissing {id} — {shelf}",
        "Reclamação contra a decisão {id} — {shelf}",
    ];
    /// Mail to the operator: a complaint.
    MailNewComplaintBody => [
        "Bonjour,\n\nUne réclamation contre la décision {id} attend votre réponse sur {shelf}.\n\n{link}\n",
        "Hello,\n\nA complaint against decision {id} is waiting for your answer on {shelf}.\n\n{link}\n",
        "Guten Tag,\n\neine Beschwerde gegen die Entscheidung {id} wartet auf Ihre Antwort bei {shelf}.\n\n{link}\n",
        "Hola:\n\nUna reclamación contra la decisión {id} espera tu respuesta en {shelf}.\n\n{link}\n",
        "Buongiorno,\n\nun reclamo contro la decisione {id} attende la tua risposta su {shelf}.\n\n{link}\n",
        "Hallo,\n\nEen klacht tegen beslissing {id} wacht op uw antwoord bij {shelf}.\n\n{link}\n",
        "Olá,\n\nUma reclamação contra a decisão {id} aguarda a sua resposta em {shelf}.\n\n{link}\n",
    ];
    /// Mail to an inactive account.
    MailInactiveSubject => [
        "Votre compte sera fermé le {date} — {shelf}",
        "Your account will be closed on {date} — {shelf}",
        "Ihr Konto wird am {date} geschlossen — {shelf}",
        "Tu cuenta se cerrará el {date} — {shelf}",
        "Il tuo account sarà chiuso il {date} — {shelf}",
        "Uw account wordt gesloten op {date} — {shelf}",
        "A sua conta será encerrada em {date} — {shelf}",
    ];
    /// Mail to an inactive account.
    MailInactiveBody => [
        "Bonjour,\n\nVous ne vous êtes pas connecté à {shelf} depuis longtemps et aucun de vos cadeaux n’est encore utilisable. Votre compte sera fermé à partir du {date}\u{a0}: vos livres seront effacés.\nPour le garder, connectez-vous avant cette date\u{a0}: {link}\n",
        "Hello,\n\nYou have not signed in to {shelf} for a long time and none of your gifts can still be used. Your account will be closed from {date}: your books will be erased.\nTo keep it, sign in before that date: {link}\n",
        "Guten Tag,\n\nSie haben sich lange nicht bei {shelf} angemeldet, und keines Ihrer Geschenke ist noch einlösbar. Ihr Konto wird ab dem {date} geschlossen: Ihre Bücher werden gelöscht.\nWenn Sie es behalten möchten, melden Sie sich vorher an: {link}\n",
        "Hola:\n\nHace mucho que no inicias sesión en {shelf} y ninguno de tus regalos se puede usar ya. Tu cuenta se cerrará a partir del {date}: tus libros se borrarán.\nPara conservarla, inicia sesión antes de esa fecha: {link}\n",
        "Buongiorno,\n\nnon accedi a {shelf} da molto tempo e nessuno dei tuoi regali è ancora utilizzabile. Il tuo account sarà chiuso dal {date}: i tuoi libri saranno cancellati.\nPer conservarlo, accedi prima di quella data: {link}\n",
        "Hallo,\n\nU hebt al lang niet ingelogd bij {shelf} en geen van uw cadeaus is nog bruikbaar. Uw account wordt gesloten vanaf {date}: uw boeken worden gewist.\nWilt u het houden, log dan voor die datum in: {link}\n",
        "Olá,\n\nHá muito que não inicia sessão em {shelf} e nenhuma das suas ofertas pode ainda ser usada. A sua conta será encerrada a partir de {date}: os seus livros serão apagados.\nPara a manter, inicie sessão antes dessa data: {link}\n",
    ];
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_string_exists_in_every_language_with_the_same_placeholders() {
        let placeholders = |text: &str| {
            let mut found: Vec<String> = text
                .split('{')
                .skip(1)
                .filter_map(|rest| rest.split_once('}').map(|(name, _)| name.to_owned()))
                .collect();
            found.sort();
            found
        };
        for msg in S::ALL {
            let texts = msg.texts();
            let reference = placeholders(texts[0]);
            for (index, text) in texts.iter().enumerate() {
                assert!(!text.trim().is_empty(), "{msg:?} is empty in locale {index}");
                assert_eq!(placeholders(text), reference, "{msg:?} placeholders in locale {index}");
            }
        }
        assert_eq!(
            sf(Locale::En, S::TooMany, &[("minutes", "5")]),
            "Too many requests. Try again in 5 minutes."
        );
    }

    #[test]
    fn french_puts_a_no_break_space_before_double_punctuation() {
        for msg in S::ALL {
            let french = msg.texts()[0];
            for mark in [" ?", " !", " :", " ;"] {
                assert!(!french.contains(mark), "{msg:?}: use U+00A0 before {mark:?}");
            }
        }
    }

    #[test]
    fn no_wording_presents_the_shelf_as_a_way_to_pass_on_bought_books() {
        // Research 09, implication 1: never "share", "lend" or "resell" an eBook.
        for msg in S::ALL {
            for text in msg.texts() {
                let lower = text.to_lowercase();
                for word in ["partager", "prêter", "revendre", "share your", "lend", "resell"] {
                    assert!(!lower.contains(word), "{msg:?}: {text}");
                }
            }
        }
    }
}
