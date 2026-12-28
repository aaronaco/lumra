# mac-shell

A light desktop for Windows 11 that looks like macOS 27: a menu bar with a Dynamic Island, a glass dock, a search box, Control Center, Notification Center, app switching with Alt+Tab, all windows at once with Windows+Tab, and a settings window. One small Rust program, no web view, no graphics card needed, and nothing is injected into other programs.

![Dark, with the menu, Control Center and the dock put together from three pictures](docs/dark.jpg)

![The same in light](docs/light.jpg)

![The Dynamic Island: quick timers and battery, a running timer, a song, the player, the volume and the charger](docs/island.jpg)

![Desktop Settings in light and dark](docs/settings.jpg)

![Notification Center in dark and light, with made-up notifications](docs/notifications.jpg)

## Install and remove

```powershell
cargo build --release
.\install.ps1        # no admin rights needed
.\uninstall.ps1      # puts everything back the way it was
```

`install.ps1` starts mac-shell with Windows, adds it to the Start menu, sets the wallpaper (`-KeepWallpaper` skips that), turns off Windows' suggestions, ads and silent app installs (`-KeepSuggestions` skips that), stops Windows from holding back the programs that start with it (`-KeepDelay` skips that) and takes widgets and tips off the lock screen (`-KeepLockScreen` skips that). It saves the old values first in `before.json`.

## Make it yours

Choose **Desktop Settings** in the ⌘ menu, the gear in Control Center, or **Dock Settings** after a right-click on the space between dock icons. Sliders show their effect while you drag them. The **Wallpaper** page has the pictures of mac-shell and of Windows and the last ones you used, and takes your own with **Add Photo...**. With several virtual desktops, Windows keeps a picture for each, and this changes the one you are on.

Everything is kept in one text file, `%USERPROFILE%\.config\mac-shell\config.toml`. Edit it by hand if you like (**Settings File** in the window opens it); saved changes apply within about two seconds.

| Setting | What it does |
|---|---|
| `look.theme` | `auto`, `light` or `dark` |
| `look.glass` | 0 is clear, 1 is strongly tinted, as the Glass slider in Control Center |
| `look.corner` | corner roundness |
| `look.font` | `Inter`, which comes with mac-shell, or the name of any installed font |
| `bar.height`, `bar.text`, `bar.clock_date`, `bar.clock_time` | size, text colour and clock format |
| `bar.show_cpu`, `bar.show_ram`, `bar.show_battery_percent` | extra readouts |
| `widgets.cards`, `widgets.seconds` | the widgets on the desktop, and the second hand of the clock |
| `bar.tray`, `bar.tray_hide` | the icons of other programs in the menu bar, and which of them stay behind the chevron |
| `notifications.banners` | our own banners for new notifications in place of Windows' |
| `island.enabled`, `island.idle` | the Dynamic Island, and whether the small pill also shows when nothing happens |
| `island.music`, `island.volume`, `island.power` | what it shows |
| `island.player` | only listen to one program, for example `"spotify"` |
| `island.timers` | the quick timers in minutes, up to four, for example `"3 5 20 60"` |
| `island.sound` | ring when a timer ends |
| `dock.side` | the edge of the screen where the dock stands: `bottom`, `left` or `right` |
| `dock.size`, `dock.magnify`, `dock.gap` | icon size, growth under the mouse, space to the edge of the screen |
| `dock.autohide`, `dock.autohide_delay` | slide away when not used, and how long the mouse rests at the dock's edge to bring it back |
| `dock.icon_plates`, `dock.hide_windows_taskbar` | behaviour |
| `dock.background` | a grey dot under apps that go on running after their last window closed |
| `switcher.enabled` | `false` gives Windows' own Alt+Tab back |
| `overview.enabled` | `false` gives Windows' own Windows+Tab back |
| `search.windows_key` | what the Windows key opens on its own: `apps`, `search`, or `start` for Windows' Start menu |
| `lock.mac_style` | **Lock Screen** in the ⌘ menu shows a large clock and your name, `false` gives Windows' own lock screen |
| `lock.hotkey` | shortcut for it, normally Ctrl+Alt+Q, `""` for none |
| `lock.display_off` | seconds until the display goes off on it, 60 as on Windows' own, `0` for never |
| `lock.wallpaper` | Windows' own lock screen shows the wallpaper and follows when it changes, `false` leaves it alone |
| `search.hotkey`, `search.apps_hotkey`, `search.files`, `search.web` | shortcuts and what is searched |
| `search.clipboard`, `search.clipboard_hotkey` | remember what was copied (off at first), and the shortcut that shows it |
| `game.enabled`, `game.when`, `game.games` | game mode: on at first, for games or for any full-screen app, and the file names of games it does not know |
| `game.ask`, `game.ask_after`, `game.not_games` | ask once after an app that could be a game, when it had the whole screen this many seconds, and the file names of those that are none |
| `game.slow` | programs that run slower during a game, with a slash between them (none at first) |
| `search.skip` | names of folders that the file search leaves out, such as `"Games, Backup"` |

