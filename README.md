# mac-shell

A light desktop for Windows 11 that looks and works like macOS 27: menu bar, Dock, Dynamic Island, search, Mission Control and more, in one small program written in Rust.

**[Download](https://github.com/nylla8444/mac-shell/releases/latest)** · [Guide](docs/GUIDE.md) · [Changes](CHANGELOG.md)

![The desktop in dark: Finder, widgets, the menu bar with the Dynamic Island, and the Dock](docs/dark.jpg)

- **Light.** 24 to 30 MB of memory and a 5.7 MB download. See [the numbers](#the-numbers).
- **Native.** No browser engine, and no graphics card needed.
- **Careful.** Nothing is injected into other programs or into Windows. No administrator rights are needed.
- **Yours.** A settings window, and one text file behind it.
- **Private.** It sends nothing over the internet.
- **Easy to undo.** Quit it, and the Windows taskbar is back. Uninstall it, and Windows' settings are as before.

## What is in it

| | |
|---|---|
| **Menu bar** | clock, battery, sound, Wi-Fi, and the icons of other programs if you like |
| **Dynamic Island** | music, volume, charging, and quick timers |
| **Dock** | at the bottom, left or right; drag to rearrange, folders that open on the spot, hiding, the genie effect |
| **Search** (Alt+Space) | apps, files on all drives, sums, settings, and what you copied |
| **All apps** (Alt+A or the Windows key) | the app grid |
| **Mission Control** (Windows+Tab) | all windows at once, still live, and virtual desktops |
| **App switcher** (Alt+Tab) | one icon per app, as on a Mac |
| **Control Center** | Wi-Fi, Bluetooth, dark mode, brightness, sound |
| **Notification Center** | notifications stacked by app, a calendar, and banners |
| **Widgets** | clocks, calendar, battery, processor and memory, notes |
| **Finder, Preview, Activity Monitor** | light windows for files, for pictures and PDFs, and for what is running |
| **Game mode** | keeps quiet while you play, and slows down the programs you choose |
| **Sign-in page** | a second, separate program, see [below](#the-sign-in-page) |

## Pictures

They were taken on a real screen, with a copy that leaves out private things: the files, notifications, notes, songs and copied texts are made up, the drives have other names, and only ordinary Windows programs are listed. The dark wallpaper is drawn for these pictures and is not in the download.

**The menu, Control Center and Notification Center**

![The menu at the top left, Control Center, and Notification Center with a calendar](docs/panels.jpg)

**The Dynamic Island**: the volume, the charger, the player, quick timers, a running timer, and both at once

![Six states of the Dynamic Island](docs/island.jpg)

**Search**: an app, a sum, and what was copied

![The search box with an app, with a sum and with the clipboard history](docs/search.jpg)

**All apps, and a folder opened from the Dock**

<p>
<img src="docs/apps.jpg" width="49%" alt="The app grid with a search field">
<img src="docs/dock.jpg" width="49%" alt="A folder in the Dock that shows its files">
</p>

**Mission Control and the app switcher**

![Mission Control with five windows and two desktops](docs/mission-control.jpg)

![The app switcher with five apps](docs/switcher.jpg)

**Widgets**, while they are edited

![Six widgets on the desktop, and the gallery to choose more from](docs/widgets.jpg)

**Activity Monitor and Preview**

<p>
<img src="docs/activity.jpg" width="49%" alt="Activity Monitor with the processor use of each program">
<img src="docs/preview.jpg" width="49%" alt="Preview with a picture">
</p>

**Desktop Settings**: four of the nine pages

![The pages Appearance, Dock, Dynamic Island and Game Mode](docs/settings.jpg)

**The same desktop in light**

![The desktop in light](docs/light.jpg)

## The numbers

Measured on 29 December 2026 on one laptop with Windows 11, an Intel Core i5-13500HX and 32 GB of memory. Yours will differ.

**Finding a file by its name**, the first nine results, with six different searches:

| | mac-shell | Windows' own index |
|---|---|---|
| the word is anywhere in the name | **9 to 20 ms** | 140 to 860 ms |
| a word in the name starts with it | **9 to 20 ms** | 13 to 50 ms |
| files it knew about | 150,000 on both drives | 147,000, none of them on the second drive |

So it is about as fast as Windows' index at what that is best at, and many times faster at the rest. The first list of both drives takes about 3 seconds to make, and bringing it up to date less than a millisecond.

**Next to similar programs.** Only mac-shell was measured here. The others are what their makers publish, on other PCs and with other features, so take it as a rough picture.

| | Memory | Download |
|---|---|---|
| **mac-shell 0.1.0** | 24 MB after starting, 30 MB after six hours | 5.7 MB |
| [WacOS](https://github.com/smartworldarafath/WacOS) | 350 to 500 MB, and about 100 MB for its Finder | not stated |
| [Muelle 0.1.55](https://github.com/crafter-station/Muelle) | not stated | 8.3 MB |
| [Seelen UI 2.9.0](https://github.com/eythaann/Seelen-UI) | not stated | 45.4 MB |
| [Everything](https://www.voidtools.com/faq/) (only file search) | about 35 MB for 250,000 files | not stated |

**Processor:** 0.1 to 0.2% of the whole processor (2 to 5% of one core) while the laptop was in use.

[How to measure it yourself](docs/TESTS.md#measuring)

## Install

You need Windows 11, 64-bit.

1. Download `mac-shell-<version>-x64.zip` from [Releases](https://github.com/nylla8444/mac-shell/releases/latest) and extract it.
2. Double-click **Install.cmd**. It installs for you only and needs no administrator.

Windows will probably warn you: the program is new and not signed, because a certificate costs money every year. If you would rather not trust a download, [build it yourself](#build-it-yourself). `SHA256SUMS.txt` beside the downloads has their checksums.

**What the installer changes.** It copies mac-shell to `%USERPROFILE%\.config\mac-shell`, starts it with Windows and adds it to the Start menu. It also does four things you can leave out, by running `Install.cmd` in a terminal with these words behind it:

| Also does this | Leave it out |
|---|---|
| sets the wallpaper | `-KeepWallpaper` |
| turns off Windows' suggestions, ads and silent app installs | `-KeepSuggestions` |
| stops Windows from holding back the programs that start with it | `-KeepDelay` |
| takes widgets and tips off the lock screen | `-KeepLockScreen` |

The old values are written down first.

**To update**, download the new version and run its `Install.cmd`. Your settings and your wallpaper stay.

**To remove it**, double-click **Uninstall.cmd** in the same folder. It puts back everything above. Your settings stay in `%USERPROFILE%\.config\mac-shell`; `Uninstall.cmd -All` removes them too.

## First steps

- **⌘** at the top left has the settings, Lock Screen, and **Quit mac-shell**. To start it again, press the Windows key, type `mac-shell` and press Enter.
- Right-click an icon in the Dock to keep it there. Drag the icons to move them.
- **⌘, Edit Widgets...** puts widgets on the desktop.
- Hide the Dock, move it to a side, or change its size under **⌘, Desktop Settings, Dock**.

The [guide](docs/GUIDE.md) explains every part and every setting.

## If something goes wrong

If mac-shell crashes, a tiny second process brings the Windows taskbar back and starts it again. It gives up after three crashes in a minute. To bring the taskbar back by hand:

```powershell
& "$env:USERPROFILE\.config\mac-shell\mac-shell.exe" restore
```

## Good to know

- **It is young.** It is in daily use on one laptop with Windows 11, and was tried in a virtual machine. Other PCs may show things nobody has seen yet. Please [open an issue](https://github.com/nylla8444/mac-shell/issues).
- Only the main screen has the menu bar and the Dock.
- Windows keep their own buttons, and other programs' File and Edit menus stay where they are. Both would need code inside other programs.
- **Games:** it makes way for full-screen games and does not touch them. No maker of anti-cheat software has said whether they mind programs like this one, so decide for yourself.
- The texts are in English. Dates follow your Windows.

There is a [longer list](docs/GUIDE.md#limits).

## The sign-in page

![The sign-in page in a virtual machine, with test accounts](docs/sign-in.jpg)

A second program makes Windows' sign-in and unlock screen look like that of a Mac. It is **not** part of mac-shell's installer: each works without the other.

> **Be careful with this one.** Windows loads it into its own sign-in screen. It has several ways back to Windows' own sign-in, but it was only used on one real PC and in a virtual machine. Read [its README](signin/README.md) first, above all [when you cannot get in](signin/README.md#when-you-cannot-get-in).

## Privacy

- mac-shell sends nothing over the internet. A web search opens in your browser.
- What you copied is only remembered when you switch that on, only in memory, and never written to the disk. It is gone after 8 hours, when mac-shell ends, or when you switch it off. What programs mark as private, as password managers do, is left out. A password copied from a program that does not mark it is kept like any other text.
- The Dynamic Island reads the title, artist and cover of the song from Windows. They are only kept in memory, and `island.music = false` stops it.
- Alt+Tab, Windows+Tab and the Windows key need a keyboard hook. It only reacts to those and to the keys used while switching, and never stores a key or passes it on. It also sends one unused key and one empty mouse movement, so that menus stay closed and Windows allows the switch.
- Notifications are read only while Notification Center is open and are not saved.
- The networks nearby are read only while the Wi-Fi list is open and are not saved. Windows only shows them while its Location setting is on, and may mark mac-shell there as a program that asked.

## Build it yourself

You need [Rust](https://rustup.rs) with the MSVC tools.

```powershell
git clone https://github.com/nylla8444/mac-shell
cd mac-shell
cargo build --release
.\Install.cmd
```

`cargo test` runs the unit tests, and [docs/TESTS.md](docs/TESTS.md) describes the others. `tools/release.ps1` builds the files for a release.

## License and credits

[MIT](LICENSE). The text is set in [Inter](https://github.com/rsms/inter) by The Inter Project Authors, under the SIL Open Font License (`assets/Inter-LICENSE.txt`). Inter is opened by mac-shell alone and is not installed in Windows. The wallpapers and symbols are its own. What else is inside is in [THIRD-PARTY.txt](THIRD-PARTY.txt).

mac-shell is not made by Apple or Microsoft and has nothing to do with them. macOS, Mac, Finder, Mission Control and Dynamic Island are trademarks of Apple Inc. Windows is a trademark of Microsoft.
