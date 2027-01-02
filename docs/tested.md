# What was tried, and how

State of version 0.4.0. Where another version is named, it was tried with that one.

- **Played by a person:** the training camp and the first missions in German, and the first mission in English, on one Linux PC. All other missions were only gone through by a script: begun, won by force, result, newspaper, film, saved, loaded, and
  on to the next. The last mission was gone through with three lost pigs, too, in both styles.
- **Battles** were compared with the original by machine, step by step, for hundreds of battles by lot. That finds other rules, but not whether a mission is fun or can be lost to a fault nobody saw. For 0.1.0 these battles pressed keys only and never moved a stick, and so a fault went unseen: a stick held in the computer's turn moved its pig. Since 0.2.0 every player in
  some of these battles moves the sticks of a pad of its own, in every turn and in the pause. The long battles by lot ran without pictures, so
  they say nothing about drawing or the memory of the graphics card; that was measured apart, for ten minutes each in the menu and in a battle, and did not grow.
- **Whole missions:** a script that only presses keys has won all 25 missions of the campaign, and the original did the same with the same keys, equal in every step.
- **The whole automatic check** of version 0.4.0 has 63 parts: the tests with the files of all four languages, the memory in menu and battle, battles beside the original and the 25 missions. None failed. One of these battles by lot is compared only up to step 573: there a pig of the computer sits in a vehicle without a gun and aims all the same, and the original then reckons with a place left over in its memory,
  which nobody can follow. Ours counts that as a miss and plays on. Earlier, 650 battles by lot were equal and two more parted for such a reason, one of them for a single step of the camera.
- **Updating** from 0.3.0 was tried by script on Linux, with a squad and settings of that version.
- **The home network:** two to four copies of the program on one PC have fought nearly 140 battles of three and four players by script, equal in every step; lines were cut, players left, the host left. Between two PCs, one with Linux and one
  with Windows 11, one whole battle was fought through the lobby by script: 9,928 steps, and both wrote down the same, byte for byte. The two were joined by a line that somebody had laid for the test. That PCs in a home network find each other's rooms by themselves
  was seen only with two programs on one PC. A person has fought one whole battle by hand, in two windows on one PC: nine and a half minutes, both recordings the same, and the longest wait was 22 milliseconds. Nobody has sat at two PCs yet.
- **The painted ground** was made for all 50 maps and for 40 made by chance and compared with the game's own pictures by machine: each piece keeps its colour, and lines go on from tile to tile. The signs for mines were measured at 736 places: nowhere are they clearly weaker than
  in the original. One person has looked at it, on a few maps.
- **The finer pigs:** every kind of body was looked at from behind and from the side, in all clothes by machine only. A person has played with them on one map and found them fine. Swimming, dying and sitting in vehicles were not looked at on purpose.
- **Films:** all 11,624 pictures of the game's eleven films are the same, point for point, as those of the game's own library. See [FILMS.md](../crates/bink1/FILMS.md).
- **English** was tested by machine (files, films, speech, battles, pages); by hand only the first mission was played, from a new campaign to the newspaper.
- **French and Spanish** were tested by machine: the setup programs unpacked, all files known, all films and all 1,823 lines of speech readable, pages with room for their words. The first start, the menus, the camp and the first mission
  were gone through by script and looked at. Nobody has played them.
- **Windows** was tried on one PC with Windows 11 and one graphics card, a small office PC, by script and not by hand: the first start, battles, the window put away and brought back, full screen, other game files, and sound through the Windows sound
  system into a virtual device, which nobody heard. No controller, no ear and no eye of a person was there. A battle of three and a half minutes ran there without a picture that took longer than a tenth of a second; loading a page or a battle can
  take one or two seconds. A battle written down there plays the same on Linux. All that was
  version 0.1.0. With 0.2.0 only a short run was repeated there, in German: the menus and a battle of three minutes. The Spanish game was brought in and begun with the Windows program under Wine. With 0.3.0 26 recorded battles, all 25 missions won and one
  battle of two players, were calculated through there without a window: each ends exactly as on Linux.
  The menus, the page for four players and a battle of three minutes were gone through there again, in German. With 0.4.0 the menus and the first mission were gone through there twice by script, once in a hurry: no page and no battle waited longer than 0.6 seconds,
  with 49 to 66 pictures a second at 1920x1080 in three recorded battles. That was a build from shortly before the final one; the final file was tried under Wine only, from the first start to the first newspaper.
- **Linux** was tried on one distribution only (CachyOS).
- **Several players:** every level offered to four was played to its end by a script with four persons. **Controllers of their own** were tried by hand with two different ones on Linux (a Steam Controller and an 8BitDo SF30 Pro over Bluetooth), with vibration; by script with four, pulled out and shared. Not on Windows. That the pages of a squad listen to its owner's controller only came after that, and was tried by script only.
- **Surround** was checked by numbers only: by calculation and with a pretended six-channel device. We know of nobody who has heard it on real 5.1 or 7.1 speakers.
- **The computer's pigs** find their way in Modern; how well they play then, nobody has judged yet.
- **A screen that is locked or a monitor that is switched off** was only imitated: the game goes on without pictures and shows them again when it can. If the graphics driver itself is started anew, the game has to end; save now and then.
