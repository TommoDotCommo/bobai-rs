# Changelog

## 0.50 · Stronger late turns

Boards that the second opinion built from recorded positions fell behind from about turn 10. This version goes after the reasons.

- **Second opinion.** It now makes room for small minions that grow your whole board, aims cards at any minion that gains from them, puts Magnetic minions on a Mech and names that Mech. It refreshes instead of buying filler late, and discards cards for minions that ask for it. In 160 simulated Duos games, following it finished 1.63 on average against the normal advice (2.50 is even, 1.50 the best possible). Against the second opinion of v0.49 it finished 2.10. It is still off by default and only for Duos.
- **It compares more.** Every purchase in the shop is played through this turn and the next, instead of the best five through three turns.
- **No more made-up targets.** The second opinion sometimes named a target for a card that has none.
- **Lobby types.** Once five minion types have been in your shops, MechaBob knows the lobby. The other types then leave the odds of finding key cards, the build guides mark their cards as *Out of lobby*, and the second opinion stops expecting them.
- **Practice table.** Quick and Thoughtful opponents play the same stronger late turns.

## 0.49 · BobAI is now MechaBob

- **New name and logo.** A robot barkeep in a gold ring replaces the star, in the Control Centre, the overlay, the tray and the taskbar. Small icons have their own simpler drawing, so his face stays readable.
- **He keeps the bar.** MechaBob now stands behind the counter in the Control Centre. He sleeps while he waits for a game, thinks along in drills, raises his mug after a good result and looks worried after a bad one. His face is on the overlay too, beside everything he says.
- **Brass, copper and dark planks.** Tables have riveted brass frames, the tavern has gears and pipes, and the Live game page shows the room behind the bar. The purple is gone: everything stands on navy iron.
- **One colour for advice.** What MechaBob recommends glows blue, like his lenses: rings, arrows, steps and signs. Mint now only means a win or a good result, silver marks support cards and close calls, and lilac your Duos partner.
- **Tray.** His eyes are shut while he waits for Hearthstone, and he turns grey while the overlay is paused.
- **Program files.** They are now `mechabob.exe` and `mechabob-overlay.exe`. If MechaBob starts with Windows, the first launch from the same folder moves that setting to the new file. You can then delete `bobai.exe` and `bobai-overlay.exe`.
- **Your data stays.** Match history, notes and settings remain in `%LOCALAPPDATA%\BobAI`, so nothing has to be moved. Duos Link still connects to a partner on BobAI v0.43 or later, and shared board codes still work.

## 0.48 · The tavern after dark

### A new look

- **One table everywhere.** Replays, drills, the practice table, the simulator and your live game now show the same wooden table. Minions stand on it as portraits in metal rings, with Tier, Attack and Health where Hearthstone puts them. Golden cards have a golden ring, Taunt a shield behind it and Divine Shield a pale gold bubble.
- **Overlay.** The next move is a large portrait with a glow, and the steps after it have small ones. Turn, Tier, Health, Gold and hand are game pieces in one row. Reminders and lessons lie on paper. The panel is shorter, and general hints stay away when they would cover the game's countdown.
- **Next fight.** Both opponents stand there with their boards, and a rival with 10 Health or less glows red. Hints about buying and playing are gone by then.
- **Home** replaces Overview. It shows your last game, your next lesson and your recent games on one page.
- **Search.** Ctrl+K lists cards with their pictures.
- **Titles** have their own typeface, Grenze.

### Advice

- **Second opinion.** Off by default. Under the advice, BobAI can name another move when playing your position two turns ahead in the practice engine makes your board clearly stronger. It works in the overlay, on the Live game page and at the practice table, for Duos. Turn it on under Overlay. In a replay, open *Look two turns ahead* below any decision. In 160 simulated Duos games, following it finished 2.00 on average against the normal advice, where 2.50 is even.
- **Upgrade advice.** BobAI used to stay on low Tavern Tiers far longer than people do. It now knows how fast players who finish well usually upgrade and recommends catching up when you fall behind. Below 16 Health it leaves this out.
- **Drills.** An upgrade at a normal time no longer counts as a miss when BobAI would have waited.

