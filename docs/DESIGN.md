# How Smooth works

This is the map: what the parts are, which rules hold them together, and the reasons that cannot be read from the code.

## Rules

1. **The taskbar can always be brought back.** Everything that touches it is written so that the program may die on the next line.
2. **Nothing runs when nothing happens.** The program sleeps in `GetMessageW`. There are no frames, no polling for things that can
   announce themselves, and what must be polled (processor load, for example) is polled only while it is on screen.
3. **What moves is moved by the compositor.** The program says where things should end up; Windows' own compositor gets them
   there, on its own thread and at the refresh rate of each screen. A busy program does not make a movement stutter.
4. **What can be decided without Windows is decided in `core`** and has tests.
5. **No guest code in other programs.** No injection, no hooks inside other processes, no changed system files.

## Crates

```
motion   springs; no dependencies            ┐
shapes   colours, palettes, rectangles       ├ MIT or Apache-2.0, usable on their own
compose  glass, text, small moving parts     ┘
core     settings, dates, search, parsers, which button belongs to which window
platform windows, keys, sound, media, network, notifications, taskbar, tray
shell    state, views, input, and the loop that ties them together
```

`compose` knows nothing about the shell, `platform` draws nothing, and `core` has no Windows in it.

## One screen

Each monitor has a pair of windows covering all of it:

- the **showing** window has no redirection bitmap, holds the tree of visuals and lets every click through;
- the **input** window is invisible and has a region cut to the islands and panels, so clicks elsewhere reach whatever is below.

One pair per screen, however many islands there are, is what makes a pill able to grow into a panel without any window being
resized. With *Floating panels* enabled, the same pair draws the panel separately and leaves the islands in place.
Neither window ever takes part in Alt+Tab, Win+Tab or “show desktop”.

Above the painted content come live window pictures from the window manager (`compose/thumbs.rs`).

## Glass

A `Glass` is a backdrop, a tint, a rim, a shadow and content. All of them are tied by expressions to **five numbers in one property
set**: x, y, width, height, corner radius. The springs run on those numbers. The parts cannot drift apart while the shape
changes, because none of them has a size of its own.

Three backdrops: *live* (blurred windows behind, from the host backdrop brush), *wallpaper* (a blurred picture painted once, the
cheapest that still looks like glass) and *solid* (also used when Windows is told to show no transparency).

A live wallpaper does not announce that it is another one. While there is one and the bar is seen, a strip along its upper edge is read twice a
second; only when that has changed is all of it read, and at most twice a minute if it keeps changing like a film (`wallpaper::Watch`).

The live backdrop shows what is behind the *window*, never the glass below in the same window. So a menu, which opens over panels, has a second
blur between backdrop and tint that takes care of those (`Glass::over`). Windows blurs only the box around everything that shows it, and what is
outside does not bleed in. With the bar alone that box is as low as the bar, with a card above it is not, and the colour of the bar would jump. So
each glass has a sheet of the same blur around it, too faint to be seen (`Glass::around`).

## Movement

`motion` describes springs by angular frequency and damping, and keeps an exact model of each one that runs. When a movement is
interrupted, the model supplies the position and the velocity at that moment and the next spring starts from there. This avoids asking
the compositor, whose answer would be a frame old.

Measured, because the documentation says otherwise: what the Windows spring animation calls `Period` is `1/ω`, not the time of one
oscillation.

Three things move on layers of their own, so that they never have to know about each other:

- An island sits in a *carrier* (`compose/play.rs`) that takes it over the edge of the screen and back. All islands set out from the pointer: the delay grows
  with the distance to it, and what is close starts smaller and is damped less, so it swings further. That is why the bar looks fullest where the
  pointer is. A carrier that is called back halfway turns around where it is.
- An app icon is two visuals. The outer one glides along the bar and grows under the pointer, by an expression; the inner one is squashed by a click
  and hops.
- The highlight of a button is squeezed, and a round light clipped to the button spreads from the click. It is thrown away afterwards.

To put a moving value somewhere *at once*, start an animation of a millisecond (`glass::put`). Stopping the old one and setting the value looks right
and is wrong now and then: the compositor skips a value it believes to be there already, and does not know where an animation has left it.
For the same reason a spring from a value to the same value is not started at all.

If Windows is set to show no animations, values jump and only short fades remain.

## Painting

