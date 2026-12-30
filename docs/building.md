# Building, parts and command line

You need Rust and SDL3: `cargo build --release -p hogs-host`

```
crates/hogs-host       the program: window, input, menus, campaign, recordings
crates/hogs-sim        the rules of a battle: no picture, no sound, and the same result every time from the same keys
crates/hogs-render     the picture
crates/hogs-sound      the sound
crates/hogs-settings   all settings
crates/hogs-formats    the files of the game
crates/hogs-importer   takes them out of an installed copy or GOG's setup program
crates/bink1           the films
tools/art.py           icon, logo and the pictures in docs/art
```

`cargo test` runs the tests. Some need the files of an installed game: name its folder in `HOGS_DATA`, or they fail. Those that take minutes or a graphics card are marked `ignored`.

## Command line

`resaustralasia --help` lists everything. Without a folder in front, the game takes its own copy of the files.

- `--mission <0 to 25>`: a single battle at once; 0 is the training camp
- `--campaign <0 to 25>`: a new campaign from this place on
- `--several <map> <pc..>`: a battle of two to four at once; `p` is a person, `c` the computer
- `--replay <file>`: watch a battle that was written down
- `--mute`: without sound
