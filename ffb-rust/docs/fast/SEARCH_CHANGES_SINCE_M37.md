# What changed for a search since m37

For the agent that builds the search on the fast core. Read [SEARCH_API.md](SEARCH_API.md)
first; this page lists only what changed after the m37 certificate (`682485752`, 12-29).

**Scope assumed here:** human v human, bb2025, one fixed roster (the bb2025 Human roster, at
most 16 players a team), no stars, no inducements.

**Sources:** both lanes up to 12-30:
- `origin/fast-core-start` up to `7972bf042`;
- this branch, `fast-core-legal`, up to the commit that adds this page;
- lane S's local commit `1908053dc` (on the local `fast-core-start`, not on origin when this
  was written).

What could not be checked in code is marked **unverified**.

Each item says what changed, **In scope** (can it happen in the scope above) and **Do** (what
the caller must do). Most important first.

1. **The list format and every existing code are unchanged.**
   - The code layout, the kinds and the decode of every m37 code are the same. Test:
     `the_indexed_form_leaves_every_existing_code_unchanged`.
   - The changes below add codes to some lists or drop codes from others. None changes what an
     existing code means.
   - In scope: yes.
   - Do: nothing. Stored `Action`s from m37 games still replay. A recorded code is still tied to
     the list it came from, as before.

2. **Lists now hold only the answers the Java client can send** (`legal::client_never_sends`,
   ACCEPTED_CODES.md; most commits from 12-29 and 12-30). A policy trained on m37 lists sees
   different sets of codes:
   - **BLOCK at StepInitBlocking names an opponent only.** A team-mate is no longer listed
     (`BlockLogicExtension.isValidBlitzTarget`). In scope: yes.
   - **Blitz at the move step.** At StepInitMoving, a blitzer now has BLITZ_MOVE routes and
     BLOCK listed. In scope: yes, at every blitz.
   - **ACKNOWLEDGE at StepInitSelecting** ends a committed but unmoved blitz. It is one code
     for the deselect plus the confirm dialog's yes; the bridge sends the engine both. In scope:
     yes.
   - **Hit and Run: END_TURN** is the decline. SELECT_NONE, which changed nothing, is no longer
     listed. Also new: Trickster's END_TURN at its square wait, and InitPunt's END_TURN and
     END_PLAYER_ACTION. In scope: no (no human has these skills).
   - **Pass, hand-off and Secure the Ball are withheld by the skills that forbid them** (lane S,
     local commit `1908053dc`):
     - Pass, PassMove, Hail Mary Pass and Shot to Nothing on preventRegularPassAction;
     - HandOver and HandOverMove on preventRegularHandOverAction;
     - Secure the Ball on preventSecureTheBallAction;
     - which skills carry these (My Ball, No Hands, Unsteady, Ball & Chain, No Ball) is read
       from `ffb-model`'s skill property table, not checked against Java here.
     - Also: Fumblerooskie is offered only when its canDropBall skill is not cancelled (My Ball
       cancels it).
     - In scope: no; the Human roster has none of these skills.
   - **USE_HATRED at StepBlockRoll** is listed only when the block dialog offers it. In scope:
     no.
   - **MVP nomination lists only sets of exactly k = min(nominations, eligible) players.** Before,
     it listed every set of 1 to k players. In scope: yes, at the end of every game.
   - Do: retrain or re-map any policy whose action space was built on m37 lists. Never send a
     code that is not in the current list. Treat ACKNOWLEDGE at InitSelecting as "end this
     blitz".

