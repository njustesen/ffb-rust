//! R4.2g: does the bb2025 generator, told the game is BB2020, build the sequence the bb2020
//! generator port builds?
//!
//! Java picks `generator.bb2020.X` for a BB2020 game. Rust's BB2020 steps build
//! `generator::bb2025::x` with `rules: Bb2020`, which branches inside; the `generator::bb2020`
//! modules are 1:1 ports of the Java classes that (mostly) nothing builds. Where the two agree
//! step for step and label for label, moving a step to the bb2020 module is a rename; where
//! they differ, one of them is not Java -- read `generator/bb2020/X.java` before choosing.

#[cfg(test)]
mod tests {
    use crate::step::framework::SequenceStep;
    use ffb_model::enums::Rules;

    fn shape(seq: &[SequenceStep]) -> Vec<String> {
        seq.iter()
            .map(|s| {
                let id = match &s.label {
                    Some(l) => format!("{:?}[{}]", s.step_id, l),
                    None => format!("{:?}", s.step_id),
                };
                // `FFB_GEN_PARAMS=1`: compare the step parameters too (order-insensitive).
                if std::env::var("FFB_GEN_PARAMS").is_ok() {
                    let mut ps: Vec<String> = s.params.iter().map(|p| format!("{p:?}")).collect();
                    ps.sort();
                    format!("{id}({})", ps.join(","))
                } else {
                    id
                }
            })
            .collect()
    }

    macro_rules! compare {
        ($out:ident, $m:ident, $g:ident, $p:ident) => {{
            let served = crate::step::generator::bb2025::$m::$g::build_sequence(
                &crate::step::generator::bb2025::$m::$p { rules: Rules::Bb2020, ..Default::default() });
            let own = crate::step::generator::bb2020::$m::$g::build_sequence(&Default::default());
            let (a, b) = (shape(&served), shape(&own));
            if a != b {
                $out.push(format!(
                    "{}:\n   bb2025 generator, rules = Bb2020: {}\n   bb2020 generator:                 {}",
                    stringify!($m), a.join(" "), b.join(" ")));
            }
        }};
    }

    /// The types listed in `KNOWN` differ today; every other type agrees. A type leaving the
    /// list (fixed) or joining it (regressed) fails this test: update the list with the reason.
    #[test]
    fn the_bb2025_generators_build_the_bb2020_sequences_for_a_bb2020_game() {
        let mut diffs: Vec<String> = Vec::new();
        compare!(diffs, block, Block, BlockParams);
        compare!(diffs, blitz_block, BlitzBlock, BlitzBlockParams);
        compare!(diffs, blitz_move, BlitzMove, BlitzMoveParams);
        compare!(diffs, foul, Foul, FoulParams);
        compare!(diffs, move_, Move, MoveParams);
        compare!(diffs, pass, Pass, PassParams);
        compare!(diffs, select, Select, SelectParams);
        compare!(diffs, throw_team_mate, ThrowTeamMate, ThrowTeamMateParams);
        compare!(diffs, multi_block, MultiBlock, MultiBlockParams);
        compare!(diffs, look_into_my_eyes, LookIntoMyEyes, LookIntoMyEyesParams);
        // treacherous, throw_keg, raiding_party, catch_of_the_day, black_ink, baleful_hex: since
        // 2026-12-03 the BB2020 StepEndSelecting builds the `generator::bb2020` module itself
        // (each read against its Java class), so there is nothing left to compare.
        // `FFB_GEN_DIFF=<file>` writes the two step lists of every differing type to that file.
        if let Ok(path) = std::env::var("FFB_GEN_DIFF") {
            std::fs::write(path, diffs.join("\n")).expect("write FFB_GEN_DIFF");
        }
        let differing: Vec<&str> = diffs.iter().map(|d| d.split(':').next().unwrap()).collect();
        assert_eq!(differing, KNOWN, "\n{}", diffs.join("\n"));
    }

    /// Measured 2026-12-03: 13 of 16 types differed, 12 are left (pass, multi_block and look_into_my_eyes
    /// agree). What the differences are, read off the two step lists:
    /// - block, blitz_block, throw_keg, throw_team_mate: the bb2025 generator keeps its
    ///   STEADY_FOOTING steps (and CHOMP) for a BB2020 game; the bb2020 port has FALL_DOWN /
    ///   DROP_FALLING_PLAYERS branches instead, and block / throw_team_mate a SET_DEFENDER.
    /// - blitz_move: FIXED 2026-12-03 (a PLACE_BALL after FALL_DOWN Java's bb2020 class lacks).
    /// - foul, move_, select: see the test output (activation and label differences).
    /// - treacherous, throw_keg, raiding_party, catch_of_the_day, baleful_hex: the bb2025
    ///   generator adds `GotoLabel, BoneHead[NEXT]` where the bb2020 port has a plain BoneHead.
    /// - black_ink: the bb2020 port has a FOUL_APPEARANCE step the other lacks.
    /// Checked against Java on 2026-12-03, the bb2020 PORT is the Java side in each of these:
    /// - `generator/bb2020/Treacherous.java`: a plain BONE_HEAD, no GOTO_LABEL before it.
    /// - `generator/bb2020/BlackInk.java`: FOUL_APPEARANCE after BLOOD_LUST. A BB2020 Black Ink
    ///   against a Foul Appearance player rolls it in Java and not in Rust.
    /// - `generator/bb2020/{Block,Foul,Move,ThrowTeamMate}.java`: SET_DEFENDER is added
    ///   UNCONDITIONALLY (with a null id it clears the defender); the bb2025 builder adds it
    ///   only when a defender is given, as Java's bb2025 ActivationSequenceBuilder does.
    /// Not checked: the block tails. So do not assume: each row is "read
    /// `generator/bb2020/X.java`, make the bb2020 module equal it (step parameters too: this
    /// test compares ids and labels only), point the BB2020 steps at it, gate with a roster
    /// that uses it, remove the name here".
    /// 2026-12-03 evening: every type but `select` hands a BB2020 game to its bb2020 module (so
    /// the comparison is an identity for them, and stays as a guard on the hand-off). `select`:
    /// the bb2025 generator lists a FOUL_APPEARANCE(IN_SELECT) for BB2020 that
    /// `generator/bb2020/Select.java` does not have. It stands in for the SELECT_BLITZ_TARGET
    /// sequence that the agents' single blitz command skips; removing it means sending Java's
    /// two commands (see FINISH_BACKLOG R4.2g).
    const KNOWN: &[&str] = &["select"];
}
