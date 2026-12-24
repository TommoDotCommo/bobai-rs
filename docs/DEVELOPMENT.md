# Development

How to build MechaBob, use him from the command line and check a change. For what the app does, see the [README](../README.md) and the [guide](GUIDE.md).

## Build

The Windows app is built on Ubuntu under WSL. Install Rust stable with [rustup](https://rustup.rs/), then the Windows linker and target:

```sh
sudo apt install build-essential gcc-mingw-w64-x86-64
rustup target add x86_64-pc-windows-gnu
```

`run.sh` builds both programs, installs them in `%LOCALAPPDATA%\BobAI\Rust` and starts the overlay. When the program has changed, it runs the tests before it replaces the installed files. It needs the Windows interop of WSL, and the tracker and the Control Centre must be closed.

```sh
./run.sh               # build, install and start
./run.sh --build-only  # build and install
```

The engine and most commands also run on Linux:

```sh
cargo build --release --locked
target/release/mechabob doctor
```

## Commands

`mechabob --help` lists all commands. Without one, `mechabob.exe` opens the Control Centre, and the Linux build runs `check`.

**Advice**

| Command | What it does |
| --- | --- |
| `check` | Prints the advice for the current log once, as JSON |
| `watch` | Prints it again after every change |
| `recommend STATE.json` | Advice for one saved position, such as `tests/recruit-state.json` |
| `serve` | Answers `GET /health` and `POST /v1/recommend` on 127.0.0.1, port 8123. The body is the same JSON as for `recommend` |

**Your games**

| Command | What it does |
| --- | --- |
| `history` | The latest 30 matches as JSON |
| `recover` | Adds complete games from the logs that are missing |
| `import [LOGS]` | The same for a chosen log, session folder or Logs folder, and fills in older recordings |
| `coach` | Grades, reviews and Gold per turn, one JSON line per recording |
| `insights` | Compares your choices with the advice |
| `flags` | Prints your flags, what today's advice and looking ahead say, and the first games checklist |

**Checks**

| Command | What it does |
| --- | --- |
| `validate [LOGS]` | Plays logs through the advice, checks every plan and compares it with the baseline |
| `baseline [LOGS]` | The same, and makes the result the new baseline |
| `recheck` | Checks today's plans for all recorded positions, without logs |
| `combat-check` | Simulates all recorded fights again. `combat-auto` skips those that have not changed |
| `replay LOG` | Reads one Power log and prints every decision |
| `review [LOGS]` | A summary per log |
| `engine-check [--details]` | Replays recorded turns in the practice engine |
| `engine-games [GAMES [PLAYER PLAYER]]` | Lets computer players play each other |
| `engine-boards [GAMES [PLAYER]]` | Compares simulated boards with recorded ones |
| `engine-growth [ROUNDS [GAMES]]` | Learns how much each minion helps a board grow and prints it as JSON for `data/growth.json`. Takes about a quarter of an hour on eleven cores |
| `engine-play [GAMES]` | Random games, to find crashes and illegal positions |
| `engine-learn` | Plays for `training/learn.py`, which trains a network by self-play |

**Data and older formats**

| Command | What it does |
| --- | --- |
| `doctor` | Shows the loaded data, the data folder and the latest log |
| `refresh` | Downloads card data and statistics |
| `refresh-turns` | Downloads only the Solo shop statistics |
| `audit PATH` | Checks older JSONL recordings against today's advice |
| `jsonl FILE` | The same, with output per record |

**Windows only**

| Command | What it does |
| --- | --- |
| `centre` | Opens the Control Centre |
| `overlay [LOG]` | Shows the overlay without the tray |
| `rehearse [LOG [START [TURN]]]` | Plays a recorded game in a window with the overlay on top. Without a log it takes the last game |
| `after PID [COMMAND]` | Waits until that process has ended, then runs the command. The updater uses it to restart |

`version` prints the version, and `rehearsal-check [LOGS]` reads whole games the way the rehearsal does, on Linux too. It reports how long the advice took, when the panel was empty and where it differed from the screen.

The schemas of the JSON formats are in [contracts](../contracts).

### Folders

| Variable | Meaning |
| --- | --- |
| `BOBAI_LOGS` | Hearthstone's Logs folder, if it is not in the usual place |
| `BOBAI_CACHE` | The data folder |

Use paths in the style of the program you run. Without `BOBAI_CACHE`, the Linux build uses `~/.cache/bobai` when it holds card data, and otherwise the folder of the Windows app. Point it at a copy when you try something out, and keep recordings and data out of Git.

## Checks before a change goes in

```sh
cargo fmt --check
cargo clippy --all-targets --locked -- -D warnings
cargo clippy --release --target x86_64-pc-windows-gnu --locked -- -D warnings
cargo test --release --locked
```

## Pictures without the game

Both parts of the interface can draw themselves into PNG files. These variables are read by the Windows program, so list them in `WSLENV` when you start it from WSL, with `/p` after those that hold a path. Unset them for normal use.

**Overlay.** Set `BOBAI_PREVIEW_DIR` to an empty folder and run `mechabob.exe overlay` with a recorded Power log.

| Variable | Shows |
| --- | --- |
| `BOBAI_PREVIEW_SCENES=1` | The whole table in every situation, such as the last call or the next fight |
| `BOBAI_PREVIEW_TURN=8` | A certain turn |
| `BOBAI_PREVIEW_WIDTH=3840` | Another width of the Hearthstone window |
| `BOBAI_PREVIEW_WARP=1` | The Timewarped Tavern |
| `BOBAI_PREVIEW_PASS=1` | A keep or pass comparison, if the log has one |

**Rehearsal.** `BOBAI_PREVIEW_PLACE=x,y,width,height` opens the window of `mechabob.exe rehearse` at a fixed place without taking the focus.

**Control Centre.** Set `BOBAI_CENTRE_TEST` to a folder and run `mechabob.exe centre`. It saves a picture of every page and closes.

| Variable | Does |
| --- | --- |
| `BOBAI_WAIT_ART=1` | Waits for the card pictures |
| `BOBAI_TEST_SMALL=1` | Uses a small window |
| `BOBAI_TEST_SCROLL=400` | Scrolls each page down |
| `BOBAI_TEST_DECISION=95` | Opens a certain decision in Replay |
| `BOBAI_TEST_UPDATE=load` | Shows a download in progress. `fail` shows a failed one, `done` the message after an update |
| `BOBAI_TEST_INPUT='Ctrl+K\|=shield\|Enter'` | Presses keys, types after `=`, clicks after `@x,y` and drags after `~x,y,x,y` |

## Releases

The updater in every installed copy depends on how a release is put together:

- The tag is `vX.Y.Z`, the same as the version in `Cargo.toml`.
- `MechaBob-vX.Y.Z-windows-x64.zip` holds `mechabob.exe` and `mechabob-overlay.exe` at its top level, without a folder around them.
- `SHA256SUMS.txt` lists the checksum of that ZIP, as `sha256sum` writes it.

Before you publish, unpack the ZIP and run `mechabob.exe version`. The updater does the same and refuses a program that does not answer.

## Where things are

| Path | Contents |
| --- | --- |
| `src/log.rs` | Reads the Power log and rebuilds the position |
| `src/view.rs` | Turns a position into the advice, notes and tracker pages |
| `src/planner.rs` | Searches for the best sequence of moves |
| `src/second.rs` | The second opinion |
| `src/combat.rs`, `src/combat/` | The fight simulator |
| `src/game/` | The practice engine and its computer players |
| `src/windows.rs`, `src/hud.rs`, `src/guides.rs` | The overlay |
| `src/rehearsal.rs`, `src/stand_in.rs` | The rehearsal: a recorded log played again, and its window |
| `src/centre.rs`, `src/shell.rs`, `src/*_page.rs` | The Control Centre |
| `src/update.rs`, `src/updating.rs` | The updater and its card in the Control Centre |
| `src/history.rs`, `src/coach.rs` | Saved games and reviews |
| `data/` | Build guides, card effects and roles, what simulated games taught about minions (`growth.json`), some from bgtracker under [its licence](../data/bgtracker-LICENSE.txt) |
| `tests/` | Tests with recorded and made-up positions |

Folder names, window classes and variables still say `BobAI`, the app's name up to v0.48. They stay that way so that settings, recordings and Duos Link keep working.
