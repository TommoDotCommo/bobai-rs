# MechaBob

<img src="docs/images/mechabob.png" alt="MechaBob: a robot barkeep in a gold ring, beside the name in gold letters" width="620">

A Hearthstone Battlegrounds advisor for Duos and Solo, called BobAI up to v0.48. It reads the game's Power log and shows suggestions over the game. It never sends input to Hearthstone.

![Game table with an arrow from a card in hand to its target, the next two buys numbered in the shop, and a short answer above the card under the pointer](docs/images/table.png)

<p>
  <img src="docs/images/focus.png" alt="Advisor naming the next move, with two more steps below" width="270">
  <img src="docs/images/fight.png" alt="Both opponents of the next Duos fight with their boards and your odds" width="270">
  <img src="docs/images/story.png" alt="A finished game with the chance to win each fight and one lesson" width="270">
</p>

## Install

1. Download the Windows x64 ZIP from [Releases](https://github.com/TommoDotCommo/mechabob/releases).
2. Extract both executables to the same folder and read START-HERE.md.
3. Run `mechabob-overlay.exe`, then start Hearthstone in windowed or borderless mode.

MechaBob downloads its card data on first launch. If Hearthstone's Power logging is off, Home offers to turn it on. Restart Hearthstone afterwards.

To update, close the tray tracker and the Control Centre between games, then replace both files.

## What it does

**While you play**

- Ranks buy, play, sell, pass, refresh and level sequences, and draws the next move on the table itself
- Speaks up right away, only when you pause, or only before the shop closes
- Can add a second opinion that plays your position through this turn and the next (Duos, off by default)
- Answers when you rest the pointer on a card, and names what you would leave undone at the end of a turn
- Shows the next opponents with their last seen boards, and your own notes when their moment comes
- Sets your board's stats beside the average for the turn
- Simulates fights in 1v1 and four-board Duos, and estimates the next Duos fight from the boards you last saw
- Picks purchases in the Timewarped Tavern so no Chronum is wasted
- Tracks a pinned build, scouted opponents and the odds of finding key cards
- Warns when you reach the turns where your own games usually slip

**Between games**

![MechaBob asleep behind his bar while he waits for a game](docs/images/waiting.png)

- **Drills** ask about decisions from your own games and bring back the ones you missed
- **Practice table** is a full Duos game against computer players, with moves you can take back and turns you can play again
- **Home** recaps your session, picks one lesson from your last game and checks who was right when you ignored the advice
- **Replay** puts your move beside MechaBob's for every decision, charts fight odds and jumps to disagreements and mistakes
- **Simulator** tests any two boards and shares them as a text code
- **Cards**, **Builds** and **Notes** hold the card library, build guides and your own reminders

![Practice table on turn seven, with MechaBob pointing at a card in hand](docs/images/practice.png)

![Replay page comparing a played card with the advised one](docs/images/replay.png)

![Simulator page with two full boards and their odds](docs/images/simulator.png)

The [guide](docs/GUIDE.md) explains each part and its limits. The [changelog](CHANGELOG.md) lists what changed in each version.

## Duos Link

Duos Link shows your partner's hand, gold and plan while you both shop, and MechaBob uses them for pass advice. It is off by default, and both partners need v0.43 or later.

1. One partner opens **Duos Link → Host**, saves, and sends the code and address to the other.
2. The other chooses **Join**, enters both and saves.

The host's computer must be reachable on TCP port 47655. The same home network or a shared VPN such as Tailscale works. Otherwise, forward the port on the host's router. Anyone who has the code and can reach the host can connect, so make a new code when you change partners.

## Hotkeys

These work while Hearthstone is in front. Turn them off under **Overlay**. The × on the advisor also hides MechaBob and keeps recording.

| Keys | Action |
| --- | --- |
| Ctrl+Shift+B | Hide or show MechaBob |
| Ctrl+Shift+F | Switch between Focus and Details |
| Ctrl+Shift+A | Change when MechaBob speaks up |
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

Match history, recordings, notes, drill results and the personal model stay on your computer. MechaBob downloads public card data, statistics and artwork, and checks GitHub for new releases. Those requests contain no match data or player names.

Duos Link is the one feature that shares game data. It sends your turn, hero, board, hand, gold, tier, build and next suggestion directly to your partner, encrypted with your shared code. There is no MechaBob server.

## Limits

MechaBob only knows what the log reveals. Fight odds come from a simulator that approximates some effects and skips boards it cannot model. Scouted boards have usually changed since you saw them, so odds before a fight are estimates. Comparisons of your own games describe patterns and cannot prove which choice was better.

## Typeface

Titles use [Grenze](https://github.com/Omnibus-Type/Grenze) by Omnibus-Type under the SIL Open Font License 1.1. The license is in [assets/fonts/OFL.txt](assets/fonts/OFL.txt).

## Build from source

On Ubuntu under WSL, install Rust stable with rustup and enable Windows interop. Then run:

    sudo apt install build-essential gcc-mingw-w64-x86-64
    rustup target add x86_64-pc-windows-gnu
    ./run.sh

`run.sh` builds both Windows binaries, installs them in `%LOCALAPPDATA%\BobAI\Rust` and starts the overlay. Use `./run.sh --build-only` to install without starting. Close the tracker and the Control Centre first.

The engine and CLI also run on Linux:

    cargo build --release --locked
    target/release/mechabob doctor
    target/release/mechabob check
    target/release/mechabob watch
    target/release/mechabob recommend tests/recruit-state.json
    target/release/mechabob review
    target/release/mechabob insights

- `doctor` shows the catalog and live log path. `refresh` retries a failed data update.
- `insights` compares your saved choices with the current advice.
- `replay FILE` reads one Power log. `review DIRECTORY` summarizes sessions, including rotated logs.
- `audit PATH` reads older JSONL recordings. `jsonl FILE` prints output per record.
- `serve` listens on 127.0.0.1 port 8123 with `GET /health` and `POST /v1/recommend`. The sample state above works as a request body.

`BOBAI_LOGS` overrides the Hearthstone Logs path and `BOBAI_CACHE` the data folder. Use paths native to the binary you run. WSL checks `~/.cache/bobai` and can reuse the Windows cache. `refresh` writes `cards-rust.json` and `community-rust.json`, so existing Python data stays available. Keep recordings and caches outside Git.

### Checks

    cargo test --release --locked
    cargo fmt --check
    cargo clippy --all-targets --locked -- -D warnings
    cargo clippy --release --target x86_64-pc-windows-gnu --locked -- -D warnings

To render the interface without the game, set `BOBAI_PREVIEW_DIR` to an output folder and run `mechabob.exe overlay` with a recorded Power log. Add `BOBAI_PREVIEW_WARP=1` for the Timewarped Tavern. Set `BOBAI_CENTRE_TEST` to an output folder and run `mechabob.exe centre` for the Control Centre pages. `BOBAI_TEST_INPUT` feeds that run key presses and clicks, such as `Ctrl+K|=shield|Enter`. Unset them for normal use.
