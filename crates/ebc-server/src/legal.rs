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
        "De la personne qui vous offre le livre, par la librairie\u{a0}: le titre, la référence de la commande et, si elle les a indiqués, son prénom, le vôtre et un message\u{a0}; votre nom et votre adresse postale si la carte est postée. Le service note aussi quand le livre est demandé, combien de fois et depuis quel type d’appareil (liseuse, téléphone, ordinateur). Aucune ne vient d’une source publique.",
        "From the person giving you the book, through the bookshop: the title, the order reference and, if they entered them, their first name, yours and a message; your name and postal address if the card is posted. The service also notes when the book is asked for, how many times and from what type of device (e-reader, phone, computer). None of it comes from a public source.",
        "Von der schenkenden Person, über die Buchhandlung: Titel, Bestellnummer und, falls angegeben, ihr Vorname, Ihr Vorname und eine Nachricht; Ihr Name und Ihre Postanschrift, wenn die Karte verschickt wird. Der Dienst vermerkt außerdem, wann und wie oft das Buch angefordert wird und mit welcher Art von Gerät (E-Reader, Telefon, Computer). Nichts davon stammt aus öffentlichen Quellen.",
        "De la persona que te regala el libro, a través de la librería: el título, la referencia del pedido y, si los indicó, su nombre, el tuyo y un mensaje; tu nombre y dirección postal si la tarjeta se envía por correo. El servicio anota también cuándo se pide el libro, cuántas veces y desde qué tipo de dispositivo (lector, teléfono, ordenador). Nada procede de fuentes públicas.",
        "Dalla persona che ti regala il libro, tramite la libreria: il titolo, il riferimento dell’ordine e, se li ha indicati, il suo nome, il tuo e un messaggio; il tuo nome e indirizzo postale se il biglietto viene spedito. Il servizio annota anche quando il libro viene richiesto, quante volte e da quale tipo di dispositivo (e-reader, telefono, computer). Nulla proviene da fonti pubbliche.",
        "Van de gever, via de boekhandel: de titel, het bestelnummer en, als die zijn ingevuld, de voornaam van de gever, jouw voornaam en een bericht; je naam en postadres als de kaart per post komt. De dienst noteert ook wanneer en hoe vaak het boek wordt opgevraagd en met welk soort apparaat (e-reader, telefoon, computer). Niets komt uit een openbare bron.",
        "Da pessoa que lhe oferece o livro, através da livraria: o título, a referência da encomenda e, se os indicou, o nome dela, o seu e uma mensagem; o seu nome e endereço postal se o cartão for enviado pelo correio. O serviço regista também quando o livro é pedido, quantas vezes e com que tipo de dispositivo (leitor, telemóvel, computador). Nada vem de fontes públicas.",
    ];
    /// What is not kept.
    PrivacyNotKept => [
        "L’adresse saisie pour envoyer le livre vers une liseuse ne sert qu’à cet envoi. L’application n’utilise votre adresse IP qu’en mémoire, contre les abus. Elle n’enregistre ni l’une ni l’autre. Aucun cookie, aucun suivi de lecture.",
        "An address typed to send the book to an e-reader is used for that sending only. The application uses your IP address in memory only, against abuse. It records neither. No cookie, no tracking of what you read.",
        "Eine für den Versand an einen E-Reader eingegebene Adresse dient nur diesem Versand. Die Anwendung nutzt Ihre IP-Adresse nur im Arbeitsspeicher gegen Missbrauch. Sie speichert beides nicht. Keine Cookies, keine Verfolgung des Lesens.",
        "La dirección escrita para enviar el libro a un lector solo sirve para ese envío. La aplicación solo usa tu dirección IP en memoria, contra los abusos. No guarda ninguna de las dos. Sin cookies ni seguimiento de la lectura.",
        "L’indirizzo inserito per inviare il libro a un e-reader serve solo a quell’invio. L’applicazione usa il tuo indirizzo IP solo in memoria, contro gli abusi. Non registra nessuno dei due. Nessun cookie, nessun tracciamento della lettura.",
        "Een adres dat je invult om het boek naar een e-reader te sturen, wordt alleen daarvoor gebruikt. De applicatie gebruikt je IP-adres alleen in het geheugen, tegen misbruik. Ze bewaart geen van beide. Geen cookies, geen leesgedrag.",
        "O endereço escrito para enviar o livro para um leitor só serve para esse envio. A aplicação só usa o seu endereço IP em memória, contra abusos. Não regista nenhum deles. Sem cookies, sem seguimento da leitura.",
    ];
    /// Heading: purposes.
    PrivacyWhyHead => [
        "Pourquoi", "Why", "Wozu", "Para qué", "Perché", "Waarom", "Para quê",
    ];
    /// Purposes and legal basis.
    PrivacyWhy => [
        "Pour composer la carte, vous montrer votre cadeau et vous remettre le livre\u{a0}: c’est l’intérêt légitime de la personne qui offre et du vendeur (RGPD, article 6, paragraphe 1, point f). Aucune publicité, aucun profil, aucune décision automatique.",
        "To make the card, show you your gift and hand you the book: this is the legitimate interest of the giver and of the seller (GDPR, Article 6(1)(f)). No advertising, no profile, no automated decision.",
        "Um die Karte zu gestalten, Ihnen das Geschenk zu zeigen und das Buch zu übergeben: Das ist das berechtigte Interesse der schenkenden Person und des Verkäufers (DSGVO, Artikel 6 Absatz 1 Buchstabe f). Keine Werbung, kein Profil, keine automatische Entscheidung.",
        "Para componer la tarjeta, mostrarte tu regalo y entregarte el libro: es el interés legítimo de quien regala y del vendedor (RGPD, artículo 6, apartado 1, letra f). Sin publicidad, sin perfiles, sin decisiones automáticas.",
        "Per comporre il biglietto, mostrarti il regalo e consegnarti il libro: è il legittimo interesse di chi regala e del venditore (GDPR, articolo 6, paragrafo 1, lettera f). Nessuna pubblicità, nessun profilo, nessuna decisione automatica.",
        "Om de kaart te maken, je het cadeau te tonen en je het boek te geven: dat is het gerechtvaardigd belang van de gever en de verkoper (AVG, artikel 6, lid 1, onder f). Geen reclame, geen profiel, geen automatische besluiten.",
        "Para compor o cartão, mostrar-lhe o presente e entregar-lhe o livro: é o interesse legítimo de quem oferece e do vendedor (RGPD, artigo 6.º, n.º 1, alínea f). Sem publicidade, sem perfis, sem decisões automáticas.",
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
    /// The right to object, first and apart (GDPR art. 21(4)). Placeholder: `contact`.
    PrivacyObject => [
        "Vous pouvez vous opposer à tout moment à l’utilisation de votre prénom et du message, pour une raison qui tient à votre situation. Écrivez à\u{a0}: {contact}, ou donnez-lui le code de la carte. Ces données seront effacées et votre livre restera disponible.",
        "You may object at any time to the use of your first name and of the message, for a reason that has to do with your situation. Write to: {contact}, or give them the code on the card. These data will be deleted and your book will stay available.",
        "Sie können der Verwendung Ihres Vornamens und der Nachricht jederzeit aus Gründen widersprechen, die sich aus Ihrer Situation ergeben. Schreiben Sie an: {contact}, oder nennen Sie dort den Code der Karte. Diese Daten werden gelöscht, Ihr Buch bleibt verfügbar.",
        "Puedes oponerte en cualquier momento al uso de tu nombre y del mensaje por un motivo relacionado con tu situación. Escribe a: {contact}, o dale el código de la tarjeta. Esos datos se borrarán y tu libro seguirá disponible.",
        "Puoi opporti in qualsiasi momento all’uso del tuo nome e del messaggio per un motivo legato alla tua situazione. Scrivi a: {contact}, o comunica il codice del biglietto. Questi dati saranno cancellati e il libro resterà disponibile.",
        "Je kunt op elk moment bezwaar maken tegen het gebruik van je voornaam en het bericht, om een reden die met jouw situatie te maken heeft. Schrijf naar: {contact}, of geef daar de code van de kaart door. Deze gegevens worden gewist en je boek blijft beschikbaar.",
        "Pode opor-se a qualquer momento à utilização do seu nome e da mensagem por um motivo relacionado com a sua situação. Escreva para: {contact}, ou indique-lhe o código do cartão. Esses dados serão apagados e o seu livro continuará disponível.",
    ];
    /// Heading: who is responsible.
    PrivacyWhoHead => [
        "Qui est responsable", "Who is responsible", "Wer verantwortlich ist",
        "Quién es responsable", "Chi è responsabile", "Wie verantwoordelijk is",
        "Quem é responsável",
    ];
    /// The controller's address. Placeholder: `address`.
    PrivacyAddress => [
        "Adresse\u{a0}: {address}", "Address: {address}", "Anschrift: {address}",
        "Dirección: {address}", "Indirizzo: {address}", "Adres: {address}",
        "Morada: {address}",
    ];
    /// The controller's data protection officer. Placeholder: `officer`.
    PrivacyOfficer => [
        "Délégué à la protection des données\u{a0}: {officer}", "Data protection officer: {officer}",
        "Datenschutzbeauftragter: {officer}", "Delegado de protección de datos: {officer}",
        "Responsabile della protezione dei dati: {officer}",
        "Functionaris voor gegevensbescherming: {officer}",
        "Encarregado da proteção de dados: {officer}",
    ];
    /// Heading: recipients.
    PrivacyRecipientsHead => [
        "Qui les reçoit", "Who receives them", "Wer sie erhält", "Quién los recibe",
        "Chi li riceve", "Wie ze ontvangt", "Quem os recebe",
    ];
    /// Recipients.
    PrivacyRecipients => [
        "Le vendeur, ce service et son hébergeur\u{a0}; l’imprimeur, si la carte est imprimée et postée. Si vous demandez l’envoi vers votre liseuse, le livre et l’adresse saisie passent par une messagerie, puis par le service du fabricant de l’appareil, qui peut se trouver hors de l’Union européenne et applique ses propres règles.",
        "The seller, this service and its hosting provider; the printer, if the card is printed and posted. If you ask for the book to be sent to your e-reader, the book and the address you type go through a mail provider, then through the service of the maker of the device, which may be outside the European Union and applies its own rules.",
        "Der Verkäufer, dieser Dienst und sein Hosting-Anbieter; die Druckerei, wenn die Karte gedruckt und verschickt wird. Wenn Sie den Versand an Ihren E-Reader wünschen, gehen Buch und eingegebene Adresse über einen E-Mail-Anbieter und dann über den Dienst des Geräteherstellers, der außerhalb der Europäischen Union liegen kann und eigene Regeln anwendet.",
        "El vendedor, este servicio y su proveedor de alojamiento; la imprenta, si la tarjeta se imprime y se envía. Si pides el envío a tu lector, el libro y la dirección escrita pasan por un proveedor de correo y después por el servicio del fabricante del dispositivo, que puede estar fuera de la Unión Europea y aplica sus propias normas.",
        "Il venditore, questo servizio e il suo fornitore di hosting; la tipografia, se il biglietto viene stampato e spedito. Se chiedi l’invio al tuo e-reader, il libro e l’indirizzo inserito passano per un fornitore di posta e poi per il servizio del produttore del dispositivo, che può trovarsi fuori dall’Unione europea e applica le proprie regole.",
        "De verkoper, deze dienst en zijn hostingprovider; de drukker, als de kaart wordt gedrukt en verstuurd. Als je het boek naar je e-reader laat sturen, gaan het boek en het ingevulde adres via een mailprovider en daarna via de dienst van de fabrikant, die buiten de Europese Unie kan zitten en eigen regels toepast.",
        "O vendedor, este serviço e o seu fornecedor de alojamento; a gráfica, se o cartão for impresso e enviado. Se pedir o envio para o seu leitor, o livro e o endereço escrito passam por um fornecedor de correio e depois pelo serviço do fabricante do dispositivo, que pode estar fora da União Europeia e aplica as suas próprias regras.",
    ];
    /// Durations of what does not carry a name. Placeholders: `order`, `record` (days).
    PrivacyHowLongRest => [
        "La référence de la commande est gardée tant que le code est valable, puis {order} jours au plus après la fin du cadeau. Le reste (titre, dates, type d’appareil), sans aucun nom, est effacé au plus tard {record} jours après. Une panne d’horloge peut retarder un effacement de sept jours.",
        "The order reference is kept while the code is valid, then at most {order} days after the end of the gift. The rest (title, dates, type of device), without any name, is deleted at most {record} days after it. A clock failure can delay a deletion by seven days.",
        "Die Bestellnummer wird aufbewahrt, solange der Code gültig ist, danach höchstens {order} Tage nach dem Ende des Geschenks. Der Rest (Titel, Daten, Geräteart), ohne jeden Namen, wird spätestens {record} Tage danach gelöscht. Ein Uhrenfehler kann eine Löschung um sieben Tage verzögern.",
        "La referencia del pedido se guarda mientras el código es válido y después como máximo {order} días tras el fin del regalo. El resto (título, fechas, tipo de dispositivo), sin ningún nombre, se borra como máximo {record} días después. Un fallo del reloj puede retrasar un borrado siete días.",
        "Il riferimento dell’ordine è conservato finché il codice è valido, poi al massimo {order} giorni dopo la fine del regalo. Il resto (titolo, date, tipo di dispositivo), senza alcun nome, è cancellato al massimo {record} giorni dopo. Un guasto dell’orologio può ritardare una cancellazione di sette giorni.",
        "Het bestelnummer wordt bewaard zolang de code geldig is, daarna hoogstens {order} dagen na het einde van het cadeau. De rest (titel, datums, soort apparaat), zonder naam, wordt hoogstens {record} dagen daarna gewist. Een klokstoring kan het wissen zeven dagen vertragen.",
        "A referência da encomenda é guardada enquanto o código for válido e depois, no máximo, {order} dias após o fim do presente. O resto (título, datas, tipo de dispositivo), sem qualquer nome, é apagado no máximo {record} dias depois. Uma avaria do relógio pode atrasar um apagamento sete dias.",
    ];
    /// The logs of the server in front. Placeholders: `days`, `contact`.
    PrivacyLogs => [
        "Le serveur qui protège ce service tient un journal de sécurité (adresse IP et heure, sans l’adresse des pages), gardé {days} jours. L’exploitant du service en est seul responsable\u{a0}: {contact}.",
        "The server that protects this service keeps a security log (IP address and time, without the address of the pages) for {days} days. The operator of the service alone is responsible for it: {contact}.",
        "Der Server, der diesen Dienst schützt, führt ein Sicherheitsprotokoll (IP-Adresse und Uhrzeit, ohne die Adresse der Seiten), das {days} Tage aufbewahrt wird. Dafür ist allein der Betreiber des Dienstes verantwortlich: {contact}.",
        "El servidor que protege este servicio lleva un registro de seguridad (dirección IP y hora, sin la dirección de las páginas), que se guarda {days} días. El único responsable es quien opera el servicio: {contact}.",
        "Il server che protegge questo servizio tiene un registro di sicurezza (indirizzo IP e ora, senza l’indirizzo delle pagine), conservato {days} giorni. Ne è unico responsabile il gestore del servizio: {contact}.",
        "De server die deze dienst beschermt houdt een beveiligingslogboek bij (IP-adres en tijd, zonder het adres van de pagina’s), dat {days} dagen wordt bewaard. Alleen de beheerder van de dienst is daarvoor verantwoordelijk: {contact}.",
        "O servidor que protege este serviço mantém um registo de segurança (endereço IP e hora, sem o endereço das páginas), guardado {days} dias. O único responsável é o operador do serviço: {contact}.",
    ];
    /// Heading: rights.
    PrivacyRightsHead => [
        "Vos droits", "Your rights", "Ihre Rechte", "Tus derechos", "I tuoi diritti",
        "Je rechten", "Os seus direitos",
    ];
    /// Rights. Placeholder: `contact`.
    PrivacyRights => [
        "Vous pouvez demander l’accès à ces données, leur correction, leur effacement ou la limitation de leur usage\u{a0}: {contact}. Le code de la carte ou la référence de la commande est nécessaire pour retrouver le cadeau. Le livre vous reste acquis. La portabilité ne s’applique pas ici\u{a0}: il n’y a ni consentement ni contrat avec vous. Vous pouvez aussi saisir l’autorité de protection des données (en France, la CNIL, www.cnil.fr).",
        "You can ask for access to these data, their correction, their deletion or the restriction of their use: {contact}. The code on the card or the order reference is needed to find the gift. You keep the book. Portability does not apply here: there is neither consent nor a contract with you. You can also complain to the data protection authority (in France, the CNIL, www.cnil.fr).",
        "Sie können Auskunft über diese Daten, ihre Berichtigung, Löschung oder die Einschränkung ihrer Verwendung verlangen: {contact}. Um das Geschenk zu finden, braucht es den Code der Karte oder die Bestellnummer. Das Buch behalten Sie. Die Übertragbarkeit gilt hier nicht: Es gibt weder eine Einwilligung noch einen Vertrag mit Ihnen. Sie können sich auch bei der Datenschutzbehörde beschweren (in Frankreich die CNIL, www.cnil.fr).",
        "Puedes pedir el acceso a estos datos, su corrección, su borrado o la limitación de su uso: {contact}. Para encontrar el regalo hace falta el código de la tarjeta o la referencia del pedido. Conservas el libro. La portabilidad no se aplica aquí: no hay consentimiento ni contrato contigo. También puedes reclamar ante la autoridad de protección de datos (en Francia, la CNIL, www.cnil.fr).",
        "Puoi chiedere l’accesso a questi dati, la loro correzione, la cancellazione o la limitazione del loro uso: {contact}. Per trovare il regalo serve il codice del biglietto o il riferimento dell’ordine. Il libro resta tuo. La portabilità qui non si applica: non c’è né consenso né contratto con te. Puoi anche rivolgerti all’autorità per la protezione dei dati (in Francia, la CNIL, www.cnil.fr).",
        "Je kunt vragen om inzage in deze gegevens, om verbetering, wissing of beperking van het gebruik: {contact}. Om het cadeau te vinden is de code van de kaart of het bestelnummer nodig. Het boek houd je. Overdraagbaarheid geldt hier niet: er is geen toestemming en geen contract met jou. Je kunt ook een klacht indienen bij de gegevensbeschermingsautoriteit (in Frankrijk de CNIL, www.cnil.fr).",
        "Pode pedir o acesso a estes dados, a sua correção, o seu apagamento ou a limitação da sua utilização: {contact}. Para encontrar o presente é necessário o código do cartão ou a referência da encomenda. O livro continua a ser seu. A portabilidade não se aplica aqui: não há consentimento nem contrato consigo. Pode também reclamar junto da autoridade de proteção de dados (em França, a CNIL, www.cnil.fr).",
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
    /// Too many notices wait. Placeholder: `contact`.
    NoticeFull => [
        "Trop de signalements attendent\u{a0}: le formulaire ne peut pas enregistrer le vôtre. Écrivez-nous\u{a0}: {contact}.",
        "Too many reports are waiting: the form cannot record yours. Write to us: {contact}.",
        "Zu viele Meldungen warten: Das Formular kann Ihre nicht aufnehmen. Schreiben Sie uns: {contact}.",
        "Hay demasiadas notificaciones pendientes: el formulario no puede registrar la tuya. Escríbenos: {contact}.",
        "Troppe segnalazioni in attesa: il modulo non può registrare la tua. Scrivici: {contact}.",
        "Er wachten te veel meldingen: het formulier kan de jouwe niet opnemen. Schrijf ons: {contact}.",
        "Há demasiadas denúncias à espera: o formulário não consegue registar a sua. Escreva-nos: {contact}.",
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
