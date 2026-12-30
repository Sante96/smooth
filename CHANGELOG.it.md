# Novità

Quello che sta qui sotto una versione finisce nel testo della sua release, ed è ciò che Smooth in italiano mostra prima di aggiornarsi. È scritto per chi usa
Smooth: quello che si nota, in parole semplici. Le versioni prima della 0.5.1 sono solo in [inglese](CHANGELOG.md).

## Prossima

Qui dentro c'è tutto quello che è arrivato nello Smooth originale dalla versione 0.6 alla 0.7.1, accanto alle cose che ha solo questa copia. Questa è la
versione breve; ogni dettaglio è nell'[elenco dell'originale](https://github.com/fursonek/smooth/blob/main/CHANGELOG.md), in inglese. Quasi tutto è spento
finché non lo attivi.

### Novità

- La barra può stare in verticale sul bordo sinistro o destro, e può poggiare su un'unica striscia di vetro da un lato all'altro. Ogni isola può andare al
  centro o a una delle estremità, trascinandola oppure in *Impostazioni → Isole*. La disposizione che hai adesso resta.
- Con più schermi, ognuno può avere la barra o no, nasconderla o no, e fare a meno di qualche isola.
- Smooth parla 40 lingue. Quello che ha solo questa copia, come le finestre delle cartelle, è in inglese, italiano e polacco.
- Le impostazioni hanno un campo di ricerca, si possono salvare in un file per un altro PC, e una modifica a `config.toml` vale subito.
- Start ha le cartelle, un elenco con le lettere, tre dimensioni e tre posti in cui aprirsi. <kbd>Win</kbd>+<kbd>X</kbd> apre gli strumenti di Windows. La
  ricerca perdona un errore di battitura.
- Nuove isole: scheda grafica, desktop virtuali, lingua della tastiera. L'orologio può avere i secondi e la data sotto.
- Le batterie dei dispositivi Bluetooth, più riquadri nelle impostazioni rapide, e da lì si espellono anche le chiavette USB.
- Le app sulla barra mostrano i messaggi non letti e l'avanzamento di una copia, aprono i file che ci lasci sopra, e possono avere un'icona per ogni finestra.
- La pillola può mostrare il testo della canzone, un download finito, Bloc Maiusc, e un promemoria prima di un impegno con il pulsante per entrare nella
  videochiamata.
- Un pannello con il calendario, un secondo calendario come quello lunare, un cronometro, e il meteo ora per ora.
- Si può copiare il testo in un'immagine, mostrare un link come codice QR, e scegliere per quanto tenere le cose copiate. Sul disco ora sono cifrate.
- Limiti IA: si possono chiedere anche quelli di Codex, più account di Claude Code restano separati, e viene letta anche l'app di Claude.
- Schermi touch: tocca, tieni premuto per il menu, fai scorrere gli elenchi, trascina le isole.
- C'è una versione per i PC con processore ARM, `smooth-arm64.exe`.

### Migliorato

- La × di una finestra delle cartelle ha sotto il mouse una luce rossa sfumata, non più un riquadro rosso pieno.
- Alt+Tab elenca le finestre in base a quando le hai usate, con le righe centrate. Ogni finestra ha sempre la sua × in vista.
- Smooth si calma mentre Windows risparmia energia, e segue i temi a contrasto elevato di Windows.
- Un clic su una notifica porta alla conversazione, non solo alla finestra.
- Dai pannelli di memoria, processore e scheda grafica si può terminare un programma. Quello del processore ha ancora il pulsante per Argus.

### Corretto

- Smooth non fa più scrivere di continuo Windows sul disco quando ci sono notifiche. Potevano essere gigabyte in pochi minuti.
- I giochi che prendono tutto lo schermo per sé non si riducono più a icona appena avviati.
- La barra di Windows non dovrebbe più lampeggiare su un secondo schermo.
- Le finestre ingrandite non finiscono più sotto la barra dopo un riavvio di Esplora risorse.

## 0.5.4

### Novità

- Con *Mostra nella pillola* i banner di Windows non compaiono più, così una notifica non si vede due volte. Chiamate, sveglie e promemoria arrivano ancora
  come banner, perché hanno i pulsanti per rispondere. C'è un interruttore nelle impostazioni, sotto *Notifiche*.
- Sempre lì si può togliere il suono delle notifiche. È l'interruttore di Windows, quindi vale in entrambi i posti.

### Corretto

- Il tasto Windows apriva il menu Start di Windows quando era in primo piano un programma avviato come amministratore. Ora anche lì si apre quello di Smooth.
- Dopo aver allargato una finestra delle cartelle, la prima riga di icone grandi poteva restare tagliata di netto in alto invece di sfumare.
- Mentre si ridimensionava una finestra delle cartelle, i file in basso restavano tagliati di netto o sfumavano due volte. Ora la sfumatura resta al suo posto.
- Il colore della scheda aperta sfarfallava mentre si ridimensionava una finestra delle cartelle.
- Quando la pillola mostrava una notifica, l'evidenziato sotto il mouse aveva angoli diversi dai suoi.

## 0.5.3

### Corretto

- Sotto Brave, Chrome e i browser simili, a finestra ingrandita, c'era una riga grigia al bordo dello schermo.

## 0.5.2

### Novità

- Tieni un file trascinato su un'app della barra e la sua finestra torna in primo piano, anche se era ridotta a icona, così puoi lasciarlo lì. Se l'app ha più
  finestre prima si vedono le anteprime: fermati su quella che vuoi.
- Quando un altro programma chiede dove salvare un file, oppure quali file o quale cartella aprire, può farlo con una finestra di Smooth: le tue cartelle e le
  immagini come le conosci, e sotto il nome e il tipo di file. Se quando salvi quel nome esiste già, vedi di quale file si tratta prima di sostituirlo, oppure
  tieni entrambi. Arriva insieme a *Apri le cartelle con Smooth* e ha un interruttore suo lì sotto. Resta la finestra di Windows dove il programma ci aggiunge
  qualcosa, e nei programmi avviati come amministratore.
- Le novità di una versione si leggono in italiano, se Smooth è in italiano.

### Corretto

- Una finestra delle cartelle poteva chiudersi da sola passando a un'altra cartella.

## 0.5.1

### Novità

- Le cartelle si possono aprire in una finestra con l'aspetto di Smooth. File, menu e copie funzionano come in Esplora file, perché l'elenco è lo stesso. Si attiva
  in *Impostazioni → Generali → Apri le cartelle con Smooth*, e vale anche per Win+E, per Esplora file sulla barra e per cartelle e cestino sul desktop.
- Con *Anche dagli altri programmi* si aprono qui anche le cartelle aperte da altri programmi, con il file già selezionato se ne vogliono mostrare uno. Solo un
  programma che avvia da sé Esplora file ottiene ancora quello.
- Ogni cartella ricorda come la guardi. Ctrl e la rotella passano per tutte le viste, dall'elenco alle immagini grandi, e la rotella da sola scorre in modo fluido.
- I gruppi seguono l'ordinamento: per data, dimensione, tipo o nome. Nel menu *Ordina* se ne possono scegliere altri, o nessuno.
- Una riga in alto crea cartelle e documenti di testo, taglia, copia, incolla, rinomina, elimina, ordina e cambia vista. Estrae anche gli archivi, ruota
  le immagini e ne imposta una come sfondo, quando sono selezionate.
- Ctrl+L permette di scrivere o incollare un percorso. Ctrl+F cerca nella cartella e in tutto quello che contiene mentre scrivi, e tre menu restringono per
  tipo, data e dimensione.
- La pagina iniziale ha le tue cartelle, i dischi e quanto sono pieni, i file usati di recente e le cartelle usate spesso.
- La colonna a sinistra ha tutto quello che c'è in Esplora file e si apre ad albero. Trascinaci le cartelle per aggiungerle o riordinarle, e toglile con il
  tasto destro. Le chiavette USB compaiono e spariscono da sole.
- Nel cestino due pulsanti lo svuotano o rimettono tutto al suo posto. F5, o il pulsante accanto alle frecce, ricarica la cartella.
- La finestra ha le schede: Ctrl+T ne apre una, Ctrl+Tab passa alla successiva, il tasto centrale le chiude, Ctrl+Maiusc+T riapre l'ultima chiusa. Si possono
  trascinare in un altro ordine o fuori, in una finestra propria.
- La barra spaziatrice mostra un file in grande senza aprirlo: immagini da ingrandire, testi e PDF da leggere fino in fondo, film e musica. Le frecce passano
  al successivo.
- Copiare, spostare ed eliminare hanno una finestra propria, con velocità, tempo rimasto e il file in corso. Si può mettere in pausa e riprendere, e più operazioni
  stanno insieme.
- È lì che Smooth chiede prima di eliminare per sempre o svuotare il cestino, e quando un file con lo stesso nome esiste già, con i due a confronto. Quello che non è
  riuscito viene detto alla fine, con il motivo, e si può riprovare.
- *Estrai tutto* estrae subito in una cartella accanto all'archivio, senza procedura guidata.
- Tutto funziona anche senza mouse, e i lettori di schermo possono leggere e premere ogni cosa.
- Il tasto destro apre un menu di vetro, con taglia, copia, rinomina, condividi ed elimina in alto. Può aprirsi anche sul desktop e in Esplora file:
  *Impostazioni → Generali → Menu di Smooth sul tasto destro*.

### Migliorato

- Nella pillola ci sono anche i lettori che a Windows non dicono cosa suonano: mpv prima della 0.39, VLC, MPC-HC, foobar2000, PotPlayer e altri. Titolo e pulsanti
  funzionano, copertina e artista vengono dal file. Manca solo la posizione nel brano.
- La finestra delle cartelle si ingrandisce, si riduce e torna con un unico movimento fluido, senza perdere il vetro e senza strisce bianche.
- Anche il primo avvio chiede delle cartelle e del tasto destro.
- Il vetro della barra non cambia più colore quando sopra si apre una scheda.
- Quello che sta sotto il puntatore nella barra è tondo come la barra, e la luce scivola da un'icona all'altra senza spegnersi.
- Quello che aggiungi alla barra di Windows arriva anche su questa, pure dopo che ne hai cambiato l'ordine. Quello che hai tolto qui resta tolto.
- Le impostazioni si possono spostare, trascinandole da un punto senza pulsanti. Restano lì fino al prossimo avvio di Smooth.
- Le anteprime sopra la barra hanno la forma delle loro finestre, senza bordo intorno.
- I suggerimenti hanno un'ombra piccola e morbida, e la fascia scura sotto la barra non c'è più.
- Il colore segue uno sfondo animato (Wallpaper Engine e simili) in circa un secondo, invece che in un minuto, e sfuma dal vecchio al nuovo.
- Quello che sta sotto il puntatore è illuminato da una luce tenue del tuo colore che si muove con lui, invece di diventare grigio.
