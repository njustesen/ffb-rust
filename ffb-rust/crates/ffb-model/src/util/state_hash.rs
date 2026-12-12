use crate::model::game::Game;
use crate::enums::{
    PS_STANDING, PS_MOVING, PS_PRONE, PS_STUNNED,
    PS_KNOCKED_OUT, PS_BADLY_HURT, PS_SERIOUS_INJURY, PS_RIP,
};

/// FNV-1a 64-bit hash — matches Java's ParityRunner.fnv1a64().
pub fn fnv1a64(data: &[u8]) -> u64 {
    let mut hash: u64 = 0xcbf29ce484222325;
    for &b in data {
        hash ^= b as u64;
        hash = hash.wrapping_mul(1_099_511_628_211);
    }
    hash
}

/// The raw canonical state string before hashing (for diagnostics/testing).
pub fn state_string(game: &Game) -> String {
    let half = game.half.max(1);
    let turn_home = game.turn_data_home.turn_nr;
    let turn_away = game.turn_data_away.turn_nr;
    let active = if game.home_playing { "home" } else { "away" };
    let score_home = game.game_result.home.score;
    let score_away = game.game_result.away.score;

    let fm = &game.field_model;
    // ParityRunner.stateHash: -1,-1 without a ball square, and the ball-in-play flag as it is
    // (`fm.isBallInPlay()`) either way -- e.g. in play with no square while a touchback waits.
    let (bx, by) = match fm.ball_coordinate {
        Some(c) => (c.x as i32, c.y as i32),
        None => (-1, -1),
    };
    let in_play = fm.ball_in_play;

    let mut player_parts: Vec<String> = Vec::new();
    collect_player_parts(game, &mut player_parts, true);
    collect_player_parts(game, &mut player_parts, false);
    player_parts.sort();

    let mut s = String::with_capacity(256);
    s.push('h');
    s.push_str(&half.to_string());
    s.push('t');
    s.push_str(&turn_home.to_string());
    s.push_str(&turn_away.to_string());
    s.push('a');
    s.push_str(active);
    s.push('s');
    s.push_str(&score_home.to_string());
    s.push(',');
    s.push_str(&score_away.to_string());
    s.push_str(" b");
    s.push_str(&bx.to_string());
    s.push(',');
    s.push_str(&by.to_string());
    s.push(',');
    s.push_str(if in_play { "true" } else { "false" });
    // Per-team once-per-turn flags, home then away, as 0/1 in a fixed order: blitz, foul, hand-over,
    // pass. The hash encoded no turn state at all, so a team that consumed (or failed to consume) an
    // action still hashed identically — a Foul Appearance failure that skipped the dispatch setting
    // `blitz_used` let a team blitz twice, and that was caught only INDIRECTLY, because the flag
    // happened to change which actions the agent was offered next.
    //
    // The other TurnData flags and counters are in the ` td` part (`turn_data_part`). Must stay
    // byte-identical with `ParityRunner.stateString`/`stateHash`.
    let flags = |td: &crate::model::turn_data::TurnData| {
        format!("{}{}{}{}",
            td.blitz_used as u8, td.foul_used as u8, td.hand_over_used as u8, td.pass_used as u8)
    };
    s.push_str(" f");
    s.push_str(&flags(&game.turn_data_home));
    s.push(',');
    s.push_str(&flags(&game.turn_data_away));
    // Team re-rolls remaining. A re-roll wrongly consumed (or wrongly kept) changed no compared
    // field, so the two engines could disagree about a team's re-roll pool indefinitely; it only
    // ever surfaced if the difference later changed a die. Java: `TurnData.getReRolls()`.
    s.push_str(" r");
    s.push_str(&game.turn_data_home.rerolls.to_string());
    s.push(',');
    s.push_str(&game.turn_data_away.rerolls.to_string());
    // §Q1.3: apothecaries left (home,away) and the bomb square + moving flag. Must stay
    // byte-identical with `ParityRunner.stateString`/`stateHash` + `bombPart`.
    s.push_str(" o");
    s.push_str(&game.turn_data_home.apothecaries.to_string());
    s.push(',');
    s.push_str(&game.turn_data_away.apothecaries.to_string());
    // FINISH_BACKLOG R2.1a: the rest of each team's TurnData. Must match ParityRunner.turnDataPart.
    s.push_str(" td");
    s.push_str(&turn_data_part(&game.turn_data_home));
    s.push(',');
    s.push_str(&turn_data_part(&game.turn_data_away));
    // R2.1b: each team's TeamResult. Must match ParityRunner.teamResultPart.
    s.push_str(" tr");
    s.push_str(&team_result_part(&game.game_result.home));
    s.push(',');
    s.push_str(&team_result_part(&game.game_result.away));
    // R2.1d: cards, star players, prayers. Must match ParityRunner.cardPart.
    s.push_str(" ic");
    s.push_str(&card_part(&game.turn_data_home.inducement_set));
    s.push(',');
    s.push_str(&card_part(&game.turn_data_away.inducement_set));
    // R2.1e: Game fields. Must match ParityRunner.gamePart.
    s.push_str(" g");
    s.push_str(&game_part(game));
    // R2.1f: the rest of the ActingPlayer. Must match ParityRunner.actingRestPart.
    s.push_str(" aq");
    s.push_str(&acting_rest_part(game));
    // R2.1g1: FieldModel rules state. Must match ParityRunner.fieldModelPart.
    s.push_str(" fm");
    s.push_str(&field_model_part(game));
    // R2.1g2: FieldModel markers. Must match ParityRunner.fieldMarkersPart.
    s.push_str(" fx");
    s.push_str(&field_markers_part(&game.field_model));
    s.push_str(" k");
    match game.field_model.bomb_coordinate {
        None => s.push('-'),
        Some(c) => s.push_str(&format!("{},{},{}", c.x, c.y, if game.field_model.bomb_moving { "true" } else { "false" })),
    }
    // §Q2.8: each team's turn InducementSet -- `name:value:uses` sorted by name, `;`-joined, `-`
    // when empty. Bought inducements (and their uses) changed no compared field. Must stay
    // byte-identical with `ParityRunner.inducementPart`.
    s.push_str(" i");
    s.push_str(&inducement_part(&game.turn_data_home.inducement_set));
    s.push(',');
    s.push_str(&inducement_part(&game.turn_data_away.inducement_set));
    // Acting player: WHO is activated and how much movement it has spent, as `h03,2` (the same
    // h/a index the player parts use, since raw ids differ between the engines) or `-` when nobody
    // is activated. The hash carried no activation state at all, so an engine could hold a
    // different player active, or a different MA spend, with no compared field moving.
    // Must stay byte-identical with `ParityRunner.actingPlayerPart`.
    s.push_str(" ap");
    s.push_str(&acting_player_part(game));
    // Weather. Nothing compared it, yet it gates real rules — Sweltering Heat faints players at
    // drive end, a Blizzard puts Long Pass and Long Bomb out of range (an actual bug fixed earlier
    // in this project's history). Uses the display name, which both engines already spell the same
    // way (`Weather.getName()` / `Weather::name()`).
    s.push_str(" w");
    s.push_str(game.field_model.weather.name());
    // Turn mode. The hash recorded whose turn it was but never WHICH KIND of turn — a Blitz!, a
    // Quick Snap, a Pass Block window and a regular turn all hashed alike, though they route
    // through different step sequences and allow different actions. Both engines already emit the
    // same camelCase names ("regular", "perfectDefence", ...) across all 32 constants.
    s.push_str(" tm");
    s.push_str(game.turn_mode.name());
    s.push_str(" p");
    for (i, part) in player_parts.iter().enumerate() {
        if i > 0 {
            s.push('|');
        }
        s.push_str(part);
    }
    s
}