## 0.47 · Odds before a Duos fight

- **Next fight.** Your Duos odds now show before almost every fight. They used to be hidden, because you usually last saw the next team three turns ago. BobAI now estimates how much each board has grown since and lets every simulated fight draw its own size. In seven recorded games the forecast was much closer to the results than the old boards were.
- **Age and size.** Under each opponent you read how old the board is and what it has probably become, such as *3 turns ago, now ~640*.
- **More Duos advice.** Lethal warnings, shop comparisons, keep or pass and positioning use the same estimate, so they appear far more often. The planner takes it into account too.
- **Damage.** Expected damage uses the rival's current Tavern Tier.
- Solo is unchanged.

## 0.46 · Your board against the average

- **Average board.** From turn 4 to 12, the advisor sets your board's total Attack and Health beside the average for the turn, for Duos and Solo. Once the turn is spent it says whether you are ahead, of usual size or behind. Turn it off under Overlay.
- **Practice table.** A Golden minion keeps the end-of-turn gains, Skeleton Deathrattles and magnetized parts of its three copies. Unholy Ritual now attaches its Deathrattle, and Wave Watcher gives its extra round.

## 0.45.1 · Timewarped fights and visits

- **Combat odds.** Many Timewarped minions with fight effects, such as Promo-Drake, Ragnaros and Hawkstrider, used to fight as plain minions without a warning. They now fight as their text says, or the odds name what is missing.
- **Practice table.** The Timewarped Tavern now opens in practice games too, with Chronum and second Hero Powers.
- **Practice table.** More than 30 further cards do what they say, such as missions, cheaper Taverns and shared Discovers. A card that names a type can only be aimed at that type.

## 0.45 · On the table and in practice

### In the game

- **The next move is on the table.** A ring marks the card, an arrow shows where it goes and numbers mark the steps after it. Upgrade, Refresh, Freeze and the Hero Power light up on their own buttons.
- **You choose when BobAI speaks up.** Right away, when you pause for four seconds, or only before the shop closes. Ctrl+Shift+A changes it during a game.
- **Last call.** Before the shop closes, one line names what is left to do.
- **Point at a card to ask.** Rest the pointer on a card in the shop or on your board and BobAI says what it thinks of it.
- **Next fight.** With nothing left to do, the advisor shows both opponents, their last seen boards and your odds.
- **Faster.** Advice follows the log more quickly, and triples and key cards flash as a shop opens. A sound is optional.
- **Your game as a story.** After a game, the advisor shows your place, the turn it changed and one thing for next time. Replay opens that game.

### Control Centre

- **Notes.** Write a reminder and pick its moment: a turn, a hero, a build or a card on offer. BobAI shows it in the game when that moment comes.
- **Drills.** Ten decisions from your own games, against the clock. Misses come back the next day, and what you know stays away longer each time.
- **Practice table.** A full Duos game against computer players. Drag cards as in Hearthstone, take moves back, play a turn again and see your odds after every fight.
- **Overlay settings** have a switch for each new part.
- Heroes now have pictures, in both the Control Centre and the overlay.

### Fixes

- **Replay and Who was right?** Moving a card inside the shop no longer counts as buying it. Saved games are corrected when they load.
- **Combat odds.** Fights now follow the Hero Powers of Drek'Thar, Vanndar, Ozumat, Greybough, Rokara and N'Zoth, Bru'kan's Earth, two more Battlecruiser upgrades and both halves of Putricide's Undead. Odds are withheld while Tavish still has a minion to fire, because the log does not name it.

## 0.44 · New interface

### Overlay

