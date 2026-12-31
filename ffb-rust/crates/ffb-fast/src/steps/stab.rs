//! `StepStab` with the bb2025 `StabBehaviour` hook:
//! `ffb-engine/src/step/action/block/step_stab.rs`,
//! `ffb-engine/src/skill_behaviour/bb2025/stab_behaviour.rs`.
//!
//! Ported: a block that is not a stab (USING_STAB not true, no acting player, no defender, or no
//! unused skill that stabs): the next step. The stab: `handle_injury` with `InjuryTypeStab`
//! (`InjuryTypeStabForSpp` for an attacker with `grantsSppFromSpecialActionsCas`) of the
//! acting player on the defender, mode DEFENDER (`injury::handle_stab`), then the drop-player
//! context of the defender (eligible for Safe Pair of Hands, requires an armour break, the
//! label on success, no end of turn) is published, and the next step.
//!
//! The attacker's Toxin Connoisseur (`injury::handle_stab_modified`, 12-25): its alternate
//! result is held in `Scalars::modified` (index 0) for `StepHandleDropPlayerContext`, which
//! asks whether to use it.
//!
//! The FuriousOutburst sequence's stab (12-26) has the label NEXT on success: its result is of
//! the kind `injury::kind::FO_STAB`, whose context goes to NEXT.
//!
//! Master Assassin (12-26): the armour that held is rolled again into the alternate result,
//! held the same way (`injury::handle_stab_modified`).
//!
//! Unported: a stab `injury::handle_stab_modified` does not hold; with NEXT, an attacker with `grantsSppFromSpecialActionsCas`, Toxin
//! Connoisseur or Master Assassin (m37, class c: Swiftvine Glimmershard, the one bb2025 player
//! with Furious Outburst, has none of them). A label on success other than DEFENDER_DROPPED or
//! NEXT (the context's label is the one its kind names, `injury::kind::context_label`), and a
//! furious stab with an alternate result, are impossible by construction (m37): debug
//! assertions. So is an alternate of an earlier context still held (m37 r5): it is replaced.
//!
//! Payload: the label on success, `using_stab` (unset and false are the same word).

use crate::board::NO_SLOT;
use crate::dice::Dice;
use crate::enums::{ApothecaryMode, Label, ParamKey};
use crate::injury::{handle_stab_modified, kind, DropCtx};
use crate::machine::{Flow, Fx, Param, Recv};
use crate::props::prop;
use crate::rules::Ctx;
use crate::stack::Entry;
use crate::steps::Field;

pub const GOTO_ON_SUCCESS: usize = 0;
pub const USING: usize = 1;

pub const FIELDS: &[Field] = &[Field::label("gotoLabelOnSuccess", GOTO_ON_SUCCESS), Field::flag("usingStab", USING)];
pub const UNSET: &[&str] = &[];

