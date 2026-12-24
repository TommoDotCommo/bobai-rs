# Changelog

The newest version comes first. Up to 0.48 the app was called BobAI, and entries use the names of pages and programs from their time. The [guide](docs/GUIDE.md) describes the current version.

## 0.52 · Dress rehearsal

### New

- **Rehearsal.** Play one of your own games again in a window that looks like the game table, with the real overlay on top. Pause, jump to any turn or let it run up to eight times as fast. Everything works as in a match, flags included, and nothing but flags is saved. Open it with *Rehearse* on the Replay page, or from Overlay and the First games checklist.
- **Update inside the app.** When a new version is out, select *Update now* on Home. MechaBob downloads it, checks it, closes and opens again. It waits until Hearthstone is closed, and if anything goes wrong the old version stays. This works from this version on, so replace the files by hand one last time.

### Second opinion

- **Better cards.** It learned from about 96,000 simulated games what each minion does for the rest of the board, which no card text says.
- **Better targets.** From turn 6 it plays a card on several targets in its head before it names one.
- **What it gains.** In 80 simulated games against the version in 0.51 it finished 2.21 on average, where 2.50 is even. Against the normal advice it finished 1.59 in 160 games (before 1.63, and 1.50 is the best possible).
- **What it does not.** Late boards are still smaller than those of a player whose build comes together on turns 8 to 10. The guide has the numbers. It stays off by default and only for Duos.
- **Practice table.** Quick and Thoughtful opponents learned the same and play better. Thoughtful ones answer sooner.

### Fixed

Watching whole games in the rehearsal brought up mistakes that no single picture shows.

- **Timewarped Tavern.** The overlay never gave advice during a visit in a live game. Now it does.
- **Full hand.** With more than ten cards in hand, the advice stopped until the hand was smaller.
- **No more blinking.** The advisor went blank for about half a second after every move.
- **Fights.** The marks on dangerous enemies follow the right minion when others die or join. The standings no longer give the result away while the fight is still on screen, and your Health no longer reads *Unseen*.
- **On time.** Rings for the first shop and for an offer wait until the cards are on the table.
- **Hero Power.** Its picture shows the power instead of the coin with its price.
- **Windowed play.** The panels keep their place on the table when you move or resize the Hearthstone window.
- **Home.** Notices no longer push the text onto the tavern picture.

## 0.51.1 · A title in brass

- **New lettering.** The name in the menu is made of riveted brass, painted like the rest of the bar. The blue ice letter is gone, and the "o" in Bob is one of his goggle lenses.

## 0.51 · Flag a wrong move

### Flags and docs

- **Flag advice during a game.** Select the flag in the advisor or press Ctrl+Shift+W when a move looks wrong. MechaBob keeps the whole position for later. If the move has already left the screen, the shortcut flags the last one that was shown.
- **Flags page.** After the game, select what would have been better on the same table. If you do not answer, your own move from that game is filled in. The page also shows what the second opinion would have said and, after an update, whether the advice has changed.
- **Replay.** Flag any recorded decision with *Flag advice*.
- **First games.** A checklist of nine things that only a real game can show, such as whether the rings sit on the right cards. Copy the results as text.
- **Command line.** `mechabob.exe flags` prints all flags with today's advice.
- **Guide.** Rewritten and sorted by what you want to do. Commands and building from source have their own page.
- **Fixes.** Text in narrow columns is no longer pulled apart in Replay and Drills. In a small window, the fight result no longer covers your resources in Replay.

### One look everywhere

- **A new tavern.** Home shows MechaBob's own building at night: a copper roof, a boiler, working gears and the blue lamps of his bar. The flower cottage and its pink sunset are gone.
- **MechaBob is painted.** All his faces and the program icons now have the same brushwork as the rooms he stands in.
- **A shelf for every page.** Pages without a painting have a shelf behind the title, with things that belong there: a stopwatch and a target for Drills, card backs for Cards, speaking horns for Duos Link.
- **Buttons.** In the Control Centre they all use the title font and have a copper edge. The chosen build is brown like every other choice, because blue is for MechaBob's advice.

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

