# Cartelle, pezzo 1: la finestra vera — piano di lavoro

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:subagent-driven-development (recommended) or superpowers:executing-plans to implement this plan task-by-task. Steps use checkbox (`- [ ]`) syntax for tracking.

**Goal:** una finestra di Smooth per sfogliare le cartelle, che si apre al posto di Esplora file quando è Smooth, Win+E o il pulsante della barra ad aprirne una.

**Architecture:** `smooth.exe --files` è un processo a parte, uno per finestra. La cornice è una `Surface` di Smooth (`What::Files`) grande come la finestra; l'elenco è `IExplorerBrowser`, finestra figlia sopra al suo riquadro. Barra e finestre si parlano con messaggi di Windows registrati.

**Tech Stack:** Rust, `windows` 0.62.2, i crate del progetto. Nessuna dipendenza nuova.

**Spec:** `docs/superpowers/specs/2026-12-25-cartelle-design.md`. Prove da cui copiare le chiamate a Windows: `%LOCALAPPDATA%\Smooth-backup-0.4.1\cartelle-prova` (`src/main.rs` modo trasparente, `vetro/src/main.rs` cornice con `compose`, `aspetto.png` e `aspetto-chiaro.png` l'aspetto da raggiungere).

## Global Constraints

- I file li tocca solo Windows: mai `std::fs` per copiare, spostare, eliminare, rinominare o creare file dell'utente.
- Niente gira da fermo: nessun timer periodico nella finestra.
- Niente attese nell'interfaccia: dischi di rete e controlli su percorsi vanno su `util::thread`.
- Funzioni non documentate solo con riserva: se mancano, modo pieno; mai testo scuro su scuro.
- Logica senza Windows in `core`, con test. `unsafe` solo in `platform`, `compose` e nei file di finestra di `shell`.
- Testi con `tr("…")`, una riga in `pl.txt` e una in `it.txt`.
- Nessuna dipendenza nuova; `windows` resta `=0.62.2`.
- Prove su file veri solo in una cartella temporanea creata apposta.
- Prima di ogni commit: `cargo test --workspace --locked`, `cargo clippy --workspace --all-targets --locked` con `RUSTFLAGS=-Dwarnings`, `cargo fmt --all --check`. Commit in inglese, sul ramo `la-mia-versione`, mai pubblicati.
- Le copie di prova si aprono sul secondo schermo e senza prendere la tastiera.

## Review Focus

1. La cartella aperta sparisce (chiavetta tolta, cartella eliminata): la finestra va alla prima cartella sopra che esiste, o a "Questo PC". → Task 2
2. `--files "C:\"` arriva come `C:"` per le regole di Windows sulle virgolette: deve aprire `C:\`. → Task 1
3. Cartella senza permessi o percorso inesistente all'avvio: finestra su "Questo PC", mai vuota né chiusa. → Task 2
4. La posizione ricordata sta su uno schermo che non c'è più: la finestra si apre su uno che c'è. → Task 1
5. Un archivio `.zip` o un collegamento a una cartella aperti da Smooth: continuano ad aprirsi con il loro programma, senza errori. → Task 6

## File

| File | Compito |
|---|---|
| `core/src/files.rs` (nuovo) | destinazione, misure, percorso visibile, stato, posizione, preferenze |
| `platform/src/folder.rs` (nuovo) | l'elenco di Windows: aprire, andare, vista, avvisi, operazioni in corso |
| `platform/src/backdrop.rs` (nuovo) | vetro di Windows e tema scuro degli elenchi, con risposta "non c'è" |
| `shell/src/views/files.rs` (nuovo) | la cornice come vista |
| `shell/src/files.rs` (nuovo) | il processo: finestra, ciclo, messaggi, e le funzioni con cui la barra lo chiama |
| `compose/src/glass.rs` | `Backdrop::Behind`: nessuno sfondo né tinta, c'è già quello della finestra |
| `core/config.rs`, `core/tasks.rs`, `platform/keys.rs`, `platform/apps.rs`, `shell/{main,state,acts,app,install,update,render}.rs`, `views/{mod,settings}.rs` | collegamenti |

---

### Task 1: le decisioni, in `core`

**Files:** Create `crates/core/src/files.rs` (con i test in fondo); Modify `crates/core/src/lib.rs`, `pl.txt`, `it.txt`

**Interfaces — Produces:**
```rust
pub const ID: &str = "Smooth.Files";
pub enum Target { ThisPc, Folder(String), Select(String) }           // Clone, Debug, PartialEq
pub fn target(args: &[String]) -> Target;                            // ciò che segue `--files`
pub struct Parts { pub side: Option<Rect>, pub card: Rect, pub list: Rect }
pub fn parts(w: f32, h: f32) -> Parts;
pub fn first_shown(widths: &[f32], gap: f32, room: f32) -> usize;    // primo pezzo del percorso che si vede
pub fn status(items: u32, selected: u32) -> String;
pub struct Prefs { pub details: bool, pub icon: u32, pub place: Option<[i32; 4]>, pub full: bool } // serde(default); x, y, w, h
pub fn placed(p: &Prefs, screens: &[[i32; 4]], here: usize) -> [i32; 4];
```

- [ ] **Step 1: test che falliscono**
```rust
#[test] fn where_to_go() {
    let t = |a: &[&str]| target(&a.iter().map(|s| s.to_string()).collect::<Vec<_>>());
    assert_eq!(t(&[]), Target::ThisPc);
    assert_eq!(t(&[r"D:\A b\ż #1"]), Target::Folder(r"D:\A b\ż #1".into()));
    assert_eq!(t(&["C:\""]), Target::Folder(r"C:\".into()));      // `"C:\"` dopo le regole di Windows
    assert_eq!(t(&["C:"]), Target::Folder(r"C:\".into()));
    assert_eq!(t(&["--select", r"C:\a\b.txt"]), Target::Select(r"C:\a\b.txt".into()));
    assert_eq!(t(&["--select"]), Target::ThisPc);
}
#[test] fn the_parts_of_the_window() {
    let p = parts(1180.0, 740.0);
    assert_eq!(p.side, Some(rect(12.0, 56.0, 214.0, 672.0)));
    assert_eq!(p.card, rect(238.0, 56.0, 930.0, 646.0));
    assert_eq!(p.list, rect(246.0, 64.0, 914.0, 630.0));
    let small = parts(640.0, 420.0);                              // sotto 720 la colonna si nasconde
    assert_eq!((small.side, small.card.x), (None, 12.0));
}
#[test] fn the_end_of_a_long_path_is_seen() {
    assert_eq!(first_shown(&[50.0, 50.0, 50.0], 16.0, 200.0), 0);
    assert_eq!(first_shown(&[50.0, 50.0, 50.0], 16.0, 120.0), 1);
    assert_eq!(first_shown(&[50.0, 500.0], 16.0, 120.0), 1);      // l'ultimo c'è sempre
    assert_eq!(first_shown(&[], 16.0, 120.0), 0);
}
#[test] fn a_window_is_never_off_screen() {
    let two = [[0, 0, 1920, 1080], [1920, 0, 1920, 1080]];
    let at = |place| placed(&Prefs { place, ..Default::default() }, &two, 0);
    assert_eq!(at(None), [370, 170, 1180, 740]);
    assert_eq!(at(Some([2000, 100, 900, 600])), [2000, 100, 900, 600]);
    assert_eq!(at(Some([5000, 100, 900, 600])), [510, 240, 900, 600]);   // stessa misura, al centro di `here`
    assert_eq!(at(Some([10, 10, 5000, 5000])), [0, 0, 1920, 1080]);
}
```
  E `what_the_foot_says`: in inglese `"16 items, 2 selected"`, `"1 item"`; in italiano `"16 elementi, 2 selezionati"`, `"1 elemento, 1 selezionato"`.
- [ ] **Step 2:** `cargo test -p smooth-core files` → non compila.
- [ ] **Step 3:** scrivere le funzioni. `Prefs::default()`: `details: false, icon: 80`. "Fuori schermo" vuol dire meno di 100×40 pixel visibili della striscia in alto.
- [ ] **Step 4:** `cargo test -p smooth-core files` → passano.
- [ ] **Step 5:** commit `Decide what a window for folders shows, and where`.

### Task 2: l'elenco di Windows, in `platform`

**Files:** Create `crates/platform/src/folder.rs`, `crates/platform/src/backdrop.rs`; Modify `crates/platform/src/lib.rs`

**Interfaces — Consumes:** `core::files::Target`. **Produces:**
```rust
// folder.rs
pub enum News { Moved, Changed }                                     // altra cartella; altro contenuto o selezione
pub struct Step { pub name: String, pub path: String }               // path: nome che la shell sa riaprire
pub struct Folder;                                                   // un IExplorerBrowser e i suoi avvisi
impl Folder {
    pub fn new(parent: isize, r: [i32; 4], dark: bool, tell: impl Fn(News) + 'static) -> Result<Folder>;
    pub fn go(&self, t: &Target);      pub fn go_to(&self, path: &str);
    pub fn back(&self);  pub fn forward(&self);  pub fn up(&self);
    pub fn trail(&self) -> Vec<Step>;  pub fn counts(&self) -> (u32, u32);
    pub fn place(&self, r: [i32; 4]);  pub fn view(&self, details: bool, icon: u32);
    pub fn key(&self, m: &MSG) -> bool;                              // true: l'elenco l'ha usato
    pub fn close(self);
}
pub struct Work;                                                     // operazioni sui file avviate da questo processo
impl Work { pub fn watch() -> Work; pub fn wait(self); }             // `wait` torna quando sono finite tutte
// backdrop.rs
pub fn acrylic(h: isize, tint: Option<Color>) -> bool;               // None lo toglie; false: Windows non ce l'ha
pub fn dark_lists(on: bool) -> bool;                                 // false: resta il tema chiaro
```

- [ ] **Step 1:** test `#[ignore]` `a_real_folder` in `folder.rs` (richiede un desktop): crea in `temp_dir()` una cartella con `sub/`, `a.txt`, `b.txt`; apre `Folder` in una finestra nascosta e, facendo girare i messaggi per al massimo 5 s, controlla: dopo `go(Folder)` `counts() == (3, 0)` e l'ultimo `trail()` ha il nome giusto; dopo `go(Select(a.txt))` `counts() == (3, 1)`; dopo `go_to(sub)` e `back()` si è di nuovo nella prima; dopo aver tolto la cartella mentre è aperta `trail()` finisce nella cartella sopra; `go(Folder("Z:\\non-esiste"))` su un elenco nuovo finisce in "Questo PC".
- [ ] **Step 2:** `cargo test -p smooth-platform --locked a_real_folder -- --ignored` → non compila.
- [ ] **Step 3:** scrivere `backdrop.rs` e `folder.rs` partendo dalla prova. In più rispetto alla prova: gli avvisi di contenuto e selezione arrivano da `DShellFolderViewEvents` (punto di connessione dell'oggetto `SVGIO_BACKGROUND`), non da un timer; vista e icone si reimpostano a ogni arrivo; se una cartella non si apre si prova quella sopra, fino a "Questo PC".
- [ ] **Step 4:** `Work`: `SHSetInstanceExplorer` con un oggetto contato, che le operazioni della shell tengono vivo; `wait` fa girare i messaggi finché resta solo il nostro riferimento. Test `#[ignore]` `a_copy_outlives_its_window`: file di 2 GB in una cartella temporanea, copiato con il comando `copy`/`paste` dell'elenco, `Folder::close` subito dopo l'inizio, `wait`, poi grandezza uguale all'originale. Se il conteggio non lo trattiene, usare in `wait` la presenza di finestre `OperationStatusWindow` del nostro processo, e scriverlo in un commento.
- [ ] **Step 5:** tutti e due i test con `--ignored` → passano; la cartella temporanea viene tolta.
- [ ] **Step 6:** commit `Host the file list of Windows`.

### Task 3: la cornice, come vista

**Files:** Create `crates/shell/src/views/files.rs`; Modify `compose/src/glass.rs` (`Backdrop`), `shell/src/state.rs` (`What`, `Act`, `State`), `views/mod.rs`, `render.rs`, `ui.rs` (icone mancanti in `g`), `pl.txt`, `it.txt`

**Interfaces — Consumes:** Task 1. **Produces:**
```rust
// state.rs
What::Files
Act::Files(FilesAct)
pub enum FilesAct { Back, Forward, Up, Crumb(usize), Place(String), Details(bool), Explorer, Min, Max, Close }
pub struct FilesView { pub trail: Vec<String>, pub here: String, pub count: u32, pub selected: u32, pub details: bool,
    pub places: Vec<(String, char, String)>, pub remote: Vec<char>, pub solid: bool, pub full: bool }   // nome, icona, percorso
State { pub files: FilesView, .. }        // i dischi fissi restano in `stats.disks`
```

- [ ] **Step 1:** test in `views/files.rs`: con lo stato dimostrativo la vista ha gli spot Back, Forward, Up, un `Crumb` per pezzo visibile, un `Place` per posto e per disco, Details(false/true), Explorer, Min, Max, Close; nessuno spot tocca `parts(w, h).list`; ognuno ha un'etichetta non vuota; a 640×420 non ci sono `Place`.
- [ ] **Step 2:** test → non compila.
- [ ] **Step 3:** disegnare la vista. Raggio 14; voce attuale con `pal.slab()`, dischi con la barra già usata nella scheda dei dischi. Riquadro dell'elenco: trasparente, luce uguale a quella dell'elenco (#191919 sommato, bianco a 0,105 nella prova); pieno, `#191919` o bianco. La parte in alto senza spot serve a trascinare la finestra. "Apri in Esplora file" è un pulsante in basso, prima delle due viste.
- [ ] **Step 4:** `Backdrop::Behind` in `Glass::style`: sfondo, tinta e ombra invisibili.
- [ ] **Step 5:** `render.rs`: viste `files` e `files-solid`, con file finti al posto dell'elenco. Test → passano.
- [ ] **Step 6:** immagini scura, chiara, `pl`, `it`: confronto con `aspetto.png` e `aspetto-chiaro.png`; nessun testo tagliato.
- [ ] **Step 7:** commit `Draw the frame of the window for folders`.

### Task 4: la finestra

**Files:** Create `crates/shell/src/files.rs`; Modify `crates/shell/src/main.rs` (opzione `--files`, `HELP`)

**Interfaces — Consumes:** Task 1–3, `Surface`, `Cx`, `store::{load, save}`. **Produces:** `pub fn run(args: &[String]) -> windows::core::Result<()>`; classe di finestra `SmoothFiles`; preferenze in `files.json` nella cartella dei dati, scritte solo da queste finestre.

- [ ] **Step 1:** processo: `OleInitialize`, coda del dispatcher, `Gfx`, configurazione letta e mai scritta, lingua, tema e colore come `App::look`; con `--accent=rrggbb` quel colore, altrimenti quello scelto o quello dello sfondo calcolato su un thread.
- [ ] **Step 2:** finestra: bordi, angoli e ingrandimento come nella prova; `PKEY_AppUserModel_ID` = `files::ID` sulla finestra; titolo = nome della cartella; icona di cartella; posizione da `placed`, salvata alla chiusura; scala per schermo.
- [ ] **Step 3:** cornice: una `Surface` grande come la finestra, `DesktopWindowTarget` non in primo piano. Modo trasparente se scuro, trasparenza accesa e `acrylic` e `dark_lists` riescono; altrimenti modo pieno con `Backdrop::Live`, o `Solid` senza trasparenza o con contrasto elevato. Cambio di tema: si ricrea il contenuto sulla stessa cartella.
- [ ] **Step 4:** comandi: clic sugli spot, Alt+Sinistra/Destra/Su, Backspace, Ctrl+N, tasti laterali del mouse; tutto il resto prima a `Folder::key`. Mentre si scrive un nome, Backspace è dell'elenco.
- [ ] **Step 5:** dischi e spazio libero letti su un thread all'apertura e a ogni ritorno in primo piano. Alla chiusura: finestra nascosta, `Work::wait`, fine.
- [ ] **Step 6:** prova vera sul secondo schermo, tema scuro e chiaro, con immagini: apertura, cambio cartella, due viste, ridimensionamento, ingrandimento, affiancamento, menu del tasto destro. In una cartella temporanea: copia, incolla, rinomina, elimina, Ctrl+Z, trascinamento.
- [ ] **Step 7:** commit `Open folders in a window of our own`.

### Task 5: barra e finestre si parlano

**Files:** Modify `crates/shell/src/files.rs`, `app.rs` (`look`)

**Interfaces — Produces:**
```rust
pub fn open(t: &Target, accent: Color);   // porta avanti la finestra che mostra già quella cartella, o ne avvia una
pub fn tell_look(accent: Color);          // a tutte le finestre: colore nuovo
pub fn leave() -> bool;                   // chiede a tutte di chiudersi; true se entro 5 s non resta nessun processo
pub fn renew();                           // a tutte: riapriti con il programma nuovo sulla stessa cartella
```

- [ ] **Step 1:** messaggio registrato `SmoothFilesCall` per colore, chiusura e rinnovo; `WM_COPYDATA` per "mostri questa cartella?", con `SendMessageTimeoutW` di 200 ms, così una finestra ferma non blocca nessuno. Prima di chiedere si concede il primo piano (`AllowSetForegroundWindow`).
- [ ] **Step 2:** `renew`: ogni finestra avvia `smooth.exe --files <cartella>` dal percorso originale del programma e si chiude.
- [ ] **Step 3:** prova vera: due richieste sulla stessa cartella → una finestra; su due cartelle → due; colore cambiato in Smooth → cambia in quelle aperte; `leave()` durante una copia → `false`, e la copia finisce.
- [ ] **Step 4:** commit `Let the bar and the folder windows talk`.

### Task 6: Smooth, Win+E e il pulsante della barra

**Files:** Modify `core/config.rs`, `core/tasks.rs`, `platform/keys.rs`, `platform/apps.rs` (`write_link`), `shell/{acts,app,input,install,state}.rs`, `views/settings.rs`, `pl.txt`, `it.txt`

**Interfaces — Consumes:** Task 5. **Produces:** `Config.files: Files { pub ours: bool }` (predefinito `false` fino al pezzo 4); `On.files`, `Key::Files`; `tasks::folder_button(ours: bool, pins: &[String]) -> &'static str`; `write_link(.., id: Option<&str>, icon: Option<(&str, i32)>)`.

- [ ] **Step 1:** test che falliscono:
  - `keys.rs` `win_e_opens_our_folders`: con `files: true`, Win+E dà `Key::Files`, viene ingoiato e non apre Start al rilascio; con `files: false` o con Maiusc, Ctrl o Alt premuti resta a Windows (il test esistente `windows_shortcuts_stay_with_windows` usa `files: false`).
  - `tasks.rs` `whose_button_folders_use`: spento → `ID`; acceso → `EXPLORER`; acceso con `ID` fissato → `ID`.
  - `config.rs`: un file senza `[files]` si legge, con `ours == false`.
- [ ] **Step 2:** scrivere il minimo; test → passano.
- [ ] **Step 3:** con l'opzione accesa: `Act::Url` di una cartella vera (`is_dir`, controllato sul thread `open`) → `files::open(Folder)`; `.zip`, collegamenti e tutto il resto come ora. `Act::Reveal` → `Select`. `launch` di `EXPLORER` → `ThisPc`; "Apri come amministratore" resta a Windows. `Key::Files` → `ThisPc`. Le finestre con `ID` stanno sotto `folder_button`, quindi un clic sul pulsante porta avanti quella aperta.
- [ ] **Step 4:** Impostazioni, Generale: "Open folders with Smooth" / "Apri le cartelle con Smooth", sotto "Win+E and File Explorer on the bar too" / "Anche Win+E ed Esplora file sulla barra". Accenderla crea il collegamento "Cartelle" nel menu Start (`--files`, `ID`, icona di cartella di `imageres.dll`), spegnerla lo toglie.
- [ ] **Step 5:** immagini delle Impostazioni in `it` e `pl`. Prova vera in una copia di prova: cartella dalla ricerca, "Mostra nella cartella", disco, pulsante; un `.zip` si apre come prima; con l'opzione spenta tutto va in Esplora file. Win+E si prova sulla copia installata, con l'utente.
- [ ] **Step 6:** commit `Open folders with Smooth, from Win+E and the bar too`.

### Task 7: installare, aggiornare e togliere senza rompere niente

**Files:** Modify `crates/shell/src/install.rs`, `update.rs`, `pl.txt`, `it.txt`

- [ ] **Step 1:** `install::stop` e `uninstall` chiamano `files::leave()` prima di aspettare il file. Se una copia è in corso: "Files are still being copied. Try again when that is done." / "È ancora in corso una copia di file. Riprova quando è finita.", e non si tocca niente. La disinstallazione controlla **prima** di togliere barra e impostazioni, e toglie anche il collegamento "Cartelle".
- [ ] **Step 2:** `hand_over`: solo quando la versione nuova è partita bene, `files::renew()`.
- [ ] **Step 3:** `replace`: se `smooth.old.exe` è ancora in uso, lo stesso messaggio invece dell'errore di Windows. Test `an_old_copy_in_use_is_said`: `old` tenuto aperto senza condivisione → `Err` con quel testo, e `exe` intatto.
- [ ] **Step 4:** prova vera con programmi copiati in una cartella temporanea e `SMOOTH_HOME` di prova: finestra aperta e sostituzione del programma → la finestra torna sulla stessa cartella; durante una copia → messaggio e copia intera. Mai con l'installazione dell'utente.
- [ ] **Step 5:** commit `Update and remove Smooth while folders are open`.

### Task 8: misure, documenti, consegna

**Files:** Modify `docs/DESIGN.md`, `README.md`, `CHANGELOG.md`

- [ ] **Step 1:** misurare su una cartella locale di 300 file, media di 10 aperture: finestra visibile (traguardo 0,3 s), file visibili (0,5 s), memoria; 30 s da ferma: processore a 0. Se un traguardo manca, trovare la parte lenta e correggerla, o riferire il numero vero.
- [ ] **Step 2:** `DESIGN.md`: un capitolo breve con i due modi del vetro e il perché, un processo per finestra, chi tocca i file, `files.json`. README e CHANGELOG: due righe per chi usa Smooth.
- [ ] **Step 3:** controlli completi, build `fast`, installazione quando l'utente non è in partita, `files.ours` accesa solo nella sua configurazione (copia di riserva prima, resto del file invariato).
- [ ] **Step 4:** l'utente prova: Win+E, pulsante, ricerca, copia e trascinamento. Solo dopo il suo sì si passa al pezzo 2.
- [ ] **Step 5:** commit `Describe the window for folders`.
