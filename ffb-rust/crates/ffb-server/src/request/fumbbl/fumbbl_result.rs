/// 1:1 translation of com.fumbbl.ffb.server.request.fumbbl.FumbblResult: the `<gameResult>` XML a
/// FUMBBL-mode server uploads at the end of a game (FumbblRequestUploadResults :59). Team results,
/// casualties suffered, the inducement list (inducements, star players, mercenaries with their
/// added skill, infamous staff, cards) and every player's result.
///
/// Java writes it through `UtilXml` over a JDK SAX TransformerHandler; [`XmlWriter`] below gives
/// the same document: the XML declaration, escaped attributes and text, an empty element as
/// `<tag/>`, and with `indent` one element per line (the whitespace of the JDK serializer's
/// indentation is not part of the document's content).
use ffb_model::enums::{PlayerGender, PlayerType, Rules};
use ffb_model::model::game::Game;
use ffb_model::model::game_result::{PlayerResult, TeamResult};
use ffb_model::model::player::Player;
use ffb_model::model::team::Team;

pub struct FumbblResult<'a> {
    game: Option<&'a Game>,
}

impl<'a> FumbblResult<'a> {
    // --- game result tags ---
    const XML_TAG_GAME_RESULT: &'static str = "gameResult";
    const XML_ATTRIBUTE_REPLAY_ID: &'static str = "replayId";
    const XML_ATTRIBUTE_HALVES: &'static str = "halves";
    // --- team result tags ---
    const XML_TAG_TEAM_RESULT: &'static str = "teamResult";
    const XML_ATTRIBUTE_TEAM_ID: &'static str = "teamId";
    const XML_TAG_SCORE: &'static str = "score";
    const XML_TAG_CONCEDED: &'static str = "conceded";
    const XML_TAG_CONCEDED_LEGALLY: &'static str = "concededLegally";
    const XML_TAG_STALLED: &'static str = "stalled";
    const XML_TAG_FAME: &'static str = "fame";
    const XML_TAG_SPECTATORS: &'static str = "spectators";
    const XML_TAG_WINNINGS: &'static str = "winnings";
    const XML_TAG_FAN_FACTOR_MODIFIER: &'static str = "fanFactorModifier";
    const XML_TAG_FAN_FACTOR: &'static str = "fanFactor";
    const XML_TAG_DEDICATED_FANS_MODIFIER: &'static str = "dedicatedFansModifier";
    const XML_TAG_SPIRALLING_EXPENSES: &'static str = "spirallingExpenses";
    const XML_TAG_PENALTY_SCORE: &'static str = "penaltyScore";
    const XML_TAG_CASUALTIES_SUFFERED: &'static str = "casualtiesSuffered";
    const XML_ATTRIBUTE_BADLY_HURT: &'static str = "badlyHurt";
    const XML_ATTRIBUTE_SERIOUS_INJURY: &'static str = "seriousInjury";
    const XML_ATTRIBUTE_RIP: &'static str = "rip";
    const XML_TAG_INDUCEMENT_LIST: &'static str = "inducementList";
    const XML_TAG_INDUCEMENT: &'static str = "inducement";
    const XML_TAG_STAR_PLAYER: &'static str = "starPlayer";
    const XML_TAG_INFAMOUS_STAFF: &'static str = "infamousStaff";
    const XML_TAG_MERCENARY: &'static str = "mercenary";
    const XML_TAG_CARD: &'static str = "card";
    const XML_ATTRIBUTE_TYPE: &'static str = "type";
    const XML_ATTRIBUTE_VALUE: &'static str = "value";
    const XML_ATTRIBUTE_NAME: &'static str = "name";
    const XML_ATTRIBUTE_POSITION_ID: &'static str = "positionId";
    const XML_ATTRIBUTE_ADDED_SKILL: &'static str = "addedSkill";
    const XML_TAG_PETTY_CASH_TRANSFERRED: &'static str = "pettyCashTransferred";
    const XML_TAG_PETTY_CASH_USED: &'static str = "pettyCashUsed";
    const XML_TAG_TEAM_VALUE: &'static str = "teamValue";
    const XML_TAG_TREASURY_SPENT_ON_INDUCEMENTS: &'static str = "treasurySpentOnInducements";
    const XML_TAG_PLAYER_RESULT_LIST: &'static str = "playerResultList";
    // --- player result tags ---
    const XML_TAG_PLAYER_RESULT: &'static str = "playerResult";
    const XML_ATTRIBUTE_PLAYER_ID: &'static str = "playerId";
    const XML_ATTRIBUTE_PLAYER_TYPE: &'static str = "playerType";
    const XML_ATTRIBUTE_PLAYER_NAME: &'static str = "name";
    const XML_ATTRIBUTE_PLAYER_GENDER: &'static str = "gender";
    const XML_TAG_STAR_PLAYER_POINTS: &'static str = "starPlayerPoints";
    const XML_ATTRIBUTE_CURRENT: &'static str = "current";
    const XML_ATTRIBUTE_EARNED: &'static str = "earned";
    const XML_TAG_COMPLETIONS: &'static str = "completions";
    const XML_TAG_COMPLETIONS_WITH_ADDITIONAL_SPP: &'static str = "completionsWithAdditionalSpp";
    const XML_TAG_TOUCHDOWNS: &'static str = "touchdowns";
    const XML_TAG_DEFLECTIONS: &'static str = "deflections";
    const XML_TAG_INTERCEPTIONS: &'static str = "interceptions";
    const XML_TAG_CASUALTIES: &'static str = "casualties";
    const XML_TAG_CASUALTIES_WITH_ADDITIONAL_SPP: &'static str = "casualtiesWithAdditionalSpp";
    const XML_TAG_CATCHES_WITH_ADDITIONAL_SPP: &'static str = "catchesWithAdditionalSpp";
    const XML_TAG_PLAYER_AWARDS: &'static str = "playerAwards";
    const XML_TAG_LANDINGS: &'static str = "landings";
    const XML_TAG_STATISTICS: &'static str = "statistics";
    const XML_TAG_BLOCKS: &'static str = "blocks";
    const XML_TAG_FOULS: &'static str = "fouls";
    const XML_TAG_RUSHING: &'static str = "rushing";
    const XML_TAG_PASSING: &'static str = "passing";
    const XML_TAG_TURNS_PLAYED: &'static str = "turnsPlayed";
    const XML_TAG_DEFECTING: &'static str = "defecting";
    const XML_TAG_INJURY: &'static str = "injury";
    const XML_TAG_GAINED_HATRED: &'static str = "gainedHatred";
    const XML_TAG_KEYWORD: &'static str = "keyword";