A view is a function `fn(&mut Ui)`. It draws itself and, in the same pass, records what it is made of: clickable spots with their action and
accessible name, and things that must move (progress, wave, caret, running text). The record is then used for hit
testing, keyboard focus, hover frames and screen readers. There is no tree of widgets that could disagree with the picture.

Everything that changes has a topic (a bit). A message sets bits, and a surface repaints if it cares about one of them. Long lists are
painted in strips, only near what is visible.

Direct2D draws into composition surfaces. The device is WARP, Windows' software rasteriser: the pictures are small and
rarely change, and on the computer this was written on the driver of a hardware device alone took the program from 31 to 110 MB. The blur, the springs and the blending are done by
the compositor on the graphics card either way. The device can be lost at any time, so everything on it can be rebuilt.

Icons are taken straight from the files they are in. The usual way, `IShellItemImageFactory`, leaves every icon it has touched in a list of the shell's, at
256×256 and for as long as the process lives, which made 48 MB for some 230 apps.
A program with no icon in its file is asked for the one its window shows.

## The loop

```
wait → window procedures write events into a queue → events and messages from
threads change the state and set topics → repaint what cares → publish names
for screen readers → wait
```

A window procedure only writes down what happened. Nothing re-enters the program halfway through a change, which is what makes one
mutable `App` possible without locks.

Four things learned the hard way:

- wait in `GetMessageW` with a timer, not in `MsgWaitForMultipleObjects`: the compositor sends out changes from inside `GetMessageW`;
- `GetMessageW` handles *sent* messages without returning, so an event written down there is followed by a posted one;
- the dispatcher queue controller must live as long as its thread;
- do not touch the compositor in a tick that changes nothing, because every touch makes it draw a frame.

Slow work (files, network, icons, sound, media) lives on other threads and answers with messages.

## Keys

The low-level keyboard hook has a thread to itself and only runs a small state machine (`platform/keys.rs`, tested key by key). If the hook did
not return within the time Windows allows, it would be removed without notice, so nothing else may happen there. The machine also compares
its idea of the held keys with the real one, since key releases disappear behind the lock screen and administrator prompts. And a release always
goes where its press went: if Windows saw Ctrl go down and not come up, it would stay down for every program.

During a full-screen game only the Windows key and its shortcuts stay ours, or the Start of Windows would open over it. Alt+Tab, the volume keys
and Win+V go to Windows until the game is over.

The hook hears nothing while a program that runs as administrator is in front, but a hotkey is heard. So only then the Windows key is one, and when it goes down
an invisible window of ours takes the keyboard (`stand_in`). From there on the hook hears everything, the release too, and the Start of Windows does not
open. A key that is not for us gives the keyboard back first. Should Windows refuse any of this, its Start opens; everybody is told which window comes to
the front, so then it is closed and ours takes its place (`shell/start.rs`).

Not everything that changes the volume is a key. A gesture on the touchpad goes straight to Explorer, which shows its bubble. When that window
appears and the volume changes at the same moment, the window is hidden and the pill speaks instead (`core/bubble.rs`). One without the other is
somebody else's business: a program that sets the volume by itself, or the brightness, which has the same window.

## Handing on the keyboard

Start needs the keyboard, so its window is the one in front when something is launched from it. Windows lets a program we start take over from there,
but takes that right back at the next key, and the release of Enter is one. A browser that is running already never had it. The new window would then
lie on top without the keyboard. So whoever starts something says so (`App::expect`), and the first window that is new, or that flashes because it may
not come forward, is brought to the front by us. If the keyboard has moved on in the meantime, nothing happens. If no window comes, the keyboard
goes back to where it was before Start.

## What was copied

`core/stash.rs` keeps the list, `shell/clips.rs` does everything with it. Pictures are saved the way they were copied, each in a folder
of its own, so that the file can have a name that says something wherever it is dragged to. The folder is named after the
picture, so the same one is never there twice. There is room for 60 pictures and 150 other things; what is kept for good does not count.

Pasting is a short wait rather than an action. The thing goes on the clipboard, the window from before gets the keyboard back, and Ctrl+V is only
pressed once that window has had it for a moment and *every key is up*. An Enter still held down would repeat in the other window, and in a chat that
sends the message. If the window does not come, or runs as administrator, it stays with copying, and the pill says so.

