# Films of the first Bink format, revision f

An independent implementation, written by hand. It reads the films of games from about 2000: 8 x 8 blocks in three planes, sound as
short blocks of frequencies.

## Where what is known comes from

| What | From |
|---|---|
| Head of the file, table of frames, packets of sound, names and purpose of the nine rows of values, limits of the parts of sound | MultimediaWiki: "Bink Container", "Bink Video", "Bink Audio" (text only) |
| What those pages leave open: how trees of codes are written, starting values, frequencies and changes bit by bit, all rounding, colours, which fields are drawn anew | The behaviour of the film library that comes with the game, studied for this port to work with the game's own files |
| Codes, ways through a block, order of the frequencies, factors for them | Nobody has published them. They are not in this repository. `Tables::find` reads them out of the library in the player's own installation, by what they begin with, and refuses numbers that can not be right |

No source of another decoder was read, FFmpeg's included.

## How it was checked

The game's own library decoded all eleven films of the game on the developer's machine, without window or sound card.

- **Pictures:** all 11,624 are the same in every point.
- **Sound:** 41,009,472 samples; about one in 4,000 differs, never by more than 1 of 65,536. The library itself differs from itself by more
  than that when the processor rounds as Direct3D sets it. Its transform works with 32 bits, ours with 64.

## What is not here

- Other revisions, films with a mask, sound of the other kind (a cosine transform), and what the library does beyond 32-bit colours.
- What the library only does in films that are damaged: here they are an error.