/// Canonical state string + FNV-1a hash.
///
/// Format (must match Java's ParityRunner.stateHash()):
/// `h{half}t{turnHome}{turnAway}a{active}s{home},{away} b{bx},{by},{inPlay} p{parts...}`
pub fn state_hash(game: &Game) -> String {
    let s = state_string(game);
    let hash = fnv1a64(s.as_bytes());
    format!("{hash:016x}")
}

fn collect_player_parts(game: &Game, out: &mut Vec<String>, home: bool) {
    let team = if home { &game.team_home } else { &game.team_away };
    let fm = &game.field_model;
    let prefix = if home { "h" } else { "a" };

    // EVERY player on the roster, sorted by squad number. The hash used to stop at the first
    // 11, so a squad's 12th-16th players (snotling, goblin, halfling, underworld, ... field up
    // to 16) were invisible to parity: in the cross sweep a snotling lineman stood on (15,3) in
    // Rust and (14,4) in Java for a whole drive with every hash green, until a Black Orc's
    // reachable squares differed (black_orc vs snotling bb2020 seed 1, BACKLOG §I.2). Must stay
    // byte-identical with `ParityRunner.addPlayersFromTeam`.
    let mut players: Vec<_> = team.players.iter().collect();
    players.sort_by_key(|p| p.nr);

    for (i, player) in players.iter().enumerate() {
        let coord = fm.player_coordinate(&player.id);
        let (x, y) = match coord {
            Some(c) if c.x >= 0 && c.x <= 25 && c.y >= 0 && c.y <= 14 => {
                (c.x as i32, c.y as i32)
            }
            _ => (-1, -1),
        };
        let state_str = match fm.player_state(&player.id) {
            None => "Reserve",
            Some(ps) => player_state_str(ps.base()),
        };
        // Effective stats, i.e. base PLUS temporary modifiers. Only positions and a state label
        // were compared, so a wrong stat modifier was invisible until it happened to change a die —
        // e.g. the Dodgy Snack -MA/-AV enhancement outliving its drive left a player permanently
        // AV-1, and only surfaced when its armour broke on a roll Java's AV survived.
        // Must stay byte-identical with `ParityRunner.addPlayersFromTeam`.
        // Trailing ACTIVE bit: the hash was blind to it, and it decides whether a player can be
        // activated at all — several re-activation/lost-deactivation bugs stayed invisible for
        // whole games (a thrown player re-acting, a bomb catcher retired for the half). Must stay
        // byte-identical with `ParityRunner.addPlayersFromTeam`.
        let active_bit = fm.player_state(&player.id).map(|s| s.is_active() as u8).unwrap_or(0);
        // §Q1.3: the full PlayerState id (every flag -- rooted, confused, hypnotised, used Pro, ...
        // -- and the exact off-pitch state, which the label folds into "Reserve") and the effective
        // PA. Must stay byte-identical with `ParityRunner.addPlayersFromTeam`.
        let ps_id = fm.player_state(&player.id).map(|s| s.id()).unwrap_or(0);
        // §Q1.3: game-result counters td/cmp/cas/int/defl/land/blk/foul/rush/pass/awards; a missing
        // result reads as zeros (Java creates a zero result on read).
        let team_result = if home { &game.game_result.home } else { &game.game_result.away };
        let res = match team_result.player_result(&player.id) {
            None => "0/0/0/0/0/0/0/0/0/0/0".to_string(),
            Some(r) => format!("{}/{}/{}/{}/{}/{}/{}/{}/{}/{}/{}",
                r.touchdowns, r.completions, r.casualties, r.interceptions, r.deflections,
                r.landings, r.blocks, r.fouls, r.rushing, r.passing, r.player_awards),
        };
        // §Q1.3: number of temporarily granted skills (`,t<N>` at the end of the part).
        let temp_skills = player.temporary_skills.len();
        // R2.1c: the rest of the PlayerResult (`,r` part), as ParityRunner.addPlayersFromTeam.
        // sendToBoxByPlayerId is left out: player ids differ between the engines.
        let more = match team_result.player_result(&player.id) {
            None => "0/0/-/-/-/0/0/0/0".to_string(),
            Some(r) => {
                let si = |k: Option<crate::enums::SeriousInjuryKind>| {
                    crate::factory::serious_injury_factory::kind_to_json(game.rules, k).ok()
                        .and_then(|v| v.as_str().map(|s| s.to_string())).unwrap_or_else(|| "-".to_string())
                };
                format!("{}/{}/{}/{}/{}/{}/{}/{}/{}", r.turns_played, r.current_spps, si(r.serious_injury),
                    si(r.serious_injury_decay), r.send_to_box_reason.map(|s| s.name()).unwrap_or("-"),
                    r.send_to_box_turn, r.send_to_box_half, r.defecting as u8, r.has_used_secret_weapon as u8)
            }
        };
        out.push(format!("{prefix}{i:02}:{x},{y},{state_str},{}/{}/{}/{},{},{},{},{res},t{temp_skills},r{more},k{}",
            player.movement_with_modifiers(),
            player.strength_with_modifiers(),
            player.agility_with_modifiers(),
            player.armour_with_modifiers(),
            active_bit,
            ps_id,
            player.passing_with_modifiers(),
            player_skill_part(game, player)));
    }
}