- **Fits your screen.** Panels, text and card markers now scale with the height of the Hearthstone window, so they are readable at 1440p and 4K. Panel size in the right-click menu adjusts this from 80 to 150%.
- **Easier to read.** The next move stands out in one block, combat odds are a single bar, and edges and text are smooth at every size.
- **Fewer colors.** Mint means do this, gold marks key cards, blue marks support and red marks danger. Everything else is neutral.
- **Closing hides.** The × on the advisor hides BobAI and keeps recording. Press Ctrl+Shift+B to bring it back. Use Exit BobAI in the right-click menu to quit.

### Control Centre

- **Replay.** One chart shows every fight and its simulated odds. Your move sits beside BobAI's, both cards are ringed on the table, and the rest is sorted into Decision, Combat, Gold and Match review.
- **Keyboard.** In Replay, use the arrow keys for decisions and turns, D for the next disagreement and M for the next mistake. Ctrl+1 to Ctrl+9 open pages. F1 lists every shortcut.
- **Search.** Ctrl+K finds any card, build, match or page.
- **Overlay settings.** Changes apply at once, each option has a description, and the position preview shows panels at their real size. Size and opacity have sliders.
- **Live game.** Uses the same table as Replay and rings the card BobAI wants.
- **Simulator.** The odds update as you edit the boards.
- **Cards and Builds.** The list and the details scroll separately, so you keep your place.
- **Overview.** Shows your lesson, recent results and session side by side. New installs get a short checklist.
- Messages appear in the corner and no longer push the page down.
- Strategy is now Builds, and Validation is the Accuracy checks tab under Data.

## 0.43

### Live advice

- **Timewarped Tavern.** BobAI compares complete purchases, since unspent Chronum is lost. It recommends the best basket and marks the cards when all five offers are showing.
- **Weak-turn warning.** When your saved games show a stretch where your results usually drop, a DIP note appears if your board is smaller than the ones that held.
- **Last game's lesson.** Overview picks one takeaway from your newest game. The overlay repeats it on turn one of the next.
- **Full boards.** A minion waiting in hand now counts only for what it adds over the body it would replace. BobAI suggests far fewer buys that it has no room to play.
- **Duos Link.** Optional. Two partners can share their hand, gold, board and plan during recruitment, and pass advice uses the live data.
- **Hotkeys.** Ctrl+Shift+B hides or shows BobAI, Ctrl+Shift+F switches Focus and Details, and Ctrl+Shift+Left or Right changes tabs.

### Control Centre

- **Session recap.** Games, placements and final boards since you started playing, with a rating you can type in.
- **Fight odds.** Replay charts the simulated win chance of each fight against what happened.
- **Who was right?** Compares turns where you went against BobAI with similar turns where you didn't. It says so when there are too few fights to tell.
- **Replay jumps.** Next disagreement and Next mistake go straight to the decisions worth reviewing.
- **Simulator.** Build two boards or load them from a recorded fight or your live game. Share them as a text code.
- **Setup.** BobAI detects when Hearthstone's Power logging is off and can turn it on. It also shows a notice when a newer release is available.
- **Duos first.** Solo-only sections are hidden when all your saved games are Duos. Change this under Overlay.
- Match and session tiles use cropped portraits.

### Fixed

- **Lost finals.** A lost final could be saved with the placement from before the last fight, so third place might be recorded as second. BobAI rereads the Hearthstone logs you still have once after updating and corrects those games.

## 0.42 · Shopping opportunities

The build guide shows the shop or Discover slots for a matching card even if you already own it. A pair or triple label counts eligible copies on your board and in hand. Locked and golden copies are excluded. Open Builds for the location details.

The live summary prioritizes triples and visible key cards. Otherwise, when a missing key card can appear, it estimates your chance of finding one across the refreshes you can afford while reserving a standard minion purchase. The estimate includes free refreshes and assumes the pool and shop size stay unchanged. Hidden copies and changing prices can affect the actual odds.

## 0.41 · Full build guide

The right-hand guide keeps all key and support cards in view, including cards already on your board. Gold stars mark key cards and blue diamonds mark support. Hover over a tile to inspect its card. In short windows, the guide switches to a compact strip. The Builds tab lists the full roster with locations and flags cards outside the current lobby or pool.