A picture counts as a screenshot if it comes from a program that takes them, or right after the keys for one. It then flies from
the pointer to its place in the pill. While the editor of the Snipping Tool is in front, each stroke copies the picture again;
only the last version is worth keeping, so it replaces the one before.

Something dragged from another program tells the bar where it is (`shell/drop.rs`). Held over an app for half a second, it brings the window up it may be
meant for (`App::held`); with several windows their pictures come first, and work the same way.

Windows runs a drag in a loop of its own until the button is let go. That loop has a thread for itself (`shell/take.rs`), which borrows the state of the
mouse from ours, or the bar would stand still for as long. Only copying is offered, so no program can take the file out of the list.
The picture on the pointer is ours: Windows draws one only over programs that ask for it, and none on the way there. It leans back from the way it
goes, and a screenshot that nobody took flies back into the pill.

## Taskbar

1. `hide` writes the current state of the taskbar to `taskbar.txt`, then sets it to hide itself and hides its windows. While the file
   exists there is something to put back.
2. The guard process waits for the main one to end, for whatever reason, and puts it back. It is started by an intermediate process that ends at once,
   so it does not belong to the process tree of the main one and “End process tree” does not reach it.
   If Explorer is down at that moment, the guard keeps trying for ten minutes.
3. If both die, the next start (or `smooth --restore`) finds the file.
4. If Explorer restarts, it broadcasts `TaskbarCreated`. The new taskbar is hidden again.

Whoever asks Explorer for something waits for its answer. That is what the thread `taskbar` is for: the interface only ever leaves a
request there and goes on, even if Explorer never answers. On the way out it waits two seconds, and leaves the rest to the guard.

The bar reserves its strip as an ordinary app bar, so maximised windows end above it. A bar that hides by itself reserves nothing.
When our tray host forwards an app bar message to Explorer, it re-allocates the shared `APPBARDATA` block for Explorer's process and
copies Explorer's updated rectangle back, so in-process, elevated, and third-party app bars work without spawning helper processes.

## Hiding

What a screen shows of the bar is one of four things (`Side` in `shell/overlay.rs`): all of it, only the pill, only a panel in the middle
of the screen, or nothing. A pure function decides, from whether the bar is unwanted there (a full-screen window, the setting, a window that
reaches it), whether the pointer called it back, whether something of it is open, and whether the pill has something to say.

- The pill and the apps are in the middle of the screen, what comes before them in `bar.order` is at its left end and the rest at the right one.
  A pill that comes out alone takes the middle itself, and slides to its place in the row
  if the rest of the bar follows.
- With nothing to show, the window is hidden too, so the system can hand the screen to a video or a game directly.
- The input window keeps a thread of two pixels along the edge. Touching it lights up the place at once, and 30 ms later the bar comes out
  from there. It leaves once the pointer is 80 units away.
- What is full screen has the edge to itself, without the thread. A video has buttons down there, and in many games the pointer wanders about
  unseen while the mouse turns the view.
- The space between an island and the edge belongs to the island. The pointer that called the bar is right there, so it already points at something,
  and the edge is easy to hit.
- To notice windows that come close, Smooth listens to the end of every move, and to changes of place only from the thread of the window in
  front: listened to globally, they are reported for everything that moves, the pointer included. A look every two seconds catches the rest.

## Moving windows

A preview dragged out of the bar becomes a card of its own (`Overlay::haul`). It follows the pointer without a spring, on every
screen it touches, so between two screens each shows its part. The outline is where the window will go; no outline means that
letting go changes nothing: over the bar, over the place the preview came from, or on the same screen for a maximised window.

`wins::landing` works that out from the window as it is now, and `wins::move_to` does it. An ordinary window keeps its size,
corrected for the scale of the other screen, and its invisible edges do not count. A maximised one has to be restored first:
Windows keeps it on its screen otherwise. Everything is posted, never sent, so a program that hangs cannot take the bar with it.

The live picture is moved, not registered again, or it would blink with every step of the mouse.

## Folders

With *Open folders with Smooth*, folders open in a window of ours (`shell/files.rs`) instead of Explorer's. The list in it is the one of
Windows (`IExplorerBrowser`, `platform/folder.rs`), and only Windows touches the files: copying, deleting, undoing and questions are all its
own. Ours is what lies around it. What lies between Smooth and Explorer goes through `files::open`: Win+E, the button on the bar, search, “Show in
folder”. If our window breaks down while it starts, `open` shows the folder in Explorer.