/// `start` (the hook).
pub fn start<D: Dice>(ctx: &mut Ctx<D>, e: &mut Entry, fx: &mut Fx) -> Flow {
    let pos = &ctx.pos;
    let slot = pos.acting.slot;
    let defender = pos.g.defender;
    if e.p[USING] == 0 || slot == NO_SLOT || defender == NO_SLOT {
        return Flow::Next;
    }
    if !pos.has_unused_prop(slot, prop::CAN_PERFORM_ARMOUR_ROLL_INSTEAD_OF_BLOCK) {
        return Flow::Next;
    }
    let label = Label::from_u8(e.p[GOTO_ON_SUCCESS] as u8);
    // The FuriousOutburst sequence's stab goes to NEXT (`kind::FO_STAB`, 12-26).
    let furious = label == Label::NEXT;
    // (Class a, m37) The three sequences with this step give it DEFENDER_DROPPED (Block,
    // BlitzBlock) or NEXT (FuriousOutburst).
    debug_assert!(furious || Some(label) == kind::context_label(kind::STAB, ApothecaryMode::Defender), "Stab with the label {label:?}");
    // FO_STAB stands for the plain stab only, its context taken in the same run: no "for SPP"
    // type, no alternate result (checked before any die).
    let furious_unfielded = furious
        && (pos.players[slot as usize].has_prop(prop::GRANTS_SPP_FROM_SPECIAL_ACTIONS_CAS)
            || pos.players[slot as usize].has_skill(crate::enums::SkillId::ToxinConnoisseur)
            || pos.players[slot as usize].has_skill(crate::enums::SkillId::MasterAssassin));
    if furious_unfielded {
        debug_assert!(false, "a Furious Outburst stab for SPP or with an alternate result is refused at entry (entry::class_c)");
        return Flow::Unported;
    }
    // (m37 round 11, class c) `None` only for the defender's unused Dwarfen Grit (category 9,
    // never gained in play; entry::player_gate) or a bb2016 card property; the modification
    // pairs are asserted in the helper.
    // (The report data is recorded under the kind the result gets below.)
    let rec_kind = if furious { kind::FO_STAB } else { 0 };
    let Some((mut injury, alternate)) = crate::injury::stab_modified(ctx, slot, defender, rec_kind) else {
        debug_assert!(false, "handle_stab_modified: Dwarfen Grit and the bb2016 properties are refused at entry (entry::class_c)");
        return Flow::Unported;
    };
    if furious {
        // (Class a, m37) Only Toxin Connoisseur and Master Assassin make an alternate result,
        // and a furious stab by such an attacker was refused above.
        debug_assert!(alternate.is_none(), "a furious stab with an alternate result");
        injury.kind = kind::FO_STAB;
    }
    // Toxin Connoisseur's alternate result rides along with the context
    // (`InjuryContext::modified_injury_context`) to `StepHandleDropPlayerContext`, held in
    // `Scalars::modified` (index 0, mode DEFENDER) as the block's is.
    // (m37 r5, class a) The engine keeps the alternate inside its context, so one context's
    // alternate never meets another's; the fast core's word is emptied by the context's
    // consumer (StepHandleDropPlayerContext, or StepSteadyFooting's success) in the sequence
    // that published it, before any later stab. One still held is a debug assertion and is
    // replaced (it belongs to no live context).
    if let Some(alt) = alternate {
        #[cfg(not(test))]
        debug_assert!(ctx.pos.g.modified[0] == 0, "Stab: an alternate result of an earlier context is still held");
        ctx.pos.g.modified[0] = alt.pack();
    }
    let context = DropCtx {
        injury,
        end_turn: false,
        eligible_for_safe_pair_of_hands: true,
        requires_armour_break: true,
        already_dropped: false,
        end_turn_without_knockdown: false,
    };
    fx.publish(ParamKey::DropPlayerContext, context.pack());
    Flow::Next
}

