# reSaustralasia

A new program for the PC game *Hogs of War* (2000), written from the ground up in readable Rust. It runs on Linux and Windows and plays the
game from **your own copy**. There is no file of the game in here, and none will be.

Not connected with, and not endorsed by, the makers or owners of Hogs of War.

## What you need

- The game from GOG, in German or English: its setup program `setup_hogs_of_war_2.0.0.6.exe` or `setup_hogs_of_war_german_2.0.0.6.exe`, or the
  installed game. Other languages, other builds and the CD version are not read yet, and the program says so.
- An installed game must be unchanged. If a fan patch such as HogsFix was put into it, take the setup program instead.
- A graphics card with Vulkan, Direct3D 12 or OpenGL.

## The first start

Start `resaustralasia`. The panel that comes up has a line for the game files: choose GOG's setup program or the folder the game is installed
in, or drop it on the window. The files are read, never changed, and what the new program needs is written into a folder of its own. After
that, choose *Play*.

Mouse, keyboard and controllers work everywhere, and the texts show the buttons of the controller you hold.

## Original, Modern and your own mix

Changes are switches under *Options*, *Settings*.

| | Original | Modern |
|---|---|---|
| Picture | 4:3 pages, rough edges, haze | fills wide screens (tried up to 21:9), smooth edges, clear view |
| Letters, menus | soft, as in the files | drawn anew with clean edges |
| Clock, weapons, map signs and all else that lies over a battle | soft | the pixels of the files, sharp at any size |
| Light | even, as on the PC | coloured lamps from the numbers in the game's files, as on the PlayStation |
| Menus and pause | the pace of the PC game | 60 steps a second, a key counts at once |
| Sound | music and films as shipped, "surround" is the same as stereo | music gets softer while somebody speaks, films follow your volume, surround comes from where things are (5.1 and 7.1) |
| Faults of the game | left in, but for the three below, which have switches of their own | repaired |
| Computer's pigs | look for a way and, by a slip in the game, never find one | find it and walk |

Apart from that last line a battle goes by the rules of the shipped game in both.

### What is repaired in both styles

Three switches keep the game from stopping. They are on in Original, too; whoever wants the shipped game to the end switches them off (*Fixes*).
What is said here about the shipped game was tried with its own program.

| Switch | What happens in the shipped game, and with the switch off | On |
|---|---|---|
| *Campaign end* | When the last mission is won with more than two pigs lost, the campaign is over and the choice of levels for several players comes. The way back leads to the main menu; whoever begins a battle from there crashes the shipped game, and gets a message here | the campaign is over, too, and the main menu comes |
| *Crash guard* | The shipped game crashes when a pig climbs into something that is not there, when a gun that is not there is fired or the view jumps to it, and when an effect loses its place because of too many explosions. Here the battle ends then, and a message says why | nothing happens, and the battle goes on |
| *Camp end* | Without its only pig the training camp stands still for ever. Our pause still opens and leads out. The game takes good care of that pig, though: we have found no way to lose it, on no tile of the camp | the camp counts as failed |

With *Last mission*, which is on in Modern, the last mission can be fought again after such a victory; *Campaign end* then has no part in it.
In a few other places, such as behind the lowest edge of the map, the shipped game reads whatever lies in its memory and goes on. That cannot be
repeated, so the nearest sensible number is taken there in both styles.

If you change a single setting the style is your own mix. It is kept while you try the other two.

## If something goes wrong

The program keeps its things in `%APPDATA%\resaustralasia` on Windows and in `~/.local/share/resaustralasia` on Linux: your squads, `settings.txt`, the
battles it has written down in `plays`, and the last ten logs in `logs`. For a report the newest log helps, and the newest file in `plays` if a battle was
strange. The log names folders of your PC, and with them perhaps your name.

A setting that the program does not know is left out, and one it cannot read is as usual; the log says so.

## For the command line

`resaustralasia --help` lists everything: single battles, battles for several players, and watching a battle that was written down.

## Building

`cargo build --release -p hogs-host`

- `hogs-formats` reads the files of the game, `hogs-importer` takes them out of an installed copy or GOG's setup program.
- `hogs-sim` holds the rules of a battle: no picture, no sound, and the same result every time from the same keys.
- `hogs-render` draws and `hogs-sound` plays it; `hogs-settings` holds the switches and `hogs-host` puts it all into a window.
- `bink1` plays the films.

Tests that need the game's files are marked `ignored`; all others run with `cargo test`.

## If the picture is gone

While the window is put away, the screen locked or the monitor off, a battle stands still and goes on when there are pictures again. In Original it goes
on behind other windows, as in the shipped game.

## Licence

The code is under the MIT License or the Apache License, Version 2.0, as you like: see `LICENSE-MIT` and `LICENSE-APACHE`. That is about this program
only. The letters in the icon, the logo and the pictures in `docs/art` are outlines of Open Sans and Noto Sans, both under the SIL Open Font License 1.1:
see `LICENCE-FONTS.txt`. Hogs of War, its name, pictures, sounds and texts belong to their owners.
