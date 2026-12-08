/// 1:1 translation of com.fumbbl.ffb.factory.InjuryTypeFactory. Java's constructor registers
/// every static `InjuryType` field of `InjuryTypeConstants` (47 constants) by
/// `getName().toLowerCase()`; `forName` reads that map and throws for an unknown name. Rust holds
/// an injury type as its own struct (`crate::injury::*`); the factory answers with the
/// constant's canonical name, built from those structs (generated from InjuryTypeConstants.java).
pub struct InjuryTypeFactory {
    /// (InjuryTypeConstants field, the type's `getName()`), in Java's declaration order.
    injury_types: Vec<(&'static str, String)>,
}

impl Default for InjuryTypeFactory {
    fn default() -> Self { Self::new() }
}

impl InjuryTypeFactory {
    /// Java constructor (:28-43).
    pub fn new() -> Self {
        Self { injury_types: vec![
        ("BALL_AND_CHAIN", crate::injury::ball_and_chain::BallAndChain::new().base().name().to_string()),
        ("BITTEN", crate::injury::bitten::Bitten::new().base().name().to_string()),
        ("BLOCK", crate::injury::block::Block::new().base().name().to_string()),
        ("BLOCK_PRONE", crate::injury::block_prone::BlockProne::new().base().name().to_string()),
        ("BLOCK_PRONE_FOR_SPP", crate::injury::block_prone_for_spp::BlockProneForSpp::new().base().name().to_string()),
        ("BLOCK_STUNNED", crate::injury::block_stunned::BlockStunned::new().base().name().to_string()),
        ("BLOCK_STUNNED_FOR_SPP", crate::injury::block_stunned_for_spp::BlockStunnedForSpp::new().base().name().to_string()),
        ("BOMB", crate::injury::bomb::Bomb::new().base().name().to_string()),
        ("BOMB_FOR_SPP", crate::injury::bomb_for_spp::BombForSpp::new().base().name().to_string()),
        ("BREATHE_FIRE", crate::injury::breathe_fire::BreatheFire::new().base().name().to_string()),
        ("BREATHE_FIRE_FOR_SPP", crate::injury::breathe_fire_for_spp::BreatheFireForSpp::new().base().name().to_string()),
        ("CHAINSAW", crate::injury::chainsaw::Chainsaw::new().base().name().to_string()),
        ("CHAINSAW_FOR_SPP", crate::injury::chainsaw_for_spp::ChainsawForSpp::new().base().name().to_string()),
        ("CROWD_PUSH", crate::injury::crowd_push::CrowdPush::new().base().name().to_string()),
        ("CROWD_PUSH_FOR_SPP", crate::injury::crowd_push_for_spp::CrowdPushForSpp::new().base().name().to_string()),
        ("DROP_DODGE", crate::injury::drop_dodge::DropDodge::new().base().name().to_string()),
        ("DROP_DODGE_FOR_SPP", crate::injury::drop_dodge_for_spp::DropDodgeForSpp::new().base().name().to_string()),
        ("DROP_GFI", crate::injury::drop_gfi::DropGfi::new().base().name().to_string()),
        ("DROP_JUMP", crate::injury::drop_jump::DropJump::new().base().name().to_string()),
        ("EAT_PLAYER", crate::injury::eat_player::EatPlayer::new().base().name().to_string()),
        ("FIREBALL", crate::injury::fireball::Fireball::new().base().name().to_string()),
        ("FOUL", crate::injury::foul::Foul::new().base().name().to_string()),
        ("FOUL_FOR_SPP", crate::injury::foul_for_spp::FoulForSpp::new().base().name().to_string()),
        ("FOUL_FOR_SPP_WITH_CHAINSAW", crate::injury::foul_for_spp_with_chainsaw::FoulForSppWithChainsaw::new().base().name().to_string()),
        ("FOUL_WITH_CHAINSAW", crate::injury::foul_with_chainsaw::FoulWithChainsaw::new().base().name().to_string()),
        ("KEG_HIT", crate::injury::keg_hit::KegHit::new().base().name().to_string()),
        ("KTM_CROWD", crate::injury::ktm_crowd::KtmCrowd::new().base().name().to_string()),
        ("KTM_FUMBLE", crate::injury::ktm_fumble_injury::KtmFumbleInjury::new().base().name().to_string()),
        ("KTM_FUMBLE_APO_KO", crate::injury::ktm_fumble_apo_ko_injury::KtmFumbleApoKoInjury::new().base().name().to_string()),
        ("KTM_INJURY", crate::injury::ktm_injury::KtmInjury::new().base().name().to_string()),
        ("LIGHTNING", crate::injury::lightning::Lightning::new().base().name().to_string()),
        ("PILING_ON_ARMOUR", crate::injury::piling_on_armour::PilingOnArmour::new().base().name().to_string()),
        ("PILING_ON_INJURY", crate::injury::piling_on_injury::PilingOnInjury::new().base().name().to_string()),
        ("PILING_ON_KNOCKED_OUT", crate::injury::piling_on_knocked_out::PilingOnKnockedOut::new().base().name().to_string()),
        ("PROJECTILE_VOMIT", crate::injury::projectile_vomit::ProjectileVomit::new().base().name().to_string()),
        ("QUICK_BITE", crate::injury::quick_bite::QuickBite::new().base().name().to_string()),
        ("STAB", crate::injury::stab::Stab::new().base().name().to_string()),
        ("STAB_FOR_SPP", crate::injury::stab_for_spp::StabForSpp::new().base().name().to_string()),
        ("SABOTAGED", crate::injury::sabotaged::Sabotaged::new().base().name().to_string()),
        ("SABOTEUR", crate::injury::saboteur::Saboteur::new().base().name().to_string()),
        ("THEN_I_STARTED_BLASTIN", crate::injury::then_i_started_blastin::ThenIStartedBlastin::new().base().name().to_string()),
        ("THROW_A_ROCK", crate::injury::throw_a_rock::ThrowARock::new().base().name().to_string()),
        ("TRAP_DOOR_FALL", crate::injury::trap_door_fall::TrapDoorFall::new().base().name().to_string()),
        ("TRAP_DOOR_FALL_FOR_SPP", crate::injury::trap_door_fall_for_spp::TrapDoorFallForSpp::new().base().name().to_string()),
        ("TTM_HIT_PLAYER", crate::injury::ttm_hit_player::TtmHitPlayer::new().base().name().to_string()),
        ("TTM_HIT_PLAYER_FOR_SPP", crate::injury::ttm_hit_player_for_spp::TtmHitPlayerForSpp::new().base().name().to_string()),
        ("TTM_LANDING", crate::injury::ttm_landing::TtmLanding::new().base().name().to_string()),
        ] }
    }