## 0.43 · Weak turns, session recap and Duos Link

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

- **More places to look.** The build guide shows the shop or Discover slot of a matching card even if you already own it. Open Builds for all locations.
- **Pairs and triples.** A label counts the copies on your board and in hand, without locked and golden ones.
- **Odds of a key card.** When a key card is missing, the summary estimates your chance to find one with the refreshes you can afford while keeping enough Gold for a minion. It assumes that the pool and the shop size stay the same.

## 0.41 · Full build guide

- **All cards in view.** The guide on the right keeps every key and support card, including those on your board. Gold stars mark key cards and blue diamonds support. Point at a tile to see its card.
- **Short windows** get a compact strip.
- **Builds tab.** Lists the full build with locations and marks cards outside the current lobby or pool.
- **One badge.** Shop and Discover markers use a single shaded badge. In narrow slots a star or diamond stands in for the name.

## 0.40 · Pinned builds

- **Pin a guide.** Open Builds → Browse, choose a guide and click Pin, or use Strategy → Pin to overlay in the Control Centre. The guide on the right tracks missing key cards and shows where to find them. The pin stays across games until you unpin it.
- **Labels.** Gold ★ KEY and blue SUPPORT mark the guide's cards in the Tavern and in Discover offers, also in Focus mode. A pin does not change the scoring of purchases or your Duos partner setting.
- **Without a pin**, stars mark key cards of any guide. Turn off *Key cards before pinning* to hide them.

## 0.39 · Combat intelligence

- **Unusual results.** Validation → Investigate unusual results lists Duos handoffs that no trial matched and team results given 20% or less. Select one to open the wave in Combat Lab next to its closest trial. A difference can also come from random targets or missing events, so it does not prove the cause of a loss.
- **More effects.** Fights read the attachments of Impending Sacrifice, Wingmen and Spirit of the Beast, handle Redemption and follow a pending Rapid Reanimation. Older recordings gain them from saved attachments.
- **Labeled scenarios.** When a random pool or an earlier Automaton count is unknown, Combat Lab can offer a scenario based on later evidence. These never count toward coverage or live odds.
- **Better positioning.** BobAI tests moves to every slot against scouted boards up to two turns old, first with 40 trials and then with 160, 320 and 600. The hint names the oldest scouting turn and whether it compared 1v1 or all four Duos boards.

## 0.38 · Combat lab

- **Look into a fight.** Open Replay → Combat lab on a recorded turn, or select a flagged fight in Validation. Choose a wave to see 320 trials from your side's view. The odds cover that wave only: a partner can still win the team fight.
- **Closest opening** finds the trial with the longest run of matching attackers and defenders and marks the first difference in stats.
- **Test changes.** Edit stats and keywords on either side and run the same random seeds again. The changes are gone when you switch waves or reset.

## 0.37 · Automatic combat checks

- **In the background.** BobAI checks saved fights after a match is recorded or imported. It reuses unchanged results from the latest 60 recordings and starts over when BobAI or its card data changes.
- **Report.** Validation shows the latest one. *Check saved combats* forces a full run. The commands are `bobai.exe combat-auto` and `bobai.exe combat-check`.
- **Win comparison.** Covers decided fights without ties. The Brier score is the mean squared error of the predicted chance, and lower is better. These checks know the recorded boards, which live play does not.
- **Flagged fights** stay on the list after their recording is gone. *Still unmatched* means no trial has matched the result yet, *Regressed* that one used to, and *Missing inputs* that the check could not run.

## 0.36 · Combat events

- **Step through a trial.** Open Replay → Explore simulated fights, choose a wave and one of its 320 trials to see strikes, damage, lost shields, deaths, summons and Reborn. *Recorded attacks* shows the real log separately.
- **Simulator.** Follows each minion through summons and replacements, resolves triggered damage before the next strike and keeps immediate Whelp attacks out of the normal order. Minions that die together enter the resurrection pool together.
- **Limits.** Some stat changes are missing from the trace, and hidden effects, trigger order and random summons stay uncertain.

