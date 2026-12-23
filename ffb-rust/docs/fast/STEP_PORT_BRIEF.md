# Porting a group of steps into `ffb-fast`

You port a group of BB2025 step kinds from the existing Rust engine (`ffb-engine`) into the fast
core (`crates/ffb-fast`). Worktree: `C:/Users/Admin/niels/ffb-fast-wt/ffb-rust`. Work only there.

## Read first

1. `crates/ffb-fast/src/steps/mod.rs`: the module contract and the porting rules (top comment).
2. `crates/ffb-fast/src/init_selecting.rs`: a finished step, with unit tests. Follow its form.
3. `crates/ffb-fast/src/rules.rs` (`Ctx`, `Action`, `goto_label`), `machine.rs` (`Flow`, `Recv`,
   `Fx`, `Param`), `stack.rs` (`Entry`), `state.rs` (`Position`, `Position::blank()`),
   `board.rs`, `pstate.rs`, `props.rs`, `skills.rs`, `dice.rs`, `seqs.rs` (generators),
   `enums.rs` (`StepId`, `Label`, `ParamKey`, ...).
4. For each of your steps: the engine step that `make_step_for` in
   `crates/ffb-engine/src/step/driver.rs` builds for `Rules::Bb2025`, including its
   `set_parameter`, `init_parameter`, `consumes_parameter`, `json_fields` and its unit tests,
   and every helper it calls.

## What you write

- One new file per step: `crates/ffb-fast/src/steps/<name>.rs`, the names already listed for
  your group's feature in `steps/mod.rs`. Every one of those files must exist, or the feature
  does not compile; a step you cannot port at all still gets its file, with `FIELDS`, `UNSET`,
  `set_param` and a `start` that returns `Flow::Unported`.
- Each file: payload index constants, `FIELDS` (every key of the engine step's `json_fields`
  that the payload holds, with the exact JSON key), `UNSET` (the JSON keys it does not hold),
  `start`, `command` only if the step waits for an action, `set_param`, `init_param` only if
  the engine overrides `init_parameter`, and a `#[cfg(test)] mod tests` last.
- An entry has 8 payload words (`Entry::p`, `i16`). `set_param` must accept exactly the keys
  the engine's `set_parameter` accepts, and return `Recv::Consumed` exactly where the engine's
  `consumes_parameter` is true.
- The cheap path of each step (the player has no such skill, nothing to do) must be exact and
  complete. Any branch that needs something the fast core lacks returns `Flow::Unported`
  right at that branch. Never guess, never approximate, never skip a die.

## Hard limits

- **Do not edit any existing file.** Not `steps/mod.rs`, not `state.rs`, not `seqs.rs`, not
  `Cargo.toml`, nothing in `ffb-engine` or any other crate. If you need a helper that is
  missing, write it as a private function in your own file and say so in your report. If
  `Position` lacks a field, return `Flow::Unported` on the branch that reads it and report it.
- No `String`, `Vec`, `Box`, `HashMap`, `format!`, `std::env` outside `#[cfg(test)]`.
- Git: read-only commands only (`status`, `diff`, `log`). No add, commit, checkout, stash.
- Never run Java, Maven, `ffb-parity`, or any script under `scripts/`. Never touch
  `C:/Users/Admin/niels/ffb` or `C:/Users/Admin/niels/ffb-rust`.
- One bare command per shell call: no `&&`, `;`, pipes or redirects.
- Do not start subagents.

## Build and test (the only commands you need)

`cargo test --manifest-path C:/Users/Admin/niels/ffb-fast-wt/ffb-rust/Cargo.toml --target-dir D:/ffb_fast/target -j 2 -p ffb-fast --features <your feature> -q`

Other agents build in the same target directory, so a build may wait for a lock; that is
normal. Only your own feature. All tests, including `tests/source_checks.rs`, must pass.

## Report (your final message)

Per step: ported paths, the exact conditions that return `Flow::Unported`, `FIELDS` / `UNSET`,
what `Position` or other shared code is missing, helpers you wrote privately that belong in
shared code, and anything in the engine step that looked wrong or order-dependent (do not fix
it). Then the test result line. Be exact; a claim you did not check, mark as unchecked.