/// `h03,2` — the acting player's index in the same ordering `collect_player_parts` uses (sorted by
/// squad number, the whole roster) plus its spent movement; `-` when no player is activated.
fn acting_player_part(game: &Game) -> String {
    let pid = match game.acting_player.player_id.as_deref() {
        Some(id) if !id.is_empty() => id,
        _ => return "-".to_string(),
    };
    for (home, prefix) in [(true, "h"), (false, "a")] {
        let team = if home { &game.team_home } else { &game.team_away };
        let mut players: Vec<_> = team.players.iter().collect();
        players.sort_by_key(|p| p.nr);
        if let Some(i) = players.iter().position(|p| p.id == pid) {
            return format!("{prefix}{i:02},{}{}", game.acting_player.current_move, acting_detail(game));
        }
    }
    // Activated but on neither roster — report the move alone rather than silently claiming
    // nobody is acting.
    format!("?,{}{}", game.acting_player.current_move, acting_detail(game))
}

/// FINISH_BACKLOG R2.1a: `ttm ktm bomb secureTheBall punt reRollUsed coachBanned turnStarted
/// firstTurnAfterKickoff` as bits, then `:singleUse:brilliantCoaching:pumpUpTheCrowd:showStar:
/// wandering:plagueDoctors:leader`. Byte-identical with `ParityRunner.turnDataPart`.
fn turn_data_part(td: &crate::model::turn_data::TurnData) -> String {
    let bits: String = [td.ttm_used, td.ktm_used, td.bomb_used, td.secure_the_ball_used, td.punt_used,
        td.reroll_used, td.coach_banned, td.turn_started, td.first_turn_after_kickoff]
        .iter().map(|b| if *b { '1' } else { '0' }).collect();
    format!("{}:{}:{}:{}:{}:{}:{}:{}", bits, td.single_use_rerolls, td.rerolls_brilliant_coaching_one_drive,
        td.rerolls_pump_up_the_crowd_one_drive, td.reroll_show_star_one_drive, td.wandering_apothecaries,
        td.plague_doctors, td.leader_state.name())
}

