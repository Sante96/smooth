# Cartelle: la finestra dei file di Smooth

Stato: approvato il 25 dicembre 2026.

## Perché

Smooth ha rifatto barra, Start e Alt+Tab, ma appena si apre una cartella ricompare la finestra di Windows, che non piace per
l'aspetto in generale. Cartelle è una finestra con lo stile di Smooth per sfogliare e gestire i file, da usare al posto di quella.

È per chi usa già Smooth. Il motivo è l'aspetto, non una funzione che manca: quindi la finestra dev'essere bella e, per le cose di
tutti i giorni, non far rimpiangere quella di Windows.

## Obiettivi

- Stesso stile del resto di Smooth: vetro, angoli tondi, colore preso dallo sfondo, movimenti a molla, tema chiaro e scuro.
- Le operazioni sui file sono quelle di Windows, con le sue conferme, il suo cestino e il suo annulla.
- Si apre in fretta. Traguardo da misurare: finestra visibile entro 0,3 secondi, file della cartella entro 0,5, su una cartella
  locale con qualche centinaio di file.
- Da ferma non usa il processore. Da chiusa non resta niente in esecuzione.

## Cosa non fa

- Non modifica Esplora file, non inietta codice e non tocca file di sistema.
- Non cambia il desktop, né le finestre "Apri" e "Salva con nome" dei programmi.
- Nella prima versione non si apre al posto di Esplora file in tutto il sistema, non ha anteprima dei file e non rifà il menu del
  tasto destro (vedi "Più avanti").

## Cosa sarebbe un fallimento

- Perdere o spostare un file per colpa nostra.
- Bloccare la barra o le altre finestre perché un disco di rete o una chiavetta non risponde.
- Interrompere una copia in corso perché si chiude la finestra o si aggiorna Smooth.
- Far cadere la barra insieme alla finestra.
- Non poter tornare subito a quella di Windows.

## Modi di costruirla

1. **Elenco di Windows dentro una cornice nostra. Scelto dall'utente.** Windows permette di ospitare il suo elenco dei file
   (`IExplorerBrowser`) in un'altra finestra. Copia, rinomina, trascinamento, miniature e tasto destro funzionano già. In cambio
   righe e icone dei file restano in gran parte con l'aspetto di Windows.
2. **Tutto nostro.** Stile Smooth ovunque, ma ogni funzione sui file va collegata una per una: molto più lungo, e più rischioso
   per i file.
3. **Ridisegnare Esplora file.** Richiede codice dentro un altro programma: vietato dalla regola 5 di `docs/DESIGN.md`, e può
   rompersi a ogni aggiornamento di Windows.

Una prova usa e getta del modo 1 è stata vista e approvata dall'utente. Codice, programma e immagine (`aspetto.png`) sono in
`%LOCALAPPDATA%\Smooth-backup-0.4.1\cartelle-prova`, fuori dal progetto perché l'immagine mostra cartelle personali. Cosa ha mostrato:

- l'elenco si può rendere trasparente, con testo chiaro, sopra al vetro;
- per il tema scuro servono funzioni di `uxtheme` non documentate (ordinali 133, 135 e 104) e `DarkMode_Explorer`;
- nel tema scuro l'elenco aggiunge al vetro una luce fissa (#191919): il riquadro intorno deve avere la stessa, o si vede uno stacco;
- il vetro della prova usa `SetWindowCompositionAttribute`, anch'essa non documentata;
- la vista e la dimensione delle icone vanno reimpostate a ogni cambio di cartella.

Non sono stati provati: tasto destro, trascinamento, scorciatoie, ridimensionamento.

## Com'è fatta

```
╭──────────────────────────────────────────────────────╮
│ ╭ smooth  ✕ ╮  Download  ✕   +                 –  □  ✕ │  schede
│  ‹  ›  ↑   Progetti › smooth            🔍 Cerca       │  percorso e ricerca
│ ╭──────────╮ ╭─────────────────────────────────────╮ │
│ │ Desktop  │ │  crates    docs    film             │ │
│ │ Download │ │  README    Cargo.toml               │ │
│ │ ──────── │ │                                     │ │
│ │ C: 35 GB │ │                                     │ │
│ │ E: 367 GB│ │                                     │ │
│ │ Cestino  │ │      ╭ copia taglia rinomina ✕ ╮    │ │  compare con una selezione
│ ╰──────────╯ ╰─────────────────────────────────────╯ │
│   16 elementi, 2 selezionati       + Nuovo   ⇅   ▦ ☰ │
╰──────────────────────────────────────────────────────╯
```