    /// Java `getInjuryTypes()`: every registered type's name.
    pub fn get_injury_types(&self) -> Vec<&str> {
        self.injury_types.iter().map(|(_, name)| name.as_str()).collect()
    }

    /// Java `forName` (:52-58): case-insensitive; an unknown name throws
    /// IllegalArgumentException ("InjuryType '<name>' is unknown").
    pub fn for_name(&self, name: &str) -> Result<&str, String> {
        let lower = name.to_lowercase();
        self.injury_types.iter()
            .find(|(_, n)| n.to_lowercase() == lower)
            .map(|(_, n)| n.as_str())
            .ok_or_else(|| format!("InjuryType '{name}' is unknown"))
    }

    /// Java `forClass`: by the InjuryTypeConstants field the class is registered under.
    pub fn for_constant(&self, constant: &str) -> Option<&str> {
        self.injury_types.iter().find(|(c, _)| *c == constant).map(|(_, n)| n.as_str())
    }

    pub fn initialize(&mut self) {}
}

#[cfg(test)]
mod tests {
    use super::*;

    /// InjuryTypeFactory: all 47 InjuryTypeConstants registered, names unique.
    #[test]
    fn every_constant_is_registered_once() {
        let f = InjuryTypeFactory::new();
        let names = f.get_injury_types();
        assert_eq!(names.len(), 47);
        let mut unique = names.clone();
        unique.sort();
        unique.dedup();
        assert_eq!(unique.len(), names.len());
    }

    /// InjuryTypeFactory.forName :52-58: case-insensitive, unknown throws.
    #[test]
    fn for_name_ignores_case_and_rejects_unknown_names() {
        let f = InjuryTypeFactory::new();
        assert_eq!(f.for_name("BLOCK"), Ok("block"));
        assert_eq!(f.for_constant("BLOCK"), Some("block"));
        assert!(f.for_name("noSuchInjury").is_err());
    }
}
