<img src="docs/images/icon.png" width="96" alt="">

# Harbor

A macOS-style Dock and menu bar that replaces the Windows 11 taskbar. One small native program written in Rust.

![The menu bar at the top with quick settings open, and the Dock at the bottom](docs/images/desktop.png)

![Icons in the Dock grow under the pointer](docs/images/dock.gif)

Harbor is a customised version of [Smooth](https://github.com/fursonek/smooth) by fursonek and its contributors. Most of
the engine is their work; the Dock, the menu bar and the features marked **new** below were added here, starting in
December 2026.

## Download

Get `harbor.exe` from the [latest release](https://github.com/muzi5622/harbor-taskbar-windows/releases/latest) and start it.
To keep it, run `harbor.exe --install` once: that copies it to your programs and adds it to the Start menu. **Start with
Windows** is under Settings → General.

## Start it

| Command | What it does |
|---|---|
| `harbor.exe` | Hides the Windows taskbar and takes its place |
| `harbor.exe --try` | Runs next to the Windows taskbar and hides nothing |
| `harbor.exe --quit` | Closes Harbor and brings the Windows taskbar back |
| `harbor.exe --restore` | Brings the taskbar back if something went wrong |

You can also quit from **Settings → About → Quit**. The program is not signed, so Windows may show a warning the first
time: choose **More info → Run anyway**. It needs Windows 11 on x64, and no administrator rights.

## What it does

### Dock
- Icons grow under the pointer, their neighbours move aside, and the Dock widens with them. **New**
- Point at an open app to see its windows. The red X on a preview closes that window. **New**

![A preview of an open window with its red X](docs/images/preview.png)

- The Dock slides away when a window needs the room. Touch the bottom edge to bring it back. **New**
- The bottom edge lights up when you touch it, also when the Dock is already there. **New**
- The Recycle Bin is at the right end. Click to open it, right-click to empty it, or drop files on it to delete them. **New**

### Start
- Opens on the whole screen, like Launchpad, with your pinned apps and all others. **New**
- The dock and the menu bar stay in view, even when you press `Win` in a full-screen game or video.
- Type to search apps, files, settings and the web, or to calculate.
- Press <kbd>Esc</kbd> or click an empty place to close it.

![Start opens on the whole screen, scrolls and closes](docs/images/start.gif)

### Menu bar
- The anchor at the left has sleep, restart, shut down and **Keep awake**, which stops the PC from going to sleep by
  itself. A cup shows while it is on; click it to switch it off. **New**
- At the right: system load, Wi-Fi, volume, battery and the clock. Click them for quick settings.
- Quick settings switch Wi-Fi, Bluetooth and your mobile hotspot. While the hotspot is on, its icon shows in the menu bar. **New**
- The pill in the middle shows music, timers, notifications and login codes.

### Hot corners (new)
Push the pointer into a corner of the screen to show the desktop, open Start or lock the PC. Only the bottom right corner
is on at first: it shows the desktop, and a second push brings your windows back.

### Also
Clipboard history, Alt+Tab with live windows, to-do list, calendar, weather, volume for each app, dark and light themes,
and 16 languages.

## Keys

| Keys | |
|---|---|
| <kbd>Win</kbd> | Start and search |
| <kbd>Win</kbd>+<kbd>1</kbd>…<kbd>9</kbd> | That app in the Dock |
| <kbd>Win</kbd>+<kbd>A</kbd> | Quick settings |
| <kbd>Win</kbd>+<kbd>N</kbd> | Notifications |
| <kbd>Win</kbd>+<kbd>V</kbd> | What you copied |
| <kbd>Alt</kbd>+<kbd>Tab</kbd> | Windows |
| Three fingers left or right on the touchpad | Windows |

The swipe is off at first. Switch on **Settings → Shortcuts → Three-finger swipe**. While Harbor runs, it sets three-finger swipes
in Windows to **Nothing**, so that only one switcher appears, and puts your own setting back when it quits.

## Holding files on the menu bar (new)

![A file dropped on Tools, then one dropped on the bar and dragged out again](docs/images/drop.gif)

Drag files, or a picture from a web page, onto the menu bar. It lights up and they wait there while you switch windows. Then
drag them on into another program, one by one, or all together by the sign in front. A right click takes them off again. The
files themselves stay where they are. The bar forgets them when Harbor ends, and deletes its copies of pictures from web pages
at the next start.

| Let go of a file on | What happens |
|---|---|
| **Tools** | Its path for WSL is copied. The button turns green |
| Anywhere else on the menu bar | Harbor holds the file until you drag it on |

## Tools for WSL and security work (new)

<img src="docs/images/tools.png" width="480" alt="The Tools panel">

Drop files on **Tools**, or click one that waits on the menu bar, to copy its path for WSL:
`C:\Users\me\a.txt` becomes `/mnt/c/Users/me/a.txt`, in quotes if it needs them. Several files are put on one line.

**Tools** in the menu bar also converts what you copied (paths, Base64, URL, hex, defang and refang, JWT, SHA-256), shows the
addresses of this PC, and starts programs such as Burp Suite, Caido and Wireshark if they are installed. Everything is worked
out on your PC. A JWT is only decoded; its signature is not checked. Paths assume that WSL mounts drives under `/mnt`, as it
does unless you change that.

## Starting with Windows

Switch on **Settings → General → Start with Windows**. Harbor then starts through a task of its own as soon as you sign in,
without waiting for the other programs that start with Windows. The task is called *Harbor (your user name)* in the Task
Scheduler, so it is not in the list of startup apps in Task Manager.

## Settings worth knowing

| Setting | Where |
|---|---|
| Keep the Dock always visible | Bar → Hide by itself → Never |
| Hide Tools | Bar → Islands → Tools |
| Hot corners | Bar → Hot corners |
| Smaller Start, Recycle Bin, icon size | Bar → Apps |
| Speed and style of the animations | Appearance |
| Clipboard history | Privacy |

Harbor animates even when animations are switched off in Windows. To follow Windows instead, choose
**Appearance → Motion → Like Windows**.

Settings are in `%LOCALAPPDATA%\Harbor\config.toml`.

## Memory

Private working set (the number in Task Manager), one 1920×1080 screen, single runs on the same PC in
December 2026:

| | Before | Now |
|---|---|---|
| At rest | 18 MB | 13–17 MB |
| While Start is open | 38 MB | 31 MB |
| About a minute after closing Start | 32 MB | 20 MB |

It now cleans up after starting, lets go of icons that only Start needed, keeps no second copy of pictures at rest, and
uses the segment heap of Windows. A second, tiny process waits in the background to bring the taskbar back if Harbor crashes.

## Privacy

No telemetry and no account. Harbor goes online only for what you use or switch on: weather, GitHub activity, calendar links, web
addresses you add, and the check for updates, which is off by default. Clipboard history is on by default and stays on your
PC; it skips what password managers mark as private.

## About the pictures

They show Harbor on a real PC. The wallpaper, the name of the network, the addresses and the user name are blurred. The pointer was
added afterwards, and so was the file being dragged.

## Known limits

- Harbor can look for new versions of itself, which is off at first. Changes to Smooth have to be merged by hand.
- *Keep awake* does not stop a laptop from sleeping when its lid is closed.
- Files that cannot go to the Recycle Bin, such as those on some network drives, are deleted for good. Windows asks first.
- Virtual desktops and <kbd>Win</kbd>+<kbd>Tab</kbd> stay with Windows.

## Build it

On Windows, with [Rust](https://rustup.rs) and the Visual Studio C++ build tools:

```
cargo build --release
```

On Linux or WSL, with MinGW-w64 installed:

```
rustup target add x86_64-pc-windows-gnu
cargo build --release --target x86_64-pc-windows-gnu -p harbor-shell
```

The program is then `harbor.exe` in the `release` folder under `target`. [docs/DESIGN.md](docs/DESIGN.md)
explains how it works.

## Licence

[GNU GPL, version 3](LICENSE), like Smooth. You may change it and pass it on, but whoever gets the program must also be able to get its
source code, and the credit to the Smooth contributors has to stay. The crates `motion`, `shapes` and `compose` are under MIT
or Apache 2.0. Weather data by [Open-Meteo](https://open-meteo.com), CC BY 4.0.

Not affiliated with Microsoft, Apple or the Smooth project.
