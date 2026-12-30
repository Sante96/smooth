<p align="center"><img src="docs/images/banner.webp" width="100%" alt="La barra su tre sfondi: il suo vetro ne prende i colori mentre la pillola mostra la musica, un messaggio e il volume"></p>
<h1 align="center">Smooth</h1>
<p align="center">Una shell per Windows 11: una barra fluttuante di isole di vetro, e una pillola che diventa quello che ti serve.</p>
<p align="center"><a href="https://github.com/Sante96/smooth/releases/latest">Scarica</a> · <a href="CHANGELOG.it.md">Novità</a></p>
<p align="center"><a href="README.md"><img src="docs/images/lang-en.svg" height="40" alt="English"></a> <a href="README.it.md"><img src="docs/images/lang-it.svg" height="40" alt="Italiano"></a></p>

![Tema scuro: Start, pannello principale e impostazioni rapide sopra la barra](docs/images/dark.jpg)

Smooth prende il posto della barra delle applicazioni, del menu Start, di Alt+Tab e delle impostazioni rapide e, se vuoi, anche delle finestre di
Esplora file. È un unico programma nativo scritto in Rust, disegnato dallo stesso compositor che usa Windows. Nessun motore da browser, nessun
servizio in background, nessun account.

> **Stato: agli inizi.** Funziona, e tratta con cura la tua barra delle applicazioni, ma è giovane: aspettati qualche
> spigolo. `smooth --try` lo avvia accanto alla barra normale e non cambia nulla.

## Che cosa fa

**La barra** ha un'isola per ogni cosa: app, data e meteo, memoria, processore, scheda grafica, dischi, rete, limiti dei piani AI, attività su
GitHub, tempo allo schermo, sfondo. Isole e app si riordinano trascinandole, al centro della barra o verso una delle estremità, oppure si mettono tutte su
un'unica striscia di vetro da un lato all'altro. Le icone crescono sotto il puntatore, le finestre mostrano anteprime dal vivo che si possono trascinare dove
deve andare la finestra, e un programma che ti cerca diventa color ambra. Compare su ogni schermo, in basso, in alto o in verticale su un lato: all'inizio con
la pillola e le app al centro e il resto alle due estremità. Può nascondersi da sola, sempre o solo quando una finestra la raggiunge: tocca il bordo dello
schermo ed esce da sotto il puntatore, allargandosi ai due lati. Se vuoi, esce anche quando un programma ti cerca.

Passa sopra un lettore nella barra per mettere in pausa, riprendere o cambiare brano dalla sua anteprima. Smooth mostra i comandi che il lettore offre
a Windows, quando riesce ad abbinare l'app a una sola sessione multimediale. Per nasconderli spegni *Impostazioni → Pannello Home → Musica*.
Anche i lettori che a Windows non dicono niente, come mpv, VLC, MPC-HC e foobar2000, sono nella pillola, con titolo, copertina e pulsanti.

**Risponde al tocco.** Le icone cedono quando le premi e saltellano mentre aprono qualcosa, finché non arriva la finestra. I pulsanti si
illuminano dal punto del clic, le isole salgono incontro al puntatore. C'è uno stile calmo senza rimbalzi, e ci sono tre velocità.

**La pillola** al centro mostra quello che conta adesso: la musica con un'onda sonora dal vivo, un timer in corso, il prossimo impegno, una notifica, un
cambio di volume, un microfono o una fotocamera in uso, un codice di accesso da copiare. Con un clic diventa il pannello principale:

- lettore con barra di avanzamento, un volume suo e, se li attivi, i testi delle canzoni; timer, cronometro e modalità focus;
- appunti: le ultime cose copiate, e i file lasciati sulla pillola, pronti da trascinare in qualsiasi programma;
- lista di cose da fare, notifiche, calendario. Per aggiungere un impegno basta scrivere “Dentista domani alle 15”. La pillola può
  ricordartelo qualche minuto prima e, se è una videochiamata, con un clic ci entri. Sotto i giorni del mese può starci un secondo calendario: persiano,
  islamico, ebraico, o quello lunare di Cina, Vietnam o Corea.