Dock icons are listed in `pins.txt` in the same folder, one per line, in order. Drag the icons to change the order, or right-click one to keep or remove it.

## Turn it off and on

- Off: **⌘ menu, Quit mac-shell**. The normal Windows taskbar comes back.
- On: press the Windows key, type `mac-shell` and press Enter.
- To stop it starting with Windows: **Settings, Apps, Startup**, then switch off mac-shell.

## Use

- **Alt+Space** opens search: apps, sums, Windows settings pages, files and the web. Files and folders are found by name on all built-in drives, not only where Windows' own index looks. Every word has to be in the name, or in the name of a folder around it (`school report`), in any order. mac-shell keeps its own list of names (one small file per drive in the `files` folder of the settings folder) and brings it up to date from the change journal of the drive when you open the box, so nothing runs in between and no administrator rights are needed. Left out are hidden files, folders that belong to programs (Windows, Program Files, AppData, node_modules, folders that start with a dot and so on) and those in `search.skip`. What is written inside files is not searched.
- **What you copied**: switch on "Remember what I copied" in Desktop Settings > Search. Then the round button beside the empty search box, Ctrl+4, the right arrow or **Alt+Shift+V** shows the texts and files you copied in the last 8 hours, up to 50. Type to find one. Enter or a click pastes it into the window you came from, Ctrl+Enter only copies it, Delete forgets it, and the last line forgets all. Pictures are not kept.
- **Alt+A**, or the colourful first dock icon, shows all apps.
- Click a dock icon to open, switch to or minimise an app. Right-click for its windows and to quit it.
- An icon hops until its app is open. A minimised window bends into its icon and comes back out of it, like the genie on a Mac. Click the icon again on the way to turn it round. `minimize = "scale"` or Settings > Dock gives the simpler way back.
- A **grey dot** under an icon: the app has no window any more, but still runs, as chat programs do. Right-click it and choose **Stop Running in Background** to end it. It is asked in the way Windows asks when you sign out, and ended after two seconds if it is still there.
- **Folders in the dock** stand beside the bin. At first there is Downloads. Click one to see what is in it: files open, folders open on the same sheet, and a second click or Escape closes it. The arrows, Enter and Backspace work too. Right-click it to sort it or to take it out of the dock. Drag a folder into the dock to add it, or right-click the space between the icons and choose **Add Folder...**. There is room for 8. They are listed in `folders.txt` in the settings folder.
- Drag a dock icon to move it. Drag an open app to the left of the divider to keep it in the dock, and drag an icon high above the dock to remove it. Escape cancels.
- **Alt+Tab** switches between apps as on a Mac: tap it for the previous app, or hold Alt to see all of them. Tab, Shift+Tab, the arrows or the mouse choose, Escape cancels, Q quits and H hides the selected app.
- **Windows+Tab** shows all open windows at once, still live, as Mission Control on a Mac. Click one, or choose with the arrows and Enter. Escape, a click between them or Windows+Tab again goes back. The row at the top has Windows' virtual desktops: click one to go there, or the plus for a new one. Minimised windows stay in the dock.
- The **Windows key** on its own opens all apps, and closes them again. All shortcuts with it, such as Windows+E or Windows+L, work as before.
- To hide the dock when it is not used: right-click the space between its icons, or open the ⌘ menu, and choose **Turn Dock Hiding On**. Rest the mouse at the edge where the dock stands to bring it back. Windows then get the whole screen.
- To move the dock, right-click the space between its icons and choose Left, Bottom or Right under **Position on Screen**, or use Desktop Settings > Dock. At the sides, names and menus open beside the icons, and the icons get smaller earlier because the edge is shorter.
- The black pill in the middle of the menu bar is the **Dynamic Island**. It grows to show a new song, the volume while it changes, the charger and a low battery. While music plays it keeps the cover and moving bars; click it for the player with pause, back and next, and click the song there to go to the program that plays it. It works with every player and browser that shows up in Windows' own media controls.
- Click the empty pill for the battery and **quick timers**. A running timer counts down in the pill; click it to pause or cancel. When it ends the pill grows and Windows' alarm sound plays for up to 30 seconds. Right-click the island to start a timer while music plays. `mac-shell timer 90` starts one of 90 seconds, `timer 0` cancels it.
- **Activity Monitor** in the ⌘ menu (or in search) lists the programs that run, with their processor time and memory. Click a column to sort by it, type to search, and Delete or the cross asks before it stops the chosen one. Programs that Windows needs cannot be stopped there. It looks every two seconds, and not at all while it is minimised.
- The two-switch icon next to the clock opens **Control Center**: Wi-Fi, Bluetooth, dark mode, dock hiding, settings, and sliders for brightness, sound and the glass. Click the round button of Wi-Fi or Bluetooth to switch it. The rest of the Wi-Fi capsule opens the list of networks nearby: click one that this PC knows to join it. A new one opens Windows' own list, which asks for the password. The rest of the Bluetooth capsule opens Windows' list of devices.
- **Ctrl+Alt+Q**, or Lock Screen in the ⌘ menu, locks the PC. With the [sign-in page](signin) (a program of its own) switched on, that page comes at once. Otherwise it is a screen as on a Mac: the wallpaper, a large glass clock, and your picture and name. Any key or click leads to Windows' own password box, so mac-shell never sees your password. It is a screen saver that Windows starts and protects, and it never starts by itself. If it does not appear, the PC is locked in the normal way. **Win+L** cannot be changed and opens Windows' own lock screen.
- **Finder** (`mac-shell finder [folder]`): a light window for files. File Explorer stays as it is and stays the standard. The sidebar has your folders, drives with free space and the Trash; drag a folder there to keep it. View as icons (Ctrl+1) or list (Ctrl+2). Type in the search to find names in this folder and below. Space shows Quick Look, Enter opens, F2 renames, Ctrl+Shift+N makes a folder, Ctrl+D duplicates, Ctrl+Z undoes, Ctrl+H shows hidden files, Ctrl+N opens another window. Copy, cut, paste and dragging work with File Explorer. Delete always goes to the Recycle Bin, never further; where there is none, it refuses. "More..." in the right-click menu shows Windows' own menu. The look is kept in `finder-view.txt` and your sidebar folders in `finder-sidebar.txt`, both in the settings folder. There is no view as columns, and while a window shows a folder, the folders above it cannot be renamed.
- **Preview** shows pictures and PDFs in a light window: `mac-shell preview <file>`, or without a file to choose one. It reads PNG, JPEG, GIF, BMP, TIFF, ICO and PDF, and WebP, HEIC and AVIF when Windows has the codec. Zoom with Ctrl and the wheel, Ctrl +, -, 0 (fit) and 1 (real size), or a double-click. The left and right arrows go through the pictures of the folder, R turns the view, Ctrl+C copies, Esc closes. PDFs have a list of small pages at the side. To have it in Explorer's "Open with" list, run `tools/preview-open-with.ps1`; `-Undo` takes it out again. Your default programs stay as they are. Files are only read, never changed, and nothing is sent anywhere or remembered. Limits: only the first picture of a GIF, no text selection or search in PDFs, no PDFs with a password.
- **Widgets**: choose Edit Widgets... in the ⌘ menu to put glass cards on the desktop: a clock, a calendar, the date, the battery, processor and memory, and notes you can type in. Each comes in small and medium. Drag them anywhere, they snap to a grid and never overlap. They lie behind all windows. Right-click one to change its size or remove it. Nothing needs the internet, and without widgets this part costs nothing. Notes are plain text files in the settings folder.
- **Icons of other programs**: chat apps, VPNs, Steam and others put small icons into the Windows taskbar. With `tray = true` under `[bar]`, or the switch in Desktop Settings > Menu Bar, they appear in the menu bar, left of the other symbols. Click, double-click and right-click go to the program as in Windows. When there are many, a chevron shows and hides the rest; right-click it to choose which programs stay behind it. This is off by default because it is new: while it is on, programs find a window of mac-shell before the Windows taskbar, and it passes everything on. When mac-shell ends, they find the taskbar again. Small windows that programs open from their icon may still appear at the bottom, and tools that change the Windows taskbar may not work together with it.
- **Notification banners** (Settings > Menu Bar, off at first): a new notification slides in at the top right and leaves after five seconds, or stays while the mouse is on it. Click it to open the app, use the cross to clear it, or push it to the right to send it away; it then stays in Notification Center. There are none in full screen, while a recording covers the screen, in Do not disturb, or while the PC is locked. Meanwhile the window of Windows' own banners is fully transparent and lets the mouse through; their sounds stay, and no setting of Windows changes. It can be seen again as soon as you switch this off, quit, or mac-shell crashes, and always after signing in again. Alarms, calls from Phone Link and questions of Windows keep Windows' banner, because they have buttons. Apps whose banners you switched off in Windows get none here either. This finds that window on an English Windows; in other languages both banners show. What a notification says is never saved or sent anywhere.
- Click the clock for **Notification Center**: your notifications, stacked by app, and a calendar. Click a stack to open it, the cross to clear it. It reads the same list as Windows, so what you clear is gone there too.
- Scroll on the menu bar to change the volume.
- Tray icons of other programs: **⌘ menu, Show Windows Taskbar**.