    /// Java `new FumbblResult(Game)`.
    pub fn new(game: Option<&'a Game>) -> Self {
        Self { game }
    }

    pub fn get_game(&self) -> Option<&'a Game> {
        self.game
    }

    /// Java `toXml(boolean pIndent)` (`UtilXml.toXml(this, pIndent)`).
    pub fn to_xml(&self, indent: bool) -> String {
        let mut w = XmlWriter::new(indent);
        self.add_to_xml(&mut w);
        w.finish()
    }

    /// Java `addToXml(TransformerHandler)` (:134-152).
    fn add_to_xml(&self, w: &mut XmlWriter) {
        let Some(game) = self.game else { return };
        let attributes = vec![
            (Self::XML_ATTRIBUTE_REPLAY_ID, game.id.to_string()),
            (Self::XML_ATTRIBUTE_HALVES, game.half.to_string()),
        ];
        w.start_element(Self::XML_TAG_GAME_RESULT, &attributes);
        self.add_team_result(w, game, &game.game_result.home, &game.team_home, true);
        self.add_team_result(w, game, &game.game_result.away, &game.team_away, false);
        w.end_element(Self::XML_TAG_GAME_RESULT);
    }

    /// Java `addToXml(TransformerHandler, TeamResult)` (:158-232).
    fn add_team_result(&self, w: &mut XmlWriter, game: &Game, team_result: &TeamResult, team: &Team, home: bool) {
        w.start_element(Self::XML_TAG_TEAM_RESULT, &[(Self::XML_ATTRIBUTE_TEAM_ID, team.id.clone())]);
        w.add_value_element(Self::XML_TAG_SCORE, &team_result.score.to_string());
        w.add_value_element(Self::XML_TAG_CONCEDED, &team_result.conceded.to_string());
        if team_result.conceded {
            w.add_value_element(Self::XML_TAG_CONCEDED_LEGALLY, &game.conceded_legally.to_string());
        }
        w.add_value_element(Self::XML_TAG_STALLED, &team_result.stalled.to_string());
        if team_result.penalty_score >= 0 {
            w.add_value_element(Self::XML_TAG_PENALTY_SCORE, &team_result.penalty_score.to_string());
        }
        if team_result.spectators > 0 {
            w.add_value_element(Self::XML_TAG_SPECTATORS, &team_result.spectators.to_string());
            w.add_value_element(Self::XML_TAG_FAME, &team_result.fame.to_string());
        }
        if team_result.fan_factor > 0 {
            w.add_value_element(Self::XML_TAG_FAN_FACTOR, &team_result.fan_factor.to_string());
        }
        if team_result.winnings > 0 {
            w.add_value_element(Self::XML_TAG_WINNINGS, &team_result.winnings.to_string());
        }
        if team_result.fan_factor_modifier != 0 {
            w.add_value_element(Self::XML_TAG_FAN_FACTOR_MODIFIER, &team_result.fan_factor_modifier.to_string());
        }
        if team_result.dedicated_fans_modifier != 0 {
            w.add_value_element(Self::XML_TAG_DEDICATED_FANS_MODIFIER, &team_result.dedicated_fans_modifier.to_string());
        }
        if team_result.spiralling_expenses > 0 {
            w.add_value_element(Self::XML_TAG_SPIRALLING_EXPENSES, &team_result.spiralling_expenses.to_string());
        }
        if team_result.petty_cash_transferred > 0 {
            w.add_value_element(Self::XML_TAG_PETTY_CASH_TRANSFERRED, &team_result.petty_cash_transferred.to_string());
        }
        if team_result.petty_cash_used > 0 {
            w.add_value_element(Self::XML_TAG_PETTY_CASH_USED, &team_result.petty_cash_used.to_string());
        }
        if team_result.team_value > 0 {
            w.add_value_element(Self::XML_TAG_TEAM_VALUE, &team_result.team_value.to_string());
        }
        if team_result.treasury_spent_on_inducements > 0 {
            w.add_value_element(Self::XML_TAG_TREASURY_SPENT_ON_INDUCEMENTS,
                &team_result.treasury_spent_on_inducements.to_string());
        }
        w.add_empty_element(Self::XML_TAG_CASUALTIES_SUFFERED, &[
            (Self::XML_ATTRIBUTE_BADLY_HURT, team_result.badly_hurt_suffered.to_string()),
            (Self::XML_ATTRIBUTE_SERIOUS_INJURY, team_result.serious_injury_suffered.to_string()),
            (Self::XML_ATTRIBUTE_RIP, team_result.rip_suffered.to_string()),
        ]);
        let turn_data = if home { &game.turn_data_home } else { &game.turn_data_away };
        self.add_inducements(w, game.rules, team, &turn_data.inducement_set);
        w.start_element(Self::XML_TAG_PLAYER_RESULT_LIST, &[]);
        for player in &team.players {
            // `pTeamResult.getPlayerResult(player)` creates an empty result for a player without one.
            let empty = PlayerResult::default();
            let result = team_result.player_result(&player.id).unwrap_or(&empty);
            self.add_player_result(w, game.rules, team, result, player);
        }
        w.end_element(Self::XML_TAG_PLAYER_RESULT_LIST);
        w.end_element(Self::XML_TAG_TEAM_RESULT);
    }

    /// Java `addToXml(TransformerHandler, Team, InducementSet)` (:234-328).
    fn add_inducements(&self, w: &mut XmlWriter, rules: Rules, team: &Team, set: &ffb_model::model::inducement_set::InducementSet) {
        let excluded = ffb_model::inducement::usage::Usage::exclude_from_result();
        let inducements: Vec<_> = set.get_inducements().into_iter()
            .filter(|i| !i.usages.iter().all(|u| excluded.contains(u)))
            .collect();
        let of_type = |t: PlayerType| team.players.iter().filter(move |p| p.player_type == t).collect::<Vec<_>>();
        let star_players = of_type(PlayerType::Star);
        let mercenaries = of_type(PlayerType::Mercenary);
        let staff_players = of_type(PlayerType::InfamousStaff);
        let cards = set.get_all_cards();
        if inducements.is_empty() && star_players.is_empty() && mercenaries.is_empty() && staff_players.is_empty()
            && cards.is_empty()
        {
            return;
        }
        w.start_element(Self::XML_TAG_INDUCEMENT_LIST, &[]);
        for inducement in &inducements {
            if inducement.value > 0 {
                w.add_empty_element(Self::XML_TAG_INDUCEMENT, &[
                    (Self::XML_ATTRIBUTE_TYPE, inducement.type_id.clone()),
                    (Self::XML_ATTRIBUTE_VALUE, inducement.value.to_string()),
                ]);
            }
        }
        for star in &star_players {
            w.add_empty_element(Self::XML_TAG_STAR_PLAYER, &[
                (Self::XML_ATTRIBUTE_NAME, star.name.clone()),
                (Self::XML_ATTRIBUTE_POSITION_ID, star.position_id.clone()),
                (Self::XML_ATTRIBUTE_PLAYER_ID, star.id.clone()),
            ]);
        }
        for mercenary in &mercenaries {
            // The first skill not on the roster position and not hasToRollToUseTeamReroll (Loner).
            let roster: std::collections::HashSet<_> = mercenary.starting_skills.iter().map(|s| s.skill_id).collect();
            let added = mercenary.starting_skills.iter().chain(mercenary.extra_skills.iter())
                .map(|s| s.skill_id)
                .find(|id| !roster.contains(id)
                    && !id.has_property_in(rules, ffb_model::model::property::NamedProperties::HAS_TO_ROLL_TO_USE_TEAM_REROLL));
            w.add_empty_element(Self::XML_TAG_MERCENARY, &[
                (Self::XML_ATTRIBUTE_NAME, mercenary.name.clone()),
                (Self::XML_ATTRIBUTE_POSITION_ID, mercenary.position_id.clone()),
                (Self::XML_ATTRIBUTE_PLAYER_ID, mercenary.id.clone()),
                // StringTool.print(null) is ""
                (Self::XML_ATTRIBUTE_ADDED_SKILL, added.map(|id| id.category_and_name_for(rules).1.to_string()).unwrap_or_default()),
            ]);
        }
        for staff in &staff_players {
            w.add_empty_element(Self::XML_TAG_INFAMOUS_STAFF, &[
                (Self::XML_ATTRIBUTE_NAME, staff.name.clone()),
                (Self::XML_ATTRIBUTE_POSITION_ID, staff.position_id.clone()),
                (Self::XML_ATTRIBUTE_PLAYER_ID, staff.id.clone()),
            ]);
        }
        for card_name in cards {
            let card_type = ffb_model::factory::card_factory::card_in(rules, card_name).ok().flatten()
                .map(|c| c.card_type).unwrap_or_default();
            w.add_empty_element(Self::XML_TAG_CARD, &[
                (Self::XML_ATTRIBUTE_TYPE, card_inducement_name_single(&card_type).to_string()),
                (Self::XML_ATTRIBUTE_NAME, card_name.to_string()),
            ]);
        }
        w.end_element(Self::XML_TAG_INDUCEMENT_LIST);
    }

    /// Java `addToXml(TransformerHandler, PlayerResult, Player)` (:330-440).
    fn add_player_result(&self, w: &mut XmlWriter, rules: Rules, team: &Team, r: &PlayerResult, player: &Player) {
        // getPlayerType() is never null for a Rust player; gender NEUTRAL stands in for null.
        let gender: PlayerGender = player.gender;
        w.start_element(Self::XML_TAG_PLAYER_RESULT, &[
            (Self::XML_ATTRIBUTE_PLAYER_ID, player.id.clone()),
            (Self::XML_ATTRIBUTE_PLAYER_TYPE, player.player_type.name().to_string()),
            (Self::XML_ATTRIBUTE_PLAYER_GENDER, gender.name().to_string()),
            (Self::XML_ATTRIBUTE_PLAYER_NAME, player.name.clone()),
            (Self::XML_ATTRIBUTE_POSITION_ID, player.position_id.clone()),
        ]);
        w.add_value_element(Self::XML_TAG_DEFECTING, &r.defecting.to_string());
        let earned = total_earned_spps(rules, team, r);
        if earned > 0 {
            w.start_element(Self::XML_TAG_STAR_PLAYER_POINTS, &[
                (Self::XML_ATTRIBUTE_CURRENT, r.current_spps.to_string()),
                (Self::XML_ATTRIBUTE_EARNED, earned.to_string()),
            ]);
            for (tag, value) in [
                (Self::XML_TAG_COMPLETIONS, r.completions),
                (Self::XML_TAG_COMPLETIONS_WITH_ADDITIONAL_SPP, r.completions_with_additional_spp),
                (Self::XML_TAG_TOUCHDOWNS, r.touchdowns),
                (Self::XML_TAG_DEFLECTIONS, r.deflections),
                (Self::XML_TAG_INTERCEPTIONS, r.interceptions),
                (Self::XML_TAG_CASUALTIES, r.casualties),
                (Self::XML_TAG_CASUALTIES_WITH_ADDITIONAL_SPP, r.casualties_with_additional_spp),
                (Self::XML_TAG_CATCHES_WITH_ADDITIONAL_SPP, r.catches_with_additional_spp),
                (Self::XML_TAG_LANDINGS, r.landings),
                (Self::XML_TAG_PLAYER_AWARDS, r.player_awards),
            ] {
                if value > 0 {
                    w.add_value_element(tag, &value.to_string());
                }
            }
            w.end_element(Self::XML_TAG_STAR_PLAYER_POINTS);
        }
        if earned > 0 || r.blocks > 0 || r.fouls > 0 || r.rushing != 0 || r.passing != 0 || r.turns_played > 0 {
            w.start_element(Self::XML_TAG_STATISTICS, &[]);
            if r.blocks > 0 { w.add_value_element(Self::XML_TAG_BLOCKS, &r.blocks.to_string()); }
            if r.fouls > 0 { w.add_value_element(Self::XML_TAG_FOULS, &r.fouls.to_string()); }
            if r.rushing != 0 { w.add_value_element(Self::XML_TAG_RUSHING, &r.rushing.to_string()); }
            if r.passing != 0 { w.add_value_element(Self::XML_TAG_PASSING, &r.passing.to_string()); }
            if r.turns_played > 0 { w.add_value_element(Self::XML_TAG_TURNS_PLAYED, &r.turns_played.to_string()); }
            w.end_element(Self::XML_TAG_STATISTICS);
        }
        for injury in [r.serious_injury, r.serious_injury_decay].into_iter().flatten() {
            if let Some(name) = ffb_model::factory::serious_injury_factory::name_of_kind_in(rules, injury) {
                w.add_value_element(Self::XML_TAG_INJURY, &name);
            }
        }
        if !r.gained_hatred.is_empty() {
            w.start_element(Self::XML_TAG_GAINED_HATRED, &[]);
            for keyword in &r.gained_hatred {
                w.add_value_element(Self::XML_TAG_KEYWORD, &keyword.get_name().to_lowercase());
            }
            w.end_element(Self::XML_TAG_GAINED_HATRED);
        }
        w.end_element(Self::XML_TAG_PLAYER_RESULT);
    }
}