**Quello che hai copiato** si apre con <kbd>Win</kbd>+<kbd>V</kbd>: testi, link, colori, file, e immagini che si vedono davvero.
Scrivi per cercare, scegli con le frecce, e <kbd>Invio</kbd> lo mette proprio dove stavi scrivendo. Quello che usi spesso si può tenere per sempre.
Il testo in un'immagine si può copiare, e un link diventa un codice QR per il telefono. Quante cose restano, e per quanto, lo decidi tu.

**Uno screenshot** vola nella pillola e aspetta lì per qualche secondo. Trascinalo direttamente in una chat o in una cartella, oppure passaci sopra per
vederlo da vicino e disegnarci. Se non fai niente se ne va da solo, e resta nell'elenco se ti serve più tardi.
Allo stesso modo può aspettare lì un download finito, se lo attivi in *Impostazioni → Notifiche*.

![L'elenco delle cose copiate e uno screenshot nella pillola](docs/images/clipboard.jpg)

**Start e la ricerca** si aprono con il tasto Windows: app, giochi di Steam, programmi sul desktop, impostazioni, gli strumenti di Windows come Gestione
dispositivi, file, calcoli, qualche parola con un significato suo (`timer 10`, `yt lo-fi`, `gh rust`) e il web. Il tasto destro su un'app la fissa, la avvia
come amministratore, mostra dov'è il suo file o la disinstalla. Un errore di battitura non fa danni, e quello che hai scelto per le stesse lettere viene
prima. Le app fissate si riordinano trascinandole, e una sopra l'altra fanno una cartella. Sotto ci sono tutte le app, a riquadri o in un elenco con le
lettere. Start si apre dalla pillola, dal suo pulsante o al centro dello schermo, e il web si cerca con il motore che preferisci.

**Le cartelle** si possono aprire in una finestra dello stesso vetro, con dentro l'elenco di Windows: i file si comportano come hanno sempre fatto. Si
attiva al primo avvio oppure in *Impostazioni → Generale → Apri le cartelle con Smooth*; Esplora file resta dov'è.

![Una cartella con le schede, il menu del tasto destro e due operazioni in corso](docs/images/folders.jpg)

- Schede da trascinare in un altro ordine o fuori dalla finestra, e una pagina iniziale con le tue cartelle, i dischi e i file usati di recente.
- Anche gli altri programmi chiedono con questa finestra che cosa aprire e dove salvare un file.
- Una colonna di posti che si apre ad albero. Trascinaci le cartelle per tenerle lì.
- <kbd>Spazio</kbd> mostra un file in grande: immagini, testi, PDF, film e musica, uno dopo l'altro con le frecce.
- Ricerca mentre scrivi, da restringere per tipo, data e dimensione.
- Copiare, spostare ed eliminare hanno un'unica finestra, con velocità e tempo rimasto. Si può mettere in pausa e riprendere, e chiede lì se un file esiste già.
- Un menu del tasto destro con le cose di ogni giorno in alto. Può aprirsi anche sul desktop e in Esplora file: *Menu di Smooth sul tasto destro*.

![La pagina iniziale delle cartelle, la domanda su un file che esiste già e il primo avvio](docs/images/folders-light.jpg)

**Alt+Tab** mostra le finestre dal vivo. Scrivi per filtrare, chiudi una finestra con la sua × o con Canc, premi un numero per
saltarci.

**Su uno schermo touch** un tocco è un clic, il dito fermo apre il menu, gli elenchi scorrono con il dito e proseguono se li spingi. Toccando un campo di
testo arriva la tastiera di Windows, e la barra e i suoi pannelli si spostano sopra.

**I limiti dei piani AI** di tutti i tuoi account sono un piccolo segno sulla barra: un anello ciascuno, che si svuota man mano che usi il piano e resta discreto
finché non manca poco. Un clic mostra quanto resta di ogni limite, quando riparte e se a questo ritmo basterà. I numeri vengono da quello che
altri programmi tengono sul tuo computer: [T3 Code](https://github.com/pingdotgg/t3code) (tutti gli account che ci usi, anche quando lavora in WSL), l'app di Claude, Claude Code, Codex, Orca, oppure
[un file o un indirizzo tuo](#limiti-da-qualsiasi-fonte).

**Agenti.** Se ne fai lavorare diversi in T3 Code, la pillola può avvisarti quando uno ha finito, ha una domanda o aspetta il tuo permesso, e un clic apre
quel thread. Lo stesso vale per le sessioni di GitHub Copilot, OpenCode e OpenChamber. È spento finché non lo attivi in *Notifiche*.

**Le impostazioni rapide** contengono Wi-Fi, Bluetooth con le batterie dei tuoi dispositivi, uscita audio, un volume per ogni app, luminosità (anche dei
monitor esterni), modalità energetica, contagocce per i colori, luce notturna e le icone che gli altri programmi tengono nell'area di notifica. I riquadri si
scelgono e si ordinano in *Impostazioni → Impostazioni rapide*, dove ce ne sono altri: tema scuro, modalità aereo, hotspot, VPN, risparmio batteria,
microfoni disattivati, e che cosa mostra un secondo schermo. Finché è inserita una chiavetta USB, una scheda o un disco esterno, lì c'è una riga per aprirli o
espellerli.

**La lingua della tastiera** compare accanto all'orologio appena ne hai più di una: un clic apre l'elenco, la rotellina passa alla successiva. L'orologio può
avere i secondi e altre date, e quello che non ti serve si può nascondere, tutto in *Impostazioni → Isole*.

![Tema chiaro: meteo, pannello principale e Start](docs/images/light.jpg)

I colori seguono lo sfondo, anche quelli animati di Wallpaper Engine. Ci sono un tema scuro e uno chiaro, uso completo da tastiera, nomi e valori per i
lettori di schermo, e nessun movimento quando le animazioni sono disattivate in Windows, o solo in Smooth. Mentre Windows risparmia energia lo fa anche Smooth:
più calmo, e con un vetro ricavato dallo sfondo. Se in Windows usi un tema a contrasto elevato, Smooth ne prende i colori.

**Lingue:** 40, dall'italiano all'arabo e al persiano, che girano tutta la disposizione da destra a sinistra. Quello che ha solo questa copia, come le finestre
delle cartelle, è in inglese, italiano e polacco. Smooth segue la lingua di Windows, o quella che scegli in *Impostazioni → Generale*.

| Tasti | |
|---|---|
| <kbd>Win</kbd> o <kbd>Ctrl</kbd>+<kbd>Esc</kbd> | Start e ricerca |
| <kbd>Win</kbd>+<kbd>1</kbd>…<kbd>9</kbd> | quell'app sulla barra; con <kbd>Maiusc</kbd> una nuova finestra |
| <kbd>Win</kbd>+<kbd>A</kbd> | impostazioni rapide |
| <kbd>Win</kbd>+<kbd>X</kbd>, o tasto destro su Start | gli strumenti di Windows, un terminale e lo spegnimento |
| <kbd>Win</kbd>+<kbd>N</kbd> | le notifiche, nel pannello principale |
| <kbd>Win</kbd>+<kbd>Ctrl</kbd>+<kbd>V</kbd> | il volume di ogni app, e dove va il suono |
| <kbd>Win</kbd>+<kbd>B</kbd> | va alla prima icona dell'area di notifica nelle impostazioni rapide. Scegli con le frecce e apri il menu con <kbd>Maiusc</kbd>+<kbd>F10</kbd> o con il tasto Menu |
| <kbd>Win</kbd>+<kbd>V</kbd> | quello che hai copiato; <kbd>Ctrl</kbd>+<kbd>Invio</kbd> lo copia senza incollarlo, <kbd>Ctrl</kbd>+<kbd>P</kbd> lo conserva, <kbd>Ctrl</kbd>+<kbd>Tab</kbd> mostra solo immagini, testi o file |
| <kbd>Alt</kbd>+<kbd>Tab</kbd> | finestre |
| <kbd>Win</kbd>+<kbd>E</kbd> | cartelle, se le apre Smooth; lì <kbd>Ctrl</kbd>+<kbd>T</kbd> è una nuova scheda, <kbd>Ctrl</kbd>+<kbd>L</kbd> il percorso, <kbd>Ctrl</kbd>+<kbd>F</kbd> la ricerca, <kbd>Spazio</kbd> l'anteprima del file |
| clic centrale su un'app | di norma una nuova finestra. Con *Impostazioni → App e finestre → Clic centrale per chiudere un'app* chiude invece tutte le sue finestre |
| <kbd>Maiusc</kbd>+clic su un'app | una nuova finestra |
| rotellina sulla pillola o sull'orologio | volume. Con *Impostazioni → Barra → Rotellina del mouse sulla barra* cambia invece desktop virtuale |
| rotellina su un'app | passa tra le sue finestre o ne cambia il volume, se lo dice *Impostazioni → App e finestre → Rotella su un'app* |
| clic su un'app con più finestre | passa alla successiva. *Impostazioni → App e finestre → Più finestre di un'app* può mostrarle tutte, o dare un'icona a ognuna |
| lasciare un file su un'app | l'app lo apre. Se invece aspetti lì sopra, la sua finestra viene in primo piano |
| lasciare un programma tra le app | viene fissato lì |
| trascinare l'anteprima di una finestra | sposta lì la finestra, anche su un altro schermo; <kbd>Esc</kbd> la rimette a posto |
| tasto destro | menu; <kbd>Maiusc</kbd>+tasto destro su un'icona dell'area di notifica per fissarla, toglierla o terminare il suo programma |

Ognuno di questi si può restituire a Windows dalle impostazioni.

Attiva *Impostazioni → Barra → Pannelli fluttuanti* per aprire Start, ricerca, impostazioni rapide e gli altri pannelli sopra la barra senza spostarne le
icone. Se la barra è in alto, i pannelli si aprono sotto. Con l'interruttore spento sono di nuovo le isole ad allargarsi.

Per avere la barra solo sul monitor principale spegni *Impostazioni → Barra → Su ogni schermo*. Con una barra su ogni schermo, *App aperte* lì
sotto decide se ognuna mostra tutte le app aperte o solo quelle con una finestra su quello schermo. Con più monitor, *Impostazioni per* in cima alle pagine
*Barra* e *Isole* ne sceglie uno: se ha la barra, quando si nasconde, e quali isole non ci stanno.

Per tenere sulla barra un'icona dell'area di notifica apri le impostazioni rapide e trascinala lì, oppure scegli *Aggancia icone* accanto a *In background*.
C'è anche *Impostazioni → Isole → Icone area di notifica*, dove si nascondono quelle che non ti servono mai. Le icone fissate compaiono insieme mentre le loro
app sono in esecuzione; trascinale per riordinarle. Quando lo spazio non basta, premi sul numero per vedere le altre nelle impostazioni rapide.

Se un messaggio compare due volte, in un banner di Windows e nella pillola, scegli in *Impostazioni → Notifiche*. All'inizio *Nascondi i banner di Windows* è
attivo; per tenere i banner metti *Mostra le nuove* su *Disattivato*. Il tasto destro su un messaggio fa tacere da lì in poi la sua app.

## La tua barra delle applicazioni torna sempre

Sostituire un pezzo del sistema è accettabile solo se non può mai lasciarti senza.

- Com'era la barra delle applicazioni viene scritto **prima** di nasconderla.
- Un secondo, minuscolo processo aspetta il primo. Quando Smooth si chiude, si blocca o viene terminato, anche insieme a tutti i suoi processi, è quello a
  rimettere a posto la barra. Dopo un crash riavvia anche Smooth, a meno che non fosse aperto da meno di un minuto.
- Nessun file di sistema viene toccato, niente viene iniettato in altri programmi, non servono diritti di amministratore.
- Se tutto il resto non funziona: `smooth --restore`.

## Come averlo

Scarica `smooth.exe` dall'[ultima versione](https://github.com/Sante96/smooth/releases/latest), oppure `smooth-arm64.exe` per un PC con processore
ARM. È un solo file:

```
smooth.exe --try        accanto alla barra di Windows, senza prendere tasti
smooth.exe              quello vero
smooth.exe --install    lo copia tra i tuoi programmi, con un collegamento
```

Il file non è firmato, quindi la prima volta Windows potrebbe avvisarti. Per compilarlo da te servono [Rust](https://rustup.rs) e gli strumenti di
compilazione C++ di Visual Studio: con `cargo build --release` il programma finisce in `target\release`.

**Se Microsoft Defender lo chiama trojan**, controlla prima che il file sia quello pubblicato. In PowerShell questo deve dare la somma che la
[pagina della versione](https://github.com/Sante96/smooth/releases) mostra accanto al file:

```
(Get-FileHash .\smooth.exe -Algorithm SHA256).Hash
```

Se è diversa non avviare il file. Se è uguale è un falso allarme, e si può
[segnalare a Microsoft](https://www.microsoft.com/wdsi/filesubmission). Lascia comunque attivo Defender. Ogni versione porta anche la prova che l'ha
compilata GitHub da questo codice: `gh attestation verify smooth.exe -R Sante96/smooth`.

`--quit` lo chiude, e `--uninstall` (o *App installate* in Windows) lo rimuove. Impostazioni, cose da fare e il resto stanno in
`%LOCALAPPDATA%\Smooth`; `config.toml` si può modificare a mano, e vale appena salvi il file.
*Impostazioni → Privacy* scrive le impostazioni in un file per un altro PC, e le legge da lì.

Serve Windows 11, su x64 o ARM64. È fatto sulla build 26300 e usato anche su altre.

**Gli aggiornamenti** arrivano da dentro il programma. Quando c'è una nuova versione lo dice la pillola; un clic mostra le novità, e *Aggiorna ora* la
installa. Smooth torna in un secondo o due, con il timer in corso ancora in corso. Se la nuova versione non parte, quella vecchia riprende il suo
posto. Niente viene installato senza quel clic, e in *Impostazioni → Info* c'è un interruttore per smettere di cercare.

## Quanto costa

Build di rilascio, Ryzen 7 9800X3D, Radeon RX 7900 XTX, Windows 11 build 26300, dicembre 2026. Tutto tranne la dimensione del file è stato misurato
dal progetto originale, prima che ci fossero le finestre delle cartelle:

| | |
|---|---|
| File del programma | 8 MB, senza altro accanto |
| Dall'avvio alla comparsa della barra | 120–150 ms |
| Memoria privata, uno schermo 1080p | 20 MB; 44 MB dopo che Start ha mostrato le sue app |
| Memoria privata, tre schermi | 26 MB |
| Processore quando non si tocca niente | 0,2–0,4 % di un core (su sedici), con le isole di memoria, processore e dischi attive |
| Il processo di guardia | meno di 1 MB |

L'interfaccia dorme tra un evento e l'altro, e il compositor muove le cose alla frequenza di ogni schermo senza di lei. A riposo il processore serve a
leggere il carico per le isole ogni due secondi, e all'onda sonora mentre c'è musica.

## Privacy

Non c'è telemetria e non c'è un account. Una cosa è attiva dall'inizio, e si può spegnere in *Impostazioni → Info*: qualche volta al giorno
Smooth chiede a GitHub se c'è una nuova versione. GitHub vede quello che vede di ogni visitatore, un indirizzo e il nome del programma. Tutto il resto
usa la rete solo dopo che lo hai attivato:

| | |
|---|---|
| Nuove versioni | niente su di te o sul tuo computer, a [GitHub](https://github.com/Sante96/smooth/releases) |
| Meteo, e la qualità dell'aria se la chiedi | quello che scrivi per trovare la tua città, poi le sue coordinate (o quelle di dove sei, con circa un chilometro di margine, se scegli così), a [Open-Meteo](https://open-meteo.com) |
| Attività su GitHub | la tua pagina pubblica dei contributi, dopo che hai inserito un nome utente |
| Calendari | gli indirizzi `.ics` che aggiungi |
| Testi delle canzoni | titolo e artista di ogni brano che ascolti, una volta, a [LRCLIB](https://lrclib.net) |
| Limiti dei piani AI | gli indirizzi `https://` che aggiungi, se ce ne sono; Claude Code e Codex chiedono ai loro produttori, se lasci che Smooth li avvii |

I codici di accesso vengono trovati guardando le notifiche sul tuo computer, restano lì, e non finiscono sul disco a meno che non ne fissi uno. L'elenco delle
cose copiate, immagini comprese, è una cartella sul tuo computer e nient'altro, cifrata per il tuo account di Windows. Si può spegnere, e lascia fuori quello
che i gestori di password segnano come privato e i testi che sembrano una chiave di accesso. I limiti dei piani AI vengono dai file che T3 Code, l'app di Claude,
Codex e, se lo attivi, Orca tengono sul tuo computer, e dalla riga di stato di Claude Code, che si collega e si scollega nelle impostazioni. Se lo permetti, ogni
tanto Smooth avvia anche Claude Code e Codex, nascosti, per chiedere quanto resta. Usano il loro accesso; Smooth non accede da nessuna parte e non legge le
chiavi di altri programmi. Le foto delle persone nelle notifiche vengono dall'elenco delle notifiche che tiene Windows.

Un programma al posto della barra delle applicazioni vede più degli altri. Niente di questo lascia il tuo computer:

- **Tasti.** Per rispondere a <kbd>Win</kbd>, <kbd>Alt</kbd>+<kbd>Tab</kbd>, <kbd>Win</kbd>+<kbd>V</kbd> e ai tasti del volume prima di Windows, ogni tasto passa da
  [un punto di ascolto](crates/platform/src/keys.rs), e qualche antivirus lo segnala. Riconosce le sue scorciatoie e lascia passare il resto; solo mentre è aperto
  Alt+Tab prende quello che ci scrivi.
- **Suono.** Mentre si vede l'onda della musica, Smooth misura quello che esce dagli altoparlanti. Non registra mai un microfono o una fotocamera.
- **Schermo.** Le anteprime delle finestre le disegna Windows, senza dare le immagini a Smooth. Solo il contagocce guarda lo schermo, nel punto sotto il puntatore.
- **File di altri.** L'elenco delle notifiche di Windows, i file recenti, i nomi dei nuovi download se vuoi saperlo, gli elenchi dei giochi di Steam, e quello che
  i programmi di IA scrivono su limiti e sessioni. Di questi cambia solo la riga di stato di Claude Code, quando la colleghi, con una copia del file di prima.

## Più account di Claude Code

Se li tieni separati con `CLAUDE_CONFIG_DIR`, ogni account compare per conto suo, con il nome della sua cartella: `.claude-work` è *Claude work*. Smooth collega da
solo una cartella; per le altre copia nel loro `settings.json` la parte `statusLine` del primo.

## Limiti da qualsiasi fonte

*Impostazioni → Limiti IA → Altra fonte* accetta il percorso di un file JSON o un indirizzo `https://`. Qualunque cosa sappia scrivere questo può
mettere un limite sulla barra:

```json
{
  "name": "Budget",
  "windows": [{ "label": "Token", "used": 40, "of": 200, "resets_at": "2027-02-01", "minutes": 43200 }]
}
```

`used` è una percentuale, a meno che non ci sia `of`. `resets_at` è una data o un tempo Unix in secondi, `minutes` è quanto dura il limite; si possono
omettere entrambi. Per più account scrivi una lista di questi, oppure `{"accounts": [...]}`. Il file viene riletto appena cambia, un indirizzo ogni cinque minuti.

Dove paghi a consumo c'è solo quello che resta. Scrivi quello, da solo o accanto ai limiti: `{ "name": "API", "balance": 12.40, "currency": "USD" }`. `maker` dice
di quale servizio è un account, così quelli dello stesso servizio stanno insieme.

## Limiti noti

- I desktop virtuali e Win+Tab restano di Windows. La loro isola preme le sue scorciatoie.
- Un programma che avvia da solo Esplora file ottiene ancora Esplora file, e *Proprietà* è la finestra di Windows.
- Luce notturna e trasmissione dello schermo non hanno un'interfaccia pubblica. Il primo riquadro funziona finché Windows la segna come fa oggi, il secondo
  apre sempre la pagina di Windows.
- Mentre è in primo piano un programma avviato come amministratore, Windows non passa i suoi tasti ai programmi normali: il tasto Windows
  funziona lo stesso, ma Alt+Tab è quello di Windows.
- Alcune parti sono state provate solo con dati inventati, perché il computer su cui sono state scritte non ha l'hardware: batteria, luminosità dei
  portatili, connessione a una rete Wi-Fi.
- Gli schermi touch sono stati provati su un solo computer. Mai provati: metodi di input (IME), giochi a schermo intero esclusivo.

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