## If something goes wrong

If mac-shell crashes, a tiny guard process brings the Windows taskbar back and starts it again, and gives up after three crashes in a minute. To bring the taskbar back by hand:

```powershell
& "$env:USERPROFILE\.config\mac-shell\mac-shell.exe" restore
```

## Limits

- Other programs' File and Edit menus cannot be shown in the bar, and windows keep Windows' own buttons. Both would need code injected into other programs, which can upset game anti-cheat software.
- Only the main screen is supported.
- Windows running as administrator cannot be minimised or closed from the dock.
- The password box and the lock screen of Win+L are still Windows' own. Clicking a notification in Notification Center opens the app, not the exact message. Quick replies and Focus are only in Windows' own panel.
- Windows also shows its own volume bar at the bottom when the volume changes.
- In a full-screen app a timer rings for 10 seconds, and the island shows it once you leave the full screen. With mac-shell closed nothing rings; it tells you at the next start, up to 10 minutes later.
- The dock and the menu bar make way for full-screen apps. Recording the screen, for example with Snipping Tool, does not count as one, so they stay.
- Windows can only be moved to another virtual desktop in Windows' own view, because there is no documented way for other programs to do that.
- While a program running as administrator is in front, Windows' own Alt+Tab, Windows+Tab and Start menu appear. In full-screen apps and games they do too, unless `fullscreen = true` is set under `[switcher]`. That keeps the keyboard hook running during games, and no maker of anti-cheat software has said whether that is fine.
- Control Center changes the brightness of the built-in screen only. Passwords of new Wi-Fi networks stay in Windows' own list.

