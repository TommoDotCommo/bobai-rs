# BobAI Rust

A standalone Battlegrounds advisor for Solo and Duos. It reads Hearthstone Power.log and displays suggestions. It never sends game input. The Rust engine runs on Linux and Windows. The overlay runs on Windows so it can follow the game window directly.

## Windows preview

Download a Windows x64 ZIP from [Releases](https://github.com/TommoDotCommo/bobai-rs/releases). Extract both executables to the same folder and read START-HERE.md. Close both the tray process and Control Centre before replacing binaries between games.

## Shopping opportunities in v0.42

The build guide shows the shop or Discover slots for a matching card even if you already own it. A pair or triple label counts eligible copies on your board and in hand. Locked and golden copies are excluded. Open Builds for the location details.

The live summary prioritizes triples and visible key cards. Otherwise, when a missing key card can appear, it estimates your chance of finding one across the refreshes you can afford while reserving a standard minion purchase. The estimate includes free refreshes and assumes the pool and shop size stay unchanged. Hidden copies and changing prices can affect the actual odds.

## Full build guide in v0.41

The right-hand guide keeps all key and support cards in view, including cards already on your board. Gold stars mark key cards and blue diamonds mark support. Hover over a tile to inspect its card. In short windows, the guide switches to a compact strip. The Builds tab lists the full roster with locations and flags cards outside the current lobby or pool.

The shop and Discover markers use a single shaded badge. In narrow slots the star or diamond stands in for the role name.

## Pinned builds in v0.40

Open Builds → Browse, choose a guide and click Pin, or use Strategy → Pin to overlay in the Control Centre. The right-hand guide tracks missing key cards and shows where to find matching cards. The pin stays across games and restarts until you switch builds or click Unpin.

Gold ★ KEY and blue SUPPORT labels mark cards listed in the pinned guide in the Tavern and Discover offers. They appear alongside action advice, including in Focus mode. Pinning leaves purchase scoring and your Duos partner setting unchanged and adds no markers over your hand.

With no build pinned, stars flag key cards from any guide. Turn off **Key cards before pinning** in Overlay settings to hide those stars.

## Combat intelligence in v0.39

**Validation → Investigate unusual results** lists unmatched Duos handoffs and recorded team outcomes with a predicted probability of 20% or less among decisive outcomes. Select a match to inspect the wave in Combat Lab. The closest trial maximizes consecutive attacker and defender pairs, then uses matching stats to break ties. The first difference can reflect random targeting, missing events or trigger timing. It does not establish the cause of a loss.

Combat now reads Impending Sacrifice, Wingmen and Spirit of the Beast attachments, handles Redemption, and tracks a pending Rapid Reanimation when the opening and first attack show a full board and a replacement Reborn body. Older recordings can recover effects from saved attachments. Where the random creation pool or prior Automaton count is unknown, Combat Lab may offer a labeled scenario based on later evidence. These scenarios use a matching new hand card or a base-stat Automaton seen in the attack log. They never count toward validation coverage or live odds.

During recruitment BobAI tests moves to every slot against scouts up to two turns old. It screens moves with 40 trials and checks promising changes with 160, 320 and 600 trials. The hint labels the oldest scout turn and distinguishes 1v1 from four-board Duos comparisons. Average damage savings require known enemy tiers and a complete matchup. Shop refreshes reuse the search while combat inputs stay unchanged. The recommendation assumes the scouted boards stayed the same.

## Combat lab in v0.38

Open **Replay → Combat lab** on a recorded turn, or select a flagged fight in **Validation**. Choose a wave to see the 320 simulation trials from the friendly board’s perspective. These odds cover only that wave. A partner can still win the team fight after a loss. Select an outcome to see an example, or use **Closest opening** to find the longest sequence of matching attacker and defender names and sides. The comparison highlights the first stat difference within those pairs. Duplicate cards, trigger timing and missing recorded attacks can affect the comparison.

Choose **Test changes** to edit minion stats and keywords on either side. **Run comparison** reruns the same random seeds and shows the change in win percentage points. These hypothetical edits affect only this replay view and are discarded when you switch waves or reset. No simulation runs if required combat inputs are missing.

## Automatic combat checks in v0.37

BobAI checks saved combats after a match is recorded or imported. The background checker exits when finished. It reuses unchanged results from the latest 60 recordings and rechecks them when BobAI or its card data changes. Open **Validation** to see the latest report. **Check saved combats** forces a full rerun. The equivalent commands are `bobai.exe combat-auto` for incremental checks and `bobai.exe combat-check` for a full rerun.

The win comparison covers recorded wins and losses where the simulator produced at least one decisive outcome. It excludes ties from both sides of the comparison. The Brier score measures the mean squared error of those win probabilities. Lower is better. These are retrospective checks of recorded boards. They can include information that was unavailable during live play.

BobAI saves the report in `combat-review.json` and per-game summaries and flagged combat inputs in `combat-checks.json` in the local cache. Flagged cases survive rotation of the source recordings. **Still unmatched** means the simulation has yet to reproduce the outcome. **Regressed** means it previously reproduced the outcome and now misses it. **Missing inputs** means the check could not run. A rare result can be absent from a finite set of simulations even when the mechanics are correct.

## Combat events in v0.36

Open **Replay → Explore simulated fights** and select a wave. Choose a trial from 1 to 320 to see a possible sequence of strikes, triggered damage, shield losses, deaths, summons and Reborn. The trial uses the same starting boards and random seed as the corresponding sample in the wave estimate. Only the selected example collects events. The result is for that wave alone. **Recorded attacks** shows the original game log separately.

The simulator tracks individual minions through summons and replacements, resolves triggered damage before the next strike, and tracks immediate Whelp attacks separately from the regular attack order. Simultaneous deaths enter the resurrection pool together. Recruit projections can trigger Jaws of Death and recognize magnetic Replicating Menace effects when the log supplies them. Captured boards skip previously resolved opening effects.

Event traces show modeled actions and omit some stat changes. Hidden effects, trigger ordering and random summons remain sources of uncertainty. A missing required effect can still block a simulation.

## Hand restrictions in v0.34.1

The recruit panel shows **Locked** for unavailable cards and **Hold** for minions that would die if played this turn. H1 means the leftmost card in hand. BobAI waits for the game to clear the restriction before suggesting a play. It also avoids passing these cards or selling a minion to make room for one. It does not plan deliberate sacrifices to trigger Deathrattles.

Combat treats a summon from hand separately from playing a card. Sneed’s New Shredder can use a Tomb Turned minion. The simulator assumes locked minions are unavailable to Shredder but still contribute to hand stat totals. Reimporting matching logs can add missing Tomb Turning warnings without changing the recorded advice.

## Combat timeline in v0.35

In **Replay**, select a turn, then choose a stage in the combat strip. Select it again to collapse the boards. **Recruit end** shows your board and hand at the end of shopping. **Opening** shows the first visible matchup when the battle-starting marker clears. **First attack** and subsequent waves show the boards at attack time, including damaged survivors. **Final hit** shows the boards at the hero attack when observed. The damage taken is the change in your combined health and armor over combat.

Open **Changes before the first attack** to compare the opening with the first attack. A partner may already have taken over an empty board. Open **Attached enchantments** to inspect effects grouped under their host cards. Hover an effect for its card ID and observed script values. These values have different meanings for different cards.

Only recorded stages appear. Use **Data & learning → Import logs** to add matching stages to older games while the original logs are available. Combat odds still use the first attack and handoff boards. The earlier snapshots are for review and do not cause opening effects to run twice.

## Combat updates in v0.34.2

Battlecruiser uses the observed upgrade values for its opening shot, Rally and Deathrattle. Captured waves already include opening damage. Timewarped Converter uses the recorded Deity buff on each trigger. Import matching logs to recover Battlecruiser upgrades for older recordings.

Validation now reports when a single partner taking over is consistent with a stalemate. Flagged handoffs show the wave, heroes and which side changed. Where an attack log exists, the report can also identify a card that appeared after the opening snapshot. This may be a normal summon.

## Checking saved combats in v0.34

Open **Validation → Check saved combats** or run `bobai.exe combat-check`. The check reads up to 60 local recordings, including games whose raw logs have rotated out. It writes the latest report to `combat-review.json` in the local cache. Use **Import logs** to fill gaps in older combat snapshots when the matching Power logs still exist.

Each supported wave gets 320 trials. Each complete supported Duos round with a recorded win or loss gets 800 trials. A handoff is inferred from the next pairing in the same turn. A change of players can result from a stalemate. The check lists those inferences separately from recorded team results. Select a flagged match in Validation to inspect the turn. A flag means no trial reproduced that outcome. Small samples, missing effects and incomplete snapshots can all cause flags. Coverage and flags alone do not measure calibration.

Combat now tracks remaining shield hits, magnetic Auto Assemblers, observed Avenge progress, active player Blood Gem values and Deity countdowns where exposed. It also carries effects through Duos fights and allows an unused reserve to fight after a stalemate. Trials keep the requested sample count. Percentages are rounded to whole numbers, with at least one point for each observed outcome.

Combat remains an approximation. Random summon pools, simultaneous triggers, mid-combat copies, Deity buff distribution and hidden effects can diverge from the game. Unknown Deathrattles and missing required values can block a forecast. Old recordings without the original logs may lack these details.

## Comparing decisions in v0.32

**Overlay and Live game.** The ranked recruit search compares visible purchase, play, pass, sale and upgrade sequences. A sale can also fund a specific immediate buy and play when one gold short. Refresh and Freeze are terminal choices because the next shop is unknown. A targeted refresh needs a standard buy reserve or a free refresh. The planner can still spend spare gold on a fallback refresh. Freeze protects unaffordable triples and build engines. The advisor checks hero powers separately.

**Compare plans.** The score gaps describe the best sequence found for each opening move. Gold and attack plus health changes cover the modeled sequence. The search stops at unknown reveals. Close calls are under one point apart. A clear lead needs at least four points. Conditional recommendations rely on a refresh, freeze or partner pass. Labels are relative to the searched moves. A single scored line provides no confidence comparison.

**Two-turn outlook.** Builds compares upgrade routes and values engines with supporting pieces. The growth scenario tracks positive attack plus health changes between the first observed recruit decisions of consecutive turns for matching entity and card IDs. It drops sold pieces. Repeating buffs may overestimate one-off effects. Duos suggestions include the portal cost and use recent partner boards. Confirm partner intent, hand space and portal availability before passing.

**Before combat.** Validation reconstructs the last eligible recruit forecast separately from replay simulations that know the opening boards. Live odds require scouts at most two turns old. Older estimates appear in their own validation group. Repeat scouting can produce a stress scenario when at least two thirds of the lineup remains. It spreads observed growth evenly across existing bodies, capped at one third of current total stats. The paired Brier scores compare both scenarios on the same decisive fights. Small samples cannot establish accuracy.

**Local review.** New recordings retain up to four ranked opening lines. Re-evaluate older decisions with the current catalogue and saved partner board. Run `bobai.exe recheck` to check saved plans without needing the original logs. Missing scouting and manual settings can change the reconstruction. Data & learning counts the next observed buy, refresh, freeze or upgrade after a paid refresh within a turn. The personal hint requires eight observations in its mode and budget group.

## Launch from Ubuntu on WSL

Close the previous BobAI overlay before starting. Enable Power logging in Hearthstone and use windowed or borderless mode.

    cd ~/source/bobai-rs
    ./run.sh

This builds both Windows binaries, installs them in %LOCALAPPDATA%\BobAI\Rust and runs bobai-overlay.exe. Use ./run.sh --build-only to install without starting. After installation the Windows executable works directly. Exit the Rust overlay and control centre before replacing an active binary.

For a new Ubuntu setup, install Rust stable with rustup, enable Windows interop, then run

    sudo apt install build-essential gcc-mingw-w64-x86-64
    rustup target add x86_64-pc-windows-gnu
    ./run.sh --build-only

On a first launch with no cache the Windows app downloads its data. Run bobai.exe doctor to inspect the catalog and live log path. Run bobai.exe refresh to retry a failed update.

## Control centre

Open **BobAI** (bobai-overlay.exe) to open or focus Control centre and start the tray tracker. Closing Control centre leaves tracking enabled. Click the tray icon to reopen it or right-click for status and controls.

- **Moon · Sleeping** checks for the Hearthstone window every three seconds. The tray process does no log scanning, database work, downloads or simulation. Opening Control centre loads its own data.
- **BobAI · Tracking** starts the overlay and recording when Hearthstone opens. After Hearthstone closes, the tracker gives the log a few seconds to finish and releases the game process resources.
- **Pause bars · Overlay paused** hides the panels while recording continues. Resume from the tray or Control centre. Exit tracker stops automatic recording until the next launch. Enable sign-in under Data & learning to start directly in the tray.

- Overview charts the last 30 placements by mode and groups results by hero and inferred build.
- Live game reads the current log and shows recommendations, board, hand, shop and available combat estimates.
- Replay shows the latest 60 detailed recordings. Select a game and turn, then step through logged decisions. Green turns are recorded wins, gold turns are health losses and grey turns have unresolved results. Expand Match review to compare alternatives. The coach CLI prints the reviews as JSON lines.
- Cards searches cached stats, tribes and rules text. Strategy lists build guides and highlights missing core pieces.
- Overlay lets you drag panel and row locations. Use the separate Tavern, Offers and Heroes previews when adjusting rows that overlap. Save layout to apply it to the running overlay. Hand cards stay clear in every mode. The advisor lists plays by name.
- Data & learning imports logs, reloads local history and artwork, and displays patch changes and model results. The optional sign-in launcher keeps BobAI in the tray and hides the panels until Hearthstone opens. Fresh installs leave it off by default. Its toggle manages a BobAI Rust.cmd file in the current user's Startup folder.

The Windows app checks for data updates at launch once per day by default. You can disable checks in Data & learning. Only public data requests go to external services. The candidate catalog is checked for missing pool data and sampled against up to five recent recordings for target and cost errors. The check covers legality. It cannot predict whether a suggestion would win. The local pool-changes.json lists added or removed cards, new mechanic tags and guides with missing engines. Restart the app after updates to use the refreshed data. Full card images load on demand from HearthstoneJSON’s Battlegrounds renderer. The request contains the public card ID and version, not match logs or player names. BobAI stores the images under cache/full-cards and uses a new cache key when the card definition changes.

## Opening shops and combat playback

Enchanted Lasso evaluates the remaining shop minions, counting each slot once. On turn one, Recruit a Trainee uses eligible Tier 1 bodies and A New Sprout estimates a choice among three draws. Spare gold receives less credit if it cannot fund another purchase or a one-gold hero power. Recheck after the actual reveal.

Sneed’s New Shredder gives the highest-Health minion in hand extra value for a shielded summon. Golden Shredder considers two. Equal Health splits the planning credit. The simulator samples ties when the hand is known. BobAI withholds estimates for unknown Shredder hands.

The live overlay and Control Centre follow PowerTaskList combat markers while the recorder continues reading GameState. In Duos, **First fight simulation** covers only the opening 1v1. **Second fight simulation** uses the next observed 1v1, including surviving minions in their current condition. Both stay visible when available, even if the log delivers them together. When a second duel wipes out both active boards, a reserve revealed at the hero attack counts toward team odds without adding a fictitious third duel. **Final fight simulation** estimates the entire team round only when all four current opening boards are available and supported. The live Duos odds panel stays blank during recruitment and never fills missing boards from previous turns.

## Discover and positioning reviews

The Offers panel explains rankings using pairs, triples, partner triple flags, build roles, immediate board space and modeled spell effects. Paid offers use their visible cost. Free Discover choices do not spend the printed shop price. Replay can recalculate the ranking with the current engine while preserving the original suggestion. Unknown effects still rely on general card valuation.

The POWER note warns about spending below an available power's cost, filling your hand or changing the Lens copy. A Strike Oil copy costing up to 1g may take priority before another Tavern spell when the current plan leaves enough gold, health is above 15 and hand space allows. Discover outcomes remain unknown until the next snapshot.

After a lost Duos fight the coach checks for a unique match between the local combat wave and a recorded friendly opening board. It tests single-card moves with the recorded leads fixed. Candidates must pass 160 and 320 trial checks, then improve estimated team win chance by at least eight percentage points without increasing loss chance in 600 trials per order. Select an alternative in Overview or Replay to open the comparison. This uses hindsight and modeled effects. No alternative guarantees a win.

## Protecting against adjacent damage

During recruitment the Lobby tab's Upcoming opponents page checks both recently scouted rivals for counters. SPLASH marks unshielded neighbors that could die if a Taunt takes an opening hit. A direct action marker takes priority. The check uses visible attack, health and shields, before other triggers. It describes a possible hit, without predicting the attack target or lead order. Test Duos positioning in Replay compares the exposed slot count before and after a move.

Combat supports Foe Reaper 4000, Blade Collector and Cave Hydra hitting adjacent enemies. Wildfire Elemental sends excess damage to one adjacent enemy or both when golden. Saronite Colossus buffs a highest-health ally for each modeled excess summon, with seeded random tie resolution.

## Live board strength and shop comparisons

During recruitment the advisor and Live game show board occupancy, total attack, health and Divine Shields. The bar compares your share of combined attack and health with one opponent scouted in the last two turns. This is a raw stat comparison. The win, tie and loss bar below uses simulated combat.

The Shop tab compares affordable minions, skipping triples, full hands and unsupported effects. An empty slot assumes a play on the right. On a full board each eligible replacement is tested in place and the highest estimated win rate minus loss rate advances to verification. B1 through B7 refer to your board from left to right. Duos uses four recent supported boards when available. A 1v1 label identifies the fallback. The comparison ignores Battlecries, sale effects and future scaling. A change of at least five percentage points in the same direction across 48 and 400 trials appears on the card. Positive estimates also require no higher loss rate in the verification run. The main plan considers additional actions and longer-term value.

Combat models Blade Collector and Cave Hydra hitting adjacent minions, Defense Mechanism shielding other minions when attacked, and Deflect-o-Bot gaining attack and a shield on successful modeled Mech summons.

## Endgame coaching

From turn nine, candidate plans with recent scouting and known enemy tiers are scored for survival as well as win and loss chance. Duos requires all four boards for the survival adjustment. The planner uses 160 trials per candidate and subtracts up to eight points for elimination risk plus up to two for expected damage relative to current health. An active damage cap below current health removes the elimination penalty. The overlay calls out estimated lethal risk of 25% or more on the current board. Incomplete or older scouting can still show a matchup preview.

Overview compares complete, resolved Duos openings from turn nine onward and links to the latest recorded loss where the enemy team had at least 25% more combined attack and health. During recruitment the LATE note checks the same gap against your current board, your partner and both opponents scouted within two turns, with at least four minions on each board. It points out an available lethal trade and warns about shields. A personal loss count appears after at least three matches with this gap and more losses than wins. These comparisons are descriptive. Temporary combat buffs, board changes and hidden effects can distort raw stats.

Catacomb Crasher now buffs the board for each excess summon from modeled combat effects.

## Combat scorecards and spell planning

Overview and Replay grade the share of resolved combats won. A starts at 75%, B at 60%, C at 45% and D covers lower rates. A grade requires five wins or losses combined. Ties and unresolved fights are unscored. Grades describe fight outcomes only. They cannot isolate player skill, teammate impact or the quality of a particular decision.

Each phase compares matching turn numbers against earlier recordings in the same mode. A previous game needs two overlapping resolved turns. BobAI averages the rates of at least three qualifying games with equal weight per game. Review first loss opens the last logged recruit decision from the first loss in the phase with the largest decline. The coach command includes a scorecard for each recording.

The planner counts observed and planned Careful Investment and Strike Oil casts in the next two income estimates. This assumes standard income and one resolution per logged hand cast. Other bonuses, triggered copies and unobserved casts can change the actual total. Board buffs show how many minions benefit. A Blood Gem on Geomagus Roogug includes a predictable second target when possible. With multiple possible recipients the line stops for a fresh snapshot.

## Hero powers, commitment and late-game scouting

The advisor checks the active power so replacement powers and hero skins work. I Spy looks for possible pairs and triples on the next opponent's last two turns of scouting. A possible triple can take priority when you have over 15 HP and would keep at least 3g. The Galaxy's Lens uses the last local hand play identified as a pool Tavern spell. A free copy gets priority with two open hand slots. Neither overrides a visible affordable triple, a planned sale or a pass. Imprison considers only minions on the current legal target list, highlights a shop target and shows its estimated unlock turn. These options remain estimates when the log is incomplete.

PLAN counts distinct named core and support cards on your board. Commit requires two core cards or a core with two supporting cards. Committed builds need a larger gain to justify pivoting. Pivot checks use the same protected slots as normal sales.

Builds shows recent growth for each upcoming rival with two sightings. From turn nine the overlay also shows these notes. Projections require at least four minions at both sightings, a latest sighting no more than two turns old and at least two-thirds lineup overlap by name. Temporary combat buffs can affect the trend. Simulations still use observed boards.

## Board replacements and two-turn planning

When all seven slots are occupied, the Shop tab lists replacement candidates by estimated value, followed by protected cards. The planner skips golden minions, pairs, engines in the inferred build, lethal keywords and Leeroy. A suggested sale must be followed immediately by playing a named minion from hand. These conservative rules can miss profitable trades or pivots.

AHEAD projects scheduled minion plays, sales and leveling. In Builds, compare staying at the planned tier with leveling on either of the next two turns when feasible. The estimate uses standard income, a one-gold upgrade discount each turn and ordinary minion prices, with adjustments for Millhouse, Omu and a planned Gallywix sale. It does not predict future shops or unknown summons. The comparison is hidden when only one route remains.

Combat uses Hammer Hero's observed buff after friendly shield losses and tracks Timewarped Piper's three damage triggers. Missing Hammer Hero buff values disable the forecast for that board.

## Counter advice and automatic review

During recruitment, VS identifies a threat seen in the previous two turns. BobAI checks for Reborn, multiple lethal trades, multiple shields or a large unshielded Taunt. A COUNTER badge points to an affordable option in the current shop if there is hand space. Action and pair or triple badges take precedence. This scouting hint does not override the main plan.

Overview, Replay and the Runs panel surface up to three lost turns per game where the reconstructed first move was an affordable buy and the selected action was a refresh or level. The review skips a card bought later on that turn. It prioritizes triples, leveling decisions, rolls below the standard buy price, then pairs. Click a review in Overview or Replay to inspect that shop. These are prompts for review, without an estimate of what would have happened.

Combat includes Timewarped Jazzer and Geomagus Roogug for modeled gem triggers. Multiple Roogugs can chain. The estimate allows each copier to trigger once per branch and caps the total at 128 copied gems per event.

## Duos positioning and personal pace

When ready to freeze or end the turn, BobAI checks moves to the first and last slots. Against a recent adjacent-damage threat it also tests interior destinations. B1 is leftmost and the destination is the final slot after moving the card. Up to three candidates get independent verification. Duos advice uses all four boards when both rivals and your partner were scouted in the last two turns. A 1v1 label identifies a single matchup. A suggested simulated move must improve estimated win or loss by at least eight percentage points in two fresh batches without increasing estimated loss. These are model estimates based on possibly stale scouting.

In Replay, choose a turn with all four boards and open Test Duos positioning. Select a friendly board, a minion and a destination, then Compare orders. Each order gets 600 trials using the observed lead order and captured opening effects. Known unsupported effects and position-sensitive cards can prevent comparison. Changes leave the saved match intact.

Live game and Replay show a personal comparison after at least three earlier games in the same mode reached that turn. The medians use the last recorded recruit decision each turn. You may still have gold to spend. Raw stats omit combat effects and partner strength. This comparison can prompt a leveling check without changing move rankings.

## Refresh planning and review

In Shop, open Gold budget to compare a refresh with leveling. The refresh count keeps enough gold for one standard minion (3g, or 2g for Millhouse). It includes known free refreshes and assumes the paid price stays fixed. Discounts, sales, hand space and triggered rewards may change what you can buy. Builds estimates missing core odds using illustrative tier weights of 16, 14, 12, 10, 8, 6 and 4. It deducts observed copies in hand, on board and on recent living scouts, counting golden minions as three. Draws within a refresh use sampling without replacement. Repeated refreshes assume the same pool. Explicit tribe lists constrain the catalogue. After four single tribes appear in the shop, unobserved tribes receive reduced weight. Off-tribe generation, hidden holdings, special lobbies and the actual patch distribution can change the odds.

Overview links to the first refresh on the latest replay's highest spending turn. Replay shows buys, passes and estimated refresh spending. Below buy price jumps to the first refresh that crossed the standard buy threshold that turn. Expand Refresh history and triple opportunities to revisit a shop where you held two plain copies and could afford a third. These are review prompts based on logged selections. The coach command includes per-turn economy data with zero-based decision indices.

## Automatic recording

Keep the overlay running for live recording. Overview shows the latest saved match. Replay lets you inspect logged decisions and expand the combat boards. The Control centre can also save games from the selected log.

Every two minutes BobAI checks retained Hearthstone logs for missed games. Run `bobai.exe recover` to check manually. Recovery skips recently modified Power.log files while the live recorder handles active play. Only completed Battlegrounds matches with a recognized result and placement can be saved. Missing or overwritten logs can leave gaps. BobAI stores structured observations locally, without video or a copy of the raw log. Opponent and partner boards depend on what the client revealed.

The strategy panel compares gold left after leveling now or next turn. Pivot suggestions consider health, existing pieces and an available core card. Duos role estimates compare board strength when a recent partner board is available. These estimates influence passing and leveling advice.

## Decision validation

In Control centre, open Validation and choose Check recordings. The Windows CLI equivalent is `bobai.exe validate`. Both use the live advisor against available Power.log and Power_old.log files. Supply a file, session folder or Logs root to limit the CLI run. Archived SQLite summaries do not contain the full opponent event stream required for this check.

The first successful run saves validation-baseline.json alongside validation.json in the local data cache. Subsequent runs preserve the reference. Use `bobai.exe baseline` to deliberately replace it after reviewing changes. Once a baseline exists, run.sh also replays logs when the CLI binary changes. Unit tests must pass before installation. Replay warnings or unavailable logs are reported separately.

- Each plan is checked for shop and hand membership, gold costs, board space, pass eligibility, targets and invalid follow-ups. The validator treats buy-to-pass as conditional on portal availability. It does not reconstruct every possible spell or resource rule. Sales of golden or build-defining minions are highlighted for review.
- The comparison keys are session, game start time, turn and logged decision index. The plan includes action text, entity IDs, target IDs and prices. The opening-move count is a subset of full plan changes. Data updates can affect comparisons even with the same binary. The UI shows up to 30 examples. Local JSON includes every plan.
- Coverage separates missing boards from unsupported effects. Each blocker counts once per fight. First-attack snapshots already include start-of-combat effects. Recruit projections use observed script values for Fire-forged Evoker and U'cha. Auto Assembler requires the visible Automaton counter. Monstrous Macaw requires known Deathrattle scripts. Some other mechanics are still approximate.
- Timings measure computing the advisor view at a decision boundary, excluding file reading and window rendering. Coverage, timing and plan legality cannot establish win prediction accuracy or prove a recommendation is optimal.

## Reading the Control Centre

Select Review match on Overview to open the latest recorded game. Each recent match shows the last nonempty board in its recording. Hover its minions to inspect them or select the tile to replay that match. The placement chart reads from oldest to newest. Hover any point to see its match. Select a fight result in Replay to jump to that turn.

Live game shows the last recorded board during standby. Narrow windows use an icon sidebar with hover labels. The original tavern illustrations in assets are embedded in the executable. The headings and body use local Georgia and Segoe UI when available.

Replay and Live game use the same resource tiles. Look for the purple diamond for Tavern tier, gold coin for costs, pink heart for health, orange sword for attack and mint clock for the turn. Board and hand counts show occupied slots. Level is the current upgrade price.

Hover a blue card name, gallery entry or board tile to compare the normal and golden versions, linked spells, summons and hero powers. Use the left and right arrows for extra pages in the Control Centre and Esc to dismiss. The Cards detail panel lists the links below the selected card. Named pools such as Bounties are possible outcomes. Random minions and copies of a changing board cannot be resolved to a fixed card. The popup shows catalog stats. Recorded tiles show stats at the decision. Text links use whole catalog names, prefer active pool versions and cannot always identify skins or golden variants. The Cards page can filter by type, tier, name, tribe and rules text.

### Combat secrets

At the first attack of each matchup, BobAI records active secrets by controller. It models Pack Tactics, Better Pack Tactics, Splitting Image, Snake Trap, Venomstrike Trap, Better Venomstrike Trap and Autodefense Matrix. A detected but unrecognized secret blocks that forecast. Secrets the game does not disclose cannot be simulated. Importing retained logs adds secret data to matching replay boards without replacing saved advice.

## Lobby scouting

Hover a scouted hero’s name in Lobby → Standings to see the last observed lineup in combat order. The header shows the observation turn and age. The numbers below each card are its observed attack and health, which may differ from the printed card. Amber timestamps flag boards older than two turns. Unseen opponents have no preview. Move from a hero name into the lineup and hover a minion for its full card and related cards. Hover the rank number for the hero card or use Browse to open a persistent board and inspect individual cards.

## Overlay controls

- Drag a header by its grip to move a panel. Use the minus and plus controls to change its size. Panel bodies and badges pass clicks through to the game.
- Keep visible when unfocused is on by default. Switching apps leaves BobAI over the game area. Minimize Hearthstone or pause BobAI from the tray to hide it. To hide on app switches, clear this option under Overlay → Panels and save the layout.
- Focus opens with the recommended move. Look above the card name for its slot and cost. Numbered steps follow the move. A close alternative is a different starting move. During combat, read the fight title above the win, tie and loss percentages. Older scouting is flagged when a recruit estimate uses a board outside the previous two turns.
- Select Details in the advisor header for extra notes, board strength and enabled card metrics. Choose Focus to switch back. Compact (+/−) shows just the main action.
- Hover a recommended card or a numbered follow-up step for full artwork when available. Cards, build targets and scouted lineups use smaller whole-card thumbnails.
- Resource counters follow the right advisor. They sit above its header or directly below when there is no room above. Live Build shows the same commitment advice as the left guide, including key cards in hand.
- Meta separates Duos hero results, Solo hero results and Solo tribes. The arrows move within a category. Average placement is lower for stronger finishes. Games is the sample size. Only heroes with 50+ games and tribes with 30+ games qualify.
- Live Build stays below the right advisor independently of the left tab. During combat it shows the last shop snapshot. Hover a target for its full card. The status shows the hand slot, shop price or remaining tier upgrades.
- Select Cards or Builds to open the browser. Choose a tier and family for cards, or a strategy tile for builds. Scroll the open browser or use Previous and Next. Browse opens or closes it. The Control Centre also filters builds by card, name or tribe.
- Use the tracker arrows to change pages or select the page title to jump. Scroll over either header to read overflowing content. When a tracker page fits, the wheel changes pages. Hover over artwork for previews when available.
- Right-click a header for display options, a manual partner build, reset or exit.
- Choose Align badges and select a row. Scroll over a header to move vertically. Hold Ctrl for horizontal movement or Shift for spacing. Right-click and select Done aligning.

Rust saves overlay-rust.json beside the cache directory and can import the original overlay.json. Only full card renders are displayed. Missing images fall back to text.

## Duos and planning

The Shop tab ranks up to three opening moves. The planner searches three to seven actions ahead, keeping 10 to 18 candidate sequences at each step. It compares passing with playing, selling and buying. A buy-to-pass suggestion budgets one extra gold and assumes a standard portal. Confirm availability after purchase. A direct hand pass requires a passable card. Partner pairs can change between sightings. The planner uses partner sightings up to two turns old and lets you override the inferred build.

Team previews run 160 to 800 deterministic trials with alternate opening orders. Larger batches run in parallel. Risk estimates use surviving minion tiers, the observed rival tavern tier and the logged damage cap when available. In Duos the estimate uses the higher rival tier and surviving stars on both opposing boards. Token stars and Duos damage are approximate. Selected opening effects are applied to the recruit board. Scouted boards may already include opening effects. Offline calibration can evaluate rival snapshots up to four turns old. Only sightings within two turns influence combat scoring. Team reviews use the first observed board per player in the recorded order. Survivors retain damage, summons and spent shields. Missing scripts, uncertain order and changes since scouting can shift the outcome. The planner scores expected pass value separately because the partner's subsequent play is unknown.

The Runs tab shows team odds alongside individual positioning suggestions. Replay summaries count recommended sequences including passes, decisions with team previews and fights with team estimates.

## Builds, badges and history

During recruitment, open Builds for the live board dashboard. The guide explains the match with your board and highlights targets already in hand or in the shop. Turn planning has upgrade costs, alternate builds and scouting notes. Suggested cards prioritize your hand and shop, then current-tier options and later targets. The dashboard filters by tribe when lobby data is known. Refresh estimates use tier weights, known copies and observed shop slots. They cannot account for hidden pool depletion, lobby exclusions or actual tier weights. Scouting trends extrapolate the difference in total stats between two sightings. Neither estimate is an observed game probability. Browse forward for the existing guides. In Details mode, badges #2 and #3 indicate later steps in the current plan. The plan updates after each action.

Runs opens on an overview of up to 30 saved matches, split by mode. Top 2 in Duos and Top 4 in Solo count as top-half finishes. The placement strip shows up to ten games per mode with the newest on the right. Choose Browse to see history in groups of five, starting with the latest games, or open a separate review when available. Repeated builds are grouped by the closest match to your last observed combat board. These labels can be wrong, especially early in a run. The Windows overlay saves completed games locally in %LOCALAPPDATA%\BobAI\cache\matches.sqlite3. It stores the session directory name, start time, mode, placement, turn, hero, inferred build and board turn. The database contains no raw log lines or player names.

Use bobai.exe import to backfill available game logs, or supply a session folder or single log. The session folder and CREATE_GAME timestamp identify each game across repeated imports and rotation to Power_old.log. Run bobai.exe history for the most recent summaries as JSON. Restart the overlay after a manual import. Use the Windows executable when updating the Windows database.

### Local recordings and learning

The detailed table in the same SQLite file holds turn snapshots, visible cards, selected actions, effect targets, scouted partner boards, reconstructed recommendations and inferred combat results for completed matches. Only decisions seen in the log can be recovered. Some interactions appear as BOARD or UNKNOWN. Those actions are excluded from advice agreement. A recorded option does not prove the action resolved. The advisor reconstructs advice from the state at selection time using automatic partner inference. It cannot recover a previous engine's exact on-screen recommendation. Replay prefers enriched records with combat waves, decision timestamps and engine version when available. The legacy recordings table retains the original reconstructions.

The personal model is a regularized logistic regression fitted separately by mode using the last observed recruit decision of each resolved turn. Prediction features include health, turn, tier, stats, keywords and board size. Test predictions for a match use only earlier matches. Unresolved fights are excluded. The Live game panel displays predictions only after at least 60 out-of-sample rounds and a lower Brier score than the prior win rate. Once eligible, the live model can adjust lines within one point of the leader by at most 0.45 points based on projected board strength. Pass lines receive no adjustment. Replay reconstruction and validation omit personal adjustments to avoid using future results. Use Reload history after new games to refit. All training stays local.

## Linux CLI and tests

    cargo build --release --locked
    target/release/bobai doctor
    target/release/bobai check
    target/release/bobai watch
    target/release/bobai recommend tests/recruit-state.json
    target/release/bobai review
    cargo test --release --locked
    cargo fmt --check
    cargo clippy --all-targets --locked -- -D warnings
    cargo clippy --release --target x86_64-pc-windows-gnu --locked -- -D warnings

Use replay FILE for a single Power log or review DIRECTORY for session summaries including rotated logs. Use audit PATH for older JSONL recordings or jsonl FILE for per-record output. The optional serve command listens on 127.0.0.1 port 8123 with GET /health and POST /v1/recommend. The sample state above works as a JSON request body.

BOBAI_LOGS overrides the Hearthstone Logs path. BOBAI_CACHE overrides the data directory. Use paths native to the binary being run. WSL checks ~/.cache/bobai and can reuse the Windows user's BobAI cache. The refresh command retrieves HearthstoneJSON cards and Firestone and BattleBytes community data into separate cards-rust.json and community-rust.json files. Existing Python data remains available. Keep recordings and caches outside Git.

## Design and limitations

- src/log.rs reconstructs game state from log events. Only revealed information is available. Check the live Power.log timestamp if advice appears stale.
- src/planner.rs searches candidate recruit sequences using resources, board strength, synergy, partner information and future value. The bundled data folder contains build definitions, effect rules and role data with the bgtracker license.
- src/combat.rs samples fights and checks board order. Selected mechanics are modeled. Missing card scripts and unseen opponents limit accuracy. Duos estimates require four observed boards and exclude known unsupported interactions. Otherwise the overlay shows individual matchup estimates when available.
- src/view.rs produces the advice, badges and tracker pages. src/windows.rs renders native layered windows. To smoke test offline, set BOBAI_PREVIEW_DIR to a writable output folder and run bobai.exe overlay with a recorded Power log file argument. Unset the variable for normal use.
- src/compat.rs provides local request and recording compatibility. The contracts directory preserves the earlier schemas for reference. The legacy C# host and external simulator are outside this port. Replay checks exercise parsing and recommendations without measuring optimal play.

## Winning boards and Duos accuracy

Live game and Replay compare your board with first-place examples from [Battlebytes](https://www.battlebytes.net/boards/). Two distinct shared pool minions qualify a board. Counts show how often missing pieces occur across the matched examples. Cards already in hand are excluded and shop matches appear first. Cards also shows average finish for minions with at least 30 observations. These are descriptive final-board statistics with no purchase-turn or Duos breakdown. They do not change action scores.

Validation pairs four-board simulations with observed wins and losses from completed games by game and turn. The opening order is known in replay. Each prediction is wins divided by wins plus losses. Unresolved results and all-tie forecasts are excluded. Brier error averages squared differences from 1 for wins and 0 for losses. Expand the low-probability outcomes to investigate individual rounds. This check cannot measure live scouting accuracy.

## Firestone turn statistics

The Shop tab, Live game and Replay show Solo shop evidence for turns 1–10. Cards shows the per-turn breakdown. The source is [Firestone's card explorer](https://www.firestoneapp.com/battlegrounds/cards), top 10% MMR, last patch. The [OpenBG downloader](https://github.com/AlexanderKempes/openbg/blob/main/tools/fetch_firestone_snapshot.py) documents the feed and sign convention. Positive means the comparison group's average placement minus the card group's average placement is positive. This association does not establish that a purchase caused a better finish.

BobAI displays averages from 50 plays onward. Both groups need 50 observations before a difference is shown or scored. The smaller count n scales the difference by 2n/(n+300), capped at ±0.75 planner points per purchase. Low health (15 or less including armor), pairs and triples get no adjustment. Duos, golden cards and missing turns get no signal. Replays show current data.

The usual refresh also updates firestone-turns.json. Run bobai.exe refresh-turns for an independent refresh. Failed downloads preserve the previous file. Entries expire seven days after the feed timestamp. Restart the app to load new data.

### Solo shop grades

The letter below a shop slot number is BobAI's grade for that minion on that turn. The action beside it takes your board into account. Grades use the placement difference multiplied by n/(n+300), with n the smaller group size. S starts at +0.20 adjusted places, A at +0.10, B at zero, C at −0.10 and D below that. No letter appears when either group has fewer than 50 observations, in Duos, or when data is unavailable. The grade remains visible when low health or a pair prevents it from contributing to purchase scoring.

Toggle Solo shop grades in the overlay menu or Control centre → Overlay. This changes marker visibility only. Offline preview includes synthetic Grade.png and GradeOnly.png examples.

## Now and later

Solo and Duos tavern markers show the minion's current attack, health and keywords. T means Taunt, S Divine Shield, R Reborn, V Venomous or Poisonous and W Windfury. The separate Solo letter under the slot number is a placement grade. For supported matchups the existing 1v1 or Duos percentage-point change still shows the estimated effect of the swap on win chance.

Later identifies an engine or support piece for your inferred composition, an ally's core or support piece, or a possible build core. Other labels come from English card text. A numeric buff is a simple end-of-turn self-buff. Per turn, Lasting and Trigger flag effects to inspect. A question mark means the advisor has no clear signal. These are evidence about possible growth and synergy, not projected stats. The Shop page, Live game and Replay include the explanation. Toggle Now and later in Overlay settings or the right-click menu to hide both lines without changing advice.

## Recorded attacks

In Control centre → Replay, select a decision and expand Recorded attacks for that turn. Each wave lists the confirmed minion attacker and defender, their board slots and stats, then their remaining health when the attack flag cleared. Negative HP means excess damage. You and Ally refer to the friendly board in that wave. Missing pairs and hero attacks are skipped. The timeline does not reconstruct every spell, trigger or summon between attacks.

Import logs can add this timeline to older recordings when the original logs are still available. The attack backfill keeps existing advice for matching decision counts. Known effect blockers appear next to the timeline. Replay shows the next Whelp size at first sighting when the active Broodmother power supplies consistent stats. The simulator counts actual friendly deaths, summons a growing Whelp every fourth death and gives it an immediate attack. It assumes a fresh Avenge counter at the opening and inserts the Whelp on the right. Simultaneous triggers and older scouting information can affect the estimate. Duos forecasts remain unavailable for Onyxia with missing power stats or insufficient evidence for Catacomb Crasher overflow. Import logs can fill missing power observations in matching historical waves and team openings.

## Combat triggers and overflow

Replay shows Unholy Ritual stack counts from active enchantments. Each stack attempts one Skeleton per Deathrattle trigger. Macaw can trigger the stacks without consuming Reborn. Reborn clears them. The observed Undead Army attack bonus applies to new summons, while existing bodies already include it. Excess summons interact with Catacomb Crasher and Thundering Abomination. Patron Gatherer applies its buff once when a summon fills the board and the mission counter is active.

Timewarped Rylak supports adjacent Moon-Bacon Jazzers and Sanguine Champions, with separate positions for an actual death and a Macaw trigger. Boards with unrecognized potential Battlecries still skip this simulation. Import logs can add missing enchantment fields to saved boards when hero, turn, slot and entity match. Estimates remain approximate even when all four boards are present.

## Keep or pass

In Duos, Shop and Live game compare the current board with buying a shop minion for yourself or paying one extra gold to pass it. The panel needs the partner and both upcoming opponents seen in the last two turns, a legal purchase and enough gold for a standard portal. It skips suspected triples and unsupported effects. A full board requires a replaceable slot. Golden minions, pairs, build engines and lethal trades are protected.

The comparison screens candidate positions with 48 trials, then runs 400 per option with mixed leads. It assumes an available portal and immediate play. It omits Battlecries, sale triggers and future scaling. Close pages stay behind the main advice when both win and loss differences are below five percentage points. Validation lists examples from the last recording check. Set BOBAI_PREVIEW_PASS alongside BOBAI_PREVIEW_DIR to preview a comparison from a suitable log.

For an existing pass candidate, the planner can simulate immediate play into an open partner slot. It applies half the usual combat weight to a change of at least 12 points in win minus loss probability, capped at one score point. It never assumes the partner will sell for this adjustment. A single simulation result is an estimate based on scouted boards.


## Combat estimates in 0.32.4

[Macaw](https://hearthstone.blizzard.com/en-gb/battlegrounds/62230-monstrous-macaw/) triggers the leftmost eligible Deathrattle. Hand and shop rewards such as Flying Monkey's Bananas consume the trigger without changing combat stats directly. Move Goldrinn to the left of Flying Monkey if you want Macaw to trigger Goldrinn. Unrecognized triggers are reported by the name of the card carrying them.

Ghastcoiler samples the local catalog of pool Deathrattles. Kangor's Apprentice uses the first friendly Mechs that died, with their printed stats. These rules follow the approach in [Twan van Laarhoven's simulator](https://github.com/twanvl/hearthstone-battlegrounds-simulator/blob/b02bc5ce8934c1a5aa1e39e04e4ac78d642fbb65/src/minion_events.cpp#L136-L145). BobAI uses its own Rust implementation and the installed card definitions.

The simulator resolves Jailbird Juggernaut's Golem before the main attack when there is room. [Resilient](https://hearthstone.blizzard.com/en-gb/news/24315645/patch-372-is-now-live-battlegrounds-season-15-new-event-and-more) halves incoming attack damage, rounded up. First-attack snapshots skip already resolved opening effects.

Estimates approximate random summon pools, keyword choices, stacked effects, Deity buffs on visible minions, Sandy copies and improving Rally stats. Generated minions can have effects that are only partially modeled. Hidden hand contents, missing counters, unknown Battlecries and unobserved Stitched Salvager victims can still prevent a forecast. Replay coverage counts fights with enough data to simulate and does not measure accuracy.