## 0.35 · Combat timeline

- **Stages.** In Replay, select a turn and a stage: *Recruit end*, *Opening*, *First attack* and later waves, or *Final hit*. Select it again to close the boards.
- **Changes before the first attack** compares the opening with the first attack.
- **Attached enchantments** lists effects by host card, with their card ID and recorded values.
- **Older games** gain stages through Data & learning → Import logs while the logs still exist. Odds still use the first attack and the handoff boards.

## 0.34.2 · Combat updates

- **Battlecruiser** uses the observed upgrade values for its opening shot, Rally and Deathrattle. Import logs to recover them for older recordings.
- **Timewarped Converter** uses the recorded Deity buff on each trigger.
- **Handoffs.** Validation says when a partner taking over fits a stalemate, and which wave, heroes and side changed. With an attack log it can also name a card that appeared after the opening, which may be a normal summon.

## 0.34.1 · Hand restrictions

- **Locked and Hold.** The panel marks cards you cannot play yet and minions that would die if played this turn. H1 is the leftmost card in hand. BobAI does not play or pass them, or sell a minion to make room for one.
- **Summons from hand** count apart from playing a card, so Sneed's New Shredder can use a Tomb Turned minion. Locked minions are not available to it.
- **Older recordings** gain missing Tomb Turning warnings when you import the matching logs. The recorded advice stays.

## 0.34 · Checking saved combats

- **Check saved combats.** Open Validation or run `bobai.exe combat-check`. It reads up to 60 recordings, including games whose logs are gone, with 320 trials per wave and 800 per complete Duos round.
- **Flags** mean that no trial gave the recorded result. Small samples, missing effects and incomplete recordings can all cause them.
- **Handoffs** between partners are worked out from the next pairing and listed apart from team results.
- **More effects.** Remaining shield hits, magnetic Auto Assemblers, Avenge progress, Blood Gem values and Deity countdowns. Effects carry through Duos fights, and an unused reserve fights after a stalemate.

## 0.32.4 · Combat estimates

- **Deathrattles.** [Monstrous Macaw](https://hearthstone.blizzard.com/en-gb/battlegrounds/62230-monstrous-macaw/) triggers the leftmost one it can. Rewards for hand or shop use up the trigger, so move Goldrinn to the left of Flying Monkey if Macaw should trigger Goldrinn. Unknown triggers are named by their card.
- **Random cards.** Ghastcoiler draws from the Deathrattles in the pool. Kangor's Apprentice uses the first friendly Mechs that died, with their printed stats. Both follow [Twan van Laarhoven's simulator](https://github.com/twanvl/hearthstone-battlegrounds-simulator/blob/b02bc5ce8934c1a5aa1e39e04e4ac78d642fbb65/src/minion_events.cpp#L136-L145), with BobAI's own code.
- **Order.** Jailbird Juggernaut's Golem arrives before the main attack when there is room. [Resilient](https://hearthstone.blizzard.com/en-gb/news/24315645/patch-372-is-now-live-battlegrounds-season-15-new-event-and-more) halves attack damage, rounded up.
- **Limits.** Random summons, keyword choices and stacked effects are approximated. Hidden hands, missing counters and unknown Battlecries can still prevent a forecast.

## 0.32 · Comparing decisions

- **Ranked plans.** The search compares visible purchases, plays, passes, sales and upgrades. Refresh and Freeze end a plan, because the next shop is unknown. A sale can pay for a purchase that is one Gold short.
- **Compare plans.** Shows the gap between first moves, and the Gold and stats of each plan. Less than one point is a close call, and a clear lead needs four.
- **Two-turn outlook.** Builds compares upgrade routes and values engines with their supporting pieces. Growth compares the same minion at the start of two turns.
- **Before combat.** Validation keeps forecasts from scouted boards apart from replays that know the opening boards. Live odds need scouting at most two turns old.
- **Local review.** New recordings keep up to four ranked first moves. Run `bobai.exe recheck` to check saved plans without the logs. Data & learning counts what you did after each paid refresh.