/// Java `PlayerResult.totalEarnedSpps()` (:369-385) through the edition's SppMechanic and the
/// player's team.
fn total_earned_spps(rules: Rules, team: &Team, r: &PlayerResult) -> i32 {
    use ffb_mechanics::spp_mechanic::SppMechanic as Spp;
    fn total(spp: &dyn Spp, team: &Team, r: &PlayerResult) -> i32 {
        r.player_awards * spp.mvp_spp()
            + r.touchdowns * spp.touchdown_spp(team)
            + r.casualties * spp.casualty_spp(team)
            + r.interceptions * spp.interception_spp()
            + r.completions * spp.completion_spp()
            + r.deflections * spp.deflection_spp()
            + r.completions_with_additional_spp * spp.additional_completion_spp()
            + r.casualties_with_additional_spp * spp.additional_casualty_spp()
            + r.catches_with_additional_spp * spp.additional_catch_spp()
            + r.landings * spp.landing_spp()
    }
    match rules {
        Rules::Bb2016 | Rules::Common => total(&ffb_mechanics::bb2016::spp_mechanic::SppMechanic, team, r),
        Rules::Bb2020 => total(&ffb_mechanics::bb2020::spp_mechanic::SppMechanic, team, r),
        Rules::Bb2025 => total(&ffb_mechanics::bb2025::spp_mechanic::SppMechanic, team, r),
    }
}