/// `set_parameter`; nothing is consumed.
pub fn set_param(e: &mut Entry, p: &Param) -> Recv {
    match p.key {
        ParamKey::GotoLabelOnSuccess => e.p[GOTO_ON_SUCCESS] = p.v as i16,
        ParamKey::UsingStab => e.p[USING] = (p.v != 0) as i16,
        _ => {}
    }
    Recv::Pass
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::dice::SeededDice;
    use crate::enums::{Label, SkillId, StepId};
    use crate::geom::Path;
    use crate::state::{Position, SkillSet};

    fn ctx(stab: bool) -> Ctx<SeededDice> {
        let mut pos = Position::blank();
        pos.acting.slot = 3;
        pos.g.defender = 40;
        if stab {
            let mut skills = SkillSet::EMPTY;
            skills.insert(SkillId::Stab);
            pos.players[3].set_skills(skills);
        }
        Ctx { pos, dice: SeededDice::new(1), path: Path::EMPTY }
    }

    fn using() -> Entry {
        let mut e = Entry::new(StepId::Stab);
        set_param(&mut e, &Param { key: ParamKey::UsingStab, v: 1 });
        e
    }

    fn run(c: &mut Ctx<SeededDice>, e: &mut Entry) -> Flow {
        let flow = start(c, e, &mut Box::new(Fx::new()));
        assert_eq!(c.dice.calls, 0);
        flow
    }

    /// `not_using_stab_goes_next`, and the hook's guards.
    #[test]
    fn a_block_that_is_no_stab_goes_on() {
        assert_eq!(run(&mut ctx(true), &mut Entry::new(StepId::Stab)), Flow::Next);
        assert_eq!(run(&mut ctx(false), &mut using()), Flow::Next);
        let mut c = ctx(true);
        c.pos.g.defender = NO_SLOT;
        assert_eq!(run(&mut c, &mut using()), Flow::Next);
        let mut c = ctx(true);
        c.pos.used[3].insert(SkillId::Stab);
        assert_eq!(run(&mut c, &mut using()), Flow::Next);
    }

    /// Dice in the order they are asked for.
    struct Fixed(&'static [i32], usize);
    impl Dice for Fixed {
        fn die(&mut self, _sides: u32, _kind: crate::dice::RollKind) -> i32 {
            self.1 += 1;
            self.0[self.1 - 1]
        }
        fn collections_next_int(&mut self, _bound: i32) -> i32 {
            0
        }
        fn main_calls(&self) -> u64 {
            self.1 as u64
        }
    }

    fn stab(rolls: &'static [i32], av: i8, skills: &[SkillId]) -> (Flow, Box<Fx>, usize) {
        let c = ctx(true);
        let mut c = Ctx { pos: c.pos, dice: Fixed(rolls, 0), path: Path::EMPTY };
        c.pos.players[40].stats[crate::state::stat::AV] = av;
        let mut s = SkillSet::EMPTY;
        for k in skills {
            s.insert(*k);
        }
        c.pos.players[40].set_skills(s);
        let mut e = using();
        set_param(&mut e, &Param { key: ParamKey::GotoLabelOnSuccess, v: Label::DEFENDER_DROPPED as i32 });
        let mut fx = Box::new(Fx::new());
        let flow = start(&mut c, &mut e, &mut fx);
        (flow, fx, c.dice.1)
    }

    fn published_context(fx: &Fx) -> DropCtx {
        let Some(Param { key: ParamKey::DropPlayerContext, v }) = fx.published(0) else { panic!("no context") };
        assert!(fx.published(1).is_none());
        DropCtx::unpack(v).unwrap()
    }

    /// `bb2016_armor_not_broken_goes_to_label_without_defender_prone` and
    /// `bb2020_armor_not_broken_still_publishes_context_and_next_step` (bb2025: the context,
    /// with the label, and the next step; `injury_type_stab::armor_save_leaves_no_injury`).
    #[test]
    fn armour_that_holds_leaves_a_result_without_an_injury() {
        let (flow, fx, rolls) = stab(&[4, 4], 10, &[]);
        assert_eq!((flow, rolls), (Flow::Next, 2));
        let d = published_context(&fx);
        assert_eq!(d.injury.base, crate::pstate::UNKNOWN);
        assert!(!d.injury.armor_broken);
        assert_eq!((d.injury.defender, d.injury.attacker, d.injury.kind), (40, 3, kind::STAB));
        assert_eq!(d.injury.mode, crate::enums::ApothecaryMode::Defender);
        assert!(d.requires_armour_break && d.eligible_for_safe_pair_of_hands && !d.end_turn);
        assert!(!d.already_dropped && !d.end_turn_without_knockdown);
        assert_eq!(kind::context_label(d.injury.kind, d.injury.mode), Some(Label::DEFENDER_DROPPED));
    }

    /// `bb2020_has_property_publishes_drop_player_context_and_always_next_step`,
    /// `injury_type_stab::armor_break_results_in_injury_roll`.
    #[test]
    fn broken_armour_rolls_the_injury() {
        // 6 + 6 breaks AV 2; the injury 4 + 4 is a knock-out.
        let (flow, fx, rolls) = stab(&[6, 6, 4, 4], 2, &[]);
        assert_eq!((flow, rolls), (Flow::Next, 4));
        let d = published_context(&fx);
        assert!(d.injury.armor_broken);
        assert_eq!(d.injury.base, crate::pstate::KNOCKED_OUT);
        // Stunty applies to a stab in bb2025 (`stab_without_injury_modifiers_ignores_stunty`
        // is the other way round): a 7 is a knock-out.
        let (_, fx, _) = stab(&[6, 6, 3, 4], 2, &[SkillId::Stunty]);
        assert_eq!(published_context(&fx).injury.base, crate::pstate::KNOCKED_OUT);
    }

    /// `bb2025_with_violent_innovator_uses_injury_type_stab_for_spp`.
    #[test]
    fn an_spp_granting_attacker_stabs_for_spp() {
        let c = ctx(true);
        let mut c = Ctx { pos: c.pos, dice: Fixed(&[1, 1], 0), path: Path::EMPTY };
        let mut skills = SkillSet::EMPTY;
        skills.insert(SkillId::Stab);
        skills.insert(SkillId::ViolentInnovator);
        c.pos.players[3].set_skills(skills);
        c.pos.players[40].stats[crate::state::stat::AV] = 9;
        let mut e = using();
        set_param(&mut e, &Param { key: ParamKey::GotoLabelOnSuccess, v: Label::DEFENDER_DROPPED as i32 });
        let mut fx = Box::new(Fx::new());
        assert_eq!(start(&mut c, &mut e, &mut fx), Flow::Next);
        assert_eq!(published_context(&fx).injury.kind, kind::STAB_FOR_SPP);
    }

    /// A Ball & Chain defender (m37) is held by `injury::handle_stab_modified`: the stab rolls
    /// his armour as anyone's (`InjuryTypeStab` calls `do_armor_roll` unconditionally).
    #[test]
    fn a_ball_and_chain_defender_is_stabbed() {
        // (m37: a Ball & Chain defender is held, `injury::handle_stab_modified`: his armour is
        // rolled, 3 + 3 holds.)
        let (flow, _, rolls) = stab(&[3, 3], 8, &[SkillId::IronHardSkin, SkillId::BallAndChain]);
        assert!(flow != Flow::Unported && rolls == 2);
        // (Two modifications on one player: no bb2025 position or star has them, m37
        // `injury::unused_modification`.)
    }

    /// (m37, class a) Another label on success: a debug assertion (no sequence builds it).
    #[test]
    #[cfg(debug_assertions)]
    #[should_panic(expected = "Stab with the label")]
    fn another_label_is_a_debug_assertion() {
        let mut c = ctx(true);
        let mut e = using();
        set_param(&mut e, &Param { key: ParamKey::GotoLabelOnSuccess, v: Label::END_BLOCKING as i32 });
        let _ = start(&mut c, &mut e, &mut Box::new(Fx::new()));
    }

    /// Master Assassin (`RerollArmourModification`, `master_assassin_modification.rs`): the
    /// armour that held is rolled again into the alternate result, held in `Scalars::modified`
    /// for StepHandleDropPlayerContext; the original stays saved. Broken armour, a team-mate:
    /// no alternate.
    #[test]
    fn master_assassin_re_rolls_the_armour_that_held() {
        let assassin = |rolls: &'static [i32], defender: u8| {
            let c = ctx(true);
            let mut c = Ctx { pos: c.pos, dice: Fixed(rolls, 0), path: Path::EMPTY };
            c.pos.g.defender = defender;
            let mut skills = SkillSet::EMPTY;
            skills.insert(SkillId::Stab);
            skills.insert(SkillId::MasterAssassin);
            c.pos.players[3].set_skills(skills);
            c.pos.players[defender as usize].stats[crate::state::stat::AV] = 8;
            let mut e = using();
            set_param(&mut e, &Param { key: ParamKey::GotoLabelOnSuccess, v: Label::DEFENDER_DROPPED as i32 });
            let mut fx = Box::new(Fx::new());
            let flow = start(&mut c, &mut e, &mut fx);
            (flow, published_context(&fx), c.pos.g.modified[0], c.dice.1)
        };
        // 3 + 3 holds; 5 + 4 breaks AV 8, the injury 4 + 4 is a knock-out.
        let (flow, d, alt, rolls) = assassin(&[3, 3, 5, 4, 4, 4], 40);
        assert_eq!((flow, rolls), (Flow::Next, 6));
        assert_eq!((d.injury.base, d.injury.armor_broken), (crate::pstate::UNKNOWN, false));
        let alt = crate::injury::Injury::unpack(alt).unwrap();
        assert_eq!((alt.base, alt.armor_broken, alt.kind, alt.attacker), (crate::pstate::KNOCKED_OUT, true, kind::STAB, 3));
        // The second roll holds too: the alternate is saved as well.
        let (_, _, alt, rolls) = assassin(&[3, 3, 2, 2], 40);
        assert_eq!(rolls, 4);
        let alt = crate::injury::Injury::unpack(alt).unwrap();
        assert_eq!((alt.base, alt.armor_broken), (crate::pstate::UNKNOWN, false));
        // Broken at once: the plain stab.
        let (_, d, alt, rolls) = assassin(&[5, 4, 4, 4], 40);
        assert_eq!((d.injury.base, alt, rolls), (crate::pstate::KNOCKED_OUT, 0, 4));
        // A team-mate: no modification.
        let (_, _, alt, rolls) = assassin(&[3, 3], 5);
        assert_eq!((alt, rolls), (0, 2));
        // (m37 r5, class a) A word still held from an earlier context (none can be: its
        // consumer empties it) is replaced by this stab's alternate.
        let c = ctx(true);
        let mut c = Ctx { pos: c.pos, dice: Fixed(&[3, 3, 5, 4, 4, 4], 0), path: Path::EMPTY };
        c.pos.g.defender = 40;
        let mut skills = SkillSet::EMPTY;
        skills.insert(SkillId::Stab);
        skills.insert(SkillId::MasterAssassin);
        c.pos.players[3].set_skills(skills);
        c.pos.players[40].stats[crate::state::stat::AV] = 8;
        c.pos.g.modified[0] = 12345;
        let mut e = using();
        set_param(&mut e, &Param { key: ParamKey::GotoLabelOnSuccess, v: Label::DEFENDER_DROPPED as i32 });
        assert_eq!(start(&mut c, &mut e, &mut Box::new(Fx::new())), Flow::Next);
        let alt = crate::injury::Injury::unpack(c.pos.g.modified[0]).unwrap();
        assert_eq!((alt.base, alt.kind, alt.attacker), (crate::pstate::KNOCKED_OUT, kind::STAB, 3));
    }

    /// The FuriousOutburst sequence's stab (GOTO_LABEL_ON_SUCCESS NEXT, the engine's
    /// `dpc.label = goto_label_on_success`): the plain stab as FO_STAB, whose context goes to
    /// NEXT; an SPP-granting or Toxin Connoisseur attacker unported, no die drawn.
    #[test]
    fn the_furious_outburst_stab_goes_to_next() {
        let c = ctx(true);
        let mut c = Ctx { pos: c.pos, dice: Fixed(&[6, 6, 4, 4], 0), path: Path::EMPTY };
        c.pos.players[40].stats[crate::state::stat::AV] = 2;
        let mut e = using();
        set_param(&mut e, &Param { key: ParamKey::GotoLabelOnSuccess, v: Label::NEXT as i32 });
        let mut fx = Box::new(Fx::new());
        assert_eq!(start(&mut c, &mut e, &mut fx), Flow::Next);
        let d = published_context(&fx);
        assert_eq!((d.injury.kind, d.injury.base, d.injury.attacker), (kind::FO_STAB, crate::pstate::KNOCKED_OUT, 3));
        assert_eq!(kind::context_label(d.injury.kind, d.injury.mode), Some(Label::NEXT));
        for k in [SkillId::ViolentInnovator, SkillId::ToxinConnoisseur] {
            let c = ctx(true);
            let mut c = Ctx { pos: c.pos, dice: Fixed(&[], 0), path: Path::EMPTY };
            let mut skills = SkillSet::EMPTY;
            skills.insert(SkillId::Stab);
            skills.insert(k);
            c.pos.players[3].set_skills(skills);
            let mut e = using();
            set_param(&mut e, &Param { key: ParamKey::GotoLabelOnSuccess, v: Label::NEXT as i32 });
            // (m37) Refused at entry (a Furious Outburst player with one of them): asserted.
            crate::entry::assert_refused_at_entry(Flow::Unported, || start(&mut c, &mut e, &mut Box::new(Fx::new())));
            assert_eq!(c.dice.1, 0);
        }
    }

    /// (m37 r12) The class-c site behind `handle_stab_modified`: a defender with an unused
    /// Dwarfen Grit (the entry refuses him, `entry::class_c`) is refused at the site, asserted.
    #[test]
    fn a_stab_on_dwarfen_grit_is_refused_at_entry() {
        let c = ctx(true);
        let mut c = Ctx { pos: c.pos, dice: Fixed(&[6, 6, 4, 4, 4, 4], 0), path: Path::EMPTY };
        let mut skills = *c.pos.players[40].skills();
        skills.insert(SkillId::DwarfenGrit);
        c.pos.players[40].set_skills(skills);
        assert_eq!(crate::entry::class_c(&c.pos), Some("Dwarfen Grit"));
        let mut e = using();
        set_param(&mut e, &Param { key: ParamKey::GotoLabelOnSuccess, v: Label::NEXT as i32 });
        crate::entry::assert_refused_at_entry(Flow::Unported, || start(&mut c, &mut e, &mut Box::new(Fx::new())));
    }

    #[test]
    fn the_parameters_are_stored() {
        let mut e = Entry::new(StepId::Stab);
        assert_eq!(set_param(&mut e, &Param { key: ParamKey::GotoLabelOnSuccess, v: Label::DEFENDER_DROPPED as i32 }), Recv::Pass);
        assert_eq!(set_param(&mut e, &Param { key: ParamKey::UsingStab, v: 1 }), Recv::Pass);
        assert_eq!(e.p[..2], [Label::DEFENDER_DROPPED as i16, 1]);
        set_param(&mut e, &Param { key: ParamKey::UsingStab, v: 0 });
        assert_eq!(e.p[USING], 0);
    }
}