With *Also from other programs*, folders that anybody opens come to us (`install::everywhere`). While Smooth runs, the commands `open` and `explore` of
`Folder` in the user's part of the registry are `smooth --open "%1"`. When Smooth quits or is removed they are deleted, and commands that somebody else has put
there are never touched. Explorer started by its name never asks for them: it stays what it is for programs that do that, and `--open` can hand it what is no
folder of files, such as the Control Panel, without going round in circles. “Show in folder” asks Windows, which opens the folder and then looks for its
window among those in `IShellWindows` for up to 20 seconds. So the list that is in front is in there too (`platform/known.rs`), and Windows selects the file in it.
The list itself would also open a folder with the new command, in one more window. `step_in` in `platform/folder.rs` goes there instead.

Every window is a process, `smooth --files <folder>`. A copy that was begun there does not depend on the bar, nor on another window. When the window
closes, the process hides and stays until everything it began is done, and at least ten seconds, because Windows does not say when it starts something.

The bar speaks to these windows with messages. `WM_COPYDATA` asks “do you show this folder?”, so that the same folder does not open twice; the
registered message `SmoothFilesCall` brings new colours, asks to close, or to open again with the program that is there after an update.

The glass is made in two ways, because a list of Windows can only be drawn on black that lets everything through, or on a solid colour:

- Dark: the whole window has the acrylic of Windows (`platform/backdrop.rs`) with our tint, and one looks through the list too.
- Light, without transparency, with high contrast, or where Windows lacks what the first needs: our own glass around a list on a solid sheet.

While Windows animates a window that opens or comes back from the bar, it blurs nothing behind it. So that animation is off for these moments (`sudden`),
and what is on the glass fades in instead. The same goes for a window that takes a half of the screen, or does no longer: `WM_WINDOWPOSCHANGING`
sees every way that leads there. A list takes long to fill a larger place, so it gets its new size before the window does. A picture of it, taken
then, is painted as soon as the window has grown. The list itself paints a moment later (`STAND`): what the compositor shows around it only changes once
this thread is idle, and would come late.

To fill the screen, to go to the bar and to come back from there the window moves by itself (`files/fly.rs`), with its glass. A hook of this thread
alone (`WH_CBT`) hears of it before it becomes small, so it can sink and fade first; that is why it is a layered window from its first moment. When it
grows or shrinks, every step is drawn on the glass first, and the window follows once that has been handed over (`RequestCommitAsync`, `DRAWN`). The
last step is the place Windows wants, which sticks out of the screen by the frame: any other is changed by Windows. The list gets its new arrangement
once, not at every step, and a picture of the old one goes over into the new one (`slide::Morph`). Whoever moves the window meanwhile is right, and
it is never left at a place on the way, because Windows would remember that one.

In the column on the left folders can be opened (`views/files.rs`). A place in it is told by the way to it, such as `C:\>C:\Users`, because the same
folder can be in several places. Threads ask Windows for the folders (`places::folders`), again when the window comes to the front. When one opens or
closes there are two lists for a moment, one with the new lines and one without: each shows the part it is right about, and the lower part slides
(`surface.rs`, `unfold`).

A double click on a folder on the desktop is Explorer's to answer. The hook that serves our menu there (`platform/right.rs`) lets the first click pass and
has the helper look at what it has selected. If that is something else, all goes its usual way. If it is a folder, or if nobody knows yet, the second click
is kept. Then our window opens, or Explorer gets the click after all. Enter works the same way, but there is a hook for keys only while the desktop is
in front, and until that Enter is up again. The helper takes the keyboard for a moment, or the desktop would take the one click for the wish to rename.

The marks and the scroll bars are ours too (`platform/marks.rs`, `platform/scrollbar.rs`). With a name for its theme the list draws none of its own.
What is selected is painted into the list itself, so that it scrolls with the files. The list paints into a picture, ours goes on top, and only
then is it seen: otherwise what Windows draws would flash up first. The mark under the pointer glides,
so it lies in a layer above the list (`shell/stage.rs`). Files that are dragged over a folder light it up: our drop target stands before the one of the
list and only looks on. The names of groups and columns are painted over those of Windows (`platform/titles.rs`). Where all of this is, the list says
through the interface for screen readers. With high contrast it stays with Windows.

