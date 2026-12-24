# MechaBob guide

How each part of MechaBob works and where its estimates can be wrong. For installation and an overview, see the [README](../README.md).

- [Help on the table](#help-on-the-table)
- [Notes, drills and the practice table](#notes-drills-and-the-practice-table)
- [Odds before a Duos fight](#odds-before-a-duos-fight)
- [Control centre](#control-centre)
- [Opening shops and combat playback](#opening-shops-and-combat-playback)
- [Discover and positioning reviews](#discover-and-positioning-reviews)
- [Protecting against adjacent damage](#protecting-against-adjacent-damage)
- [Live board strength and shop comparisons](#live-board-strength-and-shop-comparisons)
- [Endgame coaching](#endgame-coaching)
- [Combat scorecards and spell planning](#combat-scorecards-and-spell-planning)
- [Hero powers, commitment and late-game scouting](#hero-powers-commitment-and-late-game-scouting)
- [Board replacements and two-turn planning](#board-replacements-and-two-turn-planning)
- [Counter advice and automatic review](#counter-advice-and-automatic-review)
- [Duos positioning and personal pace](#duos-positioning-and-personal-pace)
- [Refresh planning and review](#refresh-planning-and-review)
- [Automatic recording](#automatic-recording)
- [Decision validation](#decision-validation)
- [Reading the Control Centre](#reading-the-control-centre)
- [Lobby scouting](#lobby-scouting)
- [Overlay controls](#overlay-controls)
- [Duos and planning](#duos-and-planning)
- [Builds, badges and history](#builds-badges-and-history)
- [Design and limitations](#design-and-limitations)
- [Winning boards and Duos accuracy](#winning-boards-and-duos-accuracy)
- [Firestone turn statistics](#firestone-turn-statistics)
- [Now and later](#now-and-later)
- [Recorded attacks](#recorded-attacks)
- [Combat triggers and overflow](#combat-triggers-and-overflow)
- [Keep or pass](#keep-or-pass)

## Help on the table

MechaBob draws on the game table and reads only the Power log. It never clicks, and it cannot see the screen, so every mark is placed from the size of the Hearthstone window. If the rings sit beside the cards, open **Overlay** in the Control Centre and drag the shop, board and hand rows into place.

- **The next move.** A glowing blue ring marks the card to act on, and small numbers mark the steps after it. Arrows show where a card goes: to your board, to a target, to the seller or to your partner. Upgrade, Refresh, Freeze and the Hero Power light up on their own buttons.
- **When MechaBob speaks up.** *Right away* shows every move. *When I pause* stays quiet until you have done nothing for four seconds. *Last call only* leaves the whole turn to you. Ctrl+Shift+A changes it during a game.
- **Last call.** Before the shop closes, one short line beside the End turn button names what is left: gold to spend, cards in hand, a free refresh or a better order. The time comes from the limit in the log. In a test on 81 recorded turns the line appeared every time, usually about 20 seconds before the end. The limit in the log can be off by some seconds, so treat it as a nudge.
- **Point at a card.** Rest the pointer on a card in the shop or on your board for half a second. The answer says whether to buy, keep or sell it, and why. It uses the same advice as the panel. The game may enlarge the same card at that moment, and the two can overlap.
- **Next fight.** Once there is nothing left to do, the advisor shows whom you face, with the last boards you saw and your odds. *3 turns ago, now ~640* gives the age of a board and the Attack plus Health it has probably reached. Gold text marks an old board.
- **Second opinion.** Off until you turn it on. MechaBob's advice weighs the end of this turn. The second opinion plays your position forward instead: this turn and the next in the practice engine, with random shops that are the same for every move it compares. When another move leaves you with a clearly stronger board, it appears under the advice, such as *Looking ahead · board +14%*. Otherwise the line says that it agrees or finds nothing better. In 2,167 recorded decisions it named another move 9% of the time. On four processor cores, 95% of the answers took less than a fifth of a second. It always works beside the normal advice and never changes it. In 160 simulated Duos games, following it finished 1.63 on average against MechaBob's normal advice, where 2.50 is even and 1.50 is the best possible. Those games ran on the same engine that the second opinion uses to look ahead, so a real game may gain less. Three limits: it plays against a copy of your own board, it only works in Duos outside the Timewarped Tavern, and people choose its moves less often than MechaBob's, so treat it as an idea to check.
- **Average board.** From turn 4 to 12, one line sets the Attack and Health of your whole board beside the average for that turn, such as *Board 310, Average on turn 8: 222*. Once the turn is spent it adds Ahead, Usual size or Behind. The averages come from Firestone: all ratings, current patch, one player's board going into the fight, with Duos and Solo kept apart. A few huge boards lift them late. In 13 recorded Duos games, only about one board in four reached the average from turn 8, so Behind starts at half of it. The number says nothing about shields, poison or board order. While you still have moves to make, the line stays away when it would cover the game's countdown.
- **Rare cards.** A triple or a key card for your build lights up as the shop opens. A soft sound is available and off by default.
- **After the game.** The advisor shows your place, the chance to win each fight, the turn the game changed and one thing for next time. Select Replay to open that game.

Every part has its own switch under **Overlay**. Turn off Movement to remove fades and pulses.

## Notes, drills and the practice table

**Notes** are your own words, shown by the advisor when their moment comes. A note can belong to a turn or a range of turns, a hero, a build, a card on offer, or any mix of them. A note without any of these shows as a game begins. At most two show at once. **Remember this** in Replay and in Drills starts a note with the turn and hero filled in. Notes are kept in notes.json in the data folder.

**Drills** take ten decisions from your recorded games and ask what you would do now. Moments that cost you a fight come first. MechaBob then shows your answer, your move in that game and its own. A quick answer in line with MechaBob stays away longer each time, from one day up to ten weeks. A miss comes back the next day. An upgrade that MechaBob would not make still counts as good when many players who finish well have that Tier by then. MechaBob can be wrong: *I still prefer mine* retires a question for good. Drills measure how often you agree with MechaBob, which is not the same as playing well.

The **Practice table** is a Duos game in the Control Centre with a computer partner and six computer opponents. Cards move as in Hearthstone. *Take back* undoes a move, and any earlier turn can be played again with the same shop and the same luck. *Ask MechaBob* marks the advised move. After each fight you see the four boards and how often they would win.

- *Quick* opponents take the move that looks best now. *Thoughtful* opponents play moves out in their heads first, and late turns can take a moment. Since v0.50 both build much stronger boards late in the game.
- Both are weaker than strong players. Winning here does not predict your rating.
- The Timewarped Tavern opens on its usual two turns. Prices are in Chronum there, and what you do not spend is lost.
- There are no trinkets, and only heroes and Timewarped cards the engine fully knows.
- Cards are played from their text. When part of a text is not understood, the card carries a ≈ sign and the line below the table says what is missing.
- Practice games are not saved and never count toward your statistics.

## Odds before a Duos fight

In Duos the other teams take turns, so you usually last saw the next one three turns ago. Boards grow about fivefold in that time. MechaBob therefore estimates what each old board has become before it simulates the fight.

- **Size.** Attack and Health grow like the public averages between the two turns. A single board can stray far from that, so each of the 800 simulated fights draws its own size. Rivals get 10% extra strength per turn for shields, Reborn and synergies that an old board does not show yet.
- **Who does not grow.** A board that looked exactly the same twice belongs to a player who has left. That board and the boards of eliminated teams stay as they are. So does a partner's board shared through Duos Link, because it is up to date.
- **Damage.** The rival's current Tavern Tier comes from the leaderboard.
- **Where it counts.** The same boards are used for the next fight, lethal warnings, shop comparisons, keep or pass, positioning and the planner. Boards older than four turns are left out.

In 48 decided rounds from seven recorded games, the squared error (Brier) was 0.18. Always saying 50% scores 0.25, and the old boards without growth scored 0.40. Fights called at 80% or more were won 11 times out of 13. Counting only rounds in which all four boards were revealed, over 13 games, it is weaker at about 0.22. The 10% for rivals was chosen on these same games, so new games may turn out less accurate. Take it as a tendency: nobody can know what a rival bought since.

Solo still uses boards from the last two turns as they were seen, because no recorded Solo games have checked the growth yet.

## Control centre

Open **MechaBob** (mechabob-overlay.exe) to open or focus Control centre and start the tray tracker. Closing Control centre leaves tracking enabled. Click the tray icon to reopen it or right-click for status and controls.

- **Moon · Sleeping** checks for the Hearthstone window every three seconds. The tray process does no log scanning, database work, downloads or simulation. Opening Control centre loads its own data.
- **MechaBob · Tracking** starts the overlay and recording when Hearthstone opens. After Hearthstone closes, the tracker gives the log a few seconds to finish and releases the game process resources.
- **Pause bars · Overlay paused** hides the panels while recording continues. Resume from the tray or Control centre. Exit tracker stops automatic recording until the next launch. Enable sign-in under Data to start directly in the tray.

- Home shows your last game with one lesson, charts the last 30 placements by mode and groups results by hero and inferred build.
- Live game reads the current log and shows recommendations, board, hand, shop and available combat estimates.
- Replay shows the latest 60 detailed recordings. Pick a match in the header, then select a fight or drag along the decision line. Ticks above the line are disagreements and red ticks below it are mistakes. A cream sign marks the card you chose, a blue one the card MechaBob wanted, and *Both* a card you agreed on. Fights show as filled mint dots for wins, open red dots for losses and squares for ties and unresolved results. The Match review tab lists alternatives. The coach CLI prints the reviews as JSON lines.
- Cards searches cached stats, tribes and rules text. Builds lists the guides, and Pin to overlay marks a guide's cards while you play.
- Overlay lets you drag panels and card rows, and set the panel size and opacity. Switch between Tavern, Offers, Hero pick and Timewarp to move each row. Changes apply to the running overlay at once. Hand cards stay clear in every mode. The advisor lists plays by name.
- Data imports logs, reloads local history and artwork, and displays patch changes and model results. The optional sign-in launcher keeps MechaBob in the tray and hides the panels until Hearthstone opens. Fresh installs leave it off by default. Its toggle manages a MechaBob.cmd file in the current user's Startup folder. A BobAI Rust.cmd from an earlier version is replaced when the new program starts from the same folder.

The Windows app checks for data updates at launch once per day by default. You can disable checks under Data. Only public data requests go to external services. The candidate catalog is checked for missing pool data and sampled against up to five recent recordings for target and cost errors. The check covers legality. It cannot predict whether a suggestion would win. The local pool-changes.json lists added or removed cards, new mechanic tags and guides with missing engines. Restart the app after updates to use the refreshed data. Full card images and hero paintings load on demand from HearthstoneJSON. The request contains the public card ID and version, not match logs or player names. MechaBob stores the images under cache/full-cards and uses a new cache key when the card definition changes.

## Opening shops and combat playback

Enchanted Lasso evaluates the remaining shop minions, counting each slot once. On turn one, Recruit a Trainee uses eligible Tier 1 bodies and A New Sprout estimates a choice among three draws. Spare gold receives less credit if it cannot fund another purchase or a one-gold hero power. Recheck after the actual reveal.

Sneed’s New Shredder gives the highest-Health minion in hand extra value for a shielded summon. Golden Shredder considers two. Equal Health splits the planning credit. The simulator samples ties when the hand is known. MechaBob withholds estimates for unknown Shredder hands.

The live overlay and Control Centre follow PowerTaskList combat markers while the recorder continues reading GameState. In Duos, **First fight simulation** covers only the opening 1v1. **Second fight simulation** uses the next observed 1v1, including surviving minions in their current condition. Both stay visible when available, even if the log delivers them together. When a second duel wipes out both active boards, a reserve revealed at the hero attack counts toward team odds without adding a fictitious third duel. **Final fight simulation** estimates the entire team round only when all four current opening boards are available and supported. During combat, missing boards are never filled in from previous turns. For the odds while you shop, see [Odds before a Duos fight](#odds-before-a-duos-fight).

## Discover and positioning reviews

The Offers panel explains rankings using pairs, triples, partner triple flags, build roles, immediate board space and modeled spell effects. Paid offers use their visible cost. Free Discover choices do not spend the printed shop price. Replay can recalculate the ranking with the current engine while preserving the original suggestion. Unknown effects still rely on general card valuation.

The POWER note warns about spending below an available power's cost, filling your hand or changing the Lens copy. A Strike Oil copy costing up to 1g may take priority before another Tavern spell when the current plan leaves enough gold, health is above 15 and hand space allows. Discover outcomes remain unknown until the next snapshot.

After a lost Duos fight the coach checks for a unique match between the local combat wave and a recorded friendly opening board. It tests single-card moves with the recorded leads fixed. Candidates must pass 160 and 320 trial checks, then improve estimated team win chance by at least eight percentage points without increasing loss chance in 600 trials per order. Select an alternative in Home or Replay to open the comparison. This uses hindsight and modeled effects. No alternative guarantees a win.

## Protecting against adjacent damage

During recruitment the Lobby tab's Upcoming opponents page checks both recently scouted rivals for counters. SPLASH marks unshielded neighbors that could die if a Taunt takes an opening hit. A direct action marker takes priority. The check uses visible attack, health and shields, before other triggers. It describes a possible hit, without predicting the attack target or lead order. Test Duos positioning in Replay compares the exposed slot count before and after a move.

Combat supports Foe Reaper 4000, Blade Collector and Cave Hydra hitting adjacent enemies. Wildfire Elemental sends excess damage to one adjacent enemy or both when golden. Saronite Colossus buffs a highest-health ally for each modeled excess summon, with seeded random tie resolution.

## Live board strength and shop comparisons

During recruitment the advisor and Live game show board occupancy, total attack, health and Divine Shields. The bar compares your share of combined attack and health with one opponent scouted in the last two turns. This is a raw stat comparison. The win, tie and loss bar below uses simulated combat.

The Shop tab compares affordable minions, skipping triples, full hands and unsupported effects. An empty slot assumes a play on the right. On a full board each eligible replacement is tested in place and the highest estimated win rate minus loss rate advances to verification. B1 through B7 refer to your board from left to right. Duos uses all four boards when they are known and supported. A 1v1 label identifies the fallback. The comparison ignores Battlecries, sale effects and future scaling. A change of at least five percentage points in the same direction across 48 and 400 trials appears on the card. Positive estimates also require no higher loss rate in the verification run. The main plan considers additional actions and longer-term value.

Combat models Blade Collector and Cave Hydra hitting adjacent minions, Defense Mechanism shielding other minions when attacked, and Deflect-o-Bot gaining attack and a shield on successful modeled Mech summons.

## Endgame coaching

From turn nine, candidate plans with usable scouting and known enemy tiers are scored for survival as well as win and loss chance. Duos requires all four boards for the survival adjustment. The planner uses 160 trials per candidate and subtracts up to eight points for elimination risk plus up to two for expected damage relative to current health. An active damage cap below current health removes the elimination penalty. The overlay calls out estimated lethal risk of 25% or more on the current board. Incomplete or older scouting can still show a matchup preview.

Home compares complete, resolved Duos openings from turn nine onward and links to the latest recorded loss where the enemy team had at least 25% more combined attack and health. During recruitment the LATE note checks the same gap against your current board, your partner and both opponents scouted within two turns, with at least four minions on each board. It points out an available lethal trade and warns about shields. A personal loss count appears after at least three matches with this gap and more losses than wins. These comparisons are descriptive. Temporary combat buffs, board changes and hidden effects can distort raw stats.

Catacomb Crasher now buffs the board for each excess summon from modeled combat effects.

## Combat scorecards and spell planning

Home and Replay grade the share of resolved combats won. A starts at 75%, B at 60%, C at 45% and D covers lower rates. A grade requires five wins or losses combined. Ties and unresolved fights are unscored. Grades describe fight outcomes only. They cannot isolate player skill, teammate impact or the quality of a particular decision.

Each phase compares matching turn numbers against earlier recordings in the same mode. A previous game needs two overlapping resolved turns. MechaBob averages the rates of at least three qualifying games with equal weight per game. Review first loss opens the last logged recruit decision from the first loss in the phase with the largest decline. The coach command includes a scorecard for each recording.

The planner counts observed and planned Careful Investment and Strike Oil casts in the next two income estimates. This assumes standard income and one resolution per logged hand cast. Other bonuses, triggered copies and unobserved casts can change the actual total. Board buffs show how many minions benefit. A Blood Gem on Geomagus Roogug includes a predictable second target when possible. With multiple possible recipients the line stops for a fresh snapshot.

## Hero powers, commitment and late-game scouting

The advisor checks the active power so replacement powers and hero skins work. I Spy looks for possible pairs and triples on the next opponent's last two turns of scouting. A possible triple can take priority when you have over 15 HP and would keep at least 3g. The Galaxy's Lens uses the last local hand play identified as a pool Tavern spell. A free copy gets priority with two open hand slots. Neither overrides a visible affordable triple, a planned sale or a pass. Imprison considers only minions on the current legal target list, highlights a shop target and shows its estimated unlock turn. These options remain estimates when the log is incomplete.

PLAN counts distinct named core and support cards on your board. Commit requires two core cards or a core with two supporting cards. Committed builds need a larger gain to justify pivoting. Pivot checks use the same protected slots as normal sales.

Builds shows recent growth for each upcoming rival with two sightings. From turn nine the overlay also shows these notes. Projections require at least four minions at both sightings, a latest sighting no more than two turns old and at least two-thirds lineup overlap by name. Temporary combat buffs can affect the trend. These notes are separate from the growth used in the Duos odds.

## Board replacements and two-turn planning

When all seven slots are occupied, the Shop tab lists replacement candidates by estimated value, followed by protected cards. The planner skips golden minions, pairs, engines in the inferred build, lethal keywords and Leeroy. A suggested sale must be followed immediately by playing a named minion from hand. These conservative rules can miss profitable trades or pivots.

AHEAD projects scheduled minion plays, sales and leveling. In Builds, compare staying at the planned tier with leveling on either of the next two turns when feasible. The estimate uses standard income, a one-gold upgrade discount each turn and ordinary minion prices, with adjustments for Millhouse, Omu and a planned Gallywix sale. It does not predict future shops or unknown summons. The comparison is hidden when only one route remains.

Combat uses Hammer Hero's observed buff after friendly shield losses and tracks Timewarped Piper's three damage triggers. Missing Hammer Hero buff values disable the forecast for that board.

## Counter advice and automatic review

During recruitment, VS identifies a threat seen in the previous two turns. MechaBob checks for Reborn, multiple lethal trades, multiple shields or a large unshielded Taunt. A COUNTER badge points to an affordable option in the current shop if there is hand space. Action and pair or triple badges take precedence. This scouting hint does not override the main plan.

Home, Replay and the Runs panel surface up to three lost turns per game where the reconstructed first move was an affordable buy and the selected action was a refresh or level. The review skips a card bought later on that turn. It prioritizes triples, leveling decisions, rolls below the standard buy price, then pairs. Click a review in Home or Replay to inspect that shop. These are prompts for review, without an estimate of what would have happened.

Combat includes Timewarped Jazzer and Geomagus Roogug for modeled gem triggers. Multiple Roogugs can chain. The estimate allows each copier to trigger once per branch and caps the total at 128 copied gems per event.

## Duos positioning and personal pace

When ready to freeze or end the turn, MechaBob checks moves to the first and last slots. Against a recent adjacent-damage threat it also tests interior destinations. B1 is leftmost and the destination is the final slot after moving the card. Up to three candidates get independent verification. Duos advice uses all four boards when both rivals were seen in the last four turns and your partner in the last two. A 1v1 label identifies a single matchup. A suggested simulated move must improve estimated win or loss by at least eight percentage points in two fresh batches without increasing estimated loss. These are model estimates based on possibly stale scouting.

In Replay, choose a turn with all four boards and open Test Duos positioning. Select a friendly board, a minion and a destination, then Compare orders. Each order gets 600 trials using the observed lead order and captured opening effects. Known unsupported effects and position-sensitive cards can prevent comparison. Changes leave the saved match intact.

Live game and Replay show a personal comparison after at least three earlier games in the same mode reached that turn. The medians use the last recorded recruit decision each turn. You may still have gold to spend. Raw stats omit combat effects and partner strength. This comparison can prompt a leveling check without changing move rankings.

## Refresh planning and review

In Shop, open Gold budget to compare a refresh with leveling. The refresh count keeps enough gold for one standard minion (3g, or 2g for Millhouse). It includes known free refreshes and assumes the paid price stays fixed. Discounts, sales, hand space and triggered rewards may change what you can buy. Builds estimates missing core odds using illustrative tier weights of 16, 14, 12, 10, 8, 6 and 4. It deducts observed copies in hand, on board and on recent living scouts, counting golden minions as three. Draws within a refresh use sampling without replacement. Repeated refreshes assume the same pool. Explicit tribe lists constrain the catalogue. After four single tribes appear in the shop, unobserved tribes receive reduced weight. After five, the others are left out, because a lobby has five. Off-tribe generation, hidden holdings, special lobbies and the actual patch distribution can change the odds.

Home links to the first refresh on the latest replay's highest spending turn. Replay shows buys, passes and estimated refresh spending. Below buy price jumps to the first refresh that crossed the standard buy threshold that turn. The Gold tab lists every turn and links to a shop where you held two plain copies and could afford a third. These are review prompts based on logged selections. The coach command includes per-turn economy data with zero-based decision indices.

## Automatic recording

Keep the overlay running for live recording. Home shows the latest saved match. Replay lets you inspect logged decisions and expand the combat boards. The Control centre can also save games from the selected log.

Every two minutes MechaBob checks retained Hearthstone logs for missed games. Run `mechabob.exe recover` to check manually. Recovery skips recently modified Power.log files while the live recorder handles active play. Only completed Battlegrounds matches with a recognized result and placement can be saved. Missing or overwritten logs can leave gaps. MechaBob stores structured observations locally, without video or a copy of the raw log. Opponent and partner boards depend on what the client revealed.

An upgrade earns extra points in the plan when you are behind the usual pace: up to ten for a whole Tier, and none when you are on pace, at 15 Health or less, or when the next hit could end your game. The pace is the average Tier per turn of players who finish in the top 4 in public games, about 2.5 on turn 4, 4.5 on turn 8 and 5.5 on turn 12. Most of those games are Solo. Winners and losers upgrade at nearly the same pace, so it shows what is normal and not what wins. In 300 simulated Duos games against the advice without it, the average place was 2.41, where 2.50 is even. Against the strongest computer players it made no clear difference. It has not been tested in live games.

The strategy panel compares gold left after leveling now or next turn. Pivot suggestions consider health, existing pieces and an available core card. Duos role estimates compare board strength when a recent partner board is available. These estimates influence passing and leveling advice.

## Decision validation

In Control centre, open Data → Accuracy checks and choose Check recordings. The Windows CLI equivalent is `mechabob.exe validate`. Both use the live advisor against available Power.log and Power_old.log files. Supply a file, session folder or Logs root to limit the CLI run. Archived SQLite summaries do not contain the full opponent event stream required for this check.

The first successful run saves validation-baseline.json alongside validation.json in the local data cache. Subsequent runs preserve the reference. Use `mechabob.exe baseline` to deliberately replace it after reviewing changes. Once a baseline exists, run.sh also replays logs when the CLI binary changes. Unit tests must pass before installation. Replay warnings or unavailable logs are reported separately.

- Each plan is checked for shop and hand membership, gold costs, board space, pass eligibility, targets and invalid follow-ups. The validator treats buy-to-pass as conditional on portal availability. It does not reconstruct every possible spell or resource rule. Sales of golden or build-defining minions are highlighted for review.
- The comparison keys are session, game start time, turn and logged decision index. The plan includes action text, entity IDs, target IDs and prices. The opening-move count is a subset of full plan changes. Data updates can affect comparisons even with the same binary. The UI shows up to 30 examples. Local JSON includes every plan.
- Coverage separates missing boards from unsupported effects. Each blocker counts once per fight. First-attack snapshots already include start-of-combat effects. Recruit projections use observed script values for Fire-forged Evoker and U'cha. Auto Assembler requires the visible Automaton counter. Monstrous Macaw requires known Deathrattle scripts. Some other mechanics are still approximate.
- Timings measure computing the advisor view at a decision boundary, excluding file reading and window rendering. Coverage, timing and plan legality cannot establish win prediction accuracy or prove a recommendation is optimal.

## Reading the Control Centre

Select Review match on Home to open the latest recorded game. Each recent match shows the last nonempty board in its recording. Hover its minions to inspect them or select the tile to replay that match. The placement chart reads from oldest to newest. Hover any point to see its match. Select a fight result in Replay to jump to that turn.

Live game shows the last recorded board during standby. Narrow windows use an icon sidebar with hover labels. The tavern illustration in assets is embedded in the executable. Titles use the bundled Grenze typeface (SIL Open Font License) and other text the local Segoe UI fonts when available.

Replay, Live game, Drills, the Practice table and the Simulator show the same table: offers, shop, board and hand. Colors and shapes mean the same everywhere, in the overlay too.

- A purple shield is a Tavern Tier, an amber gem Attack, a red gem Health and a coin Gold.
- A golden ring marks a Golden minion. In a build guide, a golden ring marks a key card and a silver one a support card.
- On the table in the Control Centre, a shield behind a minion is Taunt, a pale gold bubble Divine Shield, blue light along the lower edge Reborn and curved lines on both sides Windfury. Point at a card for its full text.
- Blue, like MechaBob's lenses, is his advice. Mint is a win or a good result, red a danger or a loss, silver a close call and lilac your Duos partner. Brass marks what you can press or have chosen.
- MechaBob's face shows how things stand. He sleeps while he waits for a game, scratches his chin while he thinks, raises a mug after a good result and looks worried after a bad one. His tray icon has its eyes shut while he waits and turns grey while the overlay is paused.
- Paper holds what is worth remembering: your own notes and lessons from your games.

Hover an underlined card name, gallery entry or board tile to compare the normal and golden versions, linked spells, summons and hero powers. Use the left and right arrows for extra pages in the Control Centre and Esc to dismiss. The Cards detail panel lists the links below the selected card. Named pools such as Bounties are possible outcomes. Random minions and copies of a changing board cannot be resolved to a fixed card. The popup shows catalog stats. Recorded tiles show stats at the decision. Text links use whole catalog names, prefer active pool versions and cannot always identify skins or golden variants. The Cards page can filter by type, tier, name, tribe and rules text.

### Combat secrets

At the first attack of each matchup, MechaBob records active secrets by controller. It models Pack Tactics, Better Pack Tactics, Splitting Image, Snake Trap, Venomstrike Trap, Better Venomstrike Trap and Autodefense Matrix. A detected but unrecognized secret blocks that forecast. Secrets the game does not disclose cannot be simulated. Importing retained logs adds secret data to matching replay boards without replacing saved advice.

## Lobby scouting

Hover a scouted hero’s name in Lobby → Standings to see the last observed lineup in combat order. The header shows the observation turn and age. The gems below each portrait are its observed attack and health, which may differ from the printed card. Gold timestamps flag boards older than two turns. Unseen opponents have no preview. Move from a hero name into the lineup and hover a minion for its full card and related cards. Hover the rank number for the hero card or use Browse to open a persistent board and inspect individual cards.

## Overlay controls

- Drag a header by its grip to move a panel. Use the minus and plus controls to change its size. Panel bodies and badges pass clicks through to the game.
- Stay visible is on by default. Switching apps leaves MechaBob over the game area. Minimize Hearthstone or pause MechaBob from the tray to hide it. To hide on app switches, turn off Stay visible under Overlay.
- Focus opens with the recommended move. Its slot and cost stand beside the verb. Numbered steps follow the move. A close alternative is a different starting move. During combat, read the fight title above the win, tie and loss percentages. While you shop, the odds name the turns in which the rivals were seen. They stay hidden when the scouting is too old to use.
- Select Details in the advisor header for extra notes, board strength and enabled card metrics. Choose Focus to switch back. Compact (+/−) shows just the main action.
- Hover a recommended card, a numbered follow-up step, a build target or a scouted minion for the full card when available.
- The row above the right advisor shows the turn, your Tavern Tier, Health, Gold, cards in hand and the price of the next Tier. Free refreshes and stronger Blood Gems appear when you have them. The row sits above the header, or directly below it when there is no room. Live Build shows the same commitment advice as the left guide, including key cards in hand.
- Meta separates Duos hero results, Solo hero results and Solo tribes. The arrows move within a category. Average placement is lower for stronger finishes. Games is the sample size. Only heroes with 50+ games and tribes with 30+ games qualify.
- Live Build stays below the right advisor independently of the left tab. During combat it shows the last shop snapshot. Hover a target for its full card. The status shows the hand slot, shop price or remaining tier upgrades.
- Select Cards or Builds to open the browser. Choose a tier and family for cards, or a strategy tile for builds. Scroll the open browser or use Previous and Next. Browse opens or closes it. The Control Centre also filters builds by card, name or tribe.
- Use the tracker arrows to change pages or select the page title to jump. Scroll over either header to read overflowing content. When a tracker page fits, the wheel changes pages. Hover over artwork for previews when available.
- Right-click a header for display options, panel size, a manual partner build, reset or exit.
- Panels scale with the height of the Hearthstone window. Panel size adjusts that from 80 to 150%.
- The × on the advisor hides MechaBob while recording continues. Ctrl+Shift+B or the tray icon brings it back.
- Choose Align badges and select a row. Scroll over a header to move vertically. Hold Ctrl for horizontal movement or Shift for spacing. Right-click and select Done aligning.

Rust saves overlay-rust.json beside the cache directory and can import the original overlay.json. Cards use full renders and heroes use their painting. Missing images fall back to text.

## Duos and planning

The Shop tab ranks up to three opening moves. The planner searches three to seven actions ahead, keeping 10 to 18 candidate sequences at each step. It compares passing with playing, selling and buying. A buy-to-pass suggestion budgets one extra gold and assumes a standard portal. Confirm availability after purchase. A direct hand pass requires a passable card. Partner pairs can change between sightings. The planner uses partner sightings up to two turns old and lets you override the inferred build.

Team previews run 160 to 800 deterministic trials with alternate opening orders. Larger batches run in parallel. Risk estimates use surviving minion tiers, the observed rival tavern tier and the logged damage cap when available. In Duos the estimate uses the higher rival tier and surviving stars on both opposing boards. Token stars and Duos damage are approximate. Selected opening effects are applied to the recruit board. Scouted boards may already include opening effects. Offline calibration can evaluate rival snapshots up to four turns old. Combat scoring uses sightings up to four turns old in Duos, grown to the current turn, and up to two turns old in Solo. Team reviews use the first observed board per player in the recorded order. Survivors retain damage, summons and spent shields. Missing scripts, uncertain order and changes since scouting can shift the outcome. The planner scores expected pass value separately because the partner's subsequent play is unknown.

The Runs tab shows team odds alongside individual positioning suggestions. Replay summaries count recommended sequences including passes, decisions with team previews and fights with team estimates.

## Builds, badges and history

During recruitment, open Builds for the live board dashboard. The guide explains the match with your board and highlights targets already in hand or in the shop. Turn planning has upgrade costs, alternate builds and scouting notes. Suggested cards prioritize your hand and shop, then current-tier options and later targets. The dashboard filters by tribe when lobby data is known. Refresh estimates use tier weights, known copies and observed shop slots. They cannot account for hidden pool depletion, lobby exclusions or actual tier weights. Scouting trends extrapolate the difference in total stats between two sightings. Neither estimate is an observed game probability. Browse forward for the existing guides. In Details mode, badges #2 and #3 indicate later steps in the current plan. The plan updates after each action.

Runs opens on an overview of up to 30 saved matches, split by mode. Top 2 in Duos and Top 4 in Solo count as top-half finishes. The placement strip shows up to ten games per mode with the newest on the right. Choose Browse to see history in groups of five, starting with the latest games, or open a separate review when available. Repeated builds are grouped by the closest match to your last observed combat board. These labels can be wrong, especially early in a run. The Windows overlay saves completed games locally in %LOCALAPPDATA%\BobAI\cache\matches.sqlite3. It stores the session directory name, start time, mode, placement, turn, hero, inferred build and board turn. The database contains no raw log lines or player names.

Use mechabob.exe import to backfill available game logs, or supply a session folder or single log. The session folder and CREATE_GAME timestamp identify each game across repeated imports and rotation to Power_old.log. Run mechabob.exe history for the most recent summaries as JSON. Restart the overlay after a manual import. Use the Windows executable when updating the Windows database.

### Local recordings and learning

The detailed table in the same SQLite file holds turn snapshots, visible cards, selected actions, effect targets, scouted partner boards, reconstructed recommendations and inferred combat results for completed matches. Only decisions seen in the log can be recovered. Some interactions appear as BOARD or UNKNOWN. Those actions are excluded from advice agreement. A recorded option does not prove the action resolved. The advisor reconstructs advice from the state at selection time using automatic partner inference. It cannot recover a previous engine's exact on-screen recommendation. Replay prefers enriched records with combat waves, decision timestamps and engine version when available. The legacy recordings table retains the original reconstructions.

The personal model is a regularized logistic regression fitted separately by mode using the last observed recruit decision of each resolved turn. Prediction features include health, turn, tier, stats, keywords and board size. Test predictions for a match use only earlier matches. Unresolved fights are excluded. The Live game panel displays predictions only after at least 60 out-of-sample rounds and a lower Brier score than the prior win rate. Once eligible, the live model can adjust lines within one point of the leader by at most 0.45 points based on projected board strength. Pass lines receive no adjustment. Replay reconstruction and validation omit personal adjustments to avoid using future results. Use Reload history after new games to refit. All training stays local.

## Design and limitations

- src/log.rs reconstructs game state from log events. Only revealed information is available. Check the live Power.log timestamp if advice appears stale.
- src/planner.rs searches candidate recruit sequences using resources, board strength, synergy, partner information and future value. The bundled data folder contains build definitions, effect rules and role data with the bgtracker license.
- src/combat.rs samples fights and checks board order. Selected mechanics are modeled. Missing card scripts and unseen opponents limit accuracy. Duos estimates require four observed boards and exclude known unsupported interactions. Otherwise the overlay shows individual matchup estimates when available.
- src/view.rs produces the advice, badges and tracker pages. src/windows.rs renders native layered windows. To smoke test offline, set BOBAI_PREVIEW_DIR to a writable output folder and run mechabob.exe overlay with a recorded Power log file argument. Unset the variable for normal use.
- src/compat.rs provides local request and recording compatibility. The contracts directory preserves the earlier schemas for reference. The legacy C# host and external simulator are outside this port. Replay checks exercise parsing and recommendations without measuring optimal play.

## Winning boards and Duos accuracy

Live game and Replay compare your board with first-place examples from [Battlebytes](https://www.battlebytes.net/boards/). Two distinct shared pool minions qualify a board. Counts show how often missing pieces occur across the matched examples. Cards already in hand are excluded and shop matches appear first. Cards also shows average finish for minions with at least 30 observations. These are descriptive final-board statistics with no purchase-turn or Duos breakdown. They do not change action scores.

Validation pairs four-board simulations with observed wins and losses from completed games by game and turn. The opening order is known in replay. Each prediction is wins divided by wins plus losses. Unresolved results and all-tie forecasts are excluded. Brier error averages squared differences from 1 for wins and 0 for losses. Expand the low-probability outcomes to investigate individual rounds. This check cannot measure live scouting accuracy.

## Firestone turn statistics

The Shop tab, Live game and Replay show Solo shop evidence for turns 1–10. Cards shows the per-turn breakdown. The source is [Firestone's card explorer](https://www.firestoneapp.com/battlegrounds/cards), top 10% MMR, last patch. The [OpenBG downloader](https://github.com/AlexanderKempes/openbg/blob/main/tools/fetch_firestone_snapshot.py) documents the feed and sign convention. Positive means the comparison group's average placement minus the card group's average placement is positive. This association does not establish that a purchase caused a better finish.

MechaBob displays averages from 50 plays onward. Both groups need 50 observations before a difference is shown or scored. The smaller count n scales the difference by 2n/(n+300), capped at ±0.75 planner points per purchase. Low health (15 or less including armor), pairs and triples get no adjustment. Duos, golden cards and missing turns get no signal. Replays show current data.

The usual refresh also updates firestone-turns.json. Run mechabob.exe refresh-turns for an independent refresh. Failed downloads preserve the previous file. Entries expire seven days after the feed timestamp. Restart the app to load new data.

### Solo shop grades

The letter below a shop slot number is MechaBob's grade for that minion on that turn. The action beside it takes your board into account. Grades use the placement difference multiplied by n/(n+300), with n the smaller group size. S starts at +0.20 adjusted places, A at +0.10, B at zero, C at −0.10 and D below that. No letter appears when either group has fewer than 50 observations, in Duos, or when data is unavailable. The grade remains visible when low health or a pair prevents it from contributing to purchase scoring.

Toggle Solo shop grades in the overlay menu or Control centre → Overlay. This changes marker visibility only. Offline preview includes synthetic Grade.png and GradeOnly.png examples.

## Now and later

Solo and Duos tavern markers show the minion's current attack, health and keywords. T means Taunt, S Divine Shield, R Reborn, V Venomous or Poisonous and W Windfury. The separate Solo letter under the slot number is a placement grade. For supported matchups the existing 1v1 or Duos percentage-point change still shows the estimated effect of the swap on win chance.

Later identifies an engine or support piece for your inferred composition, an ally's core or support piece, or a possible build core. Other labels come from English card text. A numeric buff is a simple end-of-turn self-buff. Per turn, Lasting and Trigger flag effects to inspect. A question mark means the advisor has no clear signal. These are evidence about possible growth and synergy, not projected stats. The Shop page, Live game and Replay include the explanation. Toggle Now and later in Overlay settings or the right-click menu to hide both lines without changing advice.

## Recorded attacks

In Control centre → Replay, select a decision, open the Combat tab and expand Recorded attacks. Each wave lists the confirmed minion attacker and defender, their board slots and stats, then their remaining health when the attack flag cleared. Negative HP means excess damage. You and Ally refer to the friendly board in that wave. Missing pairs and hero attacks are skipped. The timeline does not reconstruct every spell, trigger or summon between attacks.

Import logs can add this timeline to older recordings when the original logs are still available. The attack backfill keeps existing advice for matching decision counts. Known effect blockers appear next to the timeline. Replay shows the next Whelp size at first sighting when the active Broodmother power supplies consistent stats. The simulator counts actual friendly deaths, summons a growing Whelp every fourth death and gives it an immediate attack. It assumes a fresh Avenge counter at the opening and inserts the Whelp on the right. Simultaneous triggers and older scouting information can affect the estimate. Duos forecasts remain unavailable for Onyxia with missing power stats or insufficient evidence for Catacomb Crasher overflow. Import logs can fill missing power observations in matching historical waves and team openings.

The simulator also follows Hero Powers that act once a fight is running. Drek'Thar and Vanndar copy a minion as soon as there is space, Ozumat's Tentacle joins the same way, Greybough strengthens summoned minions, Rokara rewards each kill, the Fish of N'Zoth repeats Deathrattles it saw, and combined Undead use both halves. The log never names the minion that Tavish fires, so those forecasts stay unavailable until it has been fired. No recorded fight shows Ozumat, Greybough or the Fish yet, so their rules come from the card text.

## Combat triggers and overflow

Replay shows Unholy Ritual stack counts from active enchantments. Each stack attempts one Skeleton per Deathrattle trigger. Macaw can trigger the stacks without consuming Reborn. Reborn clears them. The observed Undead Army attack bonus applies to new summons, while existing bodies already include it. Excess summons interact with Catacomb Crasher and Thundering Abomination. Patron Gatherer applies its buff once when a summon fills the board and the mission counter is active.

Timewarped Rylak supports adjacent Moon-Bacon Jazzers and Sanguine Champions, with separate positions for an actual death and a Macaw trigger. Boards with unrecognized potential Battlecries still skip this simulation. Import logs can add missing enchantment fields to saved boards when hero, turn, slot and entity match. Estimates remain approximate even when all four boards are present.

## Keep or pass

In Duos, Shop and Live game compare the current board with buying a shop minion for yourself or paying one extra gold to pass it. The panel needs the partner seen in the last two turns, both upcoming opponents in the last four, a legal purchase and enough gold for a standard portal. It skips suspected triples and unsupported effects. A full board requires a replaceable slot. Golden minions, pairs, build engines and lethal trades are protected.

The comparison screens candidate positions with 48 trials, then runs 400 per option with mixed leads. It assumes an available portal and immediate play. It omits Battlecries, sale triggers and future scaling. Close pages stay behind the main advice when both win and loss differences are below five percentage points. Validation lists examples from the last recording check. Set BOBAI_PREVIEW_PASS alongside BOBAI_PREVIEW_DIR to preview a comparison from a suitable log.

For an existing pass candidate, the planner can simulate immediate play into an open partner slot. It applies half the usual combat weight to a change of at least 12 points in win minus loss probability, capped at one score point. It never assumes the partner will sell for this adjustment. A single simulation result is an estimate based on scouted boards.