### Schede

- Ogni scheda ha la sua cartella, la sua cronologia e la sua selezione.
- `+` e Ctrl+T aprono una scheda sulla cartella attuale. Ctrl+W, il tasto centrale e la X la chiudono. Ctrl+Tab passa alla
  successiva. Chiudere l'ultima scheda chiude la finestra.
- Tasto centrale su una cartella a sinistra o nel percorso: la apre in una scheda nuova.
- Si riordinano trascinandole. Non si staccano in un'altra finestra. Non vengono ricordate dopo la chiusura.

### Percorso e ricerca

- Ogni pezzo del percorso è cliccabile. Se non ci sta tutto, si vedono gli ultimi pezzi.
- Un clic nel vuoto accanto al percorso, Ctrl+L o F4 lo trasformano in un campo di testo. Invio apre, Esc annulla. Si accettano
  percorsi con variabili come `%TEMP%`, percorsi di rete e il percorso di un file, che apre la sua cartella con il file selezionato.
  Un percorso che non esiste lascia il testo dov'è e mostra perché.
- Ctrl+F va alla ricerca. Cerca nella cartella attuale e in quelle sotto, con la ricerca di Windows, mentre si scrive. I risultati
  prendono il posto dell'elenco; Esc o il campo vuoto tornano alla cartella com'era. Dove Windows non ha un indice si cerca nei nomi,
  se non si chiede altro (`size:>10mb`): leggere tutto di ogni file richiede dieci volte tanto.

### Schermata Home (aggiunta il 26/12/2026)

- Si vede quando la finestra si apre senza una cartella, in ogni nuova scheda, e al posto di "Questo PC".
- È fatta di card: saluto, preferiti con la loro icona, un riquadro per ogni disco, file usati di recente e cartelle usate spesso.
- Recenti e cartelle usate sono quelli dell'Accesso rapido di Windows: se lì sono spenti, qui non c'è niente.
- Non scorre: in una finestra piccola si vede solo ciò che ci sta. Cercando da qui, i risultati arrivano nell'elenco normale.

### Colonna a sinistra

- In cima Home e Galleria; poi preferiti, cloud, dischi, telefoni, Linux e Rete, come nella barra di Esplora file.
- **Preferiti:** all'inizio le cartelle bloccate nell'Accesso rapido di Windows. Si aggiunge una cartella trascinandola lì, si
  riordina trascinando, si toglie col tasto destro. Togliere un preferito non tocca la cartella. L'elenco è di Smooth e non cambia
  l'Accesso rapido di Windows.
- **Dischi:** nome, spazio libero e barra. Chiavette e dischi compaiono e spariscono da soli. Quelli di rete si vedono subito e
  mostrano lo spazio quando rispondono. Il tasto destro apre il menu di Windows, con "Espelli".
- **Cestino** in fondo; col tasto destro si svuota, con la conferma di Windows.
- Si possono trascinare file su preferiti, dischi e cestino, e anche sui pezzi del percorso e sulle schede; tenendoli fermi su una
  scheda, si passa a quella (aggiunto il 26/12/2026). Sposta o copia secondo le regole di Windows, comprese quelle di Ctrl e
  Maiusc. Su un preferito, una cartella lasciata *tra* due voci diventa un preferito; lasciata *sopra* una voce, ci finisce dentro.

### Elenco e comandi

- L'elenco è quello di Windows. Doppio clic su una cartella la apre nella stessa scheda, su un file lo apre col suo programma.
- I comandi stanno in una riga in alto, sotto il percorso, come in Esplora file (deciso il 26/12/2026, prima dovevano stare in una barretta in
  basso): Nuovo, taglia, copia, incolla, rinomina, elimina, Ordina, Visualizza. Quelli che non servono in quel momento sono spenti.