3. **`Position` is 3,696 bytes, was 3,496, and the player table is fixed for the whole game**
   (the strict table / Position split, m37 r18 steps 1-8).
   - Every change to a player now lives in the `Position`, as a form per slot and raise slots:
     raise, zap, grant, a prayer's temporaries, Intensive Training, hire, rookie, removal.
   - `Players::identity` (the table's address) stays the same from start to end of a game.
   - `Players` is 216 bytes and its fields are private. Only the steps change it.
   - The sizes come from SEARCH_API.md's measurement. No test asserts 3,696; `state.rs` still
     asserts the 3,496 bytes the position takes without `Players`, plus 16 (**unverified** that
     no other field moved).
   - Copy + apply measured +3.7 %; the hash is unchanged in the plain case (SEARCH_API.md).
   - In scope: yes, every game.
   - Do:
     - size any node arena or transposition entry for the new size;
     - never compare `Players::identity` across games or processes. The state hash already
       includes the table's address, so a hash is only comparable within one process;
     - do not build a `Position`'s players from bytes.

4. **The codec's byte format changed: positions saved by m37 do not load.**
   - The codec writes each slot's base form, its temporaries and the raise slots. A hired player
     or rookie is an escape byte plus his origin (`codec::put_desc`).
   - There is no version byte. An old buffer either gives an error or reads wrong
     (**unverified** which of the two).
   - The codec is crate-private (`ffb-fast-bridge` `position_of_bytes`, for the differential
     cache). The search API never had a public byte form.
   - In scope: yes, if anything was saved with m37.
   - Do: store the seed and the `Action`s, not position bytes (SEARCH_API.md "To resume").
     Throw away any byte-saved state from m37.

5. **The m37 certificate's correction: m37.exe can stop in rare games; both causes are fixed.**
   - In 3,000 biased self-play games, m37 stopped 4:
     - 3 were `Overflow` at ApplyKickoffResult: a Charge or Solid Defence with more than 1,024
       player sets. Fixed in `edad5a647`: every set is listed, with no 1,024 limit.
     - 1 was `Unported` at MoveDodge: a re-roll named by Break Tackle could wait again with a
       source the step cannot hold. Fixed in `e9a78f8a0`: refused before the die.
   - In scope:
     - the kick-off overflow, yes: any game with eleven free kicking players at a Charge;
     - the MoveDodge stop, no: no Break Tackle on the Human roster.
   - Do: use a build from after these commits, not `D:/ffb_fast/m37.exe`. The certification job
     for the next certificate is the biased self-play, which needs 0 stops.

6. **Limits of the form store** (SEARCH_API.md "Memory of tables and form stores").
   - Player tables, and each table's form store, are interned for the life of the process and
     never freed.
   - The store grows with distinct rosters and distinct form combinations, not with games.
   - One form costs 1,144 bytes; a new prayer combination adds at most 16 forms (about 18 KB).
   - Cap: 65,535 forms per table. Past it, the prayer step returns `Status::Unported`.
   - In scope: practically no. Forms are only appended by prayers, Intensive Training, hires
     and rookies. A mirror of one fixed roster with no inducements has equal team values, so no
     prayers in the pre-game (**unverified** for every option set). Stand-alone self-play shows
     `FORM-STORES tables=0` after 3,000 games.
   - Do: nothing in scope. A long process that plays many rosters must watch memory.

7. **The purchase is a start input.**
   - `ffb_fast_start::start_game_bought(home, away, options, seed, buys)` takes each team's
     BUY_INDUCEMENTS command, or `None`.
   - The BuyInducements decision has no list (`Unsupported`). Certification runs count it as
     "input", not as unlisted.
   - Hires are played by the fast core now. A hire it does not play is refused with `Err`.
   - In scope: no (no inducements).
   - Do: keep using `start_game`. It returns the game at the coin toss when there is nothing to
     buy. Do not expect a list at BuyInducements.

8. **`LegalBuf::truncated()`**: the one list that may be cut.
   - It is true only at Mvp with more than 17 eligible players (C(18,6) > `CAP`).
   - Then the list holds the first `CAP` sets of size k in rising mask order. Every listed code
     is legal, and so is every unlisted set of that size.
   - In scope: no. A Human team has at most 16 players.
   - Do: nothing. Outside scope, a search may treat the cut list as the choice set; the MVP
     moves only star player points.

9. **Indexed player-set codes** (`legal::PLAYERS_INDEXED`: bits 21 and 22 both set, an index
   into `LegalBuf::sets`).
   - Used only for a set of five or more players spread over slots 0-11 and 20-31.
   - In scope: **never**. A team of at most 20 players has no slot past 19 (test
     `a_roster_of_twenty_has_no_indexed_set`).
   - Do: nothing. If the scope ever grows, decode with `legal::decode(code, &buf)` and store the
     `Action`, never the code.

10. **Unchanged since m37, repeated because the search depends on them:**
    - **`prompt().block.chooser_home`**: at the BlockRoll wait where the attacker's re-roll and
      the defender's die share one state, give BLOCK_CHOICE to that coach, not to `decider()`.
      In scope: yes.
    - **Action code 92 `RE_ROLL_MODIFIER_CHOICE`** (Swift as the Breeze at StepJump) was an
      additive code. In scope: no.
    - **One order for player sets**: `decode` lists a set's players in rising slot order, and
      both engines roll in that order. In scope: yes (the kick-off choices and MVP).
    - Do: keep these as SEARCH_API.md describes.

Not changed for a search: the dice, `apply`, the state hash's plain case, `decider()`, and the
early stop (on by default). Lane T's m38 work only removed test-only functions and added
tools; nothing a search calls.
