# reSaustralasia

**Status:** playable from start to end, in version 0.4.0.

![reSaustralasia: pigs in the desert by the water, with slabs of stone, painted sand and a sign that warns of mines, in 21:9](docs/screenshots/mine-sign.jpg)

*Six armies, one map, and not a soldier among them who ever turned down seconds.*

reSaustralasia is a native Linux and Windows port of the PC game **Hogs of War** (2000), in Germany *Frontschweine*. It plays the whole game, from the training camp to the last mission, without the original program and
without Wine. Play it as it was, or in widescreen, with sharp letters, smooth motion and a controller that knows what it is holding.

## Bring your own pigs

The download contains **nothing of the game**: no maps, pictures, sounds, films or texts, and no part of its program. The pigs have to come from your own copy, the one from GOG. At the first start you show it to the program, which reads it once,
changes nothing in it and copies what it needs into a folder of its own. Nothing is downloaded.

## What's in the trough

![A finer pig from the front, a part of the picture](docs/screenshots/pig-from-the-front.jpg)

- **The whole war:** the training camp and all 25 missions, with squad, promotions, medals, war map, newspaper and films.
- **Two styles.** **Original** is the PC game as it was shipped, quirks included. **Modern** adds the improvements below, each a setting of its own. [All 29 settings](docs/settings.md).
- **A wide, sharp picture** in the size of your window, with as many frames per second as your screen can show. The game itself keeps its 25 steps per second.
- **Sharp letters and menus,** drawn along the lines of the original ones. The clock, the weapons and all else that lies over a battle keep the original pixels, without the blur.
- **Painted ground:** grass with blades, sand with ripples, rock with joints, patchwork that looks sewn. Your PC paints it after the pictures of your own game while you read your orders. If you are quicker than the brush, the battle begins all the same and the ground catches up.
- **Finer pigs:** rounder bodies, proper buckles and boots, and a tail that curls. Your PC makes them from the pigs of your own game, as fine as it can manage.
- **The light of the PlayStation version:** pigs have a bright side and a dark side. In looks, that is.
- **Controllers:** plug one in while you play. Both sticks work, and the texts show the buttons of the one you hold. Pull it out in your turn, and the game pauses. Several players can pass one round, or everybody takes one of their own.
- **A mouse** in all menus and in the pause.
- **Voices you can hear:** in Modern, the music gets softer while somebody speaks.
- **Surround** for 5.1 and 7.1: what blows up behind you is meant to be heard behind you. Whether it is, see [Not in the rations yet](#not-in-the-rations-yet).
- **Enemies that find their way:** in the shipped game, a slip keeps the computer's pigs from ever finding a path round an obstacle. In Modern they find it. You may miss the slip.
- **Two to four players** on one PC, with the computer filling the empty places.
- **Two to four PCs in your home network:** open a room under NETWORK on the page for several players, and the others find it there or come in by its address. Every language plays with every other. Not over the internet.
- **Every battle is written down** and can be watched again.

## Kit inspection

- **The game:** Hogs of War from GOG, in **English, French, German or Spanish**: the setup program or the installed game, unchanged. Known are the setup programs `setup_hogs_of_war_2.0.0.6.exe`, `setup_hogs_of_war_french_2.0.0.10.exe`,
  `setup_hogs_of_war_german_2.0.0.6.exe` and `setup_hogs_of_war_spanish_2.0.0.6.exe`. If a patch such as HogsFix was put into your game, take the setup program. Other builds and the CD version are not read; the program says so when you try one.
- **The computer:** 64-bit Linux (glibc 2.31 or newer, which most distributions since 2020 have) or 64-bit Windows, and a graphics card with Vulkan, Direct3D 12 or OpenGL.
- **Room:** about 410 MB for the files of the game.

## Basic training

1. **Windows:** unpack the zip into a folder of its own and start `resaustralasia.exe`. The program is not signed, so Windows may show "Windows protected your PC" at the first start: choose "More info", then "Run anyway".

   **Linux:** make the AppImage executable (in most file managers under Properties, or with `chmod +x`) and start it.
2. Show it GOG's setup program or the folder of the installed game, or drop either on the window. If it finds several games in a folder, it asks which one you mean. Half a minute later at most, the pigs are in.
3. Choose your style, Original or Modern, and *Play*. If you have never thrown a grenade with trotters, say yes to the training camp.

You can change the style and every setting later under OPTIONS, SETTINGS.

## Which trotter goes where

| | Key | Controller |
|---|---|---|
| walk and turn | arrows | left stick, directional pad |
| use the weapon, confirm | space | A / cross |
| jump | right Shift | X / square |
| choose a weapon | Return | B / circle |
| put the weapon away | Backspace | Y / triangle |
| aim up, aim down | Page Up, Page Down | right trigger, right shoulder button |
| look around | right Ctrl | right stick, left shoulder button |
| pause | Escape | Start |
| help in the menus | F1 | the small button in the middle, left |
| full screen and back | Alt+Return | |

In the menus, Return confirms, too, and Backspace goes back. In Modern, B or circle goes back there and answers questions with no; in Original it says yes, as the shipped game does.

Keys and buttons can be changed under OPTIONS, CONTROLS.

## Where the rations are buried

On Linux in `~/.local/share/resaustralasia`, on Windows in `%APPDATA%\resaustralasia`:

- `squad.hogswar`, `squad-2.hogswar` to `squad-8.hogswar`: your squads, one file for each of the eight places. The game saves only when you do, with SAVE TEAM on the page of your squad.
- `settings.txt`: the settings. Whatever is not understood there is left out, and the log says so. `player.txt` holds volumes, keys and buttons.
- `plays`: the battles that were written down
- `logs`: the logs of the last ten starts
- `game`: the copy of the game's files

![The war map: Saustralasia, and who owns which part of it](docs/screenshots/map-of-saustralasia.jpg)

## Not in the rations yet

- **No play over the internet.** Only PCs in the same home network find each other.
- **Only the game from GOG,** not the CD.
- **French and Spanish:** nobody who speaks these languages has read the words that we added (settings, start panel, messages).
- **Surround** may come from the wrong side: nobody has heard it on real speakers yet. SURROUND under OPTIONS, SETTINGS, SOUND switches it off.
- **From a slow hard disk,** the picture can still halt for a moment when a line is spoken in the first seconds of a battle. After that, lines and music are read ahead.
- **A secret of the makers** works only by half: you get the reward, but not the choice of any mission that belongs to it.

Something wrong? Please open an issue: <https://github.com/MissingTheDao/reSaustralasia/issues>. The newest file in `logs` helps, and the newest one in `plays` if a battle was strange: with it we can play the battle again step by step. The log names
folders of your PC, and with them perhaps your name, so look at it first.

## What was tested

Tested with version 0.4.0, 2 January 2027. Where another version stands, it was tested with that one.

| | Result | How |
|---|---|---|
| Whole game, start to end | passed | by machine: all 25 missions won by a script, 25 of 25; by a person: the camp and the first missions in German, the first mission in English |
| Compared with the original | passed | by machine: each game step of all 25 missions and of hundreds of battles by lot; all pictures of the films; menus and battles by screenshots |
| Linux | passed | by a person: one system (CachyOS), AMD graphics card, real screen; by machine: hidden |
| Windows | passed | by machine: Windows 11 on one small office PC with built-in Intel graphics, menus and first mission, with a build shortly before this one; the final file under Wine, first start to the first newspaper |
| Discs and editions | passed | by machine: GOG's English, French, German and Spanish setup programs. Not tried: the CDs, other builds |
| Languages | passed with known issues | by machine: all four; by a person: German and English. Our own words in French and Spanish were read by nobody who speaks them |
| Controllers | passed | by a person on Linux: Steam Controller, 8BitDo SF30 Pro over Bluetooth (0.3.0); all others by a virtual pad only |
| Updating | passed | by machine, on Linux: from 0.3.0; squads and settings |
| Setup | passed | by machine: GOG's setup programs and folders of an installation |
| Sound | passed with known issues | by a person: stereo; surround by machine only, nobody has heard it |
| Speed | passed | by machine: 49 to 66 pictures a second at 1920x1080 in Modern on a small office PC with Intel graphics, the weakest PC measured; over 2,000 on a fast one at 2560x1440 |

**Battles in the home network:** by a person, one whole battle of two players in two windows on one Linux PC; by machine, one between a Linux and a Windows PC, and nearly 140 of three and four players on one PC.

**Not tried by anybody yet:**
- two PCs in a real home network that find each other by themselves, and a battle between two PCs by hand
- graphics cards by NVIDIA, Windows 10, a Steam Deck
- controllers on Windows
- surround on real speakers
- most missions by hand

Details: [docs/tested.md](docs/tested.md).

## Testers wanted

We can only try this on a few computers. If you have an NVIDIA card, Windows 10, a Steam Deck or a controller we don't know, tell us how it runs: [open an issue](https://github.com/MissingTheDao/reSaustralasia/issues) with your system, graphics card, controller and the newest log. "Everything works" helps us too. The log can contain folder names with your user name, so please have a look at it first.

## How it was made

reSaustralasia was written mostly by AI (Anthropic's Claude) under the direction of its maintainer, who sets the goals, plays the builds and decides what ships.

Its functions were written anew in Rust after reading the program of the game. The rules of a battle were then run beside the machine code of that program and compared step by step; menus and pictures were compared by screenshots, or only looked at. No file of the game, and nothing a machine made out of its program, is in this repository. Of other projects around this
game only the method and the measures for the finer ground were taken over, from FrontschweinCore, and no leaked material was used.

What it consists of, how to build it and what the command line can do: [docs/building.md](docs/building.md).

## Licences and credits

- **reSaustralasia:** MIT or Apache-2.0, as you like (`LICENSE-MIT`, `LICENSE-APACHE`). That is about this program only.
- **HogsFix** by Torisutan (MIT): its list of the PC game's faults told us where to look. <https://github.com/Torisutan/HogsFix>
- **FrontschweinCore** by RatchCore (MIT): the finer ground follows its method. `LICENCE-FRONTSCHWEINCORE.txt`. <https://github.com/ratchcore/FrontschweinCore-Mod>
- **SDL3** (zlib licence): `LICENCES-SDL3.txt`. **The Rust libraries** inside the program: `LICENCES-OF-LIBRARIES.txt`. Both files are in the downloads.
- **The AppImage runtime** (MIT), which contains other libraries, is the beginning of the Linux package: `LICENCES-APPIMAGE.txt`, in that download.
- **Open Sans** and **Noto Sans** (SIL Open Font License 1.1): the letters in the icon and the pictures of `docs/art` are their outlines. `LICENCE-FONTS.txt`.

Hogs of War, its name, pictures, sounds and texts belong to their owners. reSaustralasia is a fan project, not affiliated with or endorsed by them.

*Dismissed. The canteen is open.*
