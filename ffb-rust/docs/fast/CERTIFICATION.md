# Fast BB2025 core: certification report (m38, 2026-12-30)

This report is for sign-off. It says what was compared, how, what came out, what is not
covered, and how fast the fast core is. The machine-readable record is
[`docs/fast_cert_manifest.json`](../fast_cert_manifest.json); the run-by-run detail is in
[COVERAGE_STATUS.md](COVERAGE_STATUS.md) (top section "m38 certified" and the 12-29 / 12-30
sections below it) and [SPEED.md](SPEED.md) ("State at m38"). m38 replaces the m37 certificate
of 12-29; what changed since m37 is in section 6.

> **Known oracle gap in the m38 certificate (found 12-31, after sign-off; not a fast-core
> defect).** On seed **9904092** (`dwarf_sk nurgle_sk 9904092-9904092`, `--agent random
> --coverage-bias 1 --inducement-cash 2000000`, decision 121) the certified exe `m38b.exe`
> differs from the oracle: the stalling rock on a Steady Footing ball carrier at the end of his own
> activation. The fast core drops him without asking Steady Footing, which is head Java
> (StallingExtension.java:138-141 publishes DROP_PLAYER_CONTEXT; EndPlayerAction / EndTurn have no
> STEADY_FOOTING step). The oracle on this branch predates cert13 `0764211c5` ("bb2025 head:
> the stalling rock bypasses Steady Footing") and still asks. So m38's behaviour is right; the
> oracle is stale there. No certified set combined a stalling carrier with Steady Footing who is
> still the acting player when his action ends, so the gap did not show. The alignment to the stale oracle
> (`84f7de847`) is NOT taken into fast-core; after the oracle is
> re-based to cert13 the fast core keeps the head behaviour. The cert script gains the set
> `f17_stall` (`docs/fast/matchups/f17_stall.txt`, harness force `stall`) and the bridge tests
> `ffb-fast-bridge/src/stalling_tests.rs`, which prove the head behaviour once the oracle has it.

**Source certified:** commit `9f89c0b37` (branch `fast-core-start`; both lanes' m38 work merged,
fast-core-legal through the strict player-table split). Nothing after it is in the certificate.
**Builds certified (frozen copies), one pair for every set:**

| exe | sha256 | profile and flags |
|---|---|---|
| `D:/ffb_fast/m38b.exe` | `04104175e92f64682cadf183f11abeaaddc796ac143e47486591680172fdf4c6` | `fast` (fat LTO), `RUSTFLAGS=-Awarnings cargo build --profile fast -j 3 --target-dir D:/ffb_fast/target_start -p ffb-fast-bridge --bin fast-bench` |
| `D:/ffb_fast/m38b_debug.exe` | `cc301de713390e55585f30231468fb93d397ff32f317a8a1c8a5bc61d511d6a7` | `debugopt` (opt-level 1, `debug-assertions` and `overflow-checks` on), the same command with `--profile debugopt` |

The whole run is one script, `docs/fast/tools/cert_m38.sh`, run as two copies on disjoint set
lists into one output directory `D:/ffb_fast/cert_m38b` (copy A: the release sets; copy B: the
source checks, the unit suites and the debug sets), 4 threads each, 18:01-20:34. Its table is
`D:/ffb_fast/cert_m38b/cert_table.md` (`cert_table.py`).

**Oracle:** the existing Rust engine in the same tree (`crates/ffb-engine`, unchanged since
`ffe455631`, the behaviour-neutral m34 exception). Java was never run (decision N6), so there is
no Java figure anywhere in this report. (12-31, after this certificate: the oracle is re-based to
`cert13` head `41edb3d1d`; the next certificate names it.)

**Cache:** `D:/ffb_fast/cache_m38_cert`, seeded by copy from `D:/ffb_fast/cache_m37` (both lanes'
certified m37 recordings; never written). The engine side and the slow keys did not change
since m37, so every recording matched: all release sets that read a cache had 100 % hits
(34,682 of 34,682 games; the scene, bc1, rg1, bncrush and 46031 sets play live, `--no-cache`).
A first pass on the pre-fix exes `m38.exe` / `m38_debug.exe` (commit `2cc397d0d`) converted
every recording to the current conversion key `b7310e4642ca9bc7` (0 misses); that pass was
fault finding only (section 6) and none of its results are in this report.

## 1. What "parity" means here

The fast core (`crates/ffb-fast`) is a second BB2025 simulation. It is at parity with the
existing engine when, for the same teams, options, seed and actions:

- the same dice are drawn in the same order, on both random streams;
- the game stops for a decision at the same moments, with the same prompt;
- the state at every decision is the same, field by field (the fast `Position` built from the
  existing engine by `ffb-fast-bridge/src/convert.rs` against the fast engine's own,
  `runner::compare_view`; nothing skipped, masked or inferred since m34).

Each set is played by the differential runner (`fast-bench --diff`): one process, both
engines, one agent choosing on the existing engine's state, the action applied to both. Every
`--diff` set carries `--cert` and a legal probe:

- `--legal-oracle`: at every decision the fast `legal()` list is compared code by code with
  the commands the existing engine accepts there (missing = a command the engine takes that the
  list lacks; extra = a listed code the engine refuses or the fast core cannot play).
- `--legal-early`: `legal()` stops a trial at its first die (on by default); the side check
  runs the full trial for every stopped one and counts a verdict that differs ("early wrong").
- `--legal` (the debug sets without the oracle): the list at every decision, every listed code
  tried, under the debug asserts.
- `--legal-dialog`, `--legal-engine-selfplay` on their own sets (section 2).

**What fails a set (new in m38).** `fast-bench --cert` exits non-zero on any difference, any
panic, a decision with no list (unsupported or overflow), a cut list outside Mvp, an
`LEGAL-UNLISTED` or `LEGAL-FAULT` line, a self-play end other than "over" and the two Java
stalls, and an engine self-play code with no engine command. The script then puts every set
that exited 0 through its own verdict: a `FAIL` line, differences or panics above 0, OUTs above
0, a STOP outside the stated ones (section 4), or a self-play without `SELFPLAY-CERT ok` fails it.
All 59 sets passed both.

## 2. Coverage and results

Every row is from `D:/ffb_fast/cert_m38b/<set>/summary.txt` and `legal.txt`. Columns: listed =
decisions with a full list; input = the purchase at BuyInducements (a game-start input like the
roster, section 3); truncated = MVP lists cut at the list cap (section 3); unsupported and
overflow = decisions with no list (0 everywhere); bad code = a listed code that does not decode
to a command; no-inverse = a listed code with no engine command (engine self-play only).

### Lane S: the eleven sets, with the skill echo

`m38b.exe --diff --cache D:/ffb_fast/cache_m38_cert --legal-oracle --legal-early --cert
--threads 4 --agent both [set flags] --matchups D:/ffb_fast/runs_start/matchups/m37s_r17e_<set>.txt`.

| set | flags | games | decisions | differences | panics | STOPs | OUTs | listed | oracle equal = checks | missing / extra | input | truncated | early stops | early wrong |
|---|---|---|---|---|---|---|---|---|---|---|---|---|---|---|
| full | | 13,612 | 10,240,160 | 0 | 0 | 0 | 0 | 10,220,544 | 10,220,544 | 0 / 0 | 19,616 | 0 | 2,366,825 | 0 |
| star | | 6,560 | 4,959,042 | 0 | 0 | 0 | 0 | 4,946,210 | 4,946,210 | 0 / 0 | 12,832 | 0 | 1,193,636 | 0 |
| options | | 1,000 | 758,401 | 0 | 0 | 0 | 0 | 758,321 | 758,321 | 0 / 0 | 80 | 0 | 186,725 | 0 |
| skill_dir | | 862 | 646,446 | 0 | 0 | 0 | 0 | 646,002 | 646,002 | 0 / 0 | 444 | 0 | 151,693 | 0 |
| forced2 | bias, cash | 760 | 525,383 | 0 | 0 | 0 | 0 | 523,863 | 523,863 | 0 / 0 | 1,520 | 120 | 208,956 | 0 |
| forced | bias | 720 | 492,960 | 0 | 0 | 0 | 0 | 491,680 | 491,680 | 0 / 0 | 1,280 | 0 | 139,352 | 0 |
| bias | bias | 492 | 335,936 | 0 | 0 | 0 | 0 | 335,936 | 335,936 | 0 / 0 | 0 | 0 | 86,397 | 0 |
| forced3 | bias, cash | 460 | 319,527 | 0 | 0 | 0 | 0 | 318,607 | 318,607 | 0 / 0 | 920 | 0 | 89,483 | 0 |
| options2 | bias, cash | 280 | 219,106 | 0 | 0 | 0 | 0 | 218,546 | 218,546 | 0 / 0 | 560 | 40 | 69,106 | 0 |
| inducement | bias, cash | 200 | 136,967 | 0 | 0 | 0 | 0 | 136,567 | 136,567 | 0 / 0 | 400 | 96 | 55,936 | 0 |
| inducement_same | bias, cash, same star | 20 | 14,033 | 0 | 0 | 0 | 0 | 13,993 | 13,993 | 0 / 0 | 40 | 0 | 2,935 | 0 |
| **total** | | **24,966** | **18,647,961** | **0** | **0** | **0** | **0** | **18,610,269** | **18,610,269** | **0 / 0** | **37,692** | **256** | **4,551,044** | **0** |

(bias = `--coverage-bias 1`, cash = `--inducement-cash 2000000`, same star =
`--hire-same-star`.) listed + input = decisions in every row (a truncated list is a listed
decision, counted again in its own column); unsupported 0,
overflow 0, bad code 0 in every row. The early stops are fewer than m37's (8,013,480) because
the m38 listers settle more codes without a trial at all (SPEED.md).

### Lane S: scenes and forced sets

| set | what it holds | games | decisions | differences | panics | STOPs | OUTs | listed = oracle equal | input | early stops (wrong) |
|---|---|---|---|---|---|---|---|---|---|---|
| scenes | the searched scenes fourth, regen2, raise, even2, guffle, root (`m37s_r16_search_probe`, 116 entries) | 72 | 52,726 | 0 | 0 | 0 | 0 | 52,582 | 144 | 11,044 (0) |
| wisdom_forced | Wisdom of the White Dwarf with tracked-skill stars, both grant entries | 120 | 92,734 | 0 | 0 | 0 | 0 | 92,494 | 240 | 17,078 (0) |
| setup | `maxPlayersOnField` set, the random agent (bias, cash) | 10 | 7,802 | 0 | 0 | 0 | 0 | 7,782 | 20 | 936 (0) |
| bc1 | the BlockRollMultiple die index past the roll | 2 | 1,351 | 0 | 0 | 0 | 0 | 1,347 | 4 | 294 (0) |
| rg1 | the regenerated Stunty crowd push | 2 | 1,567 | 0 | 0 | 0 | 0 | 1,563 | 4 | 239 (0) |

Fast paths (`--speed --verify-fastpath`, seeds 1-20, 3 repeats): lineman 18,885 decisions
checked, 87.5 % fast, 0 mismatches; nurgle_sk mirror 18,862, 83.3 %, 0.

### Lane T: forced sets, scenes, oracle, legal, dialog, engine self-play

Matchup files `docs/fast/matchups/m37t_<set>.txt` and the m36 files; each line `--diff --ledger
--legal-oracle --legal-early --cert --agent both --coverage-bias 1 [extra]` (the plain engine
agents: no skill echo); games are twice the seeds, one per agent.

| set | options in the lines | games | decisions | differences | panics | STOPs | OUTs | listed = oracle equal | input | truncated | early stops (wrong) |
|---|---|---|---|---|---|---|---|---|---|---|---|
| bnc | goblin Ball & Chain lines | 120 | 84,938 | 0 | 0 | 6 | 0 | 84,778 | 160 | 0 | 39,681 (0) |
| bnc2 | `harnessForce=targetbnc@3` | 240 | 160,555 | 0 | 0 | 0 | 0 | 160,155 | 400 | 0 | 57,099 (0) |
| feed | `harnessForce=feed@3` | 360 | 225,774 | 0 | 0 | 3 | 0 | 225,294 | 480 | 0 | 64,080 (0) |
| options | lash-out, chainsaw turnover, MVP, swoop options | 640 | 438,714 | 0 | 0 | 9 | 0 | 437,954 | 760 | 0 | 122,393 (0) |
| fo | `harnessForce=foendturn@3` | 200 | 118,800 | 0 | 0 | 64 | 0 | 118,400 | 400 | 0 | 27,619 (0) |
| lashout | `animalSavageryLashOutEndsActivation=false,harnessForce=lashout@3` | 600 | 412,641 | 0 | 0 | 10 | 0 | 411,921 | 720 | 0 | 97,393 (0) |
| lashany | the same plus `lashany` | 600 | 399,710 | 0 | 0 | 13 | 0 | 398,990 | 720 | 0 | 94,805 (0) |
| lashmate | the same with `lashball+lashmate` | 600 | 415,900 | 0 | 0 | 13 | 0 | 415,180 | 720 | 0 | 97,788 (0) |
| zapwisdom | `harnessForce=zapwisdom@3`, cash | 640 | 471,404 | 0 | 0 | 1 | 0 | 470,124 | 1,280 | 0 | 150,608 (0) |
| zap2 | `inducementWizardsMax=2,harnessForce=zap2@3`, cash | 320 | 225,530 | 0 | 0 | 0 | 0 | 224,890 | 640 | 0 | 62,116 (0) |
| mercvi | `harnessForce=mercvi+itpick@3`, cash | 960 | 666,183 | 0 | 0 | 0 | 0 | 664,263 | 1,920 | 0 | 232,306 (0) |
| mercvll | `harnessForce=mercvll+itpick@3`, cash | 960 | 677,746 | 0 | 0 | 0 | 0 | 675,826 | 1,920 | 0 | 214,793 (0) |
| bncrush | scenes bncrush, trapdoors; live, 1,733 entries | 320 | 208,437 | 0 | 0 | 0 | 0 | 208,117 | 320 | 0 | 65,718 (0) |
| live46031 | guffle v elf seed 46031, live (the m37 harness race game) | 1 | 748 | 0 | 0 | 0 | 0 | 746 | 2 | 0 | 210 (0) |
| skill_dir_m36 | the m36 skill_dir file, no echo | 862 | 655,604 | 0 | 0 | 38 | 0 | 655,160 | 444 | 0 | 203,550 (0) |
| forced2_m36 | the m36 forced2 file, no echo, bias, cash | 760 | 534,282 | 0 | 0 | 15 | 0 | 532,762 | 1,520 | 107 | 233,349 (0) |
| **total** | | **8,183** | **5,696,966** | **0** | **0** | **172** | **0** | **5,684,560** | **12,406** | **107** | **1,763,508 (0)** |

The STOPs are the stated ones of section 4 (the engine random agent's skill loops, fo's 64
no-prompt endings); both engines agree up to each stop. They are the same counts as m37.

| check | games | decisions | result |
|---|---|---|---|
| `--legal` skill_dir (m36 file) | 862 | 655,604 | listed 655,160, input 444; agent misses 0, agent unmapped 0, agent unported 0, sound refused 0, sound unported 0, bad codes 0 |
| `--legal-dialog` skill_dir and k1_scope | 862 + 400 | 655,604 + 308,488 | 0 listed codes outside the open dialog at every dialog seen (`DIALOG_SEEN ... with_off_dialog_codes 0`) |
| `--legal-engine-selfplay` k1_scope (every listed code put to the existing engine) | 200 | 44,500 | 0 differences, no engine inverse 0, out of sync 0 |
| the same, f1 | 720 | 155,423 | 154,142 played with a listed code; no engine inverse 0, out of sync 0; 719 over, 1 "engine without prompt" (a Java stall, section 4) |
| fast self-play, the wide list (`m37s_selfplay_wide.txt`, `--selfplay --cert`, guided pick) | 10,200 | 2,253,961 | 10,164 over, 24 "empty list CatchScatterThrowIn" (the punt into the crowd), 12 "empty list Referee" (JD-002); 0 refused; `SELFPLAY-CERT ok` |
| fast self-play f1 | 720 | 156,098 | 719 over, 1 "empty list CatchScatterThrowIn" (black_orc v dark_elf seed 61529); `SELFPLAY-CERT ok` |

### Debug build (`m38b_debug.exe`)

| set | probe | games | decisions | differences | panics | STOPs | OUTs | listed | oracle equal |
|---|---|---|---|---|---|---|---|---|---|
| debug_scenes | oracle | 72 | 52,726 | 0 | 0 | 0 | 0 | 52,582 | 52,582 |
| debug_wisdom_forced | oracle | 120 | 92,734 | 0 | 0 | 0 | 0 | 92,494 | 92,494 |
| t_dbg_zap2 | `--legal` | 320 | 225,530 | 0 | 0 | 0 | 0 | 224,890 | |
| t_dbg_lashmate | `--legal` | 600 | 415,900 | 0 | 0 | 13 | 0 | 415,180 | |
| t_dbg_mercvi | `--legal` | 960 | 666,183 | 0 | 0 | 0 | 0 | 664,263 | |
| t_dbg_forced2 | `--legal` | 760 | 534,282 | 0 | 0 | 15 | 0 | 532,762 (107 truncated) | |
| t_dbg_bncrush | oracle | 320 | 208,437 | 0 | 0 | 0 | 0 | 208,117 | 208,117 |
| t_dbg_eng_f1 | engine self-play | 720 | 155,423 | 0 | 0 | 0 | 0 | | no engine inverse 0, out of sync 0 |
| t_dbg_selfplay_f1 | fast self-play | 720 | 156,098 | | | | | | 719 over, 1 CatchScatterThrowIn |
| debug_selfplay | fast self-play, the wide list | 10,200 | 2,253,961 | | | | | | 10,164 over, 24 CatchScatterThrowIn, 12 Referee |

No debug assert fired. Under `--legal` and the oracle every listed code (and, for the oracle,
every code the oracle lister tries) is put to the step under the debug asserts; m37's debug sets
ran without a probe, so m38 is the first certificate where the class-a asserts were exercised
under `legal()` trials (section 6).

### Totals

| | sets | games | decisions | differences | panics | STOPs | OUTs | oracle equal = checks | missing / extra | early stops (wrong) |
|---|---|---|---|---|---|---|---|---|---|---|
| release `--diff` sets | 37 | 36,399 | 26,320,726 | 0 | 0 | 248 | 0 | 24,450,597 | 0 / 0 | 6,344,143 (0) |
| debug `--diff` sets | 8 | 3,872 | 2,351,215 | 0 | 0 | 28 | 0 | 353,193 | 0 / 0 | |
| self-play (release + debug, wide + f1) | 4 | 21,840 | 4,820,118 | | 0 | | | | | |

The release row counts each set run (skill_dir_m36, legal_skill_dir and dialog_skill_dir play
the same 862 games). Over the release and debug `--diff` sets: listed 28,259,693, input
(purchases) 56,902, truncated (Mvp) 470, unsupported 0, overflow 0, bad code 0, no-inverse 0,
out of sync 0. Self-play not over: 74, all the two Java stalls of section 4 (the punt into the
crowd: 48 in the two wide runs and 2 in the two f1 runs; the referee, JD-002: 24 in the two
wide runs); 0 refused, 0 panics.

### Unit tests and the site table

- Unit tests on `9f89c0b37` (cert sets `unit_release`, `unit_debug`): `ffb-fast` 1,653 release /
  1,659 debug passed (the six extra debug tests check debug asserts), 6 ignored, plus the source
  checks that keep allocations and strings out of the hot path; `ffb-fast-bridge` 124 passed, 7
  ignored; `ffb-fast-start` 17 passed, 1 ignored; 0 failed.
- Source checks (cert sets `chk_*`): `unported_sites.py --check --strict-d` up to date, **745
  sites, 0 unclassified, 0 blocking post-die sites, 0 class-d decision sites that may follow a
  die, early-stop set 178 of 178 step kinds** ([UNPORTED_SITES.md](UNPORTED_SITES.md));
  `accepted_codes.py --check` (11 accepted-unlisted kinds, all classified,
  [ACCEPTED_CODES.md](ACCEPTED_CODES.md)); `unit_ledger.py --check` (0 gaps); `test_only_fns.py
  --check`.

A site is a place where the fast core answers `Flow::Unported`, `Recv::Unknown` or an
`Unported("..")` error. Classes:

- **a**, impossible by construction: a written proof at the site and a `debug_assert!` that
  fires if it is ever reached (in release the engine's behaviour is kept);
- **b**, a bb2025 rule the fast core does not play;
- **c**, a game the entry refuses (`entry::class_c` at every game start and bridge entry: other
  editions, never-fielded skills and properties, the stated limits), asserted at the site;
- **d**, a command refused at the decision, before any die: one no `legal()` list offers (the
  oracle counts every engine command the lists lack: 0 everywhere).

| phase | a | b | c | d | total |
|---|---|---|---|---|---|
| post-die (reachable after a trial's first die) | 314 | 0 | 89 | 9 | 412 |
| decision (only from a step's command) | 79 | 1 | 7 | 242 | 329 |
| other | 4 | 0 | 0 | 0 | 4 |
| **all** | **397** | **1** | **96** | **251** | **745** |

The one b site is a decision site: a deselect after the Zoat's gaze target selection
(`init_selecting.rs` deselect); no list offers that deselect, so no game played from `legal()`
reaches it, and no engine agent sent it in any set (oracle missing 0).

## 3. Stated limits and entry refusals

- **At most 8 zaps a game** (an option gate). The fast state holds `players::ZAP_HELD` = 8
  zapped players. Only the wizard zaps, once per wizard bought; `inducementWizardsMax` has no
  maximum in the engine (default 1). A game that could zap a ninth time is refused at its start
  (`entry::zaps_possible`) and at the purchase that would go above 8.
- **A raising team is held up to 31 players; the board holds 32 per team** (a size gate). A team
  that can still raise with 32 players is refused at entry (`entry::raise_unheld`); a hire or
  riotous rookies that would bring it to 32 are refused.
- **More than 12 distinct trap-door entrants** in a loaded entry: refused at entry (class c).
- **The form store** (m37 r18, the strict player-table split): a table's form store holds at most
  65,535 forms (a position's u16 form index), and a variant key names at most 4,096 base forms
  (12 bits: the table's forms, the virtual bases of hires and rookies, their frogs). Past either
  the step refuses loudly (`Status::Unported`), never silently. Tables and form stores are
  interned for the life of the process (SEARCH_API.md "Memory of tables and form stores").
- **MVP lists past 17 eligible players are truncated** (C(18,6) > the list cap): the list holds
  the first cap sets in the set order, marked `LegalBuf::truncated()`; every listed code is
  legal and so is every unlisted set of that size (the choice moves SPP only). `--cert` accepts
  a cut list at Mvp only, counted in its own column: 470 decisions over all sets (forced2 120,
  forced2_m36 107 and its debug run 107, inducement 96, options2 40).
- **The purchase at BuyInducements is an input**, not a listed decision: a game-start input like
  the roster (`ffb_fast_start` and `buy_inducements::buy`), counted in the input column (56,902
  decisions).
- **The two Java stalls** (section 4): the referee after a foul on a Ball & Chain player (JD-002)
  and the throw-in after a punt into the crowd. Both engines stall in the same state; self-play
  `--cert` accepts these two ends only.
- **The class-c gates** (96 sites): other editions' rules, skills and properties no bb2025
  roster or star fields (cards, Two for One, Dwarfen Grit, ...), a block modification with
  Animal Savagery, the BuyInducements step with an inducement already in a team's set.
- **Counts over every set:** 0 games refused at entry (every set's `entered` is at least its
  games; the extra entries of scenes, bc1, rg1 and bncrush are re-entries), 0 OUTs, the zap and
  raise gates fired 0 times, unsupported 0, overflow 0.

`SEARCH_API.md` Guarantees states the same limits.

### Class-a sites closed by proof, not by a comparison

These sites cannot be reached by random or forced play often enough to show in a comparison;
each is closed by a written proof at the site (UNPORTED_SITES.md, `unported_classes.tsv`) and a
debug assert, and the debug runs above, with the list probe, never fired one.

- **Root** (`pushback::hold_root`): the multiple block's second target is pushed only from the
  square he stands on (engine `step_block_choice.rs:224-261`, `util_block_sequence.rs:22-31`,
  `util_server_pushback.rs:42`, `step_block_roll_multiple.rs:51-83`).
- **Trap door, both doors** (`trap_door.rs` start): the tie of two entrants on both doors is
  decided as the engine does; unit tests cover both doors.
- **The drive end's unzap** (`end_turn.rs`): a proof for each of the six ways the table's unzap
  could fail.
- **special_effect** (a zap of a grant holder; the temporaries a player can hold at a zap) and
  the Intensive Training count, which can always be made before the kick-off.
- **The team-mate throw and kick lash-out resets**, which the lashmate set reaches.

## 4. Known stops, and what is not covered

- **JD-002** (a recorded Java defect, `docs/JAVA_DEFECTS.md`): a foul on a prone Ball & Chain
  player reaches the Sneaky Git referee hook with no armour roll; Java throws, the Rust engine
  waits (`defect_fixes.referee_survives_missing_armour_roll`, default off), the fast core waits
  in the same state. Wide self-play: 12 goblin mirrors, release and debug each.
- **The punt into the crowd** (a Java-defect candidate, COVERAGE_STATUS "The two engine stalls
  of the self-play are Java's"): StepPuntDirection publishes the throw-in at the punter's
  interior square and Java's `ThrowInMechanic.interpretThrowInDirectionRoll` throws there; the
  existing engine stalls on the same square (its JD-001 guard), the fast core waits in the same
  state with an empty list. Wide self-play: 24 dark_elf mirrors, release and debug each; f1: 1
  (black_orc v dark_elf 61529), release and debug; engine self-play f1: the 1 "engine without
  prompt" end.
  The 74 self-play ends that are not "over" are exactly these: 48 punts into the crowd and 24
  referee stalls in the two wide runs, 2 punts in the two f1 runs.
- **The engine random agent's skill loops** in lane T's sets (they do not use the skill echo):
  the random agent answers a skill prompt (Juggernaut, Saboteur, Kick, Kaboom, Safe Pass) with
  `UseSkill { Block }` and the game loops; the runner stops it after 1,000 identical decisions.
  bnc 6, feed 3, options 9, lashout 10, lashany 13, lashmate 13 (and its debug run 13),
  zapwisdom 1, skill_dir_m36 38 (and legal / dialog skill_dir 38 each), forced2_m36 15 (and its
  debug run 15). Only random-agent games stop. The script accepts this one STOP text in the t_*
  sets only.
- **fo's 64 no-prompt endings**: the `foendturn` force sends the end of the turn where the
  existing engine then has no prompt and the game is not over (both engines with an empty
  stack); the runner stops the game there. Accepted in t_fo only.
- **Not covered:** bb2016 and bb2020 (the fast core is BB2025 only), anything outside the stated
  limits, the never-native rows of the ledger (the Kick Team-Mate chain and `MULTI_BLOCK_FORK`
  are never reached; the pregame steps run before the first decision and are compared at it by
  the stand-alone start), RE_ROLL_MODIFIER_CHOICE (Swift as the Breeze: no fielded roster or
  star holds it; a unit test only), and what a stopped game would have covered after its stop.
- **Hash order** (`nondeterminism.md`): the engine iterates hash containers in places that can
  reach dice or prompts; the fast core uses one fixed order.

### Suspected existing-engine observations: reported to the user, not fixed

ffb-engine is read-only for the fast-core work; in each case the fast core follows the engine.
Unchanged since m37:

1. *Pick-me-up order*: `step_pick_me_up.rs:78-103` collects the players in a std `HashSet`
   (RandomState), so the order of the Pick-me-up rolls changes from process to process; Java
   uses a fixed `HashSet<String>` order (StepPickMeUp.java:98-106).
2. *Other hash-order sites that can reach dice*: the skill hook registry for same-priority
   hooks (`registry.rs:67`), Animal Savagery's player list (`animal_savagery_behaviour.rs:297`),
   Swoop's squares (`step_swoop`), the first inducement with a usage (`inducement_set.rs:49`),
   the prayer-end reports (reports only).
3. *The block re-roll decline does not show the dialog again* (`step_block_roll.rs`
   `after_team_reroll_prompt`).
4. *A stored pass result stands at the next pass* (`step_pass.rs` lines 490, 713-714).
5. *A skill answer for another skill ends the game with an empty stack* at the Bullseye prompt
   (`step_init_scatter_player.rs` `handle_bullseye`).
6. *StepTrickster on an ineligible square* runs the used branch again (`step_trickster.rs`
   :154-182).
7. *StepDoubleStrength (Indomitable) waits with no agent prompt*.
8. *Take Root and Monstrous Mouth in HashMap order* at StepPushback (the report text only).
9. (12-30) *The punt into the crowd* (above): a second way into JD-001's stall that JD-001's fix
   flag does not cover.

## 5. The cache

The slow engine's side is recorded once per key and replayed (`--cache`); a recording is decoded
and compared when it is made. `cache_m38_cert` was copied from `cache_m37` (56,292 recordings,
0 wrong digests at m37), so m38 did not record; the first pass reconverted every recording to the
m38 conversion key (`b7310e4642ca9bc7`), and the final run read them all (100 % hits, 0 misses,
0 mismatches, 0 failed). Slow keys (unchanged since m37): full and options `1c9e00cb3b384f22`;
star, skill_dir, wisdom_forced, skill_dir_m36 `433d3c4fe218bf34`; bias, bnc, bnc2, feed
`a7efc619ad14d9a5`; forced and lane T's options, fo and lash sets `b8325c5733ad98d7`; bias + cash
`b5a2e94600121b75`; bias + cash + same star `673c142102e883ae`.

## 6. Since m37

**The code** (`886f5ca35..9f89c0b37`; the detail in COVERAGE_STATUS):

- Lane T's strict player-table split (m37 r18): everything a game changes about its players is
  the position's (`players::Players`); hires, rookies and removals are virtual bases of the
  table's form store; the hash and codec read keys. `Position` is 3,696 bytes (m37: 3,496),
  `Machine` 3,368.
- The measurement hole closed (12-29): `--cert` fails on unlisted decisions; the MVP, indexed
  player-set and Charge lists filled; the purchase as a start input; the post-die refusals the
  debug self-play found (MoveDodge, Jump, dump-off) refused before the die; the biased self-play
  stops of "Known after certification (m37)" fixed.
- The accepted-but-unlisted audit (ACCEPTED_CODES.md), USE_HATRED listed when the dialog offers
  it, the team-mate BLOCK dropped as `client_never_sends`, My Ball and Unsteady list rules.
- The m38 speed cuts (rounds 20-22 and lane S's m38 round, SPEED.md "State at m38").

**The m38 certification itself** found one fault and one script gap:

1. *The debug sets panicked under the new list probe.* `cert_m38.sh` added `--legal` to the
   debug sets (m37's ran without a probe). `t_dbg_zap2` (22 games) and `t_dbg_lashmate` (6
   games) on the first-pass debug exe panicked with "Intensive Training: a skill the player has
   [prayer.rs:275]" (e.g. human v orc, `inducementWizardsMax=2,harnessForce=zap2@3`, random
   agent, seed 944810, decision 2). The step refused a SELECT_SKILL naming a skill the drawn
   player already has behind a class-a `debug_assert!(false)`; the lister's trials and the
   oracle try every skill. Fix (`9f89c0b37`): the assert is gone, the refusal stays, and the site
   is class d. The Java dialog offers only skills the player lacks
   (`mixed/prayers/IntensiveTrainingHandler.createDialog` :32-37), so no client sends it and no
   list offers it, and it is refused before any die (`--strict-d`). Unit test
   `intensive_training_refuses_a_skill_the_player_has`. The release behaviour did not change.
   The same pattern was searched for: the class-a `debug_assert!(false)` sites a trial can reach
   from a step's command (12 decision sites, 3 post-die sites in command-reached functions)
   were read one by one; none depends on a command argument a lister varies freely. The debug
   exe with the oracle (every code tried) on inducement, options2, forced3 and skill_dir (1,802
   games, fault finding) and every debug set above fired no assert.
2. *The script passed sets that panicked.* Both debug sets exited 0. Fixed (`5c700f82b`):
   `fast-bench --diff --cert` exits non-zero on any difference or panic, and `cert_m38.sh` puts
   every set through the verdict of section 1 (`rescan` re-checks finished sets; on the first
   pass no other set flipped).

Then the final run: one commit, one exe pair, a fresh output directory, every set once.

## 7. Speed

From SPEED.md "State at m38" (lane S line through `bcfb5d013`, the same rules code as the
certified source; plain release profile; one thread, 5 interleaved rounds, medians; **shared
machine**: differences under about 5 % are noise). m37 = the m37 certified source.

| measure (m37 / m38) | lineman | k1_scope | star (Morg v Varag) |
|---|---|---|---|
| `legal()` per decision (`legal_hot` TOTAL, ns) | 4,056 / 1,957 | 5,711 / 2,294 | 6,138 / 2,387 |
| trials per decision | 5.3 / 1.8 | 9.8 / 1.7 | 7.6 / 1.7 |
| self-play ns per decision (start + legal + pick + apply) | 11,236 / 6,587 | 14,388 / 7,987 | 16,540 / 7,849 |
| `--speed` fast copy + apply, mean / min ns | 337 / 292 → 350 / 301 | (nurgle_sk) 404 / 344 → 414 / 357 | 369 / 316 → 384 / 330 |

`legal()` is 2.1-2.6 times faster than at m37 and below the m36 targets of 3 µs (lineman) and
5 µs (k1_scope). The certified exe is built with the `fast` profile (fat LTO); the figures above
are the release profile, so they are not a profile gain. On the shared machine the fast copy +
apply is about 300 times faster than the existing engine on the same decisions (m37's
`--speed` comparison; the existing engine did not change). The costs left are listed in
SPEED.md "Measured remaining costs".

## 8. Search API

How a search copies, steps and hashes a fast game, starts one from two team specifications,
or enters a running game of the existing engine: [SEARCH_API.md](SEARCH_API.md) (the early stop
on by default, the stated limits, "Memory of tables and form stores") and
[SEARCH_CHANGES_SINCE_M37.md](SEARCH_CHANGES_SINCE_M37.md).

## 9. What follows and the user's decisions

- **Left in §F** (`FAST_CORE_SPEC.md`): F15 tuning (SPEED.md's remaining costs), F16 the search
  layer, F17 replacing the existing engine for BB2025.
- **Decisions for the user:**
  1. Sign-off of this certification (F14.4 is a gate on the user's word).
  2. The suspected engine observations (section 4), now with the punt into the crowd: fix in the
     existing engine against Java, or keep; either way the fast core follows and the sets are
     re-recorded.
  3. The engine random agent's wrong-skill answers (lane T's sets): make the skill echo the
     agent's default (changes the slow key, one re-record).
  4. Starting F17.