/// R2.1e: `h03` / `a11` -- the index the player parts use; `-` for none, `?` for an unknown id.
/// Byte-identical with `ParityRunner.playerIndex`.
fn player_index(game: &Game, pid: Option<&str>) -> String {
    let pid = match pid {
        Some(id) if !id.is_empty() => id,
        _ => return "-".to_string(),
    };
    for (home, prefix) in [(true, "h"), (false, "a")] {
        let team = if home { &game.team_home } else { &game.team_away };
        let mut players: Vec<_> = team.players.iter().collect();
        players.sort_by_key(|p| p.nr);
        if let Some(i) = players.iter().position(|p| p.id == pid) {
            return format!("{prefix}{i:02}");
        }
    }
    "?".to_string()
}

/// FINISH_BACKLOG R2.1e: pass coordinate, defender index / action, thrower index / action, last turn
/// mode, then the homeFirstOffense setupOffense concededLegally timeoutPossible timeoutEnforced bits.
/// Byte-identical with `ParityRunner.gamePart`.
fn game_part(game: &Game) -> String {
    let b = |v: bool| if v { '1' } else { '0' };
    format!("{}/{}/{}/{}/{}/{}/{}{}{}{}{}",
        game.pass_coordinate.map(|c| format!("{},{}", c.x, c.y)).unwrap_or_else(|| "-".to_string()),
        player_index(game, game.defender_id.as_deref()),
        game.defender_action.map(|a| a.name()).unwrap_or("-"),
        player_index(game, game.thrower_id.as_deref()),
        game.thrower_action.map(|a| a.name()).unwrap_or("-"),
        game.last_turn_mode.map(|t| t.name()).unwrap_or("-"),
        b(game.home_first_offense), b(game.setup_offense), b(game.conceded_legally),
        b(game.timeout_possible), b(game.timeout_enforced))
}

/// FINISH_BACKLOG R2.1h: a player's permanent skills (Java getSkills, duplicates kept), used skills,
/// lasting injuries, recovering injury and enhancement sources (the union `has_active_enhancement`
/// reads), each by Java name, sorted, `;`-joined (`-` when empty), `/`-joined.
/// Byte-identical with `ParityRunner.playerSkillPart`.
fn player_skill_part(game: &Game, player: &crate::model::player::Player) -> String {
    use crate::factory::skill_factory::SkillFactory;
    let skill = |id: &crate::enums::SkillId| SkillFactory::name_in(game.rules, *id).unwrap_or("?").to_string();
    let si = |k: Option<crate::enums::SeriousInjuryKind>| {
        crate::factory::serious_injury_factory::kind_to_json(game.rules, k).ok()
            .and_then(|v| v.as_str().map(|s| s.to_string()))
    };
    let mut sources: Vec<String> = Vec::new();
    for s in player.temporary_modifiers_map.iter().map(|(s, _)| s)
        .chain(player.temporary_properties_map.iter().map(|(s, _)| s))
        .chain(player.temporary_skills_map.iter().map(|(s, _)| s))
        .chain(player.temporary_stat_mods.iter().map(|(s, ..)| s))
        .chain(player.temporary_skill_sources.iter().map(|(s, _)| s))
        .chain(player.temporary_properties.iter().map(|(s, _)| s))
    {
        if !sources.contains(s) {
            sources.push(s.clone());
        }
    }
    format!("{}/{}/{}/{}/{}",
        sorted_or_dash(player.get_skills().iter().map(skill).collect()),
        // Java reads RosterPlayer.usedSkills; a ZappedPlayer is no RosterPlayer, so empty.
        if player.zapped { "-".to_string() } else { sorted_or_dash(player.used_skills.iter().map(skill).collect()) },
        sorted_or_dash(player.lasting_injuries.iter().map(|k| si(*k).unwrap_or_else(|| "null".to_string())).collect()),
        si(player.recovering_injury).unwrap_or_else(|| "-".to_string()),
        sorted_or_dash(sources))
}

/// `;`-joined after sorting, `-` when empty.
fn sorted_or_dash(mut v: Vec<String>) -> String {
    v.sort();
    if v.is_empty() { "-".to_string() } else { v.join(";") }
}

/// FINISH_BACKLOG R2.1g1: FieldModel rules state, `/`-joined: ballMoving outOfBounds bits; trap doors,
/// multi-block target indices, multi-block target squares, Trickster-blocked squares (each sorted,
/// `;`-joined, `-` when empty); chomped as `chomper>chompee,chompee` (non-empty lists, chompees in
/// list order, sorted by entry); per player with any, `index:cards+.../effects+...`.
/// Byte-identical with `ParityRunner.fieldModelPart`.
fn field_model_part(game: &Game) -> String {
    let fm = &game.field_model;
    let xy = |c: &crate::types::FieldCoordinate| format!("{},{}", c.x, c.y);
    let chomp: Vec<String> = fm.chomped.iter().filter(|(_, v)| !v.is_empty())
        .map(|(k, v)| format!("{}>{}", player_index(game, Some(k)),
            v.iter().map(|id| player_index(game, Some(id))).collect::<Vec<_>>().join(",")))
        .collect();
    let mut per_player = Vec::new();
    for team in [&game.team_home, &game.team_away] {
        for p in &team.players {
            let mut cards: Vec<&str> = fm.player_cards.get(&p.id).map(|v| v.iter().map(|c| c.name.as_str()).collect())
                .unwrap_or_default();
            cards.sort();
            let mut effects: Vec<&str> = fm.card_effects.get(&p.id).map(|s| s.iter().map(|e| e.name()).collect())
                .unwrap_or_default();
            effects.sort();
            if !cards.is_empty() || !effects.is_empty() {
                per_player.push(format!("{}:{}/{}", player_index(game, Some(&p.id)), cards.join("+"), effects.join("+")));
            }
        }
    }
    format!("{}{}/{}/{}/{}/{}/{}/{}",
        fm.ball_moving as u8, fm.out_of_bounds as u8,
        sorted_or_dash(fm.trap_doors.iter().map(xy).collect()),
        sorted_or_dash(fm.multi_block_targets.iter().map(|id| player_index(game, Some(id))).collect()),
        sorted_or_dash(fm.multi_block_target_coordinates.iter().map(xy).collect()),
        sorted_or_dash(fm.blocked_for_trickster_coordinates.iter().map(xy).collect()),
        sorted_or_dash(chomp),
        sorted_or_dash(per_player))
}