The shop and Discover markers use a single shaded badge. In narrow slots the star or diamond stands in for the role name.

## 0.40 · Pinned builds

Open Builds → Browse, choose a guide and click Pin, or use Strategy → Pin to overlay in the Control Centre. The right-hand guide tracks missing key cards and shows where to find matching cards. The pin stays across games and restarts until you switch builds or click Unpin.

Gold ★ KEY and blue SUPPORT labels mark cards listed in the pinned guide in the Tavern and Discover offers. They appear alongside action advice, including in Focus mode. Pinning leaves purchase scoring and your Duos partner setting unchanged and adds no markers over your hand.

With no build pinned, stars flag key cards from any guide. Turn off **Key cards before pinning** in Overlay settings to hide those stars.

## 0.39 · Combat intelligence

**Validation → Investigate unusual results** lists unmatched Duos handoffs and recorded team outcomes with a predicted probability of 20% or less among decisive outcomes. Select a match to inspect the wave in Combat Lab. The closest trial maximizes consecutive attacker and defender pairs, then uses matching stats to break ties. The first difference can reflect random targeting, missing events or trigger timing. It does not establish the cause of a loss.

Combat now reads Impending Sacrifice, Wingmen and Spirit of the Beast attachments, handles Redemption, and tracks a pending Rapid Reanimation when the opening and first attack show a full board and a replacement Reborn body. Older recordings can recover effects from saved attachments. Where the random creation pool or prior Automaton count is unknown, Combat Lab may offer a labeled scenario based on later evidence. These scenarios use a matching new hand card or a base-stat Automaton seen in the attack log. They never count toward validation coverage or live odds.

During recruitment BobAI tests moves to every slot against scouts up to two turns old. It screens moves with 40 trials and checks promising changes with 160, 320 and 600 trials. The hint labels the oldest scout turn and distinguishes 1v1 from four-board Duos comparisons. Average damage savings require known enemy tiers and a complete matchup. Shop refreshes reuse the search while combat inputs stay unchanged. The recommendation assumes the scouted boards stayed the same.

## 0.38 · Combat lab

Open **Replay → Combat lab** on a recorded turn, or select a flagged fight in **Validation**. Choose a wave to see the 320 simulation trials from the friendly board’s perspective. These odds cover only that wave. A partner can still win the team fight after a loss. Select an outcome to see an example, or use **Closest opening** to find the longest sequence of matching attacker and defender names and sides. The comparison highlights the first stat difference within those pairs. Duplicate cards, trigger timing and missing recorded attacks can affect the comparison.

Choose **Test changes** to edit minion stats and keywords on either side. **Run comparison** reruns the same random seeds and shows the change in win percentage points. These hypothetical edits affect only this replay view and are discarded when you switch waves or reset. No simulation runs if required combat inputs are missing.

## 0.37 · Automatic combat checks

BobAI checks saved combats after a match is recorded or imported. The background checker exits when finished. It reuses unchanged results from the latest 60 recordings and rechecks them when BobAI or its card data changes. Open **Validation** to see the latest report. **Check saved combats** forces a full rerun. The equivalent commands are `bobai.exe combat-auto` for incremental checks and `bobai.exe combat-check` for a full rerun.

The win comparison covers recorded wins and losses where the simulator produced at least one decisive outcome. It excludes ties from both sides of the comparison. The Brier score measures the mean squared error of those win probabilities. Lower is better. These are retrospective checks of recorded boards. They can include information that was unavailable during live play.

BobAI saves the report in `combat-review.json` and per-game summaries and flagged combat inputs in `combat-checks.json` in the local cache. Flagged cases survive rotation of the source recordings. **Still unmatched** means the simulation has yet to reproduce the outcome. **Regressed** means it previously reproduced the outcome and now misses it. **Missing inputs** means the check could not run. A rare result can be absent from a finite set of simulations even when the mechanics are correct.

