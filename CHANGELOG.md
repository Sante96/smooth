# Changes

What is under a version here becomes the text of its release, and what the program shows before it updates. So it is written for
those who use Smooth: what they will notice, in plain words.

## Next

Everything from versions 0.6 to 0.7.1 of the original Smooth is in here, beside what this copy has of its own. This is the short version;
the [list of the original](https://github.com/fursonek/smooth/blob/main/CHANGELOG.md) has every detail. Most of it is off until you switch it on.

### New

- The bar can stand upright at the left or the right edge, and can lie on one strip of glass from side to side. Any island goes to the middle or to
  one of the ends, by dragging it or under *Settings → Islands*. The arrangement you have stays.
- With several screens, each one can have a bar or not, hide it or not, and leave out islands.
- Smooth speaks 40 languages. What only this copy has, such as the folder windows, is in English, Italian and Polish.
- The settings have a search field, can be kept in a file for another PC, and take over a change to `config.toml` at once.
- Start has folders, a list with letters, three sizes and three places to open. <kbd>Win</kbd>+<kbd>X</kbd> opens the tools of Windows. The search
  forgives a slip of the fingers.
- New islands: graphics card, virtual desktops, the language of the keyboard. The clock can have seconds and the date below it.
- The batteries of Bluetooth devices, more tiles in the quick settings, and USB sticks that can be ejected there.
- Apps on the bar show badges and the progress of a copy, open the files you drop on them, and can have an icon for every window.
- The pill can show the words of the song, a finished download, Caps Lock, and a reminder before an event with a button to join the call.
- A calendar panel, a second calendar such as the lunar one, a stopwatch, and the weather hour by hour.
- Copy the text in a picture, show a link as a QR code, and choose how long copied things are kept. They are encrypted on the disk now.
- AI limits: those of Codex can be asked for as well, several accounts of Claude Code are kept apart, and the Claude app is read too.
- Touch: tap, hold for the menu, push lists, drag islands.
- There is a version for PCs with an ARM processor, `smooth-arm64.exe`.

### Better

- The × of a folder window has a soft red light under the pointer instead of a solid red plate.
- Alt+Tab lists windows by when you used them, and the rows are centred. Every window keeps its × in view.
- Smooth calms down while Windows saves energy, and follows the contrast themes of Windows.
- A click on a notification leads to the conversation, not only to the window.
- The panels of memory, processor and graphics card can end a program. The processor's still has its button for Argus.

### Fixed

- Smooth no longer keeps Windows writing to the disk while there are notifications. That could be gigabytes within minutes.
- Games that take the whole screen for themselves no longer minimize right after they start.
- The taskbar of Windows should no longer flash on a second screen.
- Maximized windows no longer end up below the bar after Explorer was restarted.

## 0.5.4

### New

- With *Show in the pill* the banners of Windows stay away, so a notification is no longer shown twice. Calls, alarms and reminders still come as banners,
  because they have buttons to answer with. There is a switch for it in the settings, under *Notifications*.
- The sound of notifications can be switched off there, too. It is the switch of Windows itself, so it is the same in both places.

### Fixed

- The Windows key opened the Start menu of Windows while a program that runs as administrator was in front. Now Smooth's opens there as well.
- After a folder window was made larger, the first row of large icons could be cut off at the top instead of fading out.
- While a folder window was pulled larger or smaller, its files were cut off at the bottom or faded out twice. Now that stays as it is.
- The colour of the open tab flickered while a folder window was resized.
- The light under the pointer had other corners than the pill while that showed a notification.

## 0.5.3

### Fixed

- Below Brave, Chrome and other browsers of their kind there was a grey line at the edge of the screen when they were maximised.

## 0.5.2

### New

- Hold a file over an app on the bar and its window comes up, also from the minimised state, so that you can drop it there. An app with several windows
  shows them first; hold the file over the one you want.
- Other programs can ask with a window of Smooth where to save something, and which files or which folder to open: your folders and pictures as you know
  them, with the name and the kind of file below. If a file of that name is there already when you save, you see which one before you replace it, or keep
  both. It comes with *Open folders with Smooth*, and has a switch of its own below it. Windows' own window stays where a program adds something to it, and
  in programs that run as administrator.
- What is new in a version is shown in Italian, too, when Smooth speaks Italian.

### Fixed

- A folder window could close by itself when it went on to another folder.

## 0.5.1

### New

- Folders can open in a window that looks like the rest of Smooth, with your places and disks on the left. Files, menus and copying work as in File
  Explorer, because the list is the same one. Switch it on under *Settings → General → Open folders with Smooth*; Win+E and File Explorer on the bar
  use it too, and so do folders and the recycle bin on the desktop, with a double click or Enter. With *Also from other programs* on, folders that other programs open come up here as well, with the file selected if they
  want one shown. Only a program that starts File Explorer itself still gets it. Every folder remembers how you look at it: Ctrl and the wheel go through
  all views, from a list to large pictures. The wheel alone glides instead of jumping by rows, and files fade out
  at the edges of the list instead of being cut off. Where files stand in groups, such as in Downloads, the groups follow the order: by date, size,
  kind or name. In the menu *Sort* one can choose other groups, or none.
  A row at the top makes new folders and text documents, cuts, copies, pastes, renames and deletes, sorts, and changes the view. It also unpacks
  archives, turns pictures and makes one the background, when that is what is selected. *View* shows or hides the endings of names and hidden files,
  and selects everything or all that is not selected. The line at the bottom says how large the selected files are together. A click beside the
  path, or Ctrl+L, lets you write or paste one. Ctrl+F searches the folder and all that is below it while you type; where Windows keeps no index, it
  looks at the names. While you search, three menus narrow it down to a kind of file, a time and a size, with or without words.
  It opens on a first page with your folders, your disks and how full they are, the files used last and the folders used often. The column on the
  left has everything File Explorer has there: the folders you pinned, the gallery, clouds, phones, Linux and the network.
  The arrow beside a place shows the folders in it, and those in them. A line marks where you are, what is open stays open for the next time, and
  files held over a folder for a moment open it. In the recycle bin two buttons empty it or put everything back. F5 or the button beside the arrows
  reads the folder again.
  The window has tabs: + or Ctrl+T opens one, Ctrl+Tab goes to the next, the middle button closes them or opens a folder in a new one, and they can be
  dragged into another order, or out of the window to become one of their own. A right click duplicates one or closes the others, and Ctrl+Shift+T
  brings back the one that was closed last. The places on the left are yours: drag a folder between them to add it, drag them to sort them, and take them off with a
  right click. USB sticks come and go by themselves, network drives show how much room they have, and the recycle bin is at the bottom. Files can be
  dropped on all of these, on the path and on the tabs.
  The space bar shows a file in large without opening it: it grows out of its place in the list and goes back there. Pictures can be looked at from
  closer with the wheel or a double click, and moved about. Texts and PDF documents can be read to the end, and films and music play. The arrow keys or
  the buttons at the sides go on to the next one, and space, Esc or a click beside it close it.
  Copying, moving and deleting have a window of their own: how far it is, how fast, how long it will take and the file it is at, with a line of the
  speed that light runs through. It can wait and go on, several share one window, and it stays when the folders are closed. It asks there too: before
  something is deleted for ever, before the recycle bin is emptied, and when a file with the same name is there already, with both of them side by side.
  What did not work is said at the end, with the reason, and can be tried again. What Windows wants to know by itself, when a file gets another kind or
  a name that is taken for instance, comes up in the same window, and so does the progress of what only Windows can do: undoing, putting things back
  from the bin, archives and phones. *Extract all* unpacks into a folder beside the archive at once, without an assistant.
  All of it works without a mouse: Tab and F6 go from the list to the tabs, the path, the buttons and the column, the arrow keys go on from there and open
  folders in the column, Enter presses, the menu key opens the menu, and Esc goes back to the files. Screen readers can read and press everything.
  The right button opens a menu of glass: cut, copy, rename, share and delete are buttons at the top, below them is everything Windows and your
  programs offer, and what is hardly ever needed is behind *More*. The menus of the row at the top look the same.
- The same menu can open on the desktop and in the windows of File Explorer. Switch it on under *Settings → General → Smooth menu on the right
  button*. Deleting, pasting and unpacking from it have the same window as in our folders. The names of the columns and the folders on the left of File Explorer keep the menu of Windows, and so does everything during a game.

### Better

- Players that do not tell Windows what they play are in the pill, too: mpv before 0.39, VLC, MPC-HC, foobar2000, PotPlayer and others. The title and the
  buttons work, and the cover and the artist come from the file. Only the position in the song they keep to themselves.
- A folder window fills the screen, goes to the bar and comes back in one smooth movement and keeps its glass meanwhile. The files go over to their
  new places instead of jumping, and there is no white strip beside them any more.
- The first start asks about folders and the right button, too.
- The glass of the bar keeps its look while a card is open above it. Its colour jumped before.
- What lies under the pointer in the bar is round like the bar itself, and the light glides from one icon to the next without going out.
- What you pin to the taskbar of Windows joins the bar, also after you have changed its order here. What you took off here stays off.
- The settings can be moved: hold them where there is no button. They stay there until Smooth starts again.
- The pictures of windows above the bar have the shape of their windows, without a border around them.
- Tooltips have a small, soft shadow, and the dark band under the bar is gone.
- The colour follows a live wallpaper (Wallpaper Engine and its like) within about a second. It took up to a minute before. The old
  colour fades into the new one.
- What lies under the pointer is lit by a soft light in your colour that moves along with it, instead of being covered by a plain grey.

## 0.5.0

### New

- Icons of programs in the background can be pinned to the bar. Choose "Pin icons" in quick settings, or go to Settings → Bar → Tray
  icons.
- With a bar on every screen, each can show only the apps that have a window there. It is "Open apps" under Settings → Bar.
- Panels can float beside the bar, so nothing on it moves when they open. Turn on "Floating panels" under Settings → Bar.
- The preview of a player has buttons for previous, pause and next, and they reach that player and no other.
- The volume of each app is one click away: the arrow next to the volume in quick settings.
- The size of the app icons on the bar can be chosen, from 16 to 32 pixels.
- A middle click can close an app instead of opening a new window. There is a switch for it under Settings → Bar.
- The disk island can show how busy the disk is instead of the free space.
- The accent can be the one of Windows. That also follows programs with moving wallpapers when they set it.
- The brightness of a screen that shows HDR can be changed.

### Better

- Search finds files on all disks when Windows is set to index them.
- New programs show up in Start within seconds, and uninstalled ones leave it.
- A click on a notification opens what it is about when the program says where that is.
- The bar steps aside for more games, not only those from Steam.
- Another tab or another page of the settings changes only what is new, and the rest no longer blinks. Changing a colour or a size no
  longer takes you back to the top of the page.
- Icons in the notification area are sharp.
- A picture of the wallpaper stands in for the glass on Windows 10, and the icons there are no longer empty boxes. Smooth is still made
  for Windows 11.

### Fixed

- SourceTree and other programs that show their progress on the taskbar no longer crash at their start.
- Menus of icons in the background stay open, and the bar no longer covers their last entries.
- Pinned profiles of Chrome and Brave have their own icon, open, and keep their windows to themselves.
- The bar comes back over maximized windows that draw their own title bar.
- Programs that dim the screen or draw on it no longer make the bar go away.
- Alt+Tab goes to the previous window even when the pointer lies over another one.
- Turning off the bar on other screens no longer crashes Smooth when the settings are open on one of them.
- A laptop beside a bigger screen has its brightness back, and a screen that cannot be dimmed no longer dims another one.
- Events made in other time zones show at the right time. Events on weekdays stay away from the weekend, and those that give their length
  have one.
- "timer 1.5h" runs for an hour and a half, not for fifteen hours.
- A screenshot flies into the pill once, not twice.
- The preview of a colour stays in sight while you pick it.

Most of this was made by people who joined in since the last version. Thank you @yanexx01, @W4L0KI, @marotherwise, @ardakrt, @till-tus,
@AetherLapse, @usopp-sama, @VitorAf0nso, @desmonub, @juminai, @MihCWats, @samu-el, @Kukzze, @yrCodem, @uqruu8, @arex6240,
@Jnyananjan, @dlndaii, @n3vzery, @electr0x0 and everyone who wrote down what went wrong!

## 0.4.1

### Fixed

- Maximized windows end where the bar begins. The space for the bar was not kept before, so it covered their edge.
- Pinned programs like Steam and Proton VPN have their icon back, and open with a click.
- Icons of programs in the background stay in the list. Some of them, Proton VPN for one, were gone after a moment.
- Windows of programs that run as administrator come back when you click them on the bar.
- Pins keep the order they have on the Windows taskbar, also when some of the programs are open already.
- Smooth no longer closes right after its start on some versions of Windows when there are a few notifications.
- The bar no longer waits for the Windows taskbar to answer. That could make it hang, most of all on older versions of Windows 11.
- Events that repeat every month show all their dates, and "the second Tuesday" or "the last working day" are understood.

### Better

- Win+B goes to the icons of programs in the background. The arrow keys move between them, and Shift+F10 or the menu key opens their
  menu.

Most of this comes from people who found the cause or sent the fix. Thank you @sakazux, @sh-ayu, @pyrosensei, @pabloescobar-reborn,
@sivasaiboggu and @MortezaFp!

## 0.4.0

### New

- Win+V opens what you copied: texts, links, colours, files, and pictures large enough to see. Type to search, and Enter puts it
  right where you were typing. What you need often can be kept for good.
- A screenshot flies into the pill and waits there for a few seconds. Drag it into a chat or a folder, or point at it for a closer
  look and draw on it. It goes away by itself and stays in the list. If you would rather not see it, there is a switch under
  *Settings → Notifications*.
- Everything in the list can be dragged out into any program.

### Better

- The bar no longer comes out over a game or a video in full screen when the pointer gets to the edge of the screen.

## 0.3.1

### Better

- A program started from Start, from search or from the bar has the keyboard at once. Before, you often had to click into it first,
  most of all with browsers.

## 0.3.0

### New

- The menu of an app in Start and in search opens the location of its file, and uninstalls it after a question. Apps from the Store
  also have a way to their settings there.
- The menu of an app on the bar opens the location of its file too.

### Better

- Menus over a panel are frosted, so that the text under them no longer shines through.

## 0.2.0

The first version to download, and the first that can replace itself with the next one.

### New

- Smooth looks for new versions. The pill says when there is one, a click shows what is new, and one more click brings it. If the
  new version does not start, the old one takes its place again.
- Windows can be moved by dragging their preview out of the bar, also to another screen.
- The agents of T3 Code can speak up in the pill when they need an answer. It is off until you switch it on under Notifications.
- Apps found by searching can be pinned to Start.

### Better

- Alt+Tab lays windows out wider than tall, so two or three of them are next to each other.
- A bar that hides comes back faster, and spreads out from where the pointer is.
- AI limits take less room: small rings on the bar, everything else after a click.
