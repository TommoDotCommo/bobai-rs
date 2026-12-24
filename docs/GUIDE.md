# MechaBob guide

How each part of MechaBob works, and where its estimates can be wrong. For installation and an overview, see the [README](../README.md). For commands and building from source, see [Development](DEVELOPMENT.md).

**Playing**

- [Starting and stopping](#starting-and-stopping)
- [The advisor](#the-advisor)
- [Help on the table](#help-on-the-table)
- [The tracker](#the-tracker)
- [Moving and resizing](#moving-and-resizing)
- [Flagging a wrong move](#flagging-a-wrong-move)
- [Rehearsal](#rehearsal)
- [Updating](#updating)

**Control Centre**

- [Pages](#pages)
- [Colours and shapes](#colours-and-shapes)
- [Replay](#replay)
- [Flags and first games](#flags-and-first-games)
- [Notes and drills](#notes-and-drills)
- [Practice table](#practice-table)

**How the advice works**

- [The plan](#the-plan)
- [Second opinion](#second-opinion)
- [Upgrades and refreshes](#upgrades-and-refreshes)
- [Full boards, builds and Hero Powers](#full-boards-builds-and-hero-powers)
- [Keep or pass](#keep-or-pass)

**Fight odds**

- [Odds before a Duos fight](#odds-before-a-duos-fight)
- [Odds during a fight](#odds-during-a-fight)
- [What the simulator knows](#what-the-simulator-knows)
- [Positioning and counters](#positioning-and-counters)
- [Late in the game](#late-in-the-game)

**Statistics and data**

- [Your own games](#your-own-games)
- [Public statistics](#public-statistics)
- [Recording and files](#recording-and-files)
- [Accuracy checks](#accuracy-checks)
- [Limits](#limits)

## Starting and stopping

Run `mechabob-overlay.exe`. It opens the Control Centre and puts MechaBob in the tray. Closing the Control Centre leaves him running there. Click the tray icon to open it again, or right-click for the menu.

| Tray icon | Status | What happens |
| --- | --- | --- |
| Eyes shut | Sleeping | Looks for the Hearthstone window every three seconds and does nothing else |
| Eyes shut | Finishing | Hearthstone has closed and the last game is being saved |
| Awake | Tracking | Shows the overlay and records your games |
| Grey | Overlay paused | Hides the panels and keeps recording |

- **Pause or resume** the overlay from the tray menu.
- **Exit tracker** stops recording until you start MechaBob again.
- **Start with Windows** under **Data** opens MechaBob in the tray when you sign in. It is off at first.

## The advisor

The panel on the right shows your next move. The row above it holds the turn, your Tavern Tier, Health, Gold, cards in hand and the price of the next Tier. Free refreshes and stronger Blood Gems appear there when you have them.

- **Your move** names the card, its slot and its cost. Numbered steps follow it. *Or start with* is another first move that is close.
- **Next fight** takes over once there is nothing left to do. It shows whom you face, their last boards and your odds. *3 turns ago, now ~640* gives the age of a board and the Attack plus Health it has probably reached. Gold text marks an old board.
- **Average board**, from turn 4 to 12, sets the Attack and Health of your whole board beside the average for the turn. See [Public statistics](#public-statistics) for where the average comes from.
- **After the game** it shows your place, your chance in each fight, the turn the game changed and one thing for next time. Select **Replay** to open that game.
- **The build guide** below the advisor shows the cards of your pinned or likely build and where to find them: in hand, in the shop, or how many Tiers away.

The buttons in the header:

| Button | Action |
| --- | --- |
| Flag | [Flags](#flagging-a-wrong-move) the advice on screen as wrong |
| Details / Focus | Shows every note and the numbers on cards, or only the next plays and one tip |
| − / + | Shows only the next move, or everything again |
| × | Hides MechaBob and keeps recording. Ctrl+Shift+B or the tray icon brings him back |

Point at a card name, a step or a portrait to see the full card.

## Help on the table

MechaBob draws on the game table and reads only the Power log. He never clicks, and he cannot see the screen, so every mark is placed from the size of the Hearthstone window. If the rings sit beside the cards, open **Overlay** in the Control Centre and drag the card rows into place.

- **The next move.** A glowing blue ring marks the card, small numbers mark the steps after it, and arrows show where a card goes. Upgrade, Refresh, Freeze and the Hero Power light up on their own buttons.
- **When MechaBob speaks up.** *Right away* shows every move. *When I pause* waits until you have done nothing for four seconds. *Last call only* leaves the whole turn to you. Ctrl+Shift+A changes it during a game.
- **Last call.** Before the shop closes, one line beside the End turn button names what is left: Gold, cards in hand, a free refresh or a better order. In a test on 81 recorded turns it appeared every time, usually about 20 seconds before the end. The time limit in the log can be off by some seconds, so treat it as a nudge.
- **Point at a card.** Rest the pointer on a card in the shop or on your board for half a second. The answer says whether to buy, keep or sell it, and why. The game may enlarge the same card, and the two can overlap.
- **Rare cards.** A triple or a key card for your build lights up as the shop opens. A soft sound is available and off at first.

Every part has its own switch under **Overlay**. Turn off *Movement* to remove fades and pulses.

## The tracker

The panel on the left has six tabs. Use the arrows or the mouse wheel to change pages, and **Browse** to pick one from a list.

| Tab | Contents |
| --- | --- |
| Lobby | Standings, scouted boards and warnings about the next opponents |
| Shop | Ranked first moves, Gold budget, shop comparisons, keep or pass, replacement candidates |
| Cards | The card library by Tier and family |
| Builds | Your live build, the next two turns, refresh odds, rival growth and the build guides |
| Meta | Average places of heroes in Duos and Solo, and of tribes in Solo |
| Runs | This session, up to 30 saved matches and reviews of recent fights |

- **Scouted boards.** Point at a hero's name in *Standings* to see the board you last saw, in combat order, with its age. Gold text marks boards older than two turns.
- **Builds.** Select **Pin** on a guide to mark its cards in the shop and in offers. The pin stays across games until you select **Unpin**. A pin changes markers, not the ranking of moves.
- **Meta.** A lower average place is better. Only heroes with at least 50 games and tribes with at least 30 appear.
- **Runs.** Top 2 in Duos and top 4 in Solo count as good finishes. The build names are the closest match to your last board and can be wrong.

## Moving and resizing

- **Panels.** Drag a header to move a panel. The panels scale with the height of the Hearthstone window, and *Panel size* adjusts that from 80 to 150%. Below the headers, clicks go through to the game.
- **Settings.** Right-click a header for all display options, the panel size, your partner's build and *Reset layout*. The **Overlay** page has the same switches with explanations. Changes apply at once.
- **Card rows.** On the **Overlay** page, drag the rows for the Tavern, offers, hero pick and Timewarped Tavern. In the game, right-click a header, choose *Align badges* and pick a row. The wheel over a header then moves it up and down, with Ctrl sideways, and with Shift it changes the gap. Right-click and choose *Done aligning* when it fits.
- **Other windows.** *Stay visible* keeps the overlay up while another window is active. Turn it off to hide the overlay whenever you leave Hearthstone.

## Flagging a wrong move

When the advice looks wrong, select the flag in the advisor's header or press **Ctrl+Shift+W**. That is all you need to do during the game. The flag turns gold, and selecting it again removes it. If the move is already gone from the screen, the shortcut flags the last one that was shown.

A flag keeps your whole position: shop, board, hand, partner and the plan MechaBob had. After the game, open [Flags](#flags-and-first-games) to say what would have been better. You can also flag any decision in Replay.

## Rehearsal

A rehearsal plays one of your own games again, with the real overlay on top. Use it to get to know MechaBob, to arrange the panels or to try the shortcuts without a match.

![A recorded turn in the rehearsal window with the overlay on top and the controls below](images/rehearsal.png)

Open it from one of three places:

- **Replay → Rehearse** plays the chosen match from the turn you are looking at.
- **Overlay → Try it in a rehearsal** and **Flags → First games → Rehearse the last game** play your last game from the start.

| Control | Keys | Action |
| --- | --- | --- |
| Pause or go on | Space | The overlay stays, so you can look around |
| Previous or next shop | Left / Right | Jumps from turn to turn |
| 1× to 8× | 1 to 4 | Speed. *1×* is as fast as it was played |
| Line at the bottom | | Drag it to any moment |

- The panels, rings, answers under the pointer and shortcuts work as in a match. The window draws a plain table with the cards where Hearthstone usually puts them. You cannot play cards in it.
- **What is saved.** Only flags, marked as coming from a rehearsal. Changed settings are forgotten when the window closes, and the game does not count again in your statistics.
- **What it cannot show.** Whether the rings sit exactly on Hearthstone's own cards, and whether the game stays smooth. Only a real match can tell.
- **Which games.** Hearthstone keeps the logs of its last few sessions. *Rehearse* stays grey for older matches.

## Updating

MechaBob looks for a new version once a day at launch. When there is one, Home shows it, and *Look for a new version* under **Data** checks at once. Nothing is downloaded until you select **Update now**.

1. MechaBob downloads the release from its GitHub page and compares it with the published checksum.
2. He starts the new programs once to see that they run on your computer.
3. The tracker and the Control Centre close, the files are swapped, and both open again.

The button stays grey while Hearthstone is open, so that no game is lost. If a step fails, the old version stays in place and the card says why. Your games, notes and settings are in another folder and are not touched.

Versions up to v0.51 have no such button. Replace both files by hand once, as described in the [README](../README.md#install).

## Pages

| Page | Contents |
| --- | --- |
| Home | Your last game with one lesson, recent matches, this session, and your form and results by hero and build over the last 30 saved games |
| Live game | The current advice, table and odds, or your last board while no game runs |
| Replay | Every decision and fight of your latest 60 detailed recordings |
| Flags | Advice you marked as wrong, and a checklist for your first games |
| Drills | Ten decisions from your own games, with your answer against MechaBob's |
| Practice table | A Duos game against computer players |
| Simulator | The odds of any two boards, also from a replay or your live game |
| Cards | Search by type, Tier, name, tribe and rules text |
| Builds | Build guides, filtered by card, name or tribe |
| Notes | Your own reminders |
| Overlay | Every overlay setting and the positions of panels and card rows |
| Duos Link | Shares your hand, Gold and plan with your partner |
| Data | Imports, [updates](#updating), start with Windows and the [accuracy checks](#accuracy-checks) |

Ctrl+K searches cards, builds, matches and pages. F1 lists all shortcuts. Narrow windows show the menu as icons.

Point at an underlined card name or a card on a table to see the normal and golden versions, linked spells and summons. The left and right arrow keys turn pages in that preview, and Esc closes it. Random results have no fixed card, so they are not shown.

## Colours and shapes

Replay, Live game, Drills, the Practice table and the Simulator show the same wooden table, and signs mean the same everywhere, in the overlay too.

| Colour | Meaning |
| --- | --- |
| Blue | MechaBob's advice, like his lenses |
| Mint | A win or a good result |
| Red | Danger or a loss |
| Silver | A close call or a support card |
| Lilac | Your Duos partner |
| Brass | Things you can press or have chosen |
| Paper | Worth remembering: your notes and lessons |

- A purple shield is a Tavern Tier, an amber gem Attack, a red gem Health and a coin Gold.
- A golden ring marks a Golden minion. In a build guide it marks a key card, and a silver ring a support card.
- A shield behind a minion is Taunt, a pale gold bubble Divine Shield, blue light along the lower edge Reborn and curved lines on both sides Windfury.
- MechaBob's face shows how things stand. He sleeps while he waits for a game, scratches his chin while he thinks, raises a mug after a good result and looks worried after a bad one.

## Replay

Pick a match at the top. The chart shows your simulated chance in each fight and what happened: a filled mint dot is a win, an open red one a loss, and a square a tie or an unknown result. Select a turn to go there.

Drag along the line below the chart to move through your decisions. Ticks above the line are disagreements with MechaBob, and red ticks below it are possible mistakes. Your card carries a cream sign and MechaBob's a blue one.

| Tab | Contents |
| --- | --- |
| Decision | Why MechaBob chose his move, other first moves, today's advice and *Look ahead* for the [second opinion](#second-opinion) |
| Combat | The boards at each stage of the fight, single simulated fights, *Recorded attacks* and *Test Duos positioning* |
| Gold | Buys, passes and refreshes per turn. *Below buy price* opens the first refresh that left you too little for a minion |
| Match review | A grade, up to three passed-up buys before lost fights, and positions that simulated better |

- **Remember this** starts a [note](#notes-and-drills) for the same turn and hero. **Flag advice** adds the decision to your [flags](#flags-and-first-games).
- *Recorded attacks* lists each attacker and defender from the log with their stats and remaining Health. It leaves out spells, triggers and summons between attacks.
- *Test Duos positioning* moves one minion and compares 600 simulated fights per order. It needs a turn on which all four boards were recorded.
- MechaBob's move in a replay is worked out from the recorded position. It can differ from what was on your screen, because the game's log does not hold everything he knew.

## Flags and first games

### Flagged moves

![Flags page with one flagged move open: MechaBob's advice, what looking ahead says and the better move above the table](images/flags.png)

Each row shows the turn, MechaBob's move and the better one. Open a row to see the table as it was, then select what would have been better: a card, or one of the round buttons. If you do not answer, MechaBob fills in what you did in that game, as long as it differs from his advice.

- **MechaBob says now** appears when a newer version gave the flag another look. It shows whether the advice has changed.
- **Looking ahead** is what the [second opinion](#second-opinion) makes of the position, whether it was turned on or not. The line at the top counts how often it finds your better move. This count is not a fair contest: flags are by nature positions where the normal advice looked wrong.
- **Why?** has room for your reason. **Copy as text** and **Copy all as text** put flags on the clipboard, for a bug report or for your partner.

MechaBob keeps the latest 200 flags in `flags.json`. They hold positions and your own notes, no player names. Flags do not change the advice by themselves.

### First games

A checklist of nine things that only a real game can show, such as whether the rings sit on the right cards and whether Hearthstone stays smooth. A [rehearsal](#rehearsal) helps with some of them, but not with these two. Tick *Works* or *Problem* and add a note. **Copy the results** turns the list into text.

## Notes and drills

**Notes** are your own words, shown by the advisor when their moment comes. A note can belong to a turn or a range of turns, a hero, a build, a card on offer, or any mix of them. A note without any of these shows as a game begins. At most two show at once.

**Drills** take ten decisions from your recorded games and ask what you would do now.

- Moments that cost you a fight come first. MechaBob then shows your answer, your move in that game and his own.
- A quick answer in line with MechaBob stays away longer each time, from one day up to ten weeks. A miss comes back the next day.
- An upgrade that MechaBob would not make still counts as good when many players who finish well have that Tier by then.
- *I still prefer mine* retires a question for good, because MechaBob can be wrong.

Drills measure how often you agree with MechaBob, which is not the same as playing well.

## Practice table

A Duos game with a computer partner and six computer opponents. Cards move as in Hearthstone. **Take back** undoes a move, and any earlier turn can be played again with the same shop and the same luck. **Ask MechaBob** marks the advised move. After each fight you see the four boards and how often they would win.

- *Quick* opponents take the move that looks best now. *Thoughtful* opponents play moves out in their heads first, and late turns can take a moment. Both are weaker than strong players, so winning here does not predict your rating.
- The Timewarped Tavern opens on its usual two turns. Prices are in Chronum there, and what you do not spend is lost.
- There are no trinkets, and only heroes and Timewarped cards the engine fully knows.
- Cards are played from their text. When part of a text is not understood, the card carries a ≈ sign and the line below the table says what is missing.
- Practice games are not saved and never count toward your statistics.

## The plan

MechaBob builds sequences of three to seven actions from your position and keeps the best 10 to 18 at each step. He weighs Gold, the strength of your board, pairs and triples, your build, your partner's last board, income over the next two turns and simulated fights against scouted boards.

- **The search stops at the unknown.** A refresh, a Discover or a triple ends the plan, and new advice follows once the cards are visible.
- **Close calls.** First moves less than one point apart are marked as a close call. A clear lead needs four points. The points only compare moves within the same position.
- **Offers** are ranked by pairs, triples, your partner's pairs, their role in your build, space on your board and what their text does. Free offers are not charged for their printed price.
- **Hold and Locked.** *Locked* marks a card the game does not let you play yet, *Hold* one that would die if played this turn. MechaBob does not plan around either.
- **Timewarped Tavern.** Unspent Chronum is lost, so MechaBob compares complete purchases and names the best one.
- **Opening shops.** Spare Gold counts less when it cannot pay for another purchase. For cards that give a random minion, he uses the average of what can come.

## Second opinion

Off until you turn it on under **Overlay**. The normal advice weighs the end of this turn. The second opinion plays your position forward in the practice engine instead: this turn and the next, with random shops that are the same for every move it compares. What each minion does for the rest of a board it learned from simulated games.

When another move leaves you with a clearly stronger board, it appears under the advice, such as *Looking ahead · board +14%*. Otherwise the line says that it agrees or finds nothing better. It never changes the normal advice.

| Measured | Result |
| --- | --- |
| Average place in 160 simulated Duos games against the normal advice | 1.59, where 2.50 is even and 1.50 the best possible |
| Another move than the normal advice, in 2,167 recorded decisions | 12% |
| Time for 95% of the answers, on four processor cores | About a quarter of a second |

Keep in mind:

- Those games ran on the same engine that looks ahead, so a real game may gain less.
- Strong late builds are beyond it. It took over 13 recorded games on turns 8 to 11. Its boards had as many stats as the recorded ones one turn later, 88% after two turns and 69% after three. Most of that gap comes from builds that take off on turns 8 to 10.
- It plays against a copy of your own board.
- It works only in Duos and outside the Timewarped Tavern.
- People choose its moves less often than MechaBob's. Treat it as an idea to check.

## Upgrades and refreshes

**Upgrades** earn extra points in the plan when you are behind the usual pace: up to ten for a whole Tier. They earn none when you are on pace, at 15 Health or less, or when the next hit could end your game.

- The pace is the average Tier per turn of players who finish in the top 4 in public games: about 2.5 on turn 4, 4.5 on turn 8 and 5.5 on turn 12. Most of those games are Solo.
- Winners and losers upgrade at nearly the same pace, so it shows what is normal and not what wins.
- In 300 simulated Duos games against the advice without it, the average place was 2.41, where 2.50 is even. Against the strongest computer players it made no clear difference. It has not been tested in live games.

**Refreshes.** *Gold budget* in the Shop tab counts the refreshes you can pay for while keeping enough Gold for a minion (3, or 2 for Millhouse). It includes free refreshes and assumes that prices stay the same.

**Odds of finding a card.** The Builds tab estimates the chance to find a missing key card.

- It gives a card of Tier 1 to 7 a weight of 16, 14, 12, 10, 8, 6 or 4 and takes away the copies it has seen: yours, your partner's and those on scouted boards. A golden minion counts as three.
- Once five minion types have been in your shops, the other types are left out, because a lobby has five. After four, unseen types count for less.
- It cannot see copies in other hands or the real numbers in the pool.

**Next turns** compares staying on your Tier with upgrading on one of the next two turns. It assumes the usual income, an upgrade that gets one Gold cheaper each turn and normal prices. It cannot know future shops.

## Full boards, builds and Hero Powers

**Full boards.** With seven minions, the Shop tab lists candidates for a sale by estimated value. Golden minions, pairs, key cards of your build, Venomous or Poisonous minions and Leeroy are protected. A suggested sale is always followed by playing a named minion from your hand. These careful rules can miss a good trade.

**Builds.** The *Plan* note says *Commit* with two different key cards on your board, or one key card and two support cards. From then on, another build needs a larger gain before MechaBob suggests a switch. Below that he keeps you flexible.

**Shop comparisons.** For each affordable minion, MechaBob simulates your next fight with and without it.

- On a full board he tests every slot that may be replaced. B1 to B7 are your slots from left to right.
- A change shows on the card from five percentage points, when 48 and 400 simulated fights agree on the direction.
- Battlecries, sale effects and later growth are left out. *1v1* marks a comparison without the partner boards.

**Hero Powers with special rules:**

| Hero Power | What MechaBob looks at |
| --- | --- |
| I Spy | Pairs and triples on the next opponent's board from the last two turns. A possible triple goes first above 15 Health with 3 Gold left |
| The Galaxy's Lens | The last Tavern spell you played. A free copy goes first while you have room for two cards |
| Imprison | The best legal target in the shop and the turn on which it is free again |

## Keep or pass

In Duos, the Shop tab and Live game compare three things: your board as it is, buying a minion for yourself, and paying one more Gold to pass it.

The comparison needs your partner's board from the last two turns, both opponents from the last four, a legal purchase and enough Gold. It skips triples and effects it cannot simulate. Candidates are screened with 48 fights and then compared with 400.

It assumes that the portal is free and that the minion is played at once, and it leaves out Battlecries, sale effects and later growth. When win and loss both differ by less than five points, it stays behind the main advice.

The plan itself also gives a pass a small bonus or penalty, at most one point, when your partner has a free slot and the simulated result changes by at least 12 points.

With [Duos Link](../README.md#duos-link), your partner's current hand, Gold and board replace the ones from the last fight.

## Odds before a Duos fight

In Duos the other teams take turns, so you usually last saw the next one three turns ago. Boards grow about fivefold in that time. MechaBob therefore estimates what each old board has become before he simulates the fight.

- **Size.** Attack and Health grow like the public averages between the two turns. A single board can stray far from that, so each of the 800 simulated fights draws its own size. Rivals get 10% extra strength per turn for shields, Reborn and synergies that an old board does not show yet.
- **Who does not grow.** A board that looked exactly the same twice belongs to a player who has left. That board and the boards of eliminated teams stay as they are. So does a partner's board shared through Duos Link, because it is up to date.
- **Damage.** The rival's current Tavern Tier comes from the leaderboard.
- **Where it counts.** The same boards are used for the next fight, lethal warnings, shop comparisons, keep or pass, positioning and the plan. Boards older than four turns are left out.

**How good is it?** In 48 decided rounds from seven recorded games, the squared error (Brier score, lower is better) was 0.18. Always saying 50% scores 0.25, and the old boards without growth scored 0.40. Fights called at 80% or more were won 11 times out of 13.

Counting only rounds in which all four boards were revealed, over 13 games, it is weaker at about 0.22. The 10% for rivals was chosen on these same games, so new games may turn out less accurate. Take it as a tendency: nobody can know what a rival bought since.

Solo uses boards from the last two turns as they were seen, because no recorded Solo games have checked the growth yet.

## Odds during a fight

- **First fight simulation** covers the opening 1v1 in Duos.
- **Second fight simulation** starts from the next 1v1, with the survivors in the state they are in.
- **Final fight simulation** estimates the whole team round. It appears only when all four current boards are known and supported.

Missing boards are never filled in from earlier turns during a fight. When both fighting boards die, a reserve that shows up at the hero's attack still counts for the team.

## What the simulator knows

The simulator plays the fight many times with random targets and an approximation of the rules. When a card or a value it needs is missing, it shows no odds and names the reason instead. It knows, among others:

- **Damage to neighbours:** Blade Collector, Cave Hydra, Foe Reaper 4000 and Wildfire Elemental.
- **Shields and Mechs:** Defense Mechanism, Deflect-o-Bot and Hammer Hero, whose buff must have been seen in the log.
- **Full boards:** Catacomb Crasher, Saronite Colossus and Thundering Abomination gain from summons that find no space.
- **Deathrattles and Rally:** Monstrous Macaw, Unholy Ritual, Timewarped Rylak and Sneed's New Shredder. When minions in hand tie for the most Health, the Shredder picks one at random.
- **Blood Gems:** Geomagus Roogug and Timewarped Jazzer.
- **Hero Powers in a fight:** Drek'Thar, Vanndar, Ozumat, Greybough, Rokara, Onyxia, the Fish of N'Zoth and both halves of combined Undead. The log never names the minion Tavish fires, so there are no odds until it has been fired. No recorded fight shows Ozumat, Greybough or the Fish yet, so their rules come from the card text.
- **Secrets:** Pack Tactics, Splitting Image, Snake Trap, Venomstrike Trap, their Better versions and Autodefense Matrix. An active secret it does not know blocks the odds.

Random summons, simultaneous triggers and hidden effects can still differ from the game.

## Positioning and counters

**Position.** MechaBob checks whether moving one minion wins more fights, against boards from the last four turns in Duos and the last two in Solo. A move has to hold up in several rounds of 160, 320 and 600 simulated fights without losing more often. The note names the slots, the change and the age of the oldest board.

**Cleave** warns about unshielded neighbours of a Taunt that could die to an attack on it. It describes a possible hit and does not predict who is attacked.

**Opponent** names a threat seen in the last two turns, such as Reborn minions, several Venomous ones, several shields or a Taunt that is too big for your board. A *Counter* badge marks an answer in the current shop. The hint never overrides the main plan.

**Growth** compares two sightings of the same rival. It needs at least four minions both times and two thirds of the names in common.

## Late in the game

From turn 9, the plan also counts survival when the scouting allows it: up to eight points off for the risk of elimination and up to two for expected damage. A damage cap below your Health removes the first part.

- **Risk** appears when a loss could eliminate you with a chance of 25% or more.
- **Scouted team ahead** appears when both rivals together have at least 25% more Attack and Health than you and your partner, with all boards seen in the last two turns. It points at a Venomous minion or Leeroy in your shop or hand. Once three of your games had such fights and you lost most of them, it adds your record.

Buffs that last for one fight and hidden effects can distort these sums.

## Your own games

**Grades** show the share of fights you won: A from 75%, B from 60%, C from 45%, and D below. A grade needs five decided fights. It says nothing about how much your partner, your luck or a single decision added.

**Comparisons with earlier games** use the same mode and the same turns. The weakest part of a game is the one furthest below your average, once three earlier games can be compared. *Watch out* appears in the overlay on turns where your results usually drop, if your board is smaller than the ones that held.

**Possible mistakes** are turns you lost on which MechaBob wanted to buy an affordable minion and you refreshed or upgraded instead, without buying it later. They are worth a look. They do not prove that the buy would have saved the fight.

**Who was right?** on Home compares turns on which you went against MechaBob with similar turns on which you did not. It says so when there are too few.

**The personal model** estimates your chance to win from your own rounds, separately for Duos and Solo.

- It is tested only on games later than the ones it learned from. It shows up after 60 such rounds, and only if it beats your plain win rate.
- It can then shift moves that are within one point of the best by at most 0.45 points. Passes are left alone.
- Replays never use it, because it would already know the result.
- It is trained on your computer and stays there. **Reload history** under **Data** trains it again.

## Public statistics

**Average board.** The averages come from Firestone: all ratings, current patch, one player's board going into the fight, with Duos and Solo kept apart. A few huge boards lift them late. In 13 recorded Duos games, only about one board in four reached the average from turn 8, so *Behind* starts at half of it. The number says nothing about shields, poison or board order.

**Solo shop statistics.** The Shop tab, Live game, Replay and Cards show how players finished after buying a minion on turns 1 to 10. The source is [Firestone](https://www.firestoneapp.com/battlegrounds/cards), top 10% rating, current patch.

- Positive means a better average place than players who did not buy it. That does not prove that the purchase was the reason.
- A comparison needs 50 games on both sides. With n games on the smaller side, the difference counts by 2n / (n + 300), at most 0.75 points per purchase.
- Nothing is added in Duos, for golden cards, pairs and triples, or at 15 Health or less. Data older than seven days is not used.

**Solo shop grades** turn the same difference, weighted by n / (n + 300), into a letter under the shop slot: S from +0.20 places, A from +0.10, B from 0, C from −0.10 and D below. The advice beside it knows your board, the letter does not. Switch the letters off under **Overlay**.

**Now and later** shows a minion's current strength and what it may become. T is Taunt, S Divine Shield, R Reborn, V Venomous or Poisonous and W Windfury. The second line names its role for you or your partner, or how its text grows. A question mark means that MechaBob sees no clear sign.

**Winning boards** compares your board with first-place boards from [BattleBytes](https://www.battlebytes.net/boards/). A board counts as similar when it shares two different minions with yours. These lists do not change the ranking of moves.

## Recording and files

MechaBob records while the tracker runs. Every two minutes it also looks through the logs Hearthstone still keeps and adds complete games it missed. Lost or overwritten logs leave gaps. **Import logs** under **Data** does the same at once and fills in details in older recordings.

Everything is in `%LOCALAPPDATA%\BobAI`, a name kept from before the rename so that nothing has to move. The overlay's settings are in `overlay-rust.json`, the rest is in the `cache` folder:

| File | Contents |
| --- | --- |
| `matches.sqlite3` | Your games: results, positions, decisions, advice and fights |
| `notes.json`, `drills.json` | Your notes and drill results |
| `flags.json` | Flagged moves and the first games checklist |
| `session.json`, `pinned-build.txt`, `link.json` | Session recap, pinned build and Duos Link code |
| `cards-rust.json`, `community-rust.json`, `firestone-turns.json` | Downloaded card data and statistics |
| `full-cards` | Downloaded card pictures |
| `validation.json`, `combat-review.json`, `insights.json` | Results of the checks |

The game database holds no raw log lines and no player names. To move to another computer, copy the folder while MechaBob is closed.

**Downloads.** Once a day at launch, MechaBob checks for new card data and statistics, and looks on GitHub for a new release. Turn off the data check under **Data**. New data is tested against up to five of your recent games before it is used, and *Patch details* lists what changed. Restart MechaBob to use it. Card pictures load when they are needed. The requests name public cards, never your matches.

## Accuracy checks

**Data → Accuracy checks** has two of them.

**Check saved combats** simulates your recorded fights again and compares them with what happened. It also runs by itself after new games. A flagged fight means that no simulated fight ended like the real one. The cause can be bad luck, a missing effect or a gap in the log. Select one to open it in Replay. *Duos win calibration* compares the predicted odds with the results, without ties and unknown results.

**Check recordings** plays the available Power logs through today's advice.

- Every plan is checked for cards that are really there, Gold, board space and legal targets. This finds broken advice and not weak advice.
- The first run becomes the reference. Later runs list the moves that have changed since. New card data can change them too.
- The timing covers the advice alone, not reading the log or drawing the panels.

## Limits

- MechaBob knows only what the log reveals. Hidden hands, unseen boards and random results stay unknown.
- Fight odds are estimates from an approximate simulator, and scouted boards have usually changed since you saw them.
- Comparisons of your own games describe patterns. They cannot prove which choice was better.
- If the advice looks frozen, check that Hearthstone still writes its Power log. Home offers to turn the logging on when it is off.
