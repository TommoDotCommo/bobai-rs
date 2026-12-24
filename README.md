# MechaBob

<img src="docs/images/mechabob.png" alt="MechaBob: a robot barkeep in a gold ring, beside the name in gold letters" width="620">

A Hearthstone Battlegrounds advisor for Duos and Solo, called BobAI up to v0.48. It reads the game's Power log and shows suggestions over the game. It never sends input to Hearthstone.

![Game table with an arrow from a card in hand to its target, the next two buys numbered in the shop, and a short answer above the card under the pointer](docs/images/table.png)

<p>
  <img src="docs/images/focus.png" alt="Advisor naming the next move, with two more steps below" width="270">
  <img src="docs/images/fight.png" alt="Both opponents of the next Duos fight with their boards and your odds" width="270">
  <img src="docs/images/story.png" alt="A finished game with the chance to win each fight and one lesson" width="270">
</p>

- [Install](#install)
- [What it does](#what-it-does)
- [Duos Link](#duos-link)
- [Hotkeys](#hotkeys)
- [Privacy](#privacy)
- [Limits](#limits)
- [Build from source](#build-from-source)

The [guide](docs/GUIDE.md) explains each part in detail, and the [changelog](CHANGELOG.md) lists what changed in each version.

## Install

You need Windows (x64) and Hearthstone in windowed or borderless mode.

1. Download the Windows x64 ZIP from [Releases](https://github.com/TommoDotCommo/mechabob/releases).
2. Extract both programs to the same folder and read `START-HERE.md`.
3. Run `mechabob-overlay.exe`, then start Hearthstone.

MechaBob downloads its card data on first launch. If Hearthstone's Power logging is off, Home offers to turn it on. Restart Hearthstone afterwards.

**To update**, select *Update now* on Home when it says that a new version is out. MechaBob downloads it, closes and opens again. Your games and settings stay. Versions up to v0.51 cannot do this yet: close the tray tracker and the Control Centre between games, then replace both files.

## What it does

### While you play

- **Next move.** Ranks buy, play, sell, pass, refresh and upgrade sequences, and draws the next move on the table itself
- **Your pace.** Speaks up right away, only when you pause, or only before the shop closes
- **Questions.** Answers when you rest the pointer on a card, and names what you would leave undone at the end of a turn
- **Next fight.** Shows the opponents with their last seen boards and your odds, in 1v1 and in four-board Duos fights
- **Your board.** Sets its stats beside the average for the turn, and warns on turns where your own games usually slip
- **Builds.** Tracks a pinned build, scouted opponents and the odds of finding key cards
- **Timewarped Tavern.** Picks purchases so that no Chronum is wasted
- **Second opinion.** Plays your position through this turn and the next, and names a stronger move (Duos, off by default)
- **Flags.** Marks advice you disagree with, so that you can look at it after the game

### Between games

![MechaBob asleep behind his bar while he waits for a game](docs/images/waiting.png)

- **Home** recaps your session, picks one lesson from your last game and checks who was right when you ignored the advice
- **Replay** puts your move beside MechaBob's for every decision, charts fight odds and jumps to disagreements and mistakes
- **Rehearsal** plays a recorded game again with the overlay on top, so you can try everything without a match
- **Flags** collects the moves you flagged, asks what would have been better and compares that with the second opinion
- **Drills** ask about decisions from your own games and bring back the ones you missed
- **Practice table** is a full Duos game against computer players, with moves you can take back and turns you can play again
- **Simulator** tests any two boards and shares them as a text code
- **Cards**, **Builds** and **Notes** hold the card library, build guides and your own reminders

![Practice table on turn seven, with MechaBob recommending an upgrade](docs/images/practice.png)

![Replay page comparing a played card with the advised one](docs/images/replay.png)

![Simulator page with two full boards and their odds](docs/images/simulator.png)

## Duos Link

Duos Link shows your partner's hand, Gold and plan while you both shop, and MechaBob uses them for pass advice. It is off by default, and both partners need v0.43 or later.

1. One partner opens **Duos Link → Host**, saves, and sends the code and address to the other.
2. The other chooses **Join**, enters both and saves.

The host's computer must be reachable on TCP port 47655. The same home network or a shared VPN such as Tailscale works. Otherwise, forward the port on the host's router. Anyone who has the code and can reach the host can connect, so make a new code when you change partners.

## Hotkeys

These work while Hearthstone is in front. Turn them off under **Overlay**.

| Keys | Action |
| --- | --- |
| Ctrl+Shift+B | Hide or show MechaBob |
| Ctrl+Shift+F | Switch between Focus and Details |
| Ctrl+Shift+A | Change when MechaBob speaks up |
| Ctrl+Shift+W | Flag the advice on screen as wrong |
| Ctrl+Shift+Left / Right | Change tab |

In the Control Centre:

| Keys | Action |
| --- | --- |
| Ctrl+K | Search cards, builds, matches and pages |
| Ctrl+1 to Ctrl+9 | Open a page |
| Left / Right | Previous or next decision in Replay |
| Up / Down | Previous or next turn in Replay |
| D / M | Next disagreement or mistake in Replay |
| R / U / F | Refresh, upgrade or freeze in Drills and at the Practice table |
| 1 to 7 | Buy or pick a card there |
| Space, Ctrl+Z | Ask MechaBob or take a move back at the Practice table |
| F1 | List all shortcuts |

## Privacy

Match history, recordings, notes, flags, drill results and the personal model stay on your computer. MechaBob downloads public card data, statistics and artwork, and checks GitHub for new releases. An update is downloaded only when you ask for it. Those requests contain no match data or player names.

Duos Link is the one feature that shares game data. It sends your turn, hero, board, hand, Gold, Tier, build and next suggestion directly to your partner, encrypted with your shared code. There is no MechaBob server.

## Limits

MechaBob only knows what the log reveals. Fight odds come from a simulator that approximates some effects and skips boards it cannot model. Scouted boards have usually changed since you saw them, so odds before a fight are estimates. Comparisons of your own games describe patterns and cannot prove which choice was better.

## Build from source

On Ubuntu under WSL, with Rust stable from [rustup](https://rustup.rs/):

```sh
sudo apt install build-essential gcc-mingw-w64-x86-64
rustup target add x86_64-pc-windows-gnu
./run.sh
```

`run.sh` builds both programs, installs them in `%LOCALAPPDATA%\BobAI\Rust` and starts the overlay. Close the tracker and the Control Centre first. [Development](docs/DEVELOPMENT.md) covers the command line, the checks and how to draw the interface without the game.

## Credits

- Titles use [Grenze](https://github.com/Omnibus-Type/Grenze) by Omnibus-Type under the [SIL Open Font License 1.1](assets/fonts/OFL.txt).
- Build guides, card effects and roles come in part from bgtracker under the [MIT License](data/bgtracker-LICENSE.txt).
- Card data and pictures come from [HearthstoneJSON](https://hearthstonejson.com/), statistics from [Firestone](https://www.firestoneapp.com/) and [BattleBytes](https://www.battlebytes.net/).

MechaBob is a fan project and is not affiliated with Blizzard Entertainment.