When the folder changes, or a group opens or closes, pictures of the list move, not the list (`platform/slide.rs`). A window before the list (the
“curtain”) shows them, put together anew for every picture on the screen. The compositor does not move them: for a moment they would lie on the list or on
a still picture of it, and what lets the glass through is brighter twice. The pictures are taken without what fades out at the edges, so that this stays in
its place while the files move. While a
group opens or closes, the list does not animate on its own (`FVO_NOANIMATIONS`), so its new look is there at once. That is not for always: new files
sometimes did not come up then.

While somebody pulls at the edge of a column, Windows paints all of the list for every step, longer than a picture on a fast screen lasts. We keep what was
painted, let the list paint only that column and bring what is right of it to its new place (`platform/pull.rs`). When the button is let go, all is painted.

The wheel moves a list by three rows at a time, however high they are. Here it glides by pixels instead (`platform/wheel.rs`): a list counts a hundred
for every row and stops anywhere in between, so we lead its scroll bar there, once for every picture on the screen. A thread that waits for the screen
gives the beat, and ends with the glide.

At the top and the bottom the files fade out, as in the start menu, and not at an end that has been reached (`Eye::melt`). It is painted into the list, because
nothing that lies above a dark list could bring back the glass behind it. It is as deep as what is out of sight there, up to 26 pixels, however high a row
is. When its depth or its place changes, the list is painted again where it was and where it is now. While somebody pulls at the edge of the window
nobody else gets time to paint, so the list is painted at once then (`Folder::follow`), and a window that gets lower shrinks its list first: it would cut
off the edge where the files fade out.

The frame that one draws around files is painted blue into the list, and Windows offers no other colour. It is always the same mixture, so
`platform/rubber.rs` takes it out again and puts ours in; if the edge is not where it should be, the blue one stays. The bubble with what Windows knows
about a file is ours as well: the text is fetched on a thread, since the file may be far away.

Every folder keeps its own look (`core/files.rs`, `Look`), whether it was chosen with the buttons, in the menu of the list or with Ctrl and the wheel. A folder
that was never changed shows icons. They are kept in `files.json`, the 500 that were changed last.

How it is sorted is kept in the same way. The commands go through the menu of the list (`folder.rs`, `order`), so they do what a click there would; what
is new is made by `IFileOperation`, so that Ctrl+Z takes it away, and named in the list as soon as the list has it.

A search is a folder that is nowhere (`platform/find.rs`): Windows makes it out of the words, and the same list shows it. `here` stays the folder that is
searched. While the results are gone to, the list of visited places is off, or every letter would be a step on the way back. What is opened from the
results lies inside the search for Windows, without a real path above it, so we stop that and go to the real folder. Without an index Windows would
read all it can know about every file, which takes ten times as long, so there only names are compared, unless somebody asks for more (`size:>10mb`).

The path and the search are drawn and written by us: the window has the keyboard while one of them is in use, otherwise the list has it. Where a written
path leads is found out on a thread, since a server that is not there takes its time.

Every tab has a list of its own (`Tab` in `shell/files.rs`), and only one is shown. The others go on hearing what happens in their folders, but move no
pictures. A tab that is closed is taken apart in the loop of the program and nowhere else, as its list may be in the middle of something. After an
update a window opens again with all of its tabs: `--files --tab=1 <folder> <folder>`.

The tabs are painted once, and each is seen through a small window of its own onto that picture (`Row`), so that it glides when there are more or fewer of
them or when one is dragged. One that is let go outside of the row begins in a new process with `--at=x,y,width,height`, and is closed here only if that began.

Whether endings and hidden files are shown is one switch for all of Windows (`SHGetSetSettings`), as in Explorer. Everybody is told with the message
Explorer sends (`ShellState`), our lists too. Groups follow the order unless somebody chose otherwise (`core/files.rs`, `Group`).

The first page is our view of “This PC”: to Windows it is a folder like any other, so back, up, tabs and the search know it without being told. While
it is open its list is hidden, and `home` in `views/files.rs` is drawn instead, in a layer of its own that can fade. What was used last and often comes
from the quick access of Windows (`platform/places.rs`, `used`), so it is empty where Windows was told to remember nothing. The pictures of files are
made on threads and asked for once. The page does not scroll: what there is no room for is left out. It is painted once, and every card shows its part of
that picture (`Front`), so they can rise one after the other. When a folder follows it, the list slides in from nothing (`arise`).