## 0.36 · Combat events

Open **Replay → Explore simulated fights** and select a wave. Choose a trial from 1 to 320 to see a possible sequence of strikes, triggered damage, shield losses, deaths, summons and Reborn. The trial uses the same starting boards and random seed as the corresponding sample in the wave estimate. Only the selected example collects events. The result is for that wave alone. **Recorded attacks** shows the original game log separately.

The simulator tracks individual minions through summons and replacements, resolves triggered damage before the next strike, and tracks immediate Whelp attacks separately from the regular attack order. Simultaneous deaths enter the resurrection pool together. Recruit projections can trigger Jaws of Death and recognize magnetic Replicating Menace effects when the log supplies them. Captured boards skip previously resolved opening effects.

Event traces show modeled actions and omit some stat changes. Hidden effects, trigger ordering and random summons remain sources of uncertainty. A missing required effect can still block a simulation.

## 0.35 · Combat timeline

In **Replay**, select a turn, then choose a stage in the combat strip. Select it again to collapse the boards. **Recruit end** shows your board and hand at the end of shopping. **Opening** shows the first visible matchup when the battle-starting marker clears. **First attack** and subsequent waves show the boards at attack time, including damaged survivors. **Final hit** shows the boards at the hero attack when observed. The damage taken is the change in your combined health and armor over combat.

Open **Changes before the first attack** to compare the opening with the first attack. A partner may already have taken over an empty board. Open **Attached enchantments** to inspect effects grouped under their host cards. Hover an effect for its card ID and observed script values. These values have different meanings for different cards.

Only recorded stages appear. Use **Data & learning → Import logs** to add matching stages to older games while the original logs are available. Combat odds still use the first attack and handoff boards. The earlier snapshots are for review and do not cause opening effects to run twice.

## 0.34.2 · Combat updates

Battlecruiser uses the observed upgrade values for its opening shot, Rally and Deathrattle. Captured waves already include opening damage. Timewarped Converter uses the recorded Deity buff on each trigger. Import matching logs to recover Battlecruiser upgrades for older recordings.

Validation now reports when a single partner taking over is consistent with a stalemate. Flagged handoffs show the wave, heroes and which side changed. Where an attack log exists, the report can also identify a card that appeared after the opening snapshot. This may be a normal summon.

## 0.34.1 · Hand restrictions

The recruit panel shows **Locked** for unavailable cards and **Hold** for minions that would die if played this turn. H1 means the leftmost card in hand. BobAI waits for the game to clear the restriction before suggesting a play. It also avoids passing these cards or selling a minion to make room for one. It does not plan deliberate sacrifices to trigger Deathrattles.

Combat treats a summon from hand separately from playing a card. Sneed’s New Shredder can use a Tomb Turned minion. The simulator assumes locked minions are unavailable to Shredder but still contribute to hand stat totals. Reimporting matching logs can add missing Tomb Turning warnings without changing the recorded advice.

## 0.34 · Checking saved combats

Open **Validation → Check saved combats** or run `bobai.exe combat-check`. The check reads up to 60 local recordings, including games whose raw logs have rotated out. It writes the latest report to `combat-review.json` in the local cache. Use **Import logs** to fill gaps in older combat snapshots when the matching Power logs still exist.

Each supported wave gets 320 trials. Each complete supported Duos round with a recorded win or loss gets 800 trials. A handoff is inferred from the next pairing in the same turn. A change of players can result from a stalemate. The check lists those inferences separately from recorded team results. Select a flagged match in Validation to inspect the turn. A flag means no trial reproduced that outcome. Small samples, missing effects and incomplete snapshots can all cause flags. Coverage and flags alone do not measure calibration.

Combat now tracks remaining shield hits, magnetic Auto Assemblers, observed Avenge progress, active player Blood Gem values and Deity countdowns where exposed. It also carries effects through Duos fights and allows an unused reserve to fight after a stalemate. Trials keep the requested sample count. Percentages are rounded to whole numbers, with at least one point for each observed outcome.

