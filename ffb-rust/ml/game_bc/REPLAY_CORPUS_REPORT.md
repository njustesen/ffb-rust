# FUMBBL replays by ruleset, and what we can use for behavioural cloning

Date: 2026-11-25. Sample: 113 replays, one per slice of the replay id range.

## Summary

- FUMBBL has replays for roughly **1.6 million** of its 1.97 million replay ids (95% interval
  about 1.5-1.8 million). They start in February 2011.
- By ruleset: about **74% BB2016** (2011 to mid-2021), **22% BB2020** (September 2021 to March
  2026) and **4% BB2025** (since April 2026, and growing).
- Our pipeline processes **all sampled BB2025** replays, **24 of 25 BB2020** and **54 of 83
  BB2016** without error. That is roughly **1.2 million replays and 1.0 billion decisions usable
  as is**, against the 2,224 replays the current model was trained on.
- Three missing pieces of the replay reader account for every failure in the sample: the Piling
  On dialog (24% of BB2016 replays), cards (11% of BB2016) and one server command (4% of BB2020).
  Porting them would add about 0.4 million replays.
- Two things are **not verified**: that our engine reproduces old replays exactly (only checked on
  recent games so far), and that old-ruleset games improve a BB2025 player.

## How the sample was taken

- The id range 1 to 1,966,000 was cut into 120 equal slices of 16,383 ids. The replay at the
  middle of each slice was requested; if it did not exist, one neighbour (id + 7) was tried.
- Requests went through the same WebSocket the game client uses, one at a time, at least 10
  seconds apart. 140 requests returned 113 replays.
- Each replay's ruleset was read from its game options, its date from the game's start time.
- All 113 were then run through `ffb-replay decisions`, the extractor that produces our training
  decisions.
- Script: `scripts/sample_fumbbl_rulesets.py`. Replays: `D:/ffb_replays/sample_strata` (outside
  git; they hold coach and team names). Decisions: `D:/ffb_game_bc/sample_strata_decisions`.

A failed first attempt cost 88 further requests and no data: the downloader in the frozen jar
rejected every replay because it predates the "all rulesets" option.

## Distribution

### How many replays exist

| | Count | Share |
|---|---|---|
| Slices sampled | 120 | |
| Replay found at the first id tried | 100 | 83% |
| Found at the neighbour instead | 13 | |
| Neither id had a replay | 7 | |

- 120 slices = 100 + 13 + 7; the 113 replays of the sample are the first two rows. The 140
  requests are 120 first ids plus 20 neighbours.
- Of the 27 requests that returned nothing, 26 were answered "no replay for this id" and one got
  no answer at all, so one "missing" id may only have been a timeout.
- The first-try rate, 83% (95% interval 76-89%), is the estimate of how many ids have a replay:
  about 1.6 million of 1.97 million.
- The misses are not spread evenly. Four consecutive slices, ids about 590,000 to 655,000 (2014),
  returned nothing on either attempt, which looks like a block of lost replays rather than
  chance.

### By ruleset

Every replay in the sample falls into one of three periods with no overlap, so the boundaries
give better estimates than the raw sample shares.

| Ruleset | Ids | Dates | Share of id range | Sampled | Estimated replays |
|---|---|---|---|---|---|
| BB2016 | 1 to about 1,458,000 | Feb 2011 to mid-2021 | 74% | 83 | about 1.2 million |
| BB2020 | about 1,458,000 to 1,884,000 | Sep 2021 to Mar 2026 | 22% | 25 | about 350,000 |
| BB2025 | from about 1,884,000 | since Apr 2026 | 4% | 5 | about 70,000, growing |

- The switch from BB2016 to BB2020 lies between ids 1,449,925 (July 2021) and 1,466,315
  (September 2021); the switch to BB2025 between 1,875,891 (March 2026) and 1,892,282 (April 2026).
- "Estimated replays" is the id count times the 83% availability.
- Within a period a small minority of games use another ruleset: among our 2,191 recent replays
  with metadata, 2,167 are BB2025, 15 BB2020 and 9 BB2016, so about 1% are off-edition.
