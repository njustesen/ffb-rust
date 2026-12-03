# Dispatch worklist (generated)

<!-- python -I scripts/dispatch_worklist.py ; source: crates/ffb-engine/src/step/java_step_dispatch_open.txt -->

Every step and edition where `make_step_for` builds another class than Java's `StepFactory`
(FINISH_BACKLOG §R4.2), cheapest first. `java diff` = changed code lines between the Java class of
that edition and the Java class whose port serves it today; `twin` = the Rust file of the edition's
class with its code lines against the Java class's.

**22 open rows: 0 with identical Java code, 1 that differ by 1-20 lines, 21 larger; 0 have no Rust twin file.**

| java diff | step | edition | Java class | served today by the port of | Rust twin | twin / Java lines |
|---:|---|---|---|---|---|---:|
| 15 | END_SCATTER_PLAYER | bb2020 | `bb2020/ttm/StepEndScatterPlayer.java` | `bb2025/ttm/StepEndScatterPlayer.java` | `bb2020/ttm/step_end_scatter_player.rs` | 83 / 98 |
| 28 | DISPATCH_SCATTER_PLAYER | bb2020 | `bb2020/ttm/StepDispatchScatterPlayer.java` | `bb2025/ttm/StepDispatchScatterPlayer.java` | `bb2020/ttm/step_dispatch_scatter_player.rs` | 84 / 113 |
| 30 | END_FEEDING | bb2016 | `bb2016/StepEndFeeding.java` | `bb2025/shared/StepEndFeeding.java` | `bb2016/step_end_feeding.rs` | 79 / 76 |
| 37 | BLITZ_TURN | bb2016 | `bb2016/StepBlitzTurn.java` | `bb2025/kickoff/StepBlitzTurn.java` | `bb2016/step_blitz_turn.rs` | 63 / 76 |
| 37 | END_INDUCEMENT | bb2016 | `bb2016/StepEndInducement.java` | `bb2025/inducements/StepEndInducement.java` | `bb2016/step_end_inducement.rs` | 97 / 90 |
| 48 | END_THROW_TEAM_MATE | bb2020 | `bb2020/ttm/StepEndThrowTeamMate.java` | `bb2025/ttm/StepEndThrowTeamMate.java` | `bb2020/ttm/step_end_throw_team_mate.rs` | 127 / 138 |
| 51 | INIT_FEEDING | bb2016 | `bb2016/StepInitFeeding.java` | `bb2025/shared/StepInitFeeding.java` | `bb2016/step_init_feeding.rs` | 147 / 146 |
| 52 | END_BOMB | bb2016 | `bb2016/special/StepEndBomb.java` | `mixed/special/StepEndBomb.java` | `bb2016/special/step_end_bomb.rs` | 81 / 80 |
| 54 | RIGHT_STUFF | bb2020 | `bb2020/ttm/StepRightStuff.java` | `bb2025/ttm/StepRightStuff.java` | `bb2020/ttm/step_right_stuff.rs` | 243 / 182 |
| 60 | INIT_INDUCEMENT | bb2016 | `bb2016/StepInitInducement.java` | `bb2025/inducements/StepInitInducement.java` | `bb2016/step_init_inducement.rs` | 103 / 141 |
| 61 | INIT_SELECTING | bb2020 | `bb2020/shared/StepInitSelecting.java` | `bb2025/shared/StepInitSelecting.java` | `bb2020/shared/step_init_selecting.rs` | 187 / 442 |
| 94 | INIT_BOMB | bb2016 | `bb2016/special/StepInitBomb.java` | `bb2025/special/StepInitBomb.java` | `bb2016/special/step_init_bomb.rs` | 86 / 134 |
| 107 | END_PASSING | bb2016 | `bb2016/pass/StepEndPassing.java` | `bb2025/pass/StepEndPassing.java` | `bb2016/pass/step_end_passing.rs` | 217 / 169 |
| 162 | END_TURN | bb2020 | `bb2020/StepEndTurn.java` | `bb2025/StepEndTurn.java` | `bb2020/step_end_turn.rs` | 312 / 823 |
| 203 | INIT_SCATTER_PLAYER | bb2020 | `bb2020/ttm/StepInitScatterPlayer.java` | `bb2025/ttm/StepInitScatterPlayer.java` | `bb2020/ttm/step_init_scatter_player.rs` | 229 / 232 |
| 266 | PASS | bb2016 | `bb2016/pass/StepPass.java` | `bb2025/pass/StepPass.java` | `bb2016/pass/step_pass.rs` | 251 / 235 |
| 296 | BLOCK_ROLL_MULTIPLE | bb2020 | `bb2020/multiblock/StepBlockRollMultiple.java` | `bb2025/mutliblock/StepBlockRollMultiple.java` | `bb2020/multiblock/step_block_roll_multiple.rs` | 364 / 380 |
| 314 | APOTHECARY | bb2020 | `bb2020/StepApothecary.java` | `bb2025/shared/StepApothecary.java` | `bb2020/step_apothecary.rs` | 343 / 312 |
| 340 | APOTHECARY | bb2016 | `bb2016/StepApothecary.java` | `bb2025/shared/StepApothecary.java` | `bb2016/step_apothecary.rs` | 290 / 286 |
| 385 | APPLY_KICKOFF_RESULT | bb2020 | `bb2020/StepApplyKickoffResult.java` | `bb2025/kickoff/StepApplyKickoffResult.java` | `bb2020/step_apply_kickoff_result.rs` | 625 / 614 |
| 567 | APOTHECARY_MULTIPLE | bb2020 | `bb2020/multiblock/StepApothecaryMultiple.java` | `bb2025/mutliblock/StepApothecaryMultiple.java` | `bb2020/multiblock/step_apothecary_multiple.rs` | 237 / 367 |
| 582 | END_TURN | bb2016 | `bb2016/StepEndTurn.java` | `bb2025/StepEndTurn.java` | `bb2016/step_end_turn.rs` | 298 / 549 |
