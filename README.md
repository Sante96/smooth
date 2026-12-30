<p align="center"><img src="docs/images/banner.webp" width="100%" alt="The bar over three wallpapers: its glass takes their colours while the pill shows music, a message and the volume"></p>
<h1 align="center">Smooth</h1>
<p align="center">A shell for Windows 11: a floating bar of glass islands, and one pill that grows into whatever you need.</p>
<p align="center"><a href="https://github.com/Sante96/smooth/releases/latest">Download</a> · <a href="CHANGELOG.md">What is new</a></p>
<p align="center"><a href="README.md"><img src="docs/images/lang-en.svg" height="40" alt="English"></a> <a href="README.it.md"><img src="docs/images/lang-it.svg" height="40" alt="Italiano"></a></p>

![Dark theme: Start, home panel and quick settings above the bar](docs/images/dark.jpg)

Smooth takes the place of the taskbar, the Start menu, Alt+Tab and the quick settings, and of the windows of File Explorer if you like. It is one native program
written in Rust, drawn by the compositor that Windows itself uses. No browser engine, no background service, no account.

> **State: 0.5, early.** It runs, and it is careful with your taskbar, but it is young, so expect
> rough edges. `smooth --try` starts it next to the normal taskbar and changes nothing.

## What it does

**The bar** has one island per thing: apps, date and weather, memory, processor, disks, network, AI plan limits, GitHub
activity, screen time, wallpaper. Drag islands and apps to reorder them. Icons grow under the pointer, windows show live
previews that can be dragged to where the window should go, a program that wants you turns amber. It appears on every
screen, at the bottom or at the top: the pill and the apps in the middle, the rest at both ends. It can hide by itself, always or only
while a window reaches it: touch the edge of the screen and it comes out from under the pointer, spreading to both
sides.

Hover over a player on the bar to play, pause or skip tracks from its window preview. Smooth shows the controls the
player offers to Windows when it can match the app to a single media session. Turn off *Settings → Home panel → Music*
to hide these controls. Players that tell Windows nothing, such as mpv, VLC, MPC-HC and foobar2000, are in the pill too, with title, cover and buttons.

**It answers to the touch.** Icons give way when pressed and hop when they open something, until its window is there. Buttons
light up from the point of the click, islands rise to meet the pointer. There is a calm style without the bounces, and
three speeds.

**The pill** in the middle shows what matters now: the music with a live sound wave, a running timer, the next event, a
notification, a volume change, a microphone or camera in use, a login code to copy. Click it and it becomes the home panel:

- player with seeking, timer and focus mode;
- stash: the last things you copied, and files you dropped on the pill, ready to be dragged out again into any program;
- to-do list, notifications, calendar. “Dentist at 3 pm tomorrow” is enough to add an event.

**What you copied** opens with <kbd>Win</kbd>+<kbd>V</kbd>: texts, links, colours, files, and pictures you can actually see.
Type to search, arrows to choose, and <kbd>Enter</kbd> puts it right where you were typing. What you use often can be kept for good.

**A screenshot** flies into the pill and waits there for a few seconds. Drag it straight into a chat or a folder, or point at it for a
closer look and draw on it. If you do nothing, it goes away by itself, and is in the list if you need it later.

![The clipboard list and a screenshot in the pill](docs/images/clipboard.jpg)

**Start and search** open with the Windows key: apps, Steam games, settings, files, sums, a few words with a meaning
of their own (`timer 10`, `yt lo-fi`, `gh rust`), and the web. A right click on an app pins it, runs it as administrator, shows where
its file is, or uninstalls it.

**Folders** can open in a window of the same glass, with the list of Windows inside, so files behave as they always did. Switch it on at the first
start or under *Settings → General → Open folders with Smooth*; File Explorer stays where it is.

![A folder with tabs, the menu of the right button, and two jobs under way](docs/images/folders.jpg)

- Tabs that can be dragged into another order or out of the window, and a first page with your folders, your disks and the files used last.
- Other programs ask with it, too, what to open and where to save something.
- A column of places that opens into a tree. Drag folders in to keep them there.
- <kbd>Space</kbd> shows a file in large: pictures, texts, PDF documents, films and music, one after the other with the arrow keys.
- Search while you type, narrowed down by kind, time and size.
- Copying, moving and deleting have one window with speed and time left. It can wait and go on, and it asks there when a file is there already.
- A right button menu with the everyday things on top. It can open on the desktop and in File Explorer as well: *Smooth menu on the right button*.

![The first page of the folders, the question about a file that is there already, and the first start](docs/images/folders-light.jpg)

**Alt+Tab** shows live windows. Type to filter, press a number to jump, Delete to close.