The keyboard is with the list or with something we draw (`focus` in `Face`). The window is divided into parts (`Area` in `views/files.rs`): Tab goes from one to the
next, the arrows stay in one. Enter does what a click there would. The same parts are the groups that screen readers see (`uia.rs`,
`publish_window`), beside the list, which speaks for itself. When something is painted again, the keyboard is looked for by what the place did, not by its number.

The favourites are kept in `files.json`, those of Windows by name (`shell:Desktop`), so that they are found when they are moved. Until somebody changes
them they are the folders pinned in Windows. The rest of the column is what File Explorer has in its tree (`tree`): clouds, phones, Linux, the network.
All windows are told when the list changes. Whether another favourite is still there is not looked up: it may be on a stick, or on a server that does not answer. Drives far
away are asked last and never twice at a time; until they answer they are shown without their room.

What we draw takes files too (`platform/onto.rs`): one drop target for the window asks what is under the pointer, and hands everything on to the target
Windows has for that folder, drive or bin. So moving, copying, Ctrl, Shift and the right button are as in Explorer. A folder let go between two
favourites is reported as a link, never as moved, or the program it came from would delete it. 
The right button shows a menu of ours with the entries of Windows and of other programs in it (`platform/menus.rs` reads them, `views/context.rs` puts them in
order). Dropdowns and this menu are the same thing, `popup.rs`: every level is a window of its own, because only that gets a blur of what lies below. It
waits for a choice in its own loop, so nothing may stay borrowed meanwhile. What an entry does is still up to whoever added it. If a screen reader is on,
the menu is that of Windows. So it stays for the names of the columns.

On the desktop and in Explorer the same menu is shown by a process of its own (`shell/desk.rs`, `smooth --desk`), which the bar starts if the user wants it
and which ends with the bar. The parts of other programs that fill the menu are loaded there, never in the bar. Explorer cannot be told to leave its menu
out, so a low-level mouse hook keeps a click of the right button from it (`platform/right.rs`, tested step by step). It has a thread to itself, compares
two numbers for a movement, and never moves the pointer. A drag, a place that is no file list, a menu that does not come within a second and a half, or
anything that fails goes back to Explorer as an ordinary click. During a game the process is not there at all. If it ends, the hook goes with it, and the
menu of Windows is back.

What lies under the pointer comes from accessibility, the list from `IShellWindows` (`platform/theirs.rs`). The menu of files is made in our process, that
of the folder by Explorer, because only there does it know how to sort. Of that one, names arrive as their first letter and pictures without what is
transparent; `menus.rs` makes up for both. Cutting, copying and renaming are done by Explorer, so they look and end as always. Deleting, pasting and unpacking plain files are ours, and the process
stays until they are done.

The acrylic and the dark lists are not documented. If a function is missing, the second way is used.

A file that is looked into (`shell/glance.rs`) lies in that layer too, over everything, and all input of the window goes to it first. Everything in it is
placed in units of the window, so that the card, what cuts its contents off and the contents can move on the same spring and stay together. Texts are broken
into rows by counting letters that are all equally wide, and both rows and pages are only painted around what is seen. A thread reads the file and ends
when nobody wants it any more. Films are drawn by Windows straight into the compositor. Reading a PDF or playing a film makes Windows start the driver
of the graphics card in our process: some 75 MB until the window closes. Nothing of that is loaded for anything else.

Files are copied, moved and deleted by Windows alone (`IFileOperation` in `platform/carry.rs`), on a thread that also outlives the window for folders. We
give it a progress window of our own, so it tells us how far it is, and look for files of the same name before it begins: what is free goes first, then what
may be replaced, then what gets another name. A pause keeps Windows waiting inside a call, because it gives up when told that there is one. Only plain
files go this way. Phones, archives, and what lies in the temporary folder of a program that may delete it are left to Windows.
`shell/carry.rs` shows all of it in one window, and only when something takes longer than half a second or has to be asked. It looks at the state 16
times a second while files move. The edge, the light and the sparks between two looks are moved by the compositor.

