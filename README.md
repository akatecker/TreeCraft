# TreeCraft

**English** · [Deutsch](README.de.md)

**Your family's history, on your own computer.** TreeCraft keeps track of who your ancestors were,
where they lived and how you know – and turns it into pictures worth hanging on the wall. Free of
charge, no account, no subscription.

![The family tree with one person's details beside it](docs/bilder/baum-en.png)

## Download

**[Download the latest version](https://github.com/akatecker/TreeCraft/releases/latest)** for Windows
and Mac. There is nothing to install.

| | |
|---|---|
| **Windows** (10 or later) | Download `TreeCraft-…-Windows-x64.zip`, unpack it and start `TreeCraft.exe`. Windows warns you the first time: “More info” → “Run anyway”. |
| **Mac** (Apple silicon, M1 or later) | Download `TreeCraft-…-macOS.zip`, open it and drag TreeCraft to the “Applications” folder. macOS blocks the first start: System Settings → Privacy & Security → “Open Anyway”. |

You see these warnings because the program is not registered with Microsoft and Apple, which costs
money. TreeCraft tells you about new versions itself: “Update to …” appears at the top left, and one
click is enough.

## Getting started

1. **Try it out:** “Load example tree” shows an invented family of 33 people.
2. **Your own family:** “New empty family tree”, enter yourself, then click the empty boxes “+ Father”,
   “+ Mother”, “+ Child”. Write dates the way you know them: `12/3/1850`, `about 1850`, `before 1900`.
   Everything is saved as you go, and every step can be undone.
3. **Already have a tree?** “Import GEDCOM file …” brings it over from webtrees, Ancestry, MyHeritage,
   Gramps and almost any other program.

Rest the mouse on anything and TreeCraft explains what it does.

## What you can do with it

**Record what you know – and how you know it.** Every fact can have a source: the baptismal register,
the family Bible, the talk with your great-aunt. TreeCraft points out contradictions and finds people
who were entered twice.

**See the family through someone's eyes.** *Life and Times* shows the circle of relatives as a person
knew it at the age of ten or forty, told in the first person, together with what was happening in the
world.

![Life and Times: the family as a ten-year-old knew it](docs/bilder/lebenswelt-en.png)

**Something to hang up or give away.** The family tree as an old copper engraving, your ancestors'
places as an antique map: as a PDF up to A0, for a plotter, or straight to the printer.

| | |
|---|---|
| ![Copper engraving family tree](docs/bilder/kupferstich-en.png) | ![Old map](docs/bilder/landkarte-en.png) |

**Follow their journeys.** The *GeoMap* plays back who lived where and when. There are also pedigree,
descendant and fan charts, the relationship between two people, statistics and anniversaries.

**Research with an AI.** Click “Connect to AI …”, and Claude or ChatGPT can look things up in your
tree, find gaps, read old handwriting and enter what they find together with its source. The step-by-step guide with ready-made
prompts is in German: **[Ahnenforschung mit KI](docs/Ahnenforschung-mit-KI.md)**.

**In your language.** English, German, French, Spanish, Italian, Hungarian, Czech, Slovak, Polish,
Ukrainian, Romanian, Croatian, Serbian and Slovenian.

## Your data stays yours

- Everything is stored on your computer. TreeCraft has no server and no user account.
- **Backup:** Family trees → “Export …” writes a GEDCOM file that any other genealogy program can
  read. An imported file comes out unchanged as long as you change nothing.
- TreeCraft uses the **internet** only for this:
  - At startup it asks GitHub for a new version (you can switch this off under “Family trees →
    Settings”). Nothing from your trees is sent.
  - The online map loads map images from OpenStreetMap if you switch it on.
  - The coordinate search sends place names, and nothing else, to a search service after asking you.
- If you connect an AI, its provider receives whatever it reads in your tree.

## More

- [Researching with an AI](docs/Ahnenforschung-mit-KI.md) – guide for Claude Code and ChatGPT (German)
- [Interface for programs and AI](docs/API.md) – all tools (German)
- [For developers](docs/ENTWICKLUNG.md) – building, structure, tests, known limits (German)
- [Changes](CHANGELOG.md) (German)

The translations were written by an AI. If something sounds odd in your language or does not work,
[let me know](https://github.com/akatecker/TreeCraft/issues).

## License and credits

TreeCraft is free software and brings the essential features of [webtrees](https://webtrees.net) to
your own computer.

© 2026 akatecker. GPL-3.0-or-later, see [LICENSE](LICENSE). The names of the GEDCOM tags, the rules
for permitted sub-lines and the character tables for ANSEL and the code pages come from webtrees
(© webtrees development team, GPL-3.0-or-later). GeoMap, Life and Times, Time Fan, Copper Engraving
and Old Map are ports of the author's webtrees modules. Rivers, lakes and coasts of the Old Map come
from Natural Earth (public domain). The fonts EB Garamond and Pinyon Script are under the SIL Open
Font License (`assets/fonts/`). The images of the online map and the results of the coordinate search
come from the OpenStreetMap contributors (ODbL).