/// Java `card.getType().getInducementNameSingle()` for a card type name (bb2016 / bb2020 cards).
fn card_inducement_name_single(card_type: &str) -> &'static str {
    match card_type {
        "magicItem" => "Magic Item Card",
        "dirtyTrick" => "Dirty Trick Card",
        _ => "",
    }
}

/// The part of `UtilXml` over a JDK TransformerHandler that FumbblResult uses.
struct XmlWriter {
    out: String,
    indent: bool,
    depth: usize,
    /// An element opened but not yet given content: closed as `<tag/>` if nothing follows.
    open_pending: bool,
    /// Whether the current element got text (its end tag then stays on the line).
    had_text: bool,
}

impl XmlWriter {
    fn new(indent: bool) -> Self {
        Self { out: String::from("<?xml version=\"1.0\" encoding=\"UTF-8\"?>"), indent, depth: 0, open_pending: false, had_text: false }
    }

    fn newline(&mut self) {
        if self.indent {
            self.out.push('\n');
            for _ in 0..self.depth {
                self.out.push_str("    ");
            }
        }
    }

    fn close_pending(&mut self) {
        if self.open_pending {
            self.out.push('>');
            self.open_pending = false;
        }
    }

    fn start_element(&mut self, name: &str, attributes: &[(&str, String)]) {
        self.close_pending();
        self.newline();
        self.out.push('<');
        self.out.push_str(name);
        for (key, value) in attributes {
            self.out.push(' ');
            self.out.push_str(key);
            self.out.push_str("=\"");
            self.out.push_str(&escape(value, true));
            self.out.push('"');
        }
        self.open_pending = true;
        self.had_text = false;
        self.depth += 1;
    }