## Game mode

While a game has the whole screen, the desktop stops what nobody can see then: the menu bar, the dock and the widgets are not updated, and no banners appear. When you leave the game, also for a moment, everything goes on at once.

The programs you choose in Desktop Settings > Game Mode run slower meanwhile. They get a lower priority and what Windows calls efficiency mode, stay open, and have what they had before as soon as you leave the game. How they were stands in `slowed.txt` until then, so that a crash does not leave them slow (`mac-shell restore` undoes it too). Programs that run as an administrator cannot be changed. Windows, the sound, and programs of Riot and of known anti-cheat makers are never slowed, also when they are on the list.

The game itself is not opened or changed. mac-shell asks Windows which program has the screen, and looks for it in the list of games that Windows keeps (`HKCU\System\GameConfigStore`, only read) or in the folders of Steam, Riot, Epic, GOG and Xbox. For any other program it reads the names of the files beside it, once, because most games come with some that nothing else has, such as `UnityPlayer.dll` or `steam_api64.dll`. Browsers, players and the like are never games.

When it still does not know, it asks, for example, "Was Chess a game?" at the top right after you leave a program that had the whole screen for a minute. It asks once for each program until the desktop starts again, and an answer is kept in the settings file. Both lists can be changed in Desktop Settings > Game Mode.

It cannot make the graphics faster. It helps when something else needs the processor at the same time.

## The sign-in page

[`signin`](signin) is a second program, for signing in to Windows and unlocking it with a page that looks like the lock screen of a Mac. It shares the drawing with the desktop and nothing else: it is built, installed and removed on its own, and each works without the other. Windows loads it into its own sign-in screen, so it is kept small, and Windows asks for administrator rights before it goes in. Nothing of the desktop runs there. `bash signin/pack.sh` builds it. Read [its README](signin/README.md) first, also for what to do when you cannot get in.

## Privacy