/// FINISH_BACKLOG R2.1g2: the FieldModel markers the client draws, `/`-joined, each list sorted and
/// `;`-joined (`-` when empty): move squares `x,y:dodge:gfi`, pushback squares
/// `x,y:Direction:selected locked homeChoice bits`, track numbers `x,y:n`, dice decorations
/// `x,y:nrOfDice:BLOCKKIND`. Byte-identical with `ParityRunner.fieldMarkersPart`.
fn field_markers_part(fm: &crate::model::field_model::FieldModel) -> String {
    let xy = |c: Option<&crate::types::FieldCoordinate>| c.map(|c| format!("{},{}", c.x, c.y)).unwrap_or_else(|| "-".to_string());
    format!("{}/{}/{}/{}",
        sorted_or_dash(fm.move_squares.values()
            .map(|m| format!("{}:{}:{}", xy(Some(&m.coordinate)), m.minimum_roll_dodge, m.minimum_roll_gfi)).collect()),
        sorted_or_dash(fm.pushback_squares.iter()
            .map(|p| format!("{}:{}:{}{}{}", xy(Some(&p.coordinate)), p.direction.name(),
                p.selected as u8, p.locked as u8, p.home_choice as u8)).collect()),
        sorted_or_dash(fm.track_numbers.iter()
            .map(|t| format!("{}:{}", xy(t.coordinate.as_ref()), t.number)).collect()),
        sorted_or_dash(fm.dice_decorations.iter()
            .map(|d| format!("{}:{}:{}", xy(d.coordinate.as_ref()), d.nr_of_dice,
                d.block_kind.map(|k| format!("{k:?}")).unwrap_or_else(|| "-".to_string()))).collect()))
}

/// FINISH_BACKLOG R2.1f: the ActingPlayer fields `acting_detail` leaves out, emitted whether or not
/// a player is activated: strength, then the dodging hasJumped wasProne heldInPlace mustCompleteAction
/// fellFromRush forgone fumblerooskiePending jumpsWithoutModifiers bits, the old PlayerState id (`-`
/// for none) and the used skills by Java name, sorted and `;`-joined (`-` when empty), `/`-joined.
/// (hasTriggeredEffect has no Java getter.) Byte-identical with `ParityRunner.actingRestPart`.
fn acting_rest_part(game: &Game) -> String {
    let ap = &game.acting_player;
    let bits: String = [ap.dodging, ap.has_jumped, ap.was_prone, ap.held_in_place, ap.must_complete_action,
        ap.fell_from_rush, ap.forgone, ap.fumblerooskie_pending, ap.jumps_without_modifiers]
        .iter().map(|b| if *b { '1' } else { '0' }).collect();
    let mut skills: Vec<&str> = ap.used_skills.iter()
        .map(|id| crate::factory::skill_factory::SkillFactory::name_in(game.rules, *id).unwrap_or("?"))
        .collect();
    skills.sort();
    format!("{}/{}/{}/{}", ap.strength, bits,
        ap.old_player_state.map(|s| s.id().to_string()).unwrap_or_else(|| "-".to_string()),
        if skills.is_empty() { "-".to_string() } else { skills.join(";") })
}

/// FINISH_BACKLOG R2.1d: available / active / deactivated cards, star position ids, prayers, each
/// sorted and `;`-joined (`-` when empty), `/`-joined. Byte-identical with `ParityRunner.cardPart`.
fn card_part(set: &crate::model::inducement_set::InducementSet) -> String {
    let join = |mut v: Vec<&str>| { v.sort(); if v.is_empty() { "-".to_string() } else { v.join(";") } };
    format!("{}/{}/{}/{}/{}", join(set.get_available_cards()), join(set.get_active_cards()),
        join(set.get_deactivated_cards()), join(set.get_star_player_position_ids()), join(set.get_prayers()))
}