    fn end_element(&mut self, name: &str) {
        self.depth -= 1;
        if self.open_pending {
            self.out.push_str("/>");
            self.open_pending = false;
        } else {
            if !self.had_text {
                self.newline();
            }
            self.out.push_str("</");
            self.out.push_str(name);
            self.out.push('>');
        }
        self.had_text = false;
    }

    fn add_empty_element(&mut self, name: &str, attributes: &[(&str, String)]) {
        self.start_element(name, attributes);
        self.end_element(name);
    }

    /// `addValueElement`: `addCharacters` writes nothing for an empty value.
    fn add_value_element(&mut self, name: &str, value: &str) {
        self.start_element(name, &[]);
        if !value.is_empty() {
            self.close_pending();
            self.out.push_str(&escape(value, false));
            self.had_text = true;
        }
        self.end_element(name);
    }

    fn finish(self) -> String {
        self.out
    }
}

fn escape(s: &str, attribute: bool) -> String {
    let mut out = String::with_capacity(s.len());
    for c in s.chars() {
        match c {
            '&' => out.push_str("&amp;"),
            '<' => out.push_str("&lt;"),
            '>' => out.push_str("&gt;"),
            '"' if attribute => out.push_str("&quot;"),
            _ => out.push(c),
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    fn game() -> Game {
        use ffb_model::model::player::Player;
        let team = |id: &str, p: &str| {
            let mut t = Team::default();
            t.id = id.into();
            t.players.push(Player { id: p.into(), name: format!("{p} name"), position_id: "pos".into(), ..Default::default() });
            t
        };
        let mut g = Game::new(team("th", "h1"), team("ta", "a1"), Rules::Bb2025);
        g.id = 77;
        g.half = 2;
        g
    }

    /// Java addToXml (:134-152, :158-232, :330-440) over an all-default game: the replay id and
    /// halves, each team's score / conceded / stalled, no penaltyScore (-1), casualties
    /// suffered, no inducement list, a player result with defecting only.
    #[test]
    fn a_plain_game_writes_both_team_results_and_their_players() {
        let g = game();
        let xml = FumbblResult::new(Some(&g)).to_xml(false);
        assert!(xml.starts_with("<?xml version=\"1.0\" encoding=\"UTF-8\"?><gameResult replayId=\"77\" halves=\"2\">"), "{xml}");
        assert!(xml.contains("<teamResult teamId=\"th\"><score>0</score><conceded>false</conceded><stalled>false</stalled>\
<casualtiesSuffered badlyHurt=\"0\" seriousInjury=\"0\" rip=\"0\"/><playerResultList>\
<playerResult playerId=\"h1\" playerType=\"Regular\" gender=\"male\" name=\"h1 name\" positionId=\"pos\">\
<defecting>false</defecting></playerResult></playerResultList></teamResult>"), "{xml}");
        assert!(!xml.contains("penaltyScore"));
        assert!(xml.ends_with("</teamResult></gameResult>"));
        assert_eq!(FumbblResult::new(None).to_xml(false), "<?xml version=\"1.0\" encoding=\"UTF-8\"?>");
    }

    /// Java :168-178 and :350-419: a concession writes concededLegally; spectators write fame;
    /// earned SPPs open starPlayerPoints with the non-zero counts and the statistics block;
    /// names are escaped.
    #[test]
    fn concession_spp_and_statistics_are_written_when_present() {
        let mut g = game();
        g.conceded_legally = true;
        g.game_result.home.conceded = true;
        g.game_result.home.spectators = 12000;
        g.game_result.home.fame = 1;
        g.game_result.home.penalty_score = 3;
        g.team_home.players[0].name = "A & B".into();
        let r = g.game_result.home.player_result_mut("h1");
        r.touchdowns = 2;
        r.blocks = 4;
        r.current_spps = 5;
        let xml = FumbblResult::new(Some(&g)).to_xml(false);
        assert!(xml.contains("<conceded>true</conceded><concededLegally>true</concededLegally><stalled>false</stalled>\
<penaltyScore>3</penaltyScore><spectators>12000</spectators><fame>1</fame>"), "{xml}");
        assert!(xml.contains("name=\"A &amp; B\""), "{xml}");
        assert!(xml.contains("<starPlayerPoints current=\"5\" earned=\"6\"><touchdowns>2</touchdowns></starPlayerPoints>\
<statistics><blocks>4</blocks></statistics>"), "{xml}");
    }

    /// Java :248-311: a star player and a mercenary (with the skill added on top of its position,
    /// Loner not counted) open the inducement list.
    #[test]
    fn star_players_and_mercenaries_go_to_the_inducement_list() {
        use ffb_model::enums::SkillId;
        use ffb_model::model::skill_def::SkillWithValue;
        let mut g = game();
        g.team_home.players.push(Player { id: "s1".into(), name: "Star".into(), position_id: "star.x".into(),
            player_type: PlayerType::Star, ..Default::default() });
        g.team_home.players.push(Player { id: "m1".into(), name: "Merc".into(), position_id: "pos".into(),
            player_type: PlayerType::Mercenary,
            starting_skills: vec![SkillWithValue::new(SkillId::Block)],
            extra_skills: vec![SkillWithValue::new(SkillId::Loner), SkillWithValue::new(SkillId::Dodge)],
            ..Default::default() });
        let xml = FumbblResult::new(Some(&g)).to_xml(false);
        assert!(xml.contains("<inducementList><starPlayer name=\"Star\" positionId=\"star.x\" playerId=\"s1\"/>\
<mercenary name=\"Merc\" positionId=\"pos\" playerId=\"m1\" addedSkill=\"Dodge\"/></inducementList>"), "{xml}");
    }

    /// `toXml(true)` (FumbblRequestUploadResults :59) writes one element per line; the content
    /// is the same document.
    #[test]
    fn the_indented_form_carries_the_same_content() {
        let g = game();
        let flat = FumbblResult::new(Some(&g)).to_xml(false);
        let indented = FumbblResult::new(Some(&g)).to_xml(true);
        assert!(indented.contains("\n    <teamResult teamId=\"th\">\n        <score>0</score>"), "{indented}");
        let squeezed: String = indented.lines().map(|l| l.trim()).collect();
        assert_eq!(squeezed, flat);
    }
}
