pub mod block;
pub mod end;
pub mod foul;
pub mod move_;
pub mod pass;
pub mod special;
pub mod start;
pub mod ttm;

pub mod step_apothecary;
pub mod step_apply_kickoff_result;
pub mod step_blitz_turn;
pub mod step_blood_lust;
pub mod step_catch_scatter_throw_in;
pub mod step_drop_diving_tackler;
pub mod step_end_feeding;
pub mod step_end_inducement;
pub mod step_end_turn;
pub mod step_fall_down;
pub mod step_foul_appearance;
pub mod step_init_blocking;
pub mod step_init_feeding;
pub mod step_init_inducement;
pub mod step_kickoff_result_roll;
pub mod step_kickoff_scatter_roll;
pub mod step_pick_up;
pub mod step_pushback;
pub mod step_setup;
pub mod step_shadowing;
pub mod step_special_effect;
pub mod step_stand_up;
pub mod step_take_root;
pub mod step_wild_animal;
pub mod step_wizard;

pub use step_apothecary::StepApothecary;
pub use step_apply_kickoff_result::StepApplyKickoffResult;
pub use step_blitz_turn::StepBlitzTurn;
pub use step_blood_lust::StepBloodLust;
pub use step_catch_scatter_throw_in::StepCatchScatterThrowIn;
pub use step_drop_diving_tackler::StepDropDivingTackler;
pub use step_end_feeding::StepEndFeeding;
pub use step_end_inducement::StepEndInducement;
pub use step_end_turn::StepEndTurn;
pub use step_fall_down::StepFallDown;
pub use step_foul_appearance::StepFoulAppearance;
pub use step_init_blocking::StepInitBlocking;
pub use step_init_feeding::StepInitFeeding;
pub use step_init_inducement::StepInitInducement;
pub use step_kickoff_result_roll::StepKickoffResultRoll;
pub use step_kickoff_scatter_roll::StepKickoffScatterRoll;
pub use step_pick_up::StepPickUp;
pub use step_pushback::StepPushback;
pub use step_setup::StepSetup;
pub use step_shadowing::StepShadowing;
pub use step_special_effect::StepSpecialEffect;
pub use step_stand_up::StepStandUp;
pub use step_take_root::StepTakeRoot;
pub use step_wild_animal::StepWildAnimal;
pub use step_wizard::StepWizard;

/// R5.4c: a FieldCoordinateBounds read back (FieldCoordinateBounds.initFrom :164-170, the inverse
/// of `step_json::bounds`); None when the key is absent or null.
pub(crate) fn json_bounds(obj: &serde_json::Map<String, serde_json::Value>, key: &str)
    -> Option<ffb_model::types::FieldCoordinateBounds> {
    let b = obj.get(key)?.as_object()?;
    let c = |k: &str| -> Option<ffb_model::types::FieldCoordinate> {
        let a = b.get(k)?.as_array()?;
        Some(ffb_model::types::FieldCoordinate::new(a.first()?.as_i64()? as i32, a.get(1)?.as_i64()? as i32))
    };
    Some(ffb_model::types::FieldCoordinateBounds { top_left: c("topLeft")?, bottom_right: c("bottomRight")? })
}

/// R5.4c: a Java `PassResult` name read back (the inverse of `step_json::pass_result`): the
/// outcome and whether it was a saved fumble.
pub(crate) fn json_pass_result(obj: &serde_json::Map<String, serde_json::Value>, key: &str)
    -> (Option<ffb_model::enums::PassOutcome>, bool) {
    use ffb_model::enums::PassOutcome;
    match obj.get(key).and_then(|v| v.as_str()) {
        None => (None, false),
        Some("SAVED_FUMBLE") => (Some(PassOutcome::Fumble), true),
        Some("FUMBLE") => (Some(PassOutcome::Fumble), false),
        Some("WILDLY_INACCURATE") => (Some(PassOutcome::WildlyInaccurate), false),
        Some("INACCURATE") => (Some(PassOutcome::Inaccurate), false),
        Some("ACCURATE") => (Some(PassOutcome::Complete), false),
        Some(other) => (PassOutcome::from_name(other), false),
    }
}