/// FINISH_BACKLOG R2.1b: a team's TeamResult, `:`-joined in `ParityRunner.teamResultPart`'s order.
fn team_result_part(tr: &crate::model::game_result::TeamResult) -> String {
    [tr.score, tr.fame, tr.spectators, tr.winnings, tr.fan_factor_modifier, tr.dedicated_fans_modifier,
        tr.fan_factor, tr.conceded as i32, tr.stalled as i32, tr.raised_dead, tr.team_value,
        tr.petty_cash_from_tv_diff, tr.penalty_score, tr.petty_cash_transferred, tr.petty_cash_used,
        tr.spiralling_expenses, tr.badly_hurt_suffered, tr.serious_injury_suffered, tr.rip_suffered,
        tr.treasury_spent_on_inducements]
        .iter().map(|v| v.to_string()).collect::<Vec<_>>().join(":")
}

/// §Q2.8: `name:value:uses;...` of an InducementSet, sorted by name; `-` when empty.
fn inducement_part(set: &crate::model::inducement_set::InducementSet) -> String {
    let mut parts: Vec<String> = set.get_inducements().iter()
        .map(|i| format!("{}:{}:{}", i.type_id, i.value, i.uses))
        .collect();
    if parts.is_empty() {
        return "-".to_string();
    }
    parts.sort();
    parts.join(";")
}

/// §Q1.3: `,<action>,<flags>` — the declared PlayerAction name (or `-`) and ten activation flags as
/// 0/1: blocked, passed, fouled, moved, fed, goingForIt, standingUp, bloodLust, animosity, jumping.
/// Must stay byte-identical with `ParityRunner.actingDetail`.
fn acting_detail(game: &Game) -> String {
    let ap = &game.acting_player;
    let flags = [ap.has_blocked, ap.has_passed, ap.has_fouled, ap.has_moved, ap.has_fed,
        ap.goes_for_it, ap.standing_up, ap.suffering_blood_lust, ap.suffering_animosity, ap.jumping];
    let mut s = String::from(",");
    s.push_str(ap.player_action.map(|a| a.name()).unwrap_or("-"));
    s.push(',');
    for f in flags { s.push(if f { '1' } else { '0' }); }
    s
}

