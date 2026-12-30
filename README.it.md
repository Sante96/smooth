<p align="center"><img src="docs/images/banner.webp" width="100%" alt="La barra su tre sfondi: il suo vetro ne prende i colori mentre la pillola mostra la musica, un messaggio e il volume"></p>
<h1 align="center">Smooth</h1>
<p align="center">Una shell per Windows 11: una barra fluttuante di isole di vetro, e una pillola che diventa quello che ti serve.</p>
<p align="center"><a href="https://github.com/Sante96/smooth/releases/latest">Scarica</a> · <a href="CHANGELOG.it.md">Novità</a></p>
<p align="center"><a href="README.md"><img src="docs/images/lang-en.svg" height="40" alt="English"></a> <a href="README.it.md"><img src="docs/images/lang-it.svg" height="40" alt="Italiano"></a></p>

![Tema scuro: Start, pannello principale e impostazioni rapide sopra la barra](docs/images/dark.jpg)

Smooth prende il posto della barra delle applicazioni, del menu Start, di Alt+Tab e delle impostazioni rapide e, se vuoi, anche delle finestre di
Esplora file. È un unico programma nativo scritto in Rust, disegnato dallo stesso compositor che usa Windows. Nessun motore da browser, nessun
servizio in background, nessun account.

> **Stato: 0.5, agli inizi.** Funziona, e tratta con cura la tua barra delle applicazioni, ma è giovane: aspettati qualche
> spigolo. `smooth --try` lo avvia accanto alla barra normale e non cambia nulla.

## Che cosa fa

**La barra** ha un'isola per ogni cosa: app, data e meteo, memoria, processore, dischi, rete, limiti dei piani AI, attività su GitHub, tempo
allo schermo, sfondo. Isole e app si riordinano trascinandole. Le icone crescono sotto il puntatore, le finestre mostrano anteprime dal vivo che si
possono trascinare dove deve andare la finestra, e un programma che ti cerca diventa color ambra. Compare su ogni schermo, in basso o in alto: la pillola e
le app al centro, il resto alle due estremità. Può nascondersi da sola, sempre o solo quando una finestra la raggiunge: tocca il bordo dello
schermo ed esce da sotto il puntatore, allargandosi ai due lati.

Passa sopra un lettore nella barra per mettere in pausa, riprendere o cambiare brano dalla sua anteprima. Smooth mostra i comandi che il lettore offre
a Windows, quando riesce ad abbinare l'app a una sola sessione multimediale. Per nasconderli spegni *Impostazioni → Pannello principale → Musica*.
Anche i lettori che a Windows non dicono niente, come mpv, VLC, MPC-HC e foobar2000, sono nella pillola, con titolo, copertina e pulsanti.

**Risponde al tocco.** Le icone cedono quando le premi e saltellano mentre aprono qualcosa, finché non arriva la finestra. I pulsanti si
illuminano dal punto del clic, le isole salgono incontro al puntatore. C'è uno stile calmo senza rimbalzi, e ci sono tre velocità.

**La pillola** al centro mostra quello che conta adesso: la musica con un'onda sonora dal vivo, un timer in corso, il prossimo impegno, una notifica, un
cambio di volume, un microfono o una fotocamera in uso, un codice di accesso da copiare. Con un clic diventa il pannello principale:

- lettore con barra di avanzamento, timer e modalità focus;
- appunti: le ultime cose copiate, e i file lasciati sulla pillola, pronti da trascinare in qualsiasi programma;
- lista di cose da fare, notifiche, calendario. Per aggiungere un impegno basta scrivere “Dentista domani alle 15”.

**Quello che hai copiato** si apre con <kbd>Win</kbd>+<kbd>V</kbd>: testi, link, colori, file, e immagini che si vedono davvero.
Scrivi per cercare, scegli con le frecce, e <kbd>Invio</kbd> lo mette proprio dove stavi scrivendo. Quello che usi spesso si può tenere per sempre.

**Uno screenshot** vola nella pillola e aspetta lì per qualche secondo. Trascinalo direttamente in una chat o in una cartella, oppure passaci sopra per
vederlo da vicino e disegnarci. Se non fai niente se ne va da solo, e resta nell'elenco se ti serve più tardi.