- "BB2016" is how the server labels every game from 2011 on, including the years played under the
  Competition Rules Pack before the 2016 edition existed.
- Nothing in the sample predates February 2011. Earlier FUMBBL games were played with a different
  client and are not in this replay store.

### By year

Sampled replays per year; each stands for about 16,400 ids.

| Year | Sampled | Year | Sampled |
|---|---|---|---|
| 2011 | 9 | 2019 | 5 |
| 2012 | 9 | 2020 | 10 |
| 2013 | 9 | 2021 | 6 |
| 2014 | 9 | 2022 | 6 |
| 2015 | 8 | 2023 | 6 |
| 2016 | 7 | 2024 | 5 |
| 2017 | 7 | 2025 | 5 |
| 2018 | 6 | 2026 (to October) | 6 |

Activity was highest in 2011-2014 (about 150,000 ids a year), declined to about 80,000 by 2019,
doubled in 2020, and has been about 80,000-100,000 a year since. 2014 is undercounted here
because of the missing block.

### Size

| Ruleset | Compressed size per replay | Commands per replay |
|---|---|---|
| BB2016 | 132 KB | 2,664 |
| BB2020 | 153 KB | 2,890 |
| BB2025 | 160 KB | 2,915 |

The whole store is therefore about **225 GB** compressed (not the 320 GB I estimated earlier from
recent replays alone), or roughly 4.7 TB as plain JSON. Three of the 113 replays are short
(469 to 1,285 commands): conceded or abandoned games.

## What we can use out of the box

"Usable" here means the extractor ran to the end of the replay without an error.

| Ruleset | Sampled | Clean | Rate (95% interval) | Decisions per clean replay |
|---|---|---|---|---|
| BB2025 | 5 | 5 | 100% (57-100%); 2,224 of 2,224 in our main corpus | 864 |
| BB2020 | 25 | 24 | 96% (80-99%) | 862 |
| BB2016 | 83 | 54 | 65% (54-74%) | 865 |

Scaled to the estimated totals:

| Ruleset | Replays usable now | Decisions |
|---|---|---|
| BB2025 | about 70,000 | about 60 million |
| BB2020 | about 340,000 | about 290 million |
| BB2016 | about 780,000 | about 680 million |
| **Total** | **about 1.2 million** | **about 1.0 billion** |

- Decisions per replay are the same across rulesets, about 865 before the coach-level split and
  the filters of `build.py` (which keep about 800 of them).
- Label quality looks unchanged on old replays: of 28,269 move decisions, 81 (0.3%) were dropped
  because the labelled square was not in the legal set, the same order as in the recent corpus.
- A replay that fails yields little: the 30 failures averaged 106 decisions before the error.

### BB2016 by era

| Era | Sampled | Clean | Failures |
|---|---|---|---|
| 2011-2013 | 27 | 18 | 7 Piling On, 2 cards |
| 2014-2016 | 24 | 11 | 11 Piling On, 2 cards |
| 2017-2019 | 18 | 13 | 1 Piling On, 4 cards |
| 2020-2021 | 14 | 12 | 1 Piling On, 1 cards |

No failure is caused by the age of the file format: the oldest replays (2011) read as well as
recent ones wherever these two features are absent.

## What it would take to use the rest

Every failure is the replay reader meeting something it cannot decode yet, and stopping.

| Blocker | Replays affected | What is missing | Effort |
|---|---|---|---|
| Piling On dialog | 20 of 83 BB2016 (24%), mostly 2011-2015 | `DialogPilingOnParameter.initFrom` | Small: one dialog class and its test |
| Cards | 9 of 83 BB2016 (11%) | `CardFactory` for the inducement set, the card-effect model change, and card-granted temporary properties | Medium: the card catalogue of the old rules has to be decodable, a few days |
| `serverRemovePlayer` | 1 of 25 BB2020 (4%) | The handler for that server command | Small |

- Fixing all three would add about 290,000 Piling On replays, about 130,000 card replays and about
  14,000 BB2020 replays: roughly **0.43 million replays, 370 million decisions**.
- The extractor stops at the first error, so these replays may hide further gaps behind the first
  one. The honest expectation is "most of them", to be confirmed by rerunning the sample after
  each fix.