fn player_state_str(base: u32) -> &'static str {
    match base {
        b if b == PS_STANDING => "Standing",
        b if b == PS_MOVING   => "Moving",
        b if b == PS_PRONE    => "Prone",
        b if b == PS_STUNNED  => "Stunned",
        b if b == PS_KNOCKED_OUT    => "Ko",
        // The three casualty states used to collapse to one "Injured" label, so the compared hash
        // could not tell a DEAD player from a bruised one: Rust could kill a player where Java
        // merely badly-hurt it and every matchup stayed green. The coverage sweep made the risk
        // concrete — 990 deaths per 8,700 games that nothing was checking. Must stay in lockstep
        // with `ParityRunner.playerStateStr`.
        b if b == PS_BADLY_HURT     => "Bh",
        b if b == PS_SERIOUS_INJURY => "Si",
        b if b == PS_RIP            => "Rip",
        _ => "Reserve",
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::model::game::Game;
    use crate::model::team::Team;
    use crate::enums::Rules;

    fn empty_team(id: &str) -> Team {
        Team {
            id: id.into(), name: id.into(), race: "Human".into(),
            roster_id: "human".into(), coach: "Coach".into(),
            rerolls: 3, apothecaries: 1, bribes: 0, master_chefs: 0, prayers_to_nuffle: 0, bloodweiser_kegs: 0, riotous_rookies: 0, cheerleaders: 0,
            assistant_coaches: 0, fan_factor: 5, dedicated_fans: 5,
            team_value: 1_000_000, treasury: 0,
            special_rules: vec![], players: vec![],
            vampire_lord: false, roster: None, base_icon_path: None, logo_url: None,
            necromancer: false,
        }
    }

    /// §Q2.8: the turn InducementSets are in the state string, sorted by name, `-` when empty,
    /// and a used inducement changes the hash (ParityRunner.inducementPart, same format).
    /// ParityRunner.stateHash: `b-1,-1,<isBallInPlay>` without a ball square -- the flag is
    /// written as it is (a touchback waits with the ball in play and no square).
    #[test]
    fn the_ball_in_play_flag_is_written_without_a_ball_square() {
        let mut g = crate::model::game::Game::new(Default::default(), Default::default(), crate::enums::Rules::Bb2025);
        g.field_model.ball_coordinate = None;
        g.field_model.ball_in_play = true;
        assert!(state_string(&g).contains(" b-1,-1,true "), "{}", state_string(&g));
        g.field_model.ball_in_play = false;
        assert!(state_string(&g).contains(" b-1,-1,false "));
    }

    #[test]
    fn the_inducement_sets_are_part_of_the_state() {
        use crate::inducement::inducement::Inducement;
        use crate::inducement::usage::Usage;
        let mut g = Game::new(empty_team("home"), empty_team("away"), Rules::Bb2025);
        assert!(state_string(&g).contains(" i-,-"));
        g.turn_data_home.inducement_set.add_inducement(Inducement::new("wizard", 1, vec![Usage::SPELL]));
        g.turn_data_home.inducement_set.add_inducement(Inducement::new("bribes", 2, vec![Usage::AVOID_BAN]));
        assert!(state_string(&g).contains(" ibribes:2:0;wizard:1:0,-"));
        let before = state_hash(&g);
        g.turn_data_home.inducement_set.use_one_of("wizard");
        assert_ne!(state_hash(&g), before);
    }

    /// R2.1a: the rest of each team's TurnData is in the state (`ParityRunner.turnDataPart`, same
    /// format): a Throw Team-Mate spent or a coach banned changes the hash.
    #[test]
    fn the_rest_of_the_turn_data_is_part_of_the_state() {
        let mut g = Game::new(empty_team("home"), empty_team("away"), Rules::Bb2025);
        let td = |g: &Game| state_string(g).split(" td").nth(1).unwrap().split(' ').next().unwrap().to_string();
        let home = td(&g).split(',').next().unwrap().to_string();
        assert_eq!(home.split(':').count(), 8, "{home}");
        assert_eq!(home.split(':').next().unwrap().len(), 9);
        let before = state_hash(&g);
        g.turn_data_home.ttm_used = true;
        assert!(td(&g).starts_with('1'));
        assert_ne!(state_hash(&g), before);
        let before = state_hash(&g);
        g.turn_data_away.coach_banned = true;
        assert_ne!(state_hash(&g), before);
    }

    /// R2.1b: each team's TeamResult is in the state (`ParityRunner.teamResultPart`, 20 values).
    #[test]
    fn the_team_results_are_part_of_the_state() {
        let mut g = Game::new(empty_team("home"), empty_team("away"), Rules::Bb2025);
        let part = state_string(&g).split(" tr").nth(1).unwrap().split(' ').next().unwrap().to_string();
        assert_eq!(part.split(',').next().unwrap().split(':').count(), 20, "{part}");
        let before = state_hash(&g);
        g.game_result.away.badly_hurt_suffered = 1;
        assert_ne!(state_hash(&g), before);
    }

    /// R2.1c: each player part ends with the rest of its PlayerResult (`,r` part, nine values,
    /// zeros and `-` for a player without a result).
    #[test]
    fn the_player_results_are_part_of_the_state() {
        let mut g = Game::new(empty_team("home"), empty_team("away"), Rules::Bb2025);
        g.team_home.players.push(crate::model::player::Player { id: "p1".into(), nr: 1, ..Default::default() });
        assert!(state_string(&g).contains(",r0/0/-/-/-/0/0/0/0"), "{}", state_string(&g));
        let before = state_hash(&g);
        g.game_result.home.player_result_mut("p1").turns_played = 3;
        assert_ne!(state_hash(&g), before);
    }

    /// R2.1d: cards, star players and prayers are in the state (`ParityRunner.cardPart`).
    #[test]
    fn cards_stars_and_prayers_are_part_of_the_state() {
        let mut g = Game::new(empty_team("home"), empty_team("away"), Rules::Bb2025);
        assert!(state_string(&g).contains(" ic-/-/-/-/-,-/-/-/-/-"));
        g.turn_data_home.inducement_set.add_prayer("IRON_MAN");
        g.turn_data_home.inducement_set.add_star_player_position_id("star.b");
        g.turn_data_home.inducement_set.add_star_player_position_id("star.a");
        assert!(state_string(&g).contains(" ic-/-/-/star.a;star.b/IRON_MAN,-/-/-/-/-"), "{}", state_string(&g));
    }

    /// R2.1e: the Game fields are in the state (`ParityRunner.gamePart`), the defender by index.
    #[test]
    fn the_game_fields_are_part_of_the_state() {
        let mut g = Game::new(empty_team("home"), empty_team("away"), Rules::Bb2025);
        g.team_away.players.push(crate::model::player::Player { id: "d".into(), nr: 4, ..Default::default() });
        // A fresh game: Java's Game fields all default false (homeFirstOffense included).
        assert!(state_string(&g).contains(" g-/-/-/-/-/-/00000 "), "{}", state_string(&g));
        g.defender_id = Some("d".into());
        g.pass_coordinate = Some(crate::types::FieldCoordinate::new(3, 7));
        assert!(state_string(&g).contains(" g3,7/a00/"), "{}", state_string(&g));
    }

    /// R2.1f: the rest of the ActingPlayer is in the state (`ParityRunner.actingRestPart`). A fresh
    /// ActingPlayer (ActingPlayer.java:61, fields default 0 / false / null, empty used skills).
    #[test]
    fn the_rest_of_the_acting_player_is_part_of_the_state() {
        use crate::enums::SkillId;
        let mut g = Game::new(empty_team("home"), empty_team("away"), Rules::Bb2025);
        assert!(state_string(&g).contains(" aq0/000000000/-/- "), "{}", state_string(&g));
        g.acting_player.strength = 4;
        g.acting_player.fell_from_rush = true;
        g.acting_player.used_skills.insert(SkillId::Sprint);
        g.acting_player.used_skills.insert(SkillId::Dodge);
        assert!(state_string(&g).contains(" aq4/000001000/-/Dodge;Sprint "), "{}", state_string(&g));
    }

    /// R2.1g1: FieldModel rules state is in the state (`ParityRunner.fieldModelPart`); fresh
    /// FieldModel (FieldModel.java:60-88) is all false / empty.
    #[test]
    fn the_field_model_rules_state_is_part_of_the_state() {
        use crate::enums::CardEffect;
        use crate::types::FieldCoordinate;
        let mut g = Game::new(empty_team("home"), empty_team("away"), Rules::Bb2016);
        g.team_home.players.push(crate::model::player::Player { id: "c".into(), nr: 1, ..Default::default() });
        g.team_away.players.push(crate::model::player::Player { id: "v".into(), nr: 2, ..Default::default() });
        assert!(state_string(&g).contains(" fm00/-/-/-/-/-/- "), "{}", state_string(&g));
        g.field_model.ball_moving = true;
        g.field_model.trap_doors.push(FieldCoordinate::new(5, 1));
        g.field_model.trap_doors.push(FieldCoordinate::new(20, 13));
        g.field_model.chomped.insert("c".into(), vec!["v".into()]);
        g.field_model.chomped.insert("v".into(), vec![]);
        g.field_model.card_effects.entry("v".into()).or_default().insert(CardEffect::Poisoned);
        assert!(state_string(&g).contains(" fm10/20,13;5,1/-/-/-/h00>a00/a00:/Poisoned "), "{}", state_string(&g));
    }

    /// R2.1g2: the client markers are in the state (`ParityRunner.fieldMarkersPart`).
    #[test]
    fn the_field_markers_are_part_of_the_state() {
        use crate::model::block_kind::BlockKind;
        use crate::model::dice_decoration::DiceDecoration;
        use crate::types::FieldCoordinate;
        let mut g = Game::new(empty_team("home"), empty_team("away"), Rules::Bb2025);
        assert!(state_string(&g).contains(" fx-/-/-/- "), "{}", state_string(&g));
        g.field_model.dice_decorations.push(DiceDecoration::new(FieldCoordinate::new(4, 5), 2, BlockKind::STAB));
        assert!(state_string(&g).contains(" fx-/-/-/4,5:2:STAB "), "{}", state_string(&g));
    }

    /// R2.1h: each player part ends with `,k` skills / used / lasting injuries / recovering /
    /// enhancement sources (`ParityRunner.playerSkillPart`).
    #[test]
    fn the_player_skills_are_part_of_the_state() {
        use crate::enums::SkillId;
        let mut g = Game::new(empty_team("home"), empty_team("away"), Rules::Bb2025);
        g.team_home.players.push(crate::model::player::Player { id: "p1".into(), nr: 1, ..Default::default() });
        assert!(state_string(&g).contains(",k-/-/-/-/-"), "{}", state_string(&g));
        g.team_home.players[0].add_skill(SkillId::Dodge);
        g.team_home.players[0].add_skill(SkillId::Block);
        g.team_home.players[0].used_skills.insert(SkillId::Dodge);
        g.team_home.players[0].add_skill_enhancement("Wisdom", &[SkillId::Sprint]);
        assert!(state_string(&g).contains(",kBlock;Dodge/Dodge/-/-/Wisdom"), "{}", state_string(&g));
    }

    /// `ParityRunner.playerSkillPart` reads `RosterPlayer.usedSkills` by reflection and an empty set
    /// for any other Player: a ZappedPlayer (its used skills live on `originalPlayer`, ZappedPlayer
    /// :392-399) shows `-` (FUMBBL 1963882).
    #[test]
    fn a_zapped_player_shows_no_used_skills() {
        use crate::enums::SkillId;
        let mut g = Game::new(empty_team("home"), empty_team("away"), Rules::Bb2025);
        g.team_home.players.push(crate::model::player::Player { id: "p1".into(), nr: 1, ..Default::default() });
        g.team_home.players[0].add_skill(SkillId::Dodge);
        g.team_home.players[0].used_skills.insert(SkillId::Dodge);
        g.team_home.players[0].zapped = true;
        assert!(state_string(&g).contains(",kDodge/-/-/-/-"), "{}", state_string(&g));
    }

    #[test]
    fn hash_is_16_hex_chars() {
        let g = Game::new(empty_team("home"), empty_team("away"), Rules::Bb2020);
        let h = state_hash(&g);
        assert_eq!(h.len(), 16);
        assert!(h.chars().all(|c| c.is_ascii_hexdigit()), "not hex: {h}");
    }

    #[test]
    fn hash_is_deterministic() {
        let g = Game::new(empty_team("home"), empty_team("away"), Rules::Bb2020);
        assert_eq!(state_hash(&g), state_hash(&g));
    }

    #[test]
    fn fnv_empty_is_offset_basis() {
        assert_eq!(fnv1a64(b""), 0xcbf29ce484222325u64);
    }

    #[test]
    fn fnv_known_values() {
        // FNV-1a("a") = 0xe40c292c0cbf29ce ^ ... compute via the algorithm
        assert_ne!(fnv1a64(b"hello"), fnv1a64(b"world"));
        assert_ne!(fnv1a64(b"hello"), fnv1a64(b"hello world"));
    }
    #[test]
    fn same_rules_produce_same_hash() {
        let g1 = Game::new(empty_team("home"), empty_team("away"), Rules::Bb2025);
        let g2 = Game::new(empty_team("home"), empty_team("away"), Rules::Bb2025);
        assert_eq!(state_hash(&g1), state_hash(&g2));
    }
}