**AI plan limits** of all your accounts are one small mark on the bar, a ring for each that empties as the plan is used,
quiet until little is left. A click shows how much of every limit is left, when it starts over, and whether it will last at
this pace. The numbers come from what other programs keep on your computer: [T3 Code](https://github.com/pingdotgg/t3code)
(every account you use in it), Claude Code, Codex, or [any file or address of your own](#limits-from-anywhere).

**Agents.** If you let several of them work in T3 Code, the pill can tell you when one is done, has a question or needs your
permission, and a click opens that thread. Off until you switch it on under *Notifications*.

**Quick settings** hold Wi-Fi, Bluetooth, sound output, a volume for every app, brightness (external monitors too), power
mode, colour picker, night light, and the icons other programs keep in the notification area.

![Light theme: weather, home panel and Start](docs/images/light.jpg)

Colours follow the wallpaper, a live one from Wallpaper Engine too. There is a dark and a light theme, English, Polish and Italian, keyboard control everywhere, names
and values for screen readers, and no movement when Windows is told to show no animations.

| Keys | |
|---|---|
| <kbd>Win</kbd> | Start and search |
| <kbd>Win</kbd>+<kbd>1</kbd>…<kbd>9</kbd> | that app on the bar; with <kbd>Shift</kbd> a new window |
| <kbd>Win</kbd>+<kbd>A</kbd> | quick settings |
| <kbd>Win</kbd>+<kbd>B</kbd> | focus the first notification-area icon in quick settings. Use the arrows to choose one and <kbd>Shift</kbd>+<kbd>F10</kbd> or the Menu key to open its menu |
| <kbd>Win</kbd>+<kbd>V</kbd> | what you copied; <kbd>Ctrl</kbd>+<kbd>Enter</kbd> copies it without pasting, <kbd>Ctrl</kbd>+<kbd>P</kbd> keeps it, <kbd>Ctrl</kbd>+<kbd>Tab</kbd> shows only pictures, texts or files |
| <kbd>Alt</kbd>+<kbd>Tab</kbd> | windows |
| <kbd>Win</kbd>+<kbd>E</kbd> | folders, when Smooth opens them; there <kbd>Ctrl</kbd>+<kbd>T</kbd> is a new tab, <kbd>Ctrl</kbd>+<kbd>L</kbd> the path, <kbd>Ctrl</kbd>+<kbd>F</kbd> search, <kbd>Space</kbd> a look at the file |
| middle click on an app | new window by default. Turn on *Settings → Bar → Apps → Middle-click to close an app* to close all its windows instead |
| drag a window's preview | move the window there, also to another screen; <kbd>Esc</kbd> puts it back |
| right click | menu; <kbd>Shift</kbd>+right click on a notification-area icon to pin it, unpin it or end its program |

Each of these can be handed back to Windows in the settings.

Turn on *Settings → Bar → Floating panels* to open Start, search, quick settings and other panels above the bar without moving its icons.
If the bar is at the top, panels open below it. Turn the switch off to let the islands expand again.

To show the bar on the main monitor alone, turn off *Settings → Bar → On every screen*. With a bar on every screen, *Open apps* below it chooses
whether each shows all open apps or only those with a window on that screen.

To keep a notification-area icon on the bar, open quick settings and choose *Pin icons* beside *In the background*.
You can also use *Settings → Bar → Tray icons*. Pinned icons appear together while their apps are running.
Drag the group to move it. When space runs out, select the count to see the rest in quick settings.

## Your taskbar always comes back

Replacing a part of the system is only acceptable if it can never leave you without one.

- What the taskbar was like is written down **before** it is hidden.
- A second, tiny process waits for the first. When Smooth quits, crashes or is killed, even together with its process tree, that one
  puts the taskbar back. After a crash it also starts Smooth again, unless it had been running for less than a minute.
- No system file is touched, nothing is injected into other programs, no administrator rights are needed.
- If all else fails: `smooth --restore`.

## Getting it

Download `smooth.exe` from the [latest release](https://github.com/Sante96/smooth/releases/latest). It is one file:

```
smooth.exe --try        beside the Windows taskbar, no keys taken
smooth.exe              the real thing
smooth.exe --install    copies it to your programs, with a shortcut
```

The file is not signed, so Windows may warn about it the first time. To build it yourself, get [Rust](https://rustup.rs) and the
Visual Studio C++ build tools, and run `cargo build --release`; the program is then in `target\release`.

`--quit` ends it, and `--uninstall` (or *Installed apps* in Windows) removes it. Settings, to-dos and the rest live in
`%LOCALAPPDATA%\Smooth`; `config.toml` can be edited by hand.

Needs Windows 11 on x64. So far it has run on one build of Windows, 26300.

**Updates** come from inside. When there is a new version, the pill says so; a click shows what is new, and *Update now* brings
it. Smooth is back within a second or two, with a running timer still running. If the new version does not start, the old one takes its place
again. Nothing is installed without that click, and *Settings → About* has a switch to stop looking.

## What it costs

Release build, Ryzen 7 9800X3D, Radeon RX 7900 XTX, Windows 11 build 26300, December 2026. All but the size of the file was measured by the
original project, before there were folder windows:

| | |
|---|---|
| Program file | 5.3 MB, nothing beside it |
| From starting it to seeing the bar | 120–150 ms |
| Private memory, one 1080p screen | 25 MB; 36 MB after Start has shown its apps |
| Private memory, three screens | 37 MB |
| Processor while nothing is touched | 0.4–0.9 % of one core (of sixteen), with the memory, processor and disk islands on |
| The guard process | under 1 MB |

The interface sleeps between events, and the compositor moves things at the refresh rate of each screen without it. Processor
time at rest comes from reading the load for the islands every two seconds, and from the sound wave while music plays.

## Privacy

There is no telemetry and no account. One thing is on from the start, and can be switched off under *Settings → About*: a few times a
day Smooth asks GitHub whether there is a new version. GitHub sees what it sees of every visitor, an address and the name of the program. Everything
else talks to the network only once you switch it on:

| | |
|---|---|
| New versions | nothing about you or your computer, to [GitHub](https://github.com/Sante96/smooth/releases) |
| Weather | what you type to find your town, then its coordinates, to [Open-Meteo](https://open-meteo.com) |
| GitHub activity | your public contributions page, once you enter a user name |
| Calendars | the `.ics` addresses you add |
| AI plan limits | the `https://` addresses you add, if any |

Login codes are found by looking at notifications on your computer, and stay there. The clipboard list, pictures included, is
a folder on your computer and nothing else. It can be switched off, and leaves out what password managers mark as private. AI plan limits come from files T3 Code and Codex keep on your computer and from the
Claude Code on it, once you connect it in the settings: Smooth asks that program now and then, without a message and without seeing your login. Smooth never signs in anywhere for them. The pictures of
people in notifications come from the list of notifications Windows keeps.

## Limits from anywhere

*Settings → AI limits → Something else* takes the path of a JSON file or an `https://` address. Whatever can write this
can put a limit on the bar:

```json
{
  "name": "Budget",
  "windows": [{ "label": "Tokens", "used": 40, "of": 200, "resets_at": "2027-02-01", "minutes": 43200 }]
}
```

`used` is a percentage unless there is an `of`. `resets_at` is a date or Unix seconds, `minutes` is how long the limit runs; both
may be left out. For several accounts, give a list of these, or `{"accounts": [...]}`. The file is read again every few minutes.

## Known limits

- Virtual desktops and Win+Tab stay with Windows.
- A program that starts File Explorer itself still gets File Explorer, and *Properties* is the window of Windows.
- Night light and casting have no public interface, so those tiles open the page Windows has for them.
- While a program that runs as administrator is in front, Windows keeps its keys from normal programs. The Windows key opens
  Smooth's menu a moment later there, and Alt+Tab is the one of Windows.
- Some parts have only been tested with made-up data, because the computer they were written on does not have the hardware:
  battery, laptop brightness, joining a Wi-Fi network.
- Not tried at all: touch screens, input method editors, games in exclusive full screen, ARM64.

## The code

| | |
|---|---|
| [`crates/motion`](crates/motion) | springs that can be interrupted at any moment |
| [`crates/shapes`](crates/shapes) | colours, palettes from a wallpaper, rectangles |
| [`crates/compose`](crates/compose) | glass, shadows, text and springs on the Windows compositor |
| [`crates/core`](crates/core) | everything decided without asking Windows; fully unit-tested |
| [`crates/platform`](crates/platform) | windows, sound, media, notifications, network, taskbar |
| [`crates/shell`](crates/shell) | the program |

[docs/DESIGN.md](docs/DESIGN.md) explains how it works and why. [CONTRIBUTING.md](CONTRIBUTING.md) says how to change it.
The film and the banner above are code too: see [`film`](film).

## Licence

The program is free software under the [GNU GPL, version 3](LICENSE). `motion`, `shapes` and `compose` can be used in anything, under
MIT or Apache 2.0. Weather data by [Open-Meteo](https://open-meteo.com), CC BY 4.0.

This is a fork of [fursonek/smooth](https://github.com/fursonek/smooth), where Smooth comes from.

Smooth is an independent project, not affiliated with or endorsed by Microsoft. Windows is a trademark of Microsoft.