- Piling On is by far the best return: one small port for a quarter of the BB2016 store.
- For training, these are reader fixes only. Using Piling On or playing a card would still not be
  decisions the model makes; like re-rolls today, they would be left to the scripted agent.

## Update, 2026-11-25 evening: two fixes made, exactness checked

- **Piling On dialog and `serverRemovePlayer` are ported.** Extraction failures on the sample
  fell from 30 to 9; all 9 are card replays (BB2016).
- **Old replays are exact.** The Java reference tool (`FumbblReplayParser`, frozen jar
  `ffb-ai-replay-o3.jar`) was run on all 113 sampled replays and compared with ours state by
  state (`ffb-replay states`): **103 replays identical in every state** (283,133 state lines),
  from 2011 to 2026, including the 20 Piling On replays. Java's own end-of-game check passed on
  them as well.
- **One replay differs, and that is the reference's limitation.** The BB2020 replay with
  `serverRemovePlayer` diverges at that command: the Java tool does not handle the command and
  counts the replay as incomplete, while ours now removes the player as the Java client does. For
  such replays there is no Java reference to match; about 4% of BB2020 by this sample.
- **Cards are ported too** (later the same evening): card and card-effect model changes, cards
  and effects in the field model, the skills / stat changes / properties each bb2016 card gives a
  player, and card-granted temporary properties on a player. All 9 card replays now match Java.
  Still unported, and not met in the sample: the pre-game card-choice dialog change, and loading
  a saved state that already holds a card effect with skills.

**Final count on the sample: 112 of 113 replays identical to the Java reference in every state
(307,759 state lines); the 113th is the remove-player replay, for which Java has no valid
reference.** No extraction errors remain.

The "usable now" figures therefore become: BB2016 83 of 83, BB2020 25 of 25 (24 verified against
Java), BB2025 5 of 5. Scaled: about **1.6 million replays, 1.4 billion decisions**, that is,
every replay that exists, within the limits of a 113-replay sample (a failure cause affecting
under about 3% of replays could still be unseen).

**Why the player was removed (checked 2026-11-26).** The server sends `serverRemovePlayer` from
one place only, the pre-game inducement step, when both coaches hire the same star player (or
staff): neither team gets them. In replay 1564608 it is command 9 of 3,349, followed by the
`doubleHiredStarPlayer` report; no turn has been played yet. Nothing has to be cut: the whole
game is usable, and the extractor now yields 975 decisions from it (0 before the fix). The Java
reference differs from that command on only because it keeps the removed star in its team list.

Not yet done after these reader changes: the regression run on the 2,224-replay corpus
(`scripts/replay_parity_check.py`) and the unit tests of the touched crates.

## Open questions before relying on the old replays

1. **Exactness on old replays: answered above** for everything except card replays and the
   remove-player case.
2. **Value for a BB2025 player.** The model is told the edition, and reach, dodge and rush
   probabilities are computed under each game's own rules. But stats are fed as raw numbers and
   mean different things across editions, and no model has been trained on mixed editions yet.
   The test is the same model trained on BB2025 only, on BB2025 + BB2020, and on all three,
   scored on held-out BB2025 coaches and in games.
3. **Other formats.** The sample only reads the rules version. Games under special formats
   (sevens, league house rules) are not identified; their share is unknown.
4. **Sample size.** 113 replays fix the large shares well and the small ones poorly: the BB2025
   share rests on 5 replays, and a failure cause that affects under about 3% of replays may not
   appear at all.

## What this means for a training set

| Set | Replays | Decisions | Needs |
|---|---|---|---|
| Today's corpus | 2,224 | 2 million | nothing |
| All BB2025 | about 70,000 | 60 million | download only |
| BB2025 + BB2020 | about 410,000 | 350 million | download; mixed-edition test |
| Everything usable now | about 1.2 million | 1.0 billion | download; exactness check on old replays; mixed-edition test |
| Everything | about 1.6 million | 1.4 billion | the three reader fixes on top |

At one request per 10 seconds, downloading is about 8 days for all BB2025, 47 days for BB2025 +
BB2020 and 185 days for everything, unless the replays are obtained in bulk.