What Windows still does by itself in our process has windows of its own. `platform/boxes.rs` hears of them as they are made, before they are seen, and
keeps them cloaked: simple boxes (`#32770`) and the window for its progress (`OperationStatusWindow`). It reads what they say the way a screen reader
does, our card shows it, and the answer presses their button. What it does not understand, a box with a field to write in for one, is uncloaked and
seen as Windows made it, and so is a box that does not go away after the answer. Nothing is put into other processes, so the boxes of Explorer itself
stay, and those of the system for administrator rights are out of reach on purpose. The process for the desktop does the same for what its menu starts.

When another program asks what to open or where to save something, a window of ours stands in for that of Windows (`platform/dialogs.rs`), and again nothing
is put into that program. A hook hears of new windows. When the list of files in such a window is made we make the window transparent, 150 ms before it is
shown: that takes until the program looks at its messages, so it cannot wait for more. Then the field for the name tells what is asked (`Edit` 1001 to save,
1148 to open, 1152 for a folder). We start `smooth --files --pick=<window>`, which reads the name, the kinds and the folder out of it, and from its list,
with UI Automation, whether several files may be chosen. In the end the whole path goes into that field, or all of them in quotes, and its button is pressed,
so the program gets its answer from Windows as always. The box “there is a file of that name” is hidden and answered in the same way. Whatever we do not
understand shows Windows' window again: fields that the program added, a process of ours that ends early, no answer after five seconds. Programs with more
rights than ours cannot be reached, and those that draw a window of their own never asked Windows. The list leaves out files of other kinds with
`ICommDlgBrowser` (`folder.rs`, `Sieve`). If Smooth runs twice only the one started last stands in (`mine`). `desk::tests::another_program_saves_with_our_window`
and `another_program_opens_with_our_window` go through all of it.

## Notification-area icons