- "Nuovo" crea una cartella o un file di testo e ne fa subito scrivere il nome.
- "Ordina" per nome, data, dimensione o tipo, crescente o decrescente.
- Due viste: icone ed elenco con dettagli. Ctrl+rotella cambia la grandezza delle icone. Vista, grandezza e ordine scelti per ultimi
  valgono per tutte le cartelle e vengono ricordati.
- Le scorciatoie di Windows funzionano nell'elenco: Ctrl+C, X, V, A, Z, F2, F5, Canc, Maiusc+Canc, Invio, Backspace o Alt+Su.
- Il tasto destro mostra un menu di vetro con tutte le voci di Windows e degli altri programmi (dal 26/12/2026). Il pulsante "Apri in Esplora file" è stato tolto il 26/12/2026.

### Finestra

- È una finestra normale: sta in Alt+Tab e sulla barra come "Cartelle", si affianca, si ingrandisce, si ridimensiona dai bordi e
  ricorda grandezza e posizione. Sotto una certa larghezza la colonna a sinistra si nasconde.
- Più finestre insieme sono possibili: Ctrl+N ne apre una nuova.
- Senza una cartella indicata si apre su "Questo PC", che è anche dove porta ↑ da `C:\`. Quindi percorso, cronologia e schede devono
  accettare anche luoghi che non sono cartelle su disco, come "Questo PC" e il cestino.

### Quando si apre

- Con l'opzione accesa, ogni volta che è Smooth ad aprire una cartella: ricerca, dischi, voci dei suoi menu.
- Anche Win+E e il pulsante di Esplora file sulla barra di Smooth, con l'opzione accesa. Sono i modi più
  comuni di aprire una cartella: senza, quella vecchia si vedrebbe di continuo. Win+E vale solo se Smooth gestisce già il tasto Windows.
- Una cartella aperta da altri programmi arriva da noi solo con «Anche dagli altri programmi» acceso.
- Si apre una finestra nuova, ma se quella cartella è già davanti in una finestra di Cartelle, viene portata avanti quella.
- "Cartelle" compare tra le app di Start, si può cercare e fissare sulla barra.
- Impostazioni ha una voce "Apri le cartelle con Smooth". Spenta, tutto torna a Esplora file. Durante i lavori
  è accesa solo sul computer dell'utente. Non si pubblica niente prima della fine del pezzo 4; da lì è accesa per tutti.

## Regole da rispettare

- **Un processo per finestra,** diverso da quello della barra. L'elenco di Windows gira insieme alla cornice, quindi un disco che non
  risponde può fermare la sua finestra, con tutte le sue schede. È accettato, come in Esplora file; non deve fermare le altre
  finestre né la barra, e si deve poter chiudere quella ferma.
- **Una copia in corso finisce sempre.** Se si chiude la finestra mentre Windows copia o sposta, la finestra sparisce ma il processo
  resta finché l'operazione non è finita. Poi termina.
- **Lo stesso file `smooth.exe`,** avviato con un'opzione sua, così la pubblicazione resta com'era. Installazione, aggiornamento e
  disinstallazione invece vanno adattati, perché oggi non prevedono un secondo processo: `install.rs` (`stop`) rinuncia se il file è in
  uso, e `update.rs` non riesce a sostituire `smooth.old.exe` se una finestra vecchia è ancora aperta. Quando serve, Smooth chiede alle
  finestre di chiudersi, aspetta le operazioni in corso e, dopo un aggiornamento, le riapre sulle stesse cartelle. Se una copia è
  ancora in corso, l'aggiornamento o la disinstallazione aspetta e lo dice.
- **I file li tocca solo Windows.** Copia, spostamento, eliminazione, rinomina e creazione passano dai suoi comandi, mai da
  `std::fs`. Così restano conferme, cestino, permessi e Ctrl+Z.
- **Niente gira da fermo.** Conteggio, selezione e dischi si aggiornano quando Windows lo annuncia, non a tempo.
- **Niente attese nell'interfaccia.** Spazio dei dischi di rete e controlli su percorsi lenti stanno su altri thread. Se è l'elenco
  di Windows a bloccarsi su una cartella, la barra di Smooth continua comunque a funzionare.
- **Funzioni non documentate solo con riserva.** Se manca quella del vetro si usa il modo pieno (vedi sotto); se mancano quelle del
  tema scuro, tutta la finestra passa al tema chiaro, mai testo scuro su scuro. Lo sfondo è pieno anche con la trasparenza di Windows spenta o il contrasto elevato.
- Valgono le regole del progetto: logica in `core` con test, testi con `tr("…")` in polacco e italiano, viste controllabili con
  `--render`, nomi per i lettori di schermo, uso completo da tastiera, "nessuna animazione" rispettato, scala diversa per ogni schermo.

## Come si disegna il vetro

Provato il 25 dicembre 2026, prima del piano. Windows ritaglia via ciò che `compose` disegna sotto a una finestra figlia, quindi sotto
all'elenco può passare solo il vetro di Windows. Ne escono due modi, con la stessa cornice disegnata e animata da `compose`:

- **Trasparente** (tema scuro): il vetro è quello di Windows, per tutta la finestra, e l'elenco lo lascia passare. È l'aspetto approvato.
- **Pieno** (tema chiaro, e riserva per lo scuro se mancano le funzioni non documentate): l'elenco sta su un riquadro di colore pieno,
  bianco o #191919, e intorno c'è il vetro di Smooth. Nel chiaro è obbligato: in trasparenza l'elenco può solo schiarire lo sfondo, e il
  testo scuro sparisce. Immagine: `aspetto-chiaro.png`, accanto a quella della prova.

## Ordine dei lavori

Ogni pezzo si installa e si prova prima di passare al successivo.

1. **La finestra vera.** Ciò che faceva la prova: cornice, elenco, colonna, percorso cliccabile, due viste,
   colore dallo sfondo, tema chiaro e scuro, apertura da Smooth, opzione nelle Impostazioni, "Apri in Esplora file", e chiusura,
   aggiornamento e disinstallazione sicuri.
2. **I comandi.** Barretta della selezione, Nuovo, Ordina, percorso scrivibile, ricerca.
3. **Schede e colonna viva.** Schede, preferiti modificabili, trascinamento sulla colonna, dischi che vanno e vengono, cestino.
4. **Rifiniture.** Animazioni, lettori di schermo, misure di velocità, memoria e consumo da ferma.
   Fatto il 26/12/2026. Misurato su questo computer, 6 aperture: finestra visibile in 0,22-0,23 s; cartella con 300 file dipinta in 0,41-0,43 s; Home in
   0,35-0,37 s. Memoria privata: 38 MB con una cartella, 93-107 MB con Home (le anteprime dei file recenti). Da ferma: 0 ms di processore in 10 s.

Come si controlla: test in `core` per percorso, schede, preferiti, ordinamento e testo della barra di stato; immagini `--render` chiare,
scure e in polacco; prove vere di copia, rinomina, eliminazione e trascinamento in una cartella temporanea creata apposta, mai sui
file dell'utente.

## Più avanti, fuori da questo progetto

- **Fatto il 26/12/2026** (`crates/platform/src/carry.rs`, `crates/shell/src/carry.rs`): la finestra di avanzamento di copia, spostamento ed eliminazione nello stile di Smooth,
  al posto di quella di Windows (percentuale, grafico, pausa, annulla, nome, tempo ed elementi rimanenti).
- **Fatto il 26/12/2026**, nella stessa finestra: tutte le finestre di conferma nello stesso stile (eliminare definitivamente, svuotare il cestino,
  sostituire o ignorare i file con lo stesso nome, unire cartelle, file in uso, permessi, errori).
- **Fatto il 26/12/2026** (`crates/platform/src/boxes.rs`): nessuna finestra di Windows nemmeno per ciò che fa da solo (avvisi sui nomi, annulla, ripristino, zip,
  telefoni): resta invisibile e al suo posto c'è la nostra. «Estrai tutto» estrae subito accanto all'archivio. Restano di Windows: la richiesta di diritti di
  amministratore, Proprietà, e ciò che chiede Esplora file nelle finestre sue.
- **Chiesto il 26/12/2026:** 1) avanzamento e conferme (sopra, fatto); 2) anteprima grande più bella e animata, al posto del pannello a destra, che
  non si fa (fatta il 26/12/2026: `crates/shell/src/glance.rs`); 3) cartelle aperte da altri programmi (sotto, fatto); 4) filtri nella ricerca per tipo, data e dimensione (fatti il 26/12/2026: `Sift` in `crates/core/src/files.rs`). Fatto il 26/12/2026: estensioni e file nascosti, peso della selezione,
  gruppi scelti, seleziona tutto e inverti, pulsanti per zip e foto, schede da duplicare, riaprire, staccare e che scivolano.
- Fatto il 26/12/2026: lo stesso menu di vetro sul desktop e nelle finestre di Esplora file, con un interruttore nelle impostazioni.
- Fatto il 26/12/2026: colonna ad albero, Aggiorna, pulsanti del cestino, cartelle e cestino del desktop nella nostra finestra.
- Fatto il 26/12/2026: apertura al posto di Esplora file in tutto il sistema. Smooth si registra per l'utente come programma che apre le cartelle
  (`install::everywhere`), così quella vecchia non parte e non lampeggia. Si spegne nelle impostazioni, e sparisce quando Smooth si chiude o si
  disinstalla. Chi chiama `explorer.exe` per nome apre ancora Esplora file: sostituirlo vorrebbe dire far lampeggiare la sua finestra.

## Cosa resta di Windows (segnato il 26/12/2026)

Non si può sostituire:
- la richiesta di diritti di amministratore e l'avviso di SmartScreen;
- ciò che chiede Esplora file stesso, per esempio premendo Canc sul desktop o nelle sue finestre.

Prossima versione (chiesto il 26/12/2026):
- le finestre «Apri» e «Salva con nome» degli altri programmi. Entrare in quei programmi resta escluso; la strada da provare è da fuori: la finestra
  di Windows resta invisibile, al suo posto c'è la nostra, e la scelta viene scritta nella sua prima di premere il suo pulsante. Prima di tutto una prova,
  perché quella vecchia non deve lampeggiare. Quella di Windows resta visibile quando ha dentro qualcosa che non capiamo (campi aggiunti dal programma),
  nei programmi avviati come amministratore e in quelli che ne disegnano una propria.
  **Provato il 26/12/2026, funziona** (dialogo nuovo e vecchio stile, «Apri», campi aggiunti, Chrome con un profilo a parte; una ventina di aperture filmate,
  anche con 12 processi che occupavano il processore): non si vede mai. Come si fa:
  - `EVENT_OBJECT_CREATE` di una finestra `DUIViewWndClassName` dentro una `#32770` dice che è un dialogo di file, 130-420 ms prima che appaia. Le altre
    `#32770` (domande, avvisi) non si toccano. `DWMWA_CLOAK` è solo per le proprie finestre: si usa `WS_EX_LAYERED` con trasparenza 0.
  - Da fuori si leggono nome (`Edit`, 1001 in «Salva»), tipi (`ComboBox`, 1136 in «Apri»), cartella (`ToolbarWindow32` 1001, «Indirizzo: …») e pulsanti (1 e 2).
  - Il percorso intero scritto con `WM_SETTEXT` e poi `BM_CLICK` sul pulsante 1: il programma riceve quel file.
  - «Il file esiste già» è un'altra `#32770` di proprietà della prima, e si riconosce alla creazione, ma appare 10 ms dopo: è il margine più stretto.
  - **«Salva con nome» fatto il 26/12/2026** (`crates/platform/src/dialogs.rs`, interruttore `[files] dialogs`). Provato con Chrome (profilo a parte), un
    programma .NET e uno in Python. Del file nuovo non si sa niente finché non è salvato: la domanda mostra solo quello che c'è già.
  - **«Apri» fatto il 26/12/2026**, anche con più file insieme e per scegliere una cartella. Provato con gli stessi programmi e con 1500 file in una volta.
    Da provare: Firefox e Office, che su questo PC non ci sono.

Resta com'è, si può riprendere:
- «Proprietà», «Apri con» e le finestre con un campo da riempire, come la password di un archivio;
- i programmi che avviano `explorer.exe` per nome: aprono ancora Esplora file;
- il menu sui nomi delle colonne e sull'albero a sinistra di Esplora file;
- più operazioni di Windows insieme nella stessa finestra si vedono una alla volta.

## Lasciato a chi costruisce

Suddivisione in moduli, tenere vive o no le schede nascoste, forma dei dati nelle impostazioni, larghezza minima, tempi delle
animazioni, icone, come Smooth avvisa le finestre che il colore è cambiato.