- mac-shell sends nothing over the internet. A web search opens in your browser.
- What you copied is only remembered when you switch that on, only in memory, and never written to the disk. It is gone after 8 hours, when mac-shell ends, or when you switch it off. What programs mark as private, as password managers do, is left out. A password copied from a program that does not mark it is kept like any other text.
- The Dynamic Island reads the title, artist and cover of the song from Windows. They are only kept in memory, and `island.music = false` stops it.
- Alt+Tab, Windows+Tab and the Windows key need a keyboard hook. It only reacts to those and to the keys used while switching, and never stores a key or passes it on. It also sends one unused key and one empty mouse movement, so that menus stay closed and Windows allows the switch.
- Notifications are read only while Notification Center is open and are not saved.
- The networks nearby are read only while the Wi-Fi list is open and are not saved. Windows only shows them while its Location setting is on, and may mark mac-shell there as a program that asked.

## Tests

`cargo test` runs the unit tests, and in the folder `signin` those of the sign-in page. The scripts in `tools` test the running program: `test-taskbar`, `test-mouse`, `test-search`, `test-daily`, `test-full` (screen recording and full-screen apps), `test-center` (Notification Center, with made-up notifications), `test-drag` (moving dock icons), `test-stack` (folders in the dock and grey dots, with the real mouse; `-Folder` drags one of your own), `test-game` (game mode, with a made-up game that covers the screen for half a minute), `test-game-kinds` (how it finds out what is a game), `test-clips` (what was copied; it uses the real clipboard and puts back what was there) and `test-hide` (for both, `-Mouse` also uses the real mouse). `test-switch` presses the real Alt+Tab on small windows of its own, so leave the keyboard alone for 20 seconds. `test-keys.sh`, `test-lists.sh` and `test-activity.sh` use real keys and a real mouse, and only do that in a virtual machine: for the Windows key and Windows+Tab, for the lists in the menu bar, and for Activity Monitor. `test-vm.sh` runs one of the other scripts on the desktop of that virtual machine. `test-dock-side` moves the dock to all sides of the screen. `test-twice` clicks the titles of the running menu bar twice with the real mouse. `test-widgets` adds, moves and removes widgets. `test-finder` works with files that it makes itself, and sends one of them through the Recycle Bin and back. `test-preview` opens pictures and PDFs that it makes itself. `test-tray` tries the icons of other programs and only runs in a virtual machine. `test-banners` shows banners for made-up notifications, and its copy only writes down when it would hide Windows' own. `test-hush` does that for real, next to real notifications, and `test-sound.sh` takes the sound card away and brings it back; both only run in a virtual machine. `test-control` switches everything in Control Center and puts it back (run it in a normal terminal). Real clicks only happen while one of mac-shell's own windows is under the pointer (`guard.ps1`). `test-settings` uses every kind of control in Desktop Settings. `test-island` tries the Dynamic Island with a silent player of its own (`player.ps1`) and changes the volume by one step for a moment. It also runs timers, and mutes only its own copy when the alarm plays (`sound.ps1`). `test-click` clicks the island with the real mouse, after everything that brings another part to the front. `test-motion` films a window that is minimised and an app that starts. `test-apps` does that with six real programs, started with empty profiles and closed again. `test-glass` checks that the dock shows the colours that are behind it now. `test-ask` answers the question before a restart or shutdown, and the PC never really restarts: a copy with its own settings folder (`MAC_SHELL_CONFIG`) only writes down what it would have done. `test-curtain` checks our lock screen without locking the PC. With `-Live` Windows starts it as a screen saver, without a password (run that in a normal terminal). `test-lock` checks that Windows' lock screen follows the wallpaper, without changing either of them. `lock-screen.ps1` turns the widgets and tips on the lock screen off or back on (`-Undo`), and as an administrator also the blur behind the password box (`-ClearSignIn`). `startup.ps1` shows how long after signing in mac-shell was ready. `test-smooth` measures how evenly the dock follows the mouse, and `test-memory` what stays in memory after using the app grid. `test-start-menu.ps1` checks the Start menu entry (run it in a normal terminal), `test-install.ps1` checks that uninstalling restores every setting, and `measure.ps1` measures memory and CPU. Quit mac-shell before running them.

## Credits

The text is set in [Inter](https://github.com/rsms/inter) by The Inter Project Authors, under the SIL Open Font License (`assets/Inter-LICENSE.txt`). Apple's own San Francisco is only licensed for Apple platforms. Inter is opened by mac-shell alone and is not installed in Windows, so other programs look the same as before.
