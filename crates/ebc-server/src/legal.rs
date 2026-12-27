//! Texts of the legal pages, in the seven supported locales: privacy notice for
//! recipients (GDPR art. 14), terms (DSA art. 14) and the notice form (DSA art. 16).
//!
//! **Drafts.** They describe what the software does; no lawyer has read them and no native
//! speaker has checked the translations (`README.md`, "Legal pages").

use ebc_model::Locale;

macro_rules! texts {
    ($( $(#[$doc:meta])* $name:ident => [ $fr:expr, $en:expr, $de:expr, $es:expr, $it:expr, $nl:expr, $pt:expr $(,)? ]; )+) => {
        /// A text of the legal pages.
        #[derive(Debug, Clone, Copy, PartialEq, Eq)]
        pub(crate) enum L { $( $(#[$doc])* $name, )+ }

        impl L {
            /// Every text (for the completeness test).
            #[cfg(test)]
            const ALL: &'static [L] = &[ $( L::$name, )+ ];

            const fn texts(self) -> [&'static str; 7] {
                match self { $( L::$name => [$fr, $en, $de, $es, $it, $nl, $pt], )+ }
            }
        }
    };
}

/// The text in `locale`.
pub(crate) fn l(locale: Locale, text: L) -> &'static str {
    let [fr, en, de, es, it, nl, pt] = text.texts();
    match locale {
        Locale::Fr => fr,
        Locale::En => en,
        Locale::De => de,
        Locale::Es => es,
        Locale::It => it,
        Locale::Nl => nl,
        Locale::Pt => pt,
    }
}

/// The text with its placeholders filled (once, never expanded again).
pub(crate) fn lf(locale: Locale, text: L, values: &[(&str, &str)]) -> String {
    ebc_i18n::format_template(l(locale, text), values)
}

texts! {
    /// Title of the privacy notice.
    PrivacyTitle => [
        "Vos données", "Your data", "Ihre Daten", "Tus datos", "I tuoi dati", "Je gegevens",
        "Os seus dados",
    ];
    /// Who is responsible. Placeholder: `partner`.
    PrivacyWho => [
        "{partner}, qui a vendu ou publié ce livre, est responsable du traitement de vos données. Le présent service agit pour son compte.",
        "{partner}, which sold or published this book, is the controller of your data. This service acts on its behalf.",
        "{partner} hat dieses Buch verkauft oder veröffentlicht und ist für die Verarbeitung Ihrer Daten verantwortlich. Dieser Dienst handelt in dessen Auftrag.",
        "{partner}, que vendió o publicó este libro, es responsable del tratamiento de tus datos. Este servicio actúa por su cuenta.",
        "{partner}, che ha venduto o pubblicato questo libro, è titolare del trattamento dei tuoi dati. Questo servizio agisce per suo conto.",
        "{partner}, dat dit boek verkocht of uitgaf, is verantwoordelijk voor de verwerking van je gegevens. Deze dienst handelt in opdracht daarvan.",
        "{partner}, que vendeu ou publicou este livro, é responsável pelo tratamento dos seus dados. Este serviço atua por sua conta.",
    ];
    /// Who is responsible when the page is not opened from a gift.
    PrivacyWhoUnknown => [
        "La librairie ou le service qui a vendu ou publié votre livre est responsable du traitement de vos données. Son nom figure ici quand vous ouvrez cette page depuis celle de votre cadeau.",
        "The bookshop or service that sold or published your book is the controller of your data. Its name appears here when you open this page from the page of your gift.",
        "Verantwortlich für die Verarbeitung Ihrer Daten ist die Buchhandlung oder der Dienst, der Ihr Buch verkauft oder veröffentlicht hat. Der Name steht hier, wenn Sie diese Seite von der Seite Ihres Geschenks aus öffnen.",
        "La librería o el servicio que vendió o publicó tu libro es responsable del tratamiento de tus datos. Su nombre aparece aquí cuando abres esta página desde la de tu regalo.",
        "La libreria o il servizio che ha venduto o pubblicato il tuo libro è titolare del trattamento dei tuoi dati. Il nome compare qui quando apri questa pagina da quella del tuo regalo.",
        "De boekhandel of dienst die je boek verkocht of uitgaf is verantwoordelijk voor de verwerking van je gegevens. De naam staat hier wanneer je deze pagina opent vanaf de pagina van je cadeau.",
        "A livraria ou o serviço que vendeu ou publicou o seu livro é responsável pelo tratamento dos seus dados. O nome aparece aqui quando abre esta página a partir da página do seu presente.",
    ];
    /// Heading: where the data come from.
    PrivacySourceHead => [
        "Quelles données, et d’où elles viennent", "Which data, and where they come from",
        "Welche Daten, und woher sie stammen", "Qué datos y de dónde proceden",
        "Quali dati e da dove provengono", "Welke gegevens, en waar ze vandaan komen",
        "Que dados e de onde vêm",
    ];
    /// Where the data come from.
    PrivacySource => [
        "La personne qui vous offre le livre a pu indiquer son prénom, le vôtre et un message. Le service note aussi le moment où le code est utilisé et le type d’appareil, sans vous identifier.",
        "The person giving you the book may have entered their first name, yours and a message. The service also notes when the code is used and the type of device, without identifying you.",
        "Die schenkende Person hat eventuell ihren Vornamen, Ihren Vornamen und eine Nachricht angegeben. Der Dienst vermerkt außerdem, wann der Code verwendet wird und mit welcher Art von Gerät, ohne Sie zu identifizieren.",
        "La persona que te regala el libro puede haber indicado su nombre, el tuyo y un mensaje. El servicio anota también cuándo se usa el código y el tipo de dispositivo, sin identificarte.",
        "Chi ti regala il libro può aver indicato il proprio nome, il tuo e un messaggio. Il servizio annota anche quando il codice viene usato e il tipo di dispositivo, senza identificarti.",
        "De gever kan een eigen voornaam, jouw voornaam en een bericht hebben ingevuld. De dienst noteert ook wanneer de code wordt gebruikt en het soort apparaat, zonder je te identificeren.",
        "A pessoa que lhe oferece o livro pode ter indicado o nome dela, o seu e uma mensagem. O serviço regista também quando o código é usado e o tipo de dispositivo, sem o identificar.",
    ];
    /// What is not kept.
    PrivacyNotKept => [
        "L’adresse saisie pour envoyer le livre vers une liseuse ne sert qu’à cet envoi. Votre adresse IP ne sert qu’à limiter les abus, en mémoire. Ni l’une ni l’autre n’est enregistrée. Aucun cookie, aucun suivi de lecture.",
        "An address typed to send the book to an e-reader is used for that sending only. Your IP address is used in memory only, to limit abuse. Neither is recorded. No cookie, no tracking of what you read.",
        "Eine für den Versand an einen E-Reader eingegebene Adresse dient nur diesem Versand. Ihre IP-Adresse wird nur im Arbeitsspeicher gegen Missbrauch genutzt. Beides wird nicht gespeichert. Keine Cookies, keine Verfolgung des Lesens.",
        "La dirección escrita para enviar el libro a un lector solo sirve para ese envío. Tu dirección IP solo se usa en memoria para limitar abusos. Ninguna se guarda. Sin cookies ni seguimiento de la lectura.",
        "L’indirizzo inserito per inviare il libro a un e-reader serve solo a quell’invio. Il tuo indirizzo IP è usato solo in memoria per limitare gli abusi. Nessuno dei due viene registrato. Nessun cookie, nessun tracciamento della lettura.",
        "Een adres dat je invult om het boek naar een e-reader te sturen, wordt alleen daarvoor gebruikt. Je IP-adres wordt alleen in het geheugen gebruikt om misbruik te beperken. Geen van beide wordt bewaard. Geen cookies, geen leesgedrag.",
        "O endereço escrito para enviar o livro para um leitor só serve para esse envio. O seu endereço IP só é usado em memória para limitar abusos. Nenhum é registado. Sem cookies, sem seguimento da leitura.",
    ];
    /// Heading: purposes.
    PrivacyWhyHead => [
        "Pourquoi", "Why", "Wozu", "Para qué", "Perché", "Waarom", "Para quê",
    ];
    /// Purposes and legal basis.
    PrivacyWhy => [
        "Pour composer la carte, vous montrer votre cadeau et vous remettre le livre\u{a0}: c’est l’intérêt légitime de la personne qui offre et du vendeur. Si la carte est imprimée et postée, l’imprimeur reçoit la carte et l’adresse.",
        "To make the card, show you your gift and hand you the book: this is the legitimate interest of the giver and of the seller. If the card is printed and posted, the printer receives the card and the address.",
        "Um die Karte zu gestalten, Ihnen das Geschenk zu zeigen und das Buch zu übergeben: Das ist das berechtigte Interesse der schenkenden Person und des Verkäufers. Wird die Karte gedruckt und verschickt, erhält die Druckerei Karte und Adresse.",
        "Para componer la tarjeta, mostrarte tu regalo y entregarte el libro: es el interés legítimo de quien regala y del vendedor. Si la tarjeta se imprime y se envía por correo, la imprenta recibe la tarjeta y la dirección.",
        "Per comporre il biglietto, mostrarti il regalo e consegnarti il libro: è il legittimo interesse di chi regala e del venditore. Se il biglietto viene stampato e spedito, la tipografia riceve il biglietto e l’indirizzo.",
        "Om de kaart te maken, je het cadeau te tonen en je het boek te geven: dat is het gerechtvaardigd belang van de gever en de verkoper. Wordt de kaart gedrukt en verstuurd, dan krijgt de drukker de kaart en het adres.",
        "Para compor o cartão, mostrar-lhe o presente e entregar-lhe o livro: é o interesse legítimo de quem oferece e do vendedor. Se o cartão for impresso e enviado, a gráfica recebe o cartão e o endereço.",
    ];
    /// Heading: durations.
    PrivacyHowLongHead => [
        "Combien de temps", "How long", "Wie lange", "Cuánto tiempo", "Per quanto tempo",
        "Hoe lang", "Durante quanto tempo",
    ];
    /// Durations. Placeholders: `claimed`, `unclaimed` (days).
    PrivacyHowLong => [
        "Les prénoms et le message sont effacés {claimed} jours après la première utilisation du code, ou {unclaimed} jours après l’achat si personne ne l’utilise, et aussitôt si le cadeau est annulé. Le livre reste accessible sans eux.",
        "The first names and the message are deleted {claimed} days after the code is first used, or {unclaimed} days after the purchase if nobody uses it, and at once if the gift is cancelled. The book stays available without them.",
        "Vornamen und Nachricht werden {claimed} Tage nach der ersten Verwendung des Codes gelöscht, oder {unclaimed} Tage nach dem Kauf, wenn niemand ihn verwendet, und sofort, wenn das Geschenk storniert wird. Das Buch bleibt auch ohne sie verfügbar.",
        "Los nombres y el mensaje se borran {claimed} días después del primer uso del código, o {unclaimed} días después de la compra si nadie lo usa, y de inmediato si se anula el regalo. El libro sigue disponible sin ellos.",
        "I nomi e il messaggio vengono cancellati {claimed} giorni dopo il primo uso del codice, o {unclaimed} giorni dopo l’acquisto se nessuno lo usa, e subito se il regalo viene annullato. Il libro resta disponibile anche senza.",
        "De voornamen en het bericht worden {claimed} dagen na het eerste gebruik van de code gewist, of {unclaimed} dagen na de aankoop als niemand die gebruikt, en meteen als het cadeau wordt geannuleerd. Het boek blijft ook zonder beschikbaar.",
        "Os nomes e a mensagem são apagados {claimed} dias após a primeira utilização do código, ou {unclaimed} dias após a compra se ninguém o utilizar, e de imediato se o presente for anulado. O livro continua disponível sem eles.",
    ];
    /// Heading: rights.
    PrivacyRightsHead => [
        "Vos droits", "Your rights", "Ihre Rechte", "Tus derechos", "I tuoi diritti",
        "Je rechten", "Os seus direitos",
    ];
    /// Rights. Placeholder: `contact`.
    PrivacyRights => [
        "Vous pouvez demander à consulter, corriger ou effacer ces données, ou vous opposer à leur usage\u{a0}: {contact}. Le livre vous reste acquis. Vous pouvez aussi saisir l’autorité de protection des données (en France, la CNIL).",
        "You can ask to see, correct or delete these data, or object to their use: {contact}. You keep the book. You can also complain to the data protection authority (in France, the CNIL).",
        "Sie können Auskunft, Berichtigung oder Löschung dieser Daten verlangen oder ihrer Verwendung widersprechen: {contact}. Das Buch behalten Sie. Sie können sich auch bei der Datenschutzbehörde beschweren (in Frankreich die CNIL).",
        "Puedes pedir consultar, corregir o borrar estos datos, u oponerte a su uso: {contact}. Conservas el libro. También puedes reclamar ante la autoridad de protección de datos (en Francia, la CNIL).",
        "Puoi chiedere di vedere, correggere o cancellare questi dati, o opporti al loro uso: {contact}. Il libro resta tuo. Puoi anche rivolgerti all’autorità per la protezione dei dati (in Francia, la CNIL).",
        "Je kunt vragen om deze gegevens in te zien, te verbeteren of te wissen, of bezwaar maken tegen het gebruik: {contact}. Het boek houd je. Je kunt ook een klacht indienen bij de gegevensbeschermingsautoriteit (in Frankrijk de CNIL).",
        "Pode pedir para consultar, corrigir ou apagar estes dados, ou opor-se à sua utilização: {contact}. O livro continua a ser seu. Pode também reclamar junto da autoridade de proteção de dados (em França, a CNIL).",
    ];
    /// Title of the terms.
    TermsTitle => [
        "Conditions et mentions légales", "Terms and legal notice", "Bedingungen und Impressum",
        "Condiciones y aviso legal", "Condizioni e note legali", "Voorwaarden en juridische informatie",
        "Condições e informação legal",
    ];
    /// Who operates the service. Placeholder: `operator`.
    TermsOperator => [
        "Service exploité par\u{a0}: {operator}", "Service operated by: {operator}",
        "Betreiber des Dienstes: {operator}", "Servicio operado por: {operator}",
        "Servizio gestito da: {operator}", "Dienst beheerd door: {operator}",
        "Serviço operado por: {operator}",
    ];
    /// The operator is not configured.
    TermsNoOperator => [
        "L’exploitant de ce service n’est pas renseigné.", "The operator of this service is not stated.",
        "Der Betreiber dieses Dienstes ist nicht angegeben.",
        "No se indica quién opera este servicio.", "Il gestore di questo servizio non è indicato.",
        "De beheerder van deze dienst is niet vermeld.", "O operador deste serviço não está indicado.",
    ];
    /// What the service does.
    TermsWhat => [
        "Ce service remet un livre numérique offert à la personne qui détient sa carte. Le livre est fourni par la librairie ou l’éditeur indiqué sur la page du cadeau, à ses conditions. Le service ne conserve aucun livre.",
        "This service hands a gifted eBook to the person holding its card. The book is supplied by the bookshop or publisher named on the page of the gift, under its own terms. The service keeps no book.",
        "Dieser Dienst übergibt ein geschenktes eBook der Person, die die Karte besitzt. Das Buch liefert die auf der Geschenkseite genannte Buchhandlung oder der Verlag zu eigenen Bedingungen. Der Dienst bewahrt keine Bücher auf.",
        "Este servicio entrega un libro electrónico regalado a la persona que tiene su tarjeta. El libro lo suministra la librería o editorial indicada en la página del regalo, según sus condiciones. El servicio no conserva ningún libro.",
        "Questo servizio consegna un e-book regalato a chi possiede il suo biglietto. Il libro è fornito dalla libreria o dall’editore indicato nella pagina del regalo, alle sue condizioni. Il servizio non conserva alcun libro.",
        "Deze dienst geeft een cadeau gedaan e-boek aan wie de kaart heeft. Het boek wordt geleverd door de boekhandel of uitgever op de cadeaupagina, onder eigen voorwaarden. De dienst bewaart geen boeken.",
        "Este serviço entrega um livro digital oferecido à pessoa que tem o cartão. O livro é fornecido pela livraria ou editora indicada na página do presente, segundo as suas condições. O serviço não guarda nenhum livro.",
    ];
    /// Rules of use.
    TermsUse => [
        "Le code de la carte sert de clé\u{a0}: ne le publiez pas. Le livre est destiné à votre usage personnel. Le nombre d’utilisations du code est limité.",
        "The code on the card is the key: do not publish it. The book is for your personal use. The number of times the code can be used is limited.",
        "Der Code der Karte ist der Schlüssel: nicht veröffentlichen. Das Buch ist für Ihren persönlichen Gebrauch bestimmt. Der Code kann nur begrenzt oft verwendet werden.",
        "El código de la tarjeta es la llave: no lo publiques. El libro es para tu uso personal. El número de usos del código es limitado.",
        "Il codice del biglietto è la chiave: non pubblicarlo. Il libro è per il tuo uso personale. Il numero di utilizzi del codice è limitato.",
        "De code op de kaart is de sleutel: maak die niet openbaar. Het boek is voor persoonlijk gebruik. De code kan een beperkt aantal keren worden gebruikt.",
        "O código do cartão é a chave: não o publique. O livro destina-se ao seu uso pessoal. O número de utilizações do código é limitado.",
    ];
    /// Moderation.
    TermsModeration => [
        "Un cadeau peut être suspendu ou annulé s’il est remboursé, s’il est signalé à juste titre comme illicite, ou à la demande du titulaire des droits. Chaque signalement est examiné par une personne, sans décision automatique. La réponse indique les motifs et les recours.",
        "A gift may be suspended or cancelled if it is refunded, if it is rightly reported as illegal, or at the request of the rights holder. A person examines every report; there are no automatic decisions. The answer gives the reasons and the means of redress.",
        "Ein Geschenk kann gesperrt oder storniert werden, wenn es erstattet wird, wenn es zu Recht als rechtswidrig gemeldet wird oder auf Verlangen des Rechteinhabers. Jede Meldung prüft ein Mensch, ohne automatische Entscheidung. Die Antwort nennt Gründe und Rechtsbehelfe.",
        "Un regalo puede suspenderse o anularse si se reembolsa, si se notifica con razón como ilícito o a petición del titular de los derechos. Una persona examina cada notificación, sin decisiones automáticas. La respuesta indica los motivos y las vías de recurso.",
        "Un regalo può essere sospeso o annullato se viene rimborsato, se è segnalato a ragione come illecito o su richiesta del titolare dei diritti. Ogni segnalazione è esaminata da una persona, senza decisioni automatiche. La risposta indica i motivi e i mezzi di ricorso.",
        "Een cadeau kan worden opgeschort of geannuleerd als het wordt terugbetaald, als het terecht als illegaal wordt gemeld of op verzoek van de rechthebbende. Een mens beoordeelt elke melding; er zijn geen automatische beslissingen. Het antwoord vermeldt de redenen en de rechtsmiddelen.",
        "Um presente pode ser suspenso ou anulado se for reembolsado, se for denunciado com razão como ilícito ou a pedido do titular dos direitos. Cada denúncia é examinada por uma pessoa, sem decisões automáticas. A resposta indica os motivos e os meios de recurso.",
    ];
    /// The contact point. Placeholder: `email`.
    TermsContact => [
        "Point de contact unique, pour les autorités et pour vous (en français ou en anglais)\u{a0}: {email}",
        "Single point of contact, for authorities and for you (in French or English): {email}",
        "Zentrale Kontaktstelle für Behörden und für Sie (auf Französisch oder Englisch): {email}",
        "Punto único de contacto, para las autoridades y para ti (en francés o en inglés): {email}",
        "Punto di contatto unico, per le autorità e per te (in francese o in inglese): {email}",
        "Centraal contactpunt, voor autoriteiten en voor jou (in het Frans of Engels): {email}",
        "Ponto único de contacto, para as autoridades e para si (em francês ou em inglês): {email}",
    ];
    /// Title of the notice form.
    NoticeTitle => [
        "Signaler un contenu", "Report content", "Inhalt melden", "Notificar un contenido",
        "Segnalare un contenuto", "Inhoud melden", "Denunciar um conteúdo",
    ];
    /// What the form is for.
    NoticeIntro => [
        "Pour signaler un livre offert, une carte ou un message que vous estimez illicite. Aucun compte n’est nécessaire.",
        "To report a gifted book, a card or a message you believe to be illegal. No account is needed.",
        "Um ein verschenktes Buch, eine Karte oder eine Nachricht zu melden, die Sie für rechtswidrig halten. Kein Konto nötig.",
        "Para notificar un libro regalado, una tarjeta o un mensaje que consideras ilícito. No hace falta cuenta.",
        "Per segnalare un libro regalato, un biglietto o un messaggio che ritieni illecito. Non serve un account.",
        "Om een cadeau gegeven boek, een kaart of een bericht te melden dat volgens jou illegaal is. Geen account nodig.",
        "Para denunciar um livro oferecido, um cartão ou uma mensagem que considere ilícito. Não é necessária conta.",
    ];
    /// Field: what it is about.
    NoticeLocation => [
        "De quoi s’agit-il\u{a0}? (titre, ISBN, adresse de la page ou code de la carte)",
        "What is it about? (title, ISBN, address of the page or code on the card)",
        "Worum geht es? (Titel, ISBN, Adresse der Seite oder Code der Karte)",
        "¿De qué se trata? (título, ISBN, dirección de la página o código de la tarjeta)",
        "Di che cosa si tratta? (titolo, ISBN, indirizzo della pagina o codice del biglietto)",
        "Waar gaat het om? (titel, ISBN, adres van de pagina of code op de kaart)",
        "De que se trata? (título, ISBN, endereço da página ou código do cartão)",
    ];
    /// Under the location field.
    NoticeCodeNote => [
        "Un code de carte sert à retrouver le cadeau, puis il est masqué\u{a0}: il n’est pas conservé.",
        "A card code is used to find the gift, then masked: it is not kept.",
        "Ein Kartencode dient dazu, das Geschenk zu finden, und wird dann unkenntlich gemacht: Er wird nicht gespeichert.",
        "El código de la tarjeta sirve para encontrar el regalo y luego se oculta: no se guarda.",
        "Il codice del biglietto serve a trovare il regalo, poi viene oscurato: non è conservato.",
        "Een kaartcode dient om het cadeau te vinden en wordt daarna onleesbaar gemaakt: die wordt niet bewaard.",
        "O código do cartão serve para encontrar o presente e depois é ocultado: não é guardado.",
    ];
    /// Field: why.
    NoticeWhy => [
        "Pourquoi ce contenu est-il illicite\u{a0}?", "Why is this content illegal?",
        "Warum ist dieser Inhalt rechtswidrig?", "¿Por qué es ilícito este contenido?",
        "Perché questo contenuto è illecito?", "Waarom is deze inhoud illegaal?",
        "Porque é que este conteúdo é ilícito?",
    ];
    /// Field: name.
    NoticeName => [
        "Votre nom", "Your name", "Ihr Name", "Tu nombre", "Il tuo nome", "Je naam", "O seu nome",
    ];
    /// Field: e-mail address.
    NoticeEmail => [
        "Votre adresse e-mail, pour vous répondre", "Your e-mail address, so that we can answer",
        "Ihre E-Mail-Adresse für unsere Antwort", "Tu dirección de correo, para responderte",
        "Il tuo indirizzo e-mail, per risponderti", "Je e-mailadres, zodat we kunnen antwoorden",
        "O seu endereço de e-mail, para lhe respondermos",
    ];
    /// Name and address may be left out.
    NoticeOptional => [
        "Le nom et l’adresse sont facultatifs s’il s’agit d’abus sexuels sur mineurs. Sinon, sans eux, nous ne pourrons pas vous répondre. Le signalement est effacé au bout d’un an.",
        "Name and address may be left out for sexual abuse of children. Otherwise, without them, we cannot answer you. The report is deleted after one year.",
        "Name und Adresse sind bei sexuellem Missbrauch von Kindern freiwillig. Andernfalls können wir Ihnen ohne sie nicht antworten. Die Meldung wird nach einem Jahr gelöscht.",
        "El nombre y la dirección son opcionales si se trata de abusos sexuales a menores. En otro caso, sin ellos no podremos responderte. La notificación se borra al cabo de un año.",
        "Nome e indirizzo sono facoltativi in caso di abusi sessuali su minori. Altrimenti, senza di essi, non potremo risponderti. La segnalazione viene cancellata dopo un anno.",
        "Naam en adres zijn niet verplicht bij seksueel misbruik van kinderen. Anders kunnen we je zonder die gegevens niet antwoorden. De melding wordt na een jaar gewist.",
        "O nome e o endereço são facultativos em caso de abuso sexual de menores. Caso contrário, sem eles, não poderemos responder-lhe. A denúncia é apagada ao fim de um ano.",
    ];
    /// The statement of good faith.
    NoticeGoodFaith => [
        "Je déclare de bonne foi que ces informations sont exactes et complètes.",
        "I declare in good faith that this information is accurate and complete.",
        "Ich erkläre nach bestem Wissen und Gewissen, dass diese Angaben richtig und vollständig sind.",
        "Declaro de buena fe que esta información es exacta y completa.",
        "Dichiaro in buona fede che queste informazioni sono esatte e complete.",
        "Ik verklaar te goeder trouw dat deze informatie juist en volledig is.",
        "Declaro de boa-fé que estas informações são exatas e completas.",
    ];
    /// Button.
    NoticeSend => [
        "Envoyer le signalement", "Send the report", "Meldung senden", "Enviar la notificación",
        "Inviare la segnalazione", "Melding versturen", "Enviar a denúncia",
    ];
    /// Something is missing.
    NoticeIncomplete => [
        "Indiquez de quoi il s’agit et pourquoi, vérifiez l’adresse e-mail et cochez la déclaration.",
        "Say what it is about and why, check the e-mail address and tick the declaration.",
        "Geben Sie an, worum es geht und warum, prüfen Sie die E-Mail-Adresse und setzen Sie das Häkchen bei der Erklärung.",
        "Indica de qué se trata y por qué, comprueba la dirección de correo y marca la declaración.",
        "Indica di che cosa si tratta e perché, controlla l’indirizzo e-mail e spunta la dichiarazione.",
        "Geef aan waar het om gaat en waarom, controleer het e-mailadres en vink de verklaring aan.",
        "Indique de que se trata e porquê, verifique o endereço de e-mail e assinale a declaração.",
    ];
    /// Received. Placeholder: `reference`.
    NoticeReceived => [
        "Signalement reçu. Référence\u{a0}: {reference}. Une personne va l’examiner.",
        "Report received. Reference: {reference}. A person will examine it.",
        "Meldung erhalten. Referenz: {reference}. Ein Mensch wird sie prüfen.",
        "Notificación recibida. Referencia: {reference}. Una persona la examinará.",
        "Segnalazione ricevuta. Riferimento: {reference}. Una persona la esaminerà.",
        "Melding ontvangen. Referentie: {reference}. Een mens gaat die beoordelen.",
        "Denúncia recebida. Referência: {reference}. Uma pessoa vai examiná-la.",
    ];
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_text_exists_in_every_locale_with_the_same_placeholders() {
        for text in L::ALL {
            let mut reference: Vec<&str> = ebc_i18n::placeholders_in(l(Locale::Fr, *text));
            reference.sort_unstable();
            for locale in Locale::ALL {
                let shown = l(locale, *text);
                assert!(!shown.trim().is_empty() && !shown.contains(['<', '>']), "{text:?}");
                let mut found = ebc_i18n::placeholders_in(shown);
                found.sort_unstable();
                assert_eq!(found, reference, "{text:?} in {locale}");
            }
        }
    }
}