![L'elenco delle cose copiate e uno screenshot nella pillola](docs/images/clipboard.jpg)

**Start e la ricerca** si aprono con il tasto Windows: app, giochi di Steam, impostazioni, file, calcoli, qualche parola con un significato suo
(`timer 10`, `yt lo-fi`, `gh rust`) e il web. Il tasto destro su un'app la fissa, la avvia come amministratore, mostra dov'è il suo file o la
disinstalla.

**Le cartelle** si possono aprire in una finestra dello stesso vetro, con dentro l'elenco di Windows: i file si comportano come hanno sempre fatto. Si
attiva al primo avvio oppure in *Impostazioni → Generali → Apri le cartelle con Smooth*; Esplora file resta dov'è.

![Una cartella con le schede, il menu del tasto destro e due operazioni in corso](docs/images/folders.jpg)

- Schede da trascinare in un altro ordine o fuori dalla finestra, e una pagina iniziale con le tue cartelle, i dischi e i file usati di recente.
- Anche gli altri programmi chiedono con questa finestra che cosa aprire e dove salvare un file.
- Una colonna di posti che si apre ad albero. Trascinaci le cartelle per tenerle lì.
- <kbd>Spazio</kbd> mostra un file in grande: immagini, testi, PDF, film e musica, uno dopo l'altro con le frecce.
- Ricerca mentre scrivi, da restringere per tipo, data e dimensione.
- Copiare, spostare ed eliminare hanno un'unica finestra, con velocità e tempo rimasto. Si può mettere in pausa e riprendere, e chiede lì se un file esiste già.
- Un menu del tasto destro con le cose di ogni giorno in alto. Può aprirsi anche sul desktop e in Esplora file: *Menu di Smooth sul tasto destro*.

![La pagina iniziale delle cartelle, la domanda su un file che esiste già e il primo avvio](docs/images/folders-light.jpg)

**Alt+Tab** mostra le finestre dal vivo. Scrivi per filtrare, premi un numero per saltare a una finestra, Canc per chiuderla.

**I limiti dei piani AI** di tutti i tuoi account sono un piccolo segno sulla barra: un anello ciascuno, che si svuota man mano che usi il piano e resta discreto
finché non manca poco. Un clic mostra quanto resta di ogni limite, quando riparte e se a questo ritmo basterà. I numeri vengono da quello che
altri programmi tengono sul tuo computer: [T3 Code](https://github.com/pingdotgg/t3code) (tutti gli account che ci usi), Claude Code, Codex, oppure
[un file o un indirizzo tuo](#limiti-da-qualsiasi-fonte).

**Agenti.** Se ne fai lavorare diversi in T3 Code, la pillola può avvisarti quando uno ha finito, ha una domanda o aspetta il tuo permesso, e un clic apre
quel thread. È spento finché non lo attivi in *Notifiche*.

**Le impostazioni rapide** contengono Wi-Fi, Bluetooth, uscita audio, un volume per ogni app, luminosità (anche dei monitor esterni), modalità
energetica, contagocce per i colori, luce notturna e le icone che gli altri programmi tengono nell'area di notifica.

![Tema chiaro: meteo, pannello principale e Start](docs/images/light.jpg)

I colori seguono lo sfondo, anche quelli animati di Wallpaper Engine. Ci sono un tema scuro e uno chiaro, inglese, polacco e italiano, uso completo da
tastiera, nomi e valori per i lettori di schermo, e nessun movimento quando in Windows le animazioni sono disattivate.

| Tasti | |
|---|---|
| <kbd>Win</kbd> | Start e ricerca |
| <kbd>Win</kbd>+<kbd>1</kbd>…<kbd>9</kbd> | quell'app sulla barra; con <kbd>Maiusc</kbd> una nuova finestra |
| <kbd>Win</kbd>+<kbd>A</kbd> | impostazioni rapide |
| <kbd>Win</kbd>+<kbd>B</kbd> | va alla prima icona dell'area di notifica nelle impostazioni rapide. Scegli con le frecce e apri il menu con <kbd>Maiusc</kbd>+<kbd>F10</kbd> o con il tasto Menu |
| <kbd>Win</kbd>+<kbd>V</kbd> | quello che hai copiato; <kbd>Ctrl</kbd>+<kbd>Invio</kbd> lo copia senza incollarlo, <kbd>Ctrl</kbd>+<kbd>P</kbd> lo conserva, <kbd>Ctrl</kbd>+<kbd>Tab</kbd> mostra solo immagini, testi o file |
| <kbd>Alt</kbd>+<kbd>Tab</kbd> | finestre |
| <kbd>Win</kbd>+<kbd>E</kbd> | cartelle, se le apre Smooth; lì <kbd>Ctrl</kbd>+<kbd>T</kbd> è una nuova scheda, <kbd>Ctrl</kbd>+<kbd>L</kbd> il percorso, <kbd>Ctrl</kbd>+<kbd>F</kbd> la ricerca, <kbd>Spazio</kbd> l'anteprima del file |
| clic centrale su un'app | di norma una nuova finestra. Con *Impostazioni → Barra → App → Chiudi un'app con il tasto centrale* chiude invece tutte le sue finestre |
| trascinare l'anteprima di una finestra | sposta lì la finestra, anche su un altro schermo; <kbd>Esc</kbd> la rimette a posto |
| tasto destro | menu; <kbd>Maiusc</kbd>+tasto destro su un'icona dell'area di notifica per fissarla, toglierla o terminare il suo programma |

Ognuno di questi si può restituire a Windows dalle impostazioni.

Attiva *Impostazioni → Barra → Pannelli staccati* per aprire Start, ricerca, impostazioni rapide e gli altri pannelli sopra la barra senza spostarne le
icone. Se la barra è in alto, i pannelli si aprono sotto. Con l'interruttore spento sono di nuovo le isole ad allargarsi.

Per avere la barra solo sul monitor principale spegni *Impostazioni → Barra → Su ogni schermo*. Con una barra su ogni schermo, *App aperte* lì
sotto decide se ognuna mostra tutte le app aperte o solo quelle con una finestra su quello schermo.

Per tenere sulla barra un'icona dell'area di notifica apri le impostazioni rapide e scegli *Fissa icone* accanto a *In background*, oppure usa
*Impostazioni → Barra → Icone dell'area di notifica*. Le icone fissate compaiono insieme mentre le loro app sono in esecuzione. Trascina il gruppo per
spostarlo. Quando lo spazio non basta, premi sul numero per vedere le altre nelle impostazioni rapide.

## La tua barra delle applicazioni torna sempre

Sostituire un pezzo del sistema è accettabile solo se non può mai lasciarti senza.

- Com'era la barra delle applicazioni viene scritto **prima** di nasconderla.
- Un secondo, minuscolo processo aspetta il primo. Quando Smooth si chiude, si blocca o viene terminato, anche insieme a tutti i suoi processi, è quello a
  rimettere a posto la barra. Dopo un crash riavvia anche Smooth, a meno che non fosse aperto da meno di un minuto.
- Nessun file di sistema viene toccato, niente viene iniettato in altri programmi, non servono diritti di amministratore.
- Se tutto il resto non funziona: `smooth --restore`.

## Come averlo

Scarica `smooth.exe` dall'[ultima versione](https://github.com/Sante96/smooth/releases/latest). È un solo file:

```
smooth.exe --try        accanto alla barra di Windows, senza prendere tasti
smooth.exe              quello vero
smooth.exe --install    lo copia tra i tuoi programmi, con un collegamento
```

Il file non è firmato, quindi la prima volta Windows potrebbe avvisarti. Per compilarlo da te servono [Rust](https://rustup.rs) e gli strumenti di
compilazione C++ di Visual Studio: con `cargo build --release` il programma finisce in `target\release`.

`--quit` lo chiude, e `--uninstall` (o *App installate* in Windows) lo rimuove. Impostazioni, cose da fare e il resto stanno in
`%LOCALAPPDATA%\Smooth`; `config.toml` si può modificare a mano.

Serve Windows 11 su x64. Finora è stato provato su una sola build di Windows, la 26300.

**Gli aggiornamenti** arrivano da dentro il programma. Quando c'è una nuova versione lo dice la pillola; un clic mostra le novità, e *Aggiorna ora* la
installa. Smooth torna in un secondo o due, con il timer in corso ancora in corso. Se la nuova versione non parte, quella vecchia riprende il suo
posto. Niente viene installato senza quel clic, e in *Impostazioni → Informazioni* c'è un interruttore per smettere di cercare.

## Quanto costa

Build di rilascio, Ryzen 7 9800X3D, Radeon RX 7900 XTX, Windows 11 build 26300, dicembre 2026. Tutto tranne la dimensione del file è stato misurato
dal progetto originale, prima che ci fossero le finestre delle cartelle:

| | |
|---|---|
| File del programma | 5,3 MB, senza altro accanto |
| Dall'avvio alla comparsa della barra | 120–150 ms |
| Memoria privata, uno schermo 1080p | 25 MB; 36 MB dopo che Start ha mostrato le sue app |
| Memoria privata, tre schermi | 37 MB |
| Processore quando non si tocca niente | 0,4–0,9 % di un core (su sedici), con le isole di memoria, processore e dischi attive |
| Il processo di guardia | meno di 1 MB |

L'interfaccia dorme tra un evento e l'altro, e il compositor muove le cose alla frequenza di ogni schermo senza di lei. A riposo il processore serve a
leggere il carico per le isole ogni due secondi, e all'onda sonora mentre c'è musica.

## Privacy

Non c'è telemetria e non c'è un account. Una cosa è attiva dall'inizio, e si può spegnere in *Impostazioni → Informazioni*: qualche volta al giorno
Smooth chiede a GitHub se c'è una nuova versione. GitHub vede quello che vede di ogni visitatore, un indirizzo e il nome del programma. Tutto il resto
usa la rete solo dopo che lo hai attivato:

| | |
|---|---|
| Nuove versioni | niente su di te o sul tuo computer, a [GitHub](https://github.com/Sante96/smooth/releases) |
| Meteo | quello che scrivi per trovare la tua città, poi le sue coordinate, a [Open-Meteo](https://open-meteo.com) |
| Attività su GitHub | la tua pagina pubblica dei contributi, dopo che hai inserito un nome utente |
| Calendari | gli indirizzi `.ics` che aggiungi |
| Limiti dei piani AI | gli indirizzi `https://` che aggiungi, se ce ne sono |

I codici di accesso vengono trovati guardando le notifiche sul tuo computer, e restano lì. L'elenco delle cose copiate, immagini comprese, è una cartella sul tuo
computer e nient'altro. Si può spegnere, e lascia fuori quello che i gestori di password segnano come privato. I limiti dei piani AI vengono dai file che
T3 Code e Codex tengono sul tuo computer e dal Claude Code che c'è sopra, dopo che lo hai collegato nelle impostazioni: ogni tanto Smooth chiede a
quel programma, senza mandare messaggi e senza vedere il tuo accesso. Smooth non accede mai da nessuna parte per averli. Le foto delle persone nelle notifiche vengono
dall'elenco delle notifiche che tiene Windows.

## Limiti da qualsiasi fonte

*Impostazioni → Limiti AI → Altro* accetta il percorso di un file JSON o un indirizzo `https://`. Qualunque cosa sappia scrivere questo può
mettere un limite sulla barra:

```json
{
  "name": "Budget",
  "windows": [{ "label": "Token", "used": 40, "of": 200, "resets_at": "2027-02-01", "minutes": 43200 }]
}
```

`used` è una percentuale, a meno che non ci sia `of`. `resets_at` è una data o un tempo Unix in secondi, `minutes` è quanto dura il limite; si possono
omettere entrambi. Per più account scrivi una lista di questi, oppure `{"accounts": [...]}`. Il file viene riletto ogni pochi minuti.

## Limiti noti

- I desktop virtuali e Win+Tab restano di Windows.
- Un programma che avvia da solo Esplora file ottiene ancora Esplora file, e *Proprietà* è la finestra di Windows.
- Luce notturna e trasmissione dello schermo non hanno un'interfaccia pubblica, quindi quei riquadri aprono la pagina che Windows ha per loro.
- Mentre è in primo piano un programma avviato come amministratore, Windows non passa i suoi tasti ai programmi normali: lì il tasto Windows apre il
  menu di Smooth un istante dopo, e Alt+Tab è quello di Windows.
- Alcune parti sono state provate solo con dati inventati, perché il computer su cui sono state scritte non ha l'hardware: batteria, luminosità dei
  portatili, connessione a una rete Wi-Fi.
- Mai provati: schermi touch, metodi di input (IME), giochi a schermo intero esclusivo, ARM64.

## Il codice

| | |
|---|---|
| [`crates/motion`](crates/motion) | molle che si possono interrompere in qualsiasi momento |
| [`crates/shapes`](crates/shapes) | colori, tavolozze da uno sfondo, rettangoli |
| [`crates/compose`](crates/compose) | vetro, ombre, testo e molle sul compositor di Windows |
| [`crates/core`](crates/core) | tutto quello che si decide senza chiedere a Windows; interamente coperto da test |
| [`crates/platform`](crates/platform) | finestre, audio, contenuti multimediali, notifiche, rete, barra delle applicazioni |
| [`crates/shell`](crates/shell) | il programma |

[docs/DESIGN.md](docs/DESIGN.md) spiega come funziona e perché, [CONTRIBUTING.md](CONTRIBUTING.md) come modificarlo; sono in inglese.
Anche il filmato e il banner qui sopra sono codice: guarda [`film`](film).

## Licenza

Il programma è software libero sotto [GNU GPL, versione 3](LICENSE). `motion`, `shapes` e `compose` si possono usare in qualsiasi cosa, sotto MIT o
Apache 2.0. Dati meteo di [Open-Meteo](https://open-meteo.com), CC BY 4.0.

Questo è un fork di [fursonek/smooth](https://github.com/fursonek/smooth), da cui nasce Smooth.

Smooth è un progetto indipendente, non affiliato a Microsoft né approvato da Microsoft. Windows è un marchio di Microsoft.