Combat remains an approximation. Random summon pools, simultaneous triggers, mid-combat copies, Deity buff distribution and hidden effects can diverge from the game. Unknown Deathrattles and missing required values can block a forecast. Old recordings without the original logs may lack these details.

## 0.32.4 · Combat estimates

[Macaw](https://hearthstone.blizzard.com/en-gb/battlegrounds/62230-monstrous-macaw/) triggers the leftmost eligible Deathrattle. Hand and shop rewards such as Flying Monkey's Bananas consume the trigger without changing combat stats directly. Move Goldrinn to the left of Flying Monkey if you want Macaw to trigger Goldrinn. Unrecognized triggers are reported by the name of the card carrying them.

Ghastcoiler samples the local catalog of pool Deathrattles. Kangor's Apprentice uses the first friendly Mechs that died, with their printed stats. These rules follow the approach in [Twan van Laarhoven's simulator](https://github.com/twanvl/hearthstone-battlegrounds-simulator/blob/b02bc5ce8934c1a5aa1e39e04e4ac78d642fbb65/src/minion_events.cpp#L136-L145). BobAI uses its own Rust implementation and the installed card definitions.

The simulator resolves Jailbird Juggernaut's Golem before the main attack when there is room. [Resilient](https://hearthstone.blizzard.com/en-gb/news/24315645/patch-372-is-now-live-battlegrounds-season-15-new-event-and-more) halves incoming attack damage, rounded up. First-attack snapshots skip already resolved opening effects.

Estimates approximate random summon pools, keyword choices, stacked effects, Deity buffs on visible minions, Sandy copies and improving Rally stats. Generated minions can have effects that are only partially modeled. Hidden hand contents, missing counters, unknown Battlecries and unobserved Stitched Salvager victims can still prevent a forecast. Replay coverage counts fights with enough data to simulate and does not measure accuracy.

## 0.32 · Comparing decisions

**Overlay and Live game.** The ranked recruit search compares visible purchase, play, pass, sale and upgrade sequences. A sale can also fund a specific immediate buy and play when one gold short. Refresh and Freeze are terminal choices because the next shop is unknown. A targeted refresh needs a standard buy reserve or a free refresh. The planner can still spend spare gold on a fallback refresh. Freeze protects unaffordable triples and build engines. The advisor checks hero powers separately.

**Compare plans.** The score gaps describe the best sequence found for each opening move. Gold and attack plus health changes cover the modeled sequence. The search stops at unknown reveals. Close calls are under one point apart. A clear lead needs at least four points. Conditional recommendations rely on a refresh, freeze or partner pass. Labels are relative to the searched moves. A single scored line provides no confidence comparison.

**Two-turn outlook.** Builds compares upgrade routes and values engines with supporting pieces. The growth scenario tracks positive attack plus health changes between the first observed recruit decisions of consecutive turns for matching entity and card IDs. It drops sold pieces. Repeating buffs may overestimate one-off effects. Duos suggestions include the portal cost and use recent partner boards. Confirm partner intent, hand space and portal availability before passing.

**Before combat.** Validation reconstructs the last eligible recruit forecast separately from replay simulations that know the opening boards. Live odds require scouts at most two turns old. Older estimates appear in their own validation group. Repeat scouting can produce a stress scenario when at least two thirds of the lineup remains. It spreads observed growth evenly across existing bodies, capped at one third of current total stats. The paired Brier scores compare both scenarios on the same decisive fights. Small samples cannot establish accuracy.

**Local review.** New recordings retain up to four ranked opening lines. Re-evaluate older decisions with the current catalogue and saved partner board. Run `bobai.exe recheck` to check saved plans without needing the original logs. Missing scouting and manual settings can change the reconstruction. Data & learning counts the next observed buy, refresh, freeze or upgrade after a paid refresh within a turn. The personal hint requires eight observations in its mode and budget group.