Programs send their icons to the window of class `Shell_TrayWnd`. Smooth has one of the same name in front of Explorer's, reads each request, and
passes it on unchanged, so Explorer stays up to date and takes over without a gap when Smooth ends. The layout of those requests is
not documented by Microsoft; the notes of the [ManagedShell](https://github.com/cairoshell/ManagedShell) project (Apache-2.0) were the source.
The parser accepts any bytes without panicking. One answer is changed on its way back: whoever asks for a taskbar that hides itself does not hear of
Windows' own while Smooth keeps it hidden (`without_ours`), because Chromium leaves two empty rows at the edge for it.

## Limits and faces

Plan limits are read, and Smooth itself never asks a service for them. `core/usage.rs` turns each source into the same accounts: the files T3 Code refreshes in
`~/.t3/caches` (only the limits; the rest of those files is left alone), the sessions Codex writes down, what Claude Code hands to its status
line or keeps in `.claude.json`, and files or addresses in a format of our own. In an editor Claude Code has no status line and rarely writes that file, so once it is
connected its program is started for a second and asked, without a message (`install::claude_ask`): every five minutes while it is in use, every half an hour otherwise. The same account from two sources is one account, with the newer numbers. An
account T3 Code has not refreshed for a day longer than the others is a leftover and is not shown. Numbers, bars and rings say what is left, unless the settings ask for what is used.

The agents of T3 Code come from its database, `userdata/statev2.sqlite`. It is opened read-only and only for the length of one query (3 ms on a
database of 1.2 GB), because T3 Code replaces the file when it tidies up, and only after its write-ahead log has changed. The query asks for
titles and states, never for messages. `core/agents.rs` decides what they mean, by the rules T3 Code applies itself. A database this does not
understand is the same as none.

Windows gives other programs the words of a notification but not its picture. That is in the original text, which Windows keeps in
`wpndatabase.db`; it is opened read-only, with the SQLite that comes with Windows, and only when there is a new notification. That there is one shows in the size and
the time of that file and its write-ahead log: asking Windows for the list takes several calls into another process for every notification in it, which with
50 of them was all the work an idle Smooth did (`core/looks.rs`). If reading ever stops working, the icon of the app
is shown instead.

The same text can say where a click leads. An address that anybody can open is opened; what only the sender understands is not guessed at, and the app
comes forward instead. A message never puts a window away, as a click on the icon does.

While the pill shows notifications, the banner of Windows is moved below the screens as soon as its window moves (`platform/wins.rs`, `banner`). No setting
of Windows is changed. A call, an alarm or a reminder waits for an answer that only the banner can give, so for those it is brought back, and also when no
notification comes that would explain it (`core/banner.rs`).

## Uninstalling

Windows has a list of apps and a list of uninstallers, and nothing that ties one to the other. `core/removal.rs` does, by the name without its
version, the program the entry shows as its icon, and the folder. A folder that holds several entries proves nothing, and two entries that fit equally
well are none. Then, and for everything without an entry, the menu leads to *Installed apps* in the settings of Windows.

Packages are removed by Windows directly, games by Steam, and the rest by their own uninstaller. Quite a few of those ask nothing, so Smooth does, and
names what the entry says: “Git”, not the “Git Bash” that was clicked. As uninstallers copy themselves elsewhere and end at once, the end of the
process means nothing. An app counts as gone when its entry is, and only then do its pins go.

## Updating

`shell/update.rs` does it, `core/release.rs` reads what GitHub says. Smooth looks 40 seconds after it starts and every six hours, and tells about each
version once. It never installs anything by itself.

A release counts if it is neither a draft nor a preview, its number is higher, and it has a file `smooth.exe` in this repository with a
SHA-256 sum. The sum is the one GitHub works out for every uploaded file, and nothing is run before it matches. It guards against a broken download, not
against somebody who can publish releases here; that would take a signature.

A running program cannot be overwritten, but it can be renamed. So:

1. The download goes next to the program as `smooth.new.exe`, and has to answer `--version` with `Smooth x.y.z`, the version it was announced as.
   A file for another processor, or one that a virus scanner took away, fails here, while nothing has changed yet.
2. The program is renamed to `smooth.old.exe`, the new one to `smooth.exe`.
3. `smooth.old.exe --handover` waits for the running copy to end, starts the new one and watches it for 20 seconds. If it ends badly or has no
   windows by then, the names are changed back, the old version starts, and says what happened.
4. The new copy deletes `smooth.old.exe` once that is over.

So two things have to stay as they are, because older versions rely on them: the name of the file in a release, and the answer to `--version`.

GitHub answers “not found” for a repository that is not public. In that case Smooth asks `gh`, GitHub's own command line tool, if it is installed;
it signs in by itself, and Smooth never sees a token.

## Files

In `%LOCALAPPDATA%\Smooth` (or the folder in `SMOOTH_HOME`):

| | |
|---|---|
| `config.toml` | settings; a wrong value falls back alone, an unreadable file is kept as `config.broken.toml` |
| `todos.json`, `events.json`, `stash.json`, `screen.json` | your data |
| `stash` | the pictures that were copied |
| `taskbar.txt` | there only while the taskbar is hidden |
| `timer.json` | there only during an update: the timer that was running |
| `update.json` | which version ran last, and which one you have been told about |
| `claude.json` | the last plan limits Claude Code reported |
| `files.json` | how the window for folders looked last, and where it was; only those windows write it |
| `crash.txt` | the last panic, if there was one; it is not sent anywhere |

Every file is written next to the old one and then swapped in, so a power cut leaves either the old or the new version.

## Trying things

- `smooth --try` starts beside the taskbar and takes no keys.
- `smooth --render <view> out.png [light] [pl|it] [scale=1.5] [wall=picture.jpg]` paints one view with made-up data and no window: `bar`, `home`,
  `month`, `notes`, `start`, `search`, `clips`, `clips-pictures`, `shot`, `quick`, `wifi`, `sound`, `weather`, `switcher`, `settings-look`, `widget-ai`, `pill-timer`, `update`, `updating`,
  `files`, `files-home`, `jobs`, `context`, `welcome2`…
- `smooth --render layers <folder> <view>…` takes views apart: the content without the glass, icons on their own, and `layers.json` with where it all goes.
  Views can have a value there, such as `pill-volume:0.4` or `search:timer 10`. Pictures and the film are put together from these.
- `SMOOTH_HOME` is the data folder. Two copies with different folders can run at once.
- `SMOOTH_SCREEN=1` uses that monitor only, counted from 0; `1,2` uses both. `SMOOTH_TEST=1` is for automatic checks: the program takes neither the focus nor the clipboard.
- `cargo run -p smooth-platform --example probe -- <part>` prints what the platform layer sees.

## Left out on purpose

- An assistant to chat with: not before 1.0. It needs keys, a renderer for answers, and a good reason to be in a shell.
- Updates that install themselves: a shell should not restart in the middle of something.
- Replacing Win+Tab and virtual desktops: Windows has no public interface for them.
