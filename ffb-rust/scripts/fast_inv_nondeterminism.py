#!/usr/bin/env python3
"""F2.7 nondeterminism: every iteration over a HashMap / HashSet in ffb-engine, ffb-model and
ffb-mechanics, outside tests.

    python -I scripts/fast_inv_nondeterminism.py            regenerate docs/fast/nondeterminism.md
    python -I scripts/fast_inv_nondeterminism.py --check    exit 1 on drift or an unclassified site
    python -I scripts/fast_inv_nondeterminism.py --context  print the unclassified sites with code

The script finds the sites; the class of each live site is kept in CLASSES below, keyed by
file, function and expression, so a new site shows up as UNCLASSIFIED and fails `--check`.
Read-only on the source.
"""
import os
import re
import sys

ROOT = os.path.dirname(os.path.dirname(os.path.abspath(__file__)))
OUT = os.path.join(ROOT, "docs", "fast", "nondeterminism.md")
CRATES = ["crates/ffb-engine/src", "crates/ffb-model/src", "crates/ffb-mechanics/src"]

OF = "order-free"
SORT = "ordered by a later sort"
ORDER = "ORDER MAY MATTER"
NOT = "not a hash collection"

# (file below crates/, function, expression) -> (class, reason)
CLASSES = {
}


def _c(cls, why, *keys):
    for k in keys:
        CLASSES[k] = (cls, why)


_AG = "ffb-mechanics/src/bb2025/agility_mechanic.rs"
_FM = "ffb-model/src/model/field_model.rs"
_c(OF, "sum of the modifiers",
   (_AG, "minimum_roll_jump_up", "modifiers.iter()"),
   (_AG, "minimum_roll_dodge", "dodge_modifiers.iter()"),
   (_AG, "minimum_roll_dodge_with_stat", "dodge_modifiers.iter()"),
   (_AG, "minimum_roll_pickup", "pickup_modifiers.iter()"),
   (_AG, "minimum_roll_interception", "interception_modifiers.iter()"),
   (_AG, "minimum_roll_jump", "jump_modifiers.iter()"),
   (_AG, "minimum_roll_catch", "catch_modifiers.iter()"),
   (_AG, "minimum_roll_right_stuff", "right_stuff_modifiers.iter()"),
   (_AG, "minimum_roll", "modifiers.iter()"),
   ("ffb-mechanics/src/bb2025/ttm_mechanic.rs", "modifier_sum", "modifiers.iter()"),
   ("ffb-engine/src/util/agility_modifier_selection_service.rs", "usage_cost", "option.get_skills().iter()"))
_c(OF, "any / all",
   ("ffb-engine/src/agent/heuristic_agent.rs", "act_boardless", ".player_coordinates.iter()"),
   ("ffb-engine/src/step/util_server_steps.rs", "retire_old_acting_player", "game.acting_player.used_skills.iter()"),
   ("ffb-engine/src/step/util_server_steps.rs", "change_player_action_to_none", "game.acting_player.used_skills.iter()"),
   ("ffb-engine/src/util/agility_modifier_selection_service.rs", "remove_redundant_supersets", "other.get_skills().iter()"),
   ("ffb-mechanics/src/bb2025/skill_mechanic.rs", "animosity_exists", "animosity_values(thrower, animosity).iter()"),
   ("ffb-mechanics/src/modifiers/bb2025/go_for_it_modifier_collection.rs", "new", "ctx.teams_with_moles_under_pitch.iter()"),
   ("ffb-model/src/model/acting_player.rs", "has_acted_ignoring_negative_traits", "self.used_skills.iter()"),
   ("ffb-model/src/model/acting_player.rs", "has_acted_ignoring", "self.used_skills.iter()"),
   ("ffb-model/src/model/change/model_change_processor.rs", "java_remove_chomp", "game.field_model.chomped.values()"),
   (_FM, "remove_chomps", "self.chomped.values()"),
   (_FM, "remove_chomp", "self.chomped.values()"),
   (_FM, "remove_single_chomp", "self.chomped.values()"),
   ("ffb-model/src/util/pathfinding/path_finder_with_multi_jump.rs", "is_on_field_set", "coords.iter()"),
   ("ffb-model/src/util/pathfinding/path_finder_with_pass_block_support.rs", "is_on_field_set", "coords.iter()"))
_c(OF, "collected into a HashSet and compared as a set",
   ("ffb-engine/src/util/offered_skill_service.rs", "is_offered_modifier_option", "o.get_skills().iter()"),
   ("ffb-model/src/util/passing.rs", "find_intercept_coordinates", "game.field_model.player_coordinates.iter()"))
_c(OF, "min over integers",
   ("ffb-engine/src/marking/marker_generator.rs", "is_subset_with_duplicates_skill", "sub_counts.iter()"),
   ("ffb-engine/src/marking/marker_generator.rs", "is_subset_with_duplicates_inj", "sub_counts.iter()"))
_c(OF, "per-element update, independent of the others",
   ("ffb-engine/src/step/bb2025/end/step_init_end_game.rs", "execute_step", "game.game_result.home.player_results.values_mut()"),
   ("ffb-engine/src/step/bb2025/end/step_init_end_game.rs", "execute_step", "game.game_result.away.player_results.values_mut()"))
_c(OF, "retain: a filter, the result is the same set",
   ("ffb-model/src/model/player.rs", "reset_used_skills", "self.used_skills.retain()"),
   ("ffb-model/src/model/player.rs", "reset_used_skills_in", "self.used_skills.retain()"),
   ("ffb-model/src/util/passing.rs", "find_intercept_coordinates", "eligible.retain()"),
   ("ffb-model/src/util/pathfinding/path_finder_with_multi_jump.rs", "get_shortest_path_impl", "path_squares.retain()"))
_c(OF, "rebuilt into another hash map",
   (_FM, "transform", ".player_coordinates.iter()"),
   (_FM, "transform", ".move_squares.values()"))
_c(OF, "written into a JSON object; serde_json's Map is a BTreeMap here (no preserve_order feature), so keys come out sorted",
   ("ffb-engine/src/step/mixed/multiblock/step_dauntless_multiple.rs", "step_state_json", "minimum_rolls.iter()"),
   ("ffb-engine/src/step/mixed/multiblock/step_foul_appearance_multiple.rs", "step_state_json", "minimum_rolls.iter()"),
   ("ffb-engine/src/step/step_json.rs", "coordinate_map", "m.iter()"))

_HA = "ffb-engine/src/agent/heuristic_agent.rs"
_PH = "ffb-engine/src/factory/mixed/prayer_handler_factory.rs"
_MX = "ffb-engine/src/step/mixed/"
_MOD = "ffb-mechanics/src/modifiers/"
_PF = "ffb-model/src/factory/prayer_factory.rs"
_IS = "ffb-model/src/model/inducement_set.rs"
_GO = "ffb-model/src/model/game_options.rs"
_SH = "ffb-model/src/util/state_hash.rs"
_PA = "ffb-model/src/util/pathfinding/"
_GS = "for .. in ffb_model::factory::skill_factory::SkillFactory::new().get_skills()"
_GM = "self.collection.get_modifiers().iter()"

_c(OF, "commutative sum (wrapping_add of a per-entry hash)",
   (_HA, "positions_stamp", "for .. in &g.field_model.player_coordinates"))
_c(OF, "counts written into a grid, one cell per entry",
   (_HA, "build_support", "for .. in &g.field_model.player_coordinates"))
_c(SORT, "sorted by a unique key before use",
   (_HA, "canon_players", ".player_coordinates.iter()"),
   (_HA, "handle_activate", "g.field_model.player_coordinates.iter()"),
   (_HA, "build_plans", ".player_coordinates.iter()"),
   (_MX + "pass/step_pass_block.rs", "execute_step", "available.iter()"),
   (_MX + "shared/step_animal_savagery.rs", "json_fields", "s.player_ids.iter()"),
   (_MX + "step_first_move_furious_outburst.rs", "execute_step", "self.eligible_squares.iter()"),
   (_MX + "step_first_move_furious_outburst.rs", "json_fields", "self.eligible_squares.iter()"),
   (_MX + "step_init_furious_outburst.rs", "execute_step", "self.eligible_players.iter()"),
   (_MX + "step_init_furious_outburst.rs", "json_fields", "self.eligible_players.iter()"),
   (_MX + "step_second_move_furious_outburst.rs", "execute_step", "self.eligible_squares.iter()"),
   (_MX + "step_second_move_furious_outburst.rs", "json_fields", "self.eligible_squares.iter()"),
   ("ffb-engine/src/step/bb2025/mutliblock/step_block_roll_multiple.rs", "block_roll_properties", "roll.re_roll_sources.iter()"),
   ("ffb-engine/src/step/bb2025/shared/step_apothecary.rs", "getting_even_keywords",
    "defender.temporary_skill_values(ffb_model::enums::SkillId::Hatred).into_iter()"),
   ("ffb-model/src/dialog/dialog_re_roll_for_targets_parameter.rs", "to_json_value", "self.minimum_rolls.iter()"),
   (_PF, "all_prayer_rolls", "self.prayers().keys()"),
   (_PF, "available_prayer_rolls", "self.prayers().iter()"),
   (_PF, "sort", "self.prayers().iter()"),
   ("ffb-model/src/factory/re_rolled_action_factory.rs", "for_skill", "registry.values().values()"),
   ("ffb-model/src/model/block_roll.rs", "to_json_value", "self.re_roll_sources.iter()"),
   (_FM, "release_all_chomps", "self.chomped.iter()"),
   (_GO, "add_to_xml", "self.options.keys()"),
   (_GO, "changed_options", "self.options.keys()"),
   (_GO, "init", "other.options.keys()"),
   (_GO, "to_json_value", "self.options.keys()"),
   (_SH, "player_skill_part", "player.used_skills.iter()"),
   (_SH, "field_model_part", "fm.chomped.iter()"),
   (_SH, "field_model_part", "fm.multi_block_target_coordinates.iter()"),
   (_SH, "field_model_part", "fm.blocked_for_trickster_coordinates.iter()"),
   (_SH, "field_markers_part", "fm.move_squares.values()"),
   (_SH, "acting_rest_part", "ap.used_skills.iter()"),
   ("ffb-model/src/util/util_box.rs", "refresh_box", ".player_coordinates.values()"))
_c(OF, "find by a unique name",
   (_PH, "prayer_display_name_by_name", "table.get_exhibition_prayers().values()"),
   (_PH, "prayer_display_name_by_name", "table.get_league_only_prayers().values()"),
   (_PH, "prayer_duration_by_name", "table.get_exhibition_prayers().values()"),
   (_PH, "prayer_duration_by_name", "table.get_league_only_prayers().values()"),
   (_PF, "for_name", "self.prayers().values()"),
   (_PF, "for_name_in", "factory.prayers().values()"),
   (_FM, "find_player_with_card", "self.player_cards.iter()"))
_c(NOT, "the receiver is a Vec or a slice",
   ("ffb-engine/src/marking/auto_marking_record.rs", "to_json_value", ".skills.iter()"),
   ("ffb-engine/src/step/bb2025/end/step_player_loss.rs", "execute_step", "pos.skills.iter()"),
   ("ffb-engine/src/step/driver.rs", "reload_from_json", "stack.steps.iter_mut()"),
   ("ffb-engine/src/step/driver.rs", "drain_report_events", "r.player_ids.iter()"),
   (_MOD + "catch_modifier_factory.rs", "find_applicable", _GM),
   (_MOD + "dodge_modifier_factory.rs", "for_name", _GM),
   (_MOD + "dodge_modifier_factory.rs", "find_applicable", _GM),
   (_MOD + "gaze_modifier_factory.rs", "for_rules", ".get_modifiers().iter()"),
   (_MOD + "go_for_it_modifier_factory.rs", "for_name", _GM),
   (_MOD + "interception_modifier_factory.rs", "find_applicable", "for .. in self.collection.get_modifiers()"),
   (_MOD + "jump_modifier_factory.rs", "for_name", _GM),
   (_MOD + "jump_modifier_factory.rs", "find_applicable", _GM),
   (_MOD + "pass_modifier_factory.rs", "for_name", _GM),
   (_MOD + "pass_modifier_factory.rs", "find_modifiers", _GM),
   (_MOD + "pickup_modifier_factory.rs", "for_name", _GM),
   (_MOD + "pickup_modifier_factory.rs", "find_applicable", _GM),
   (_MOD + "right_stuff_modifier_factory.rs", "for_name", _GM),
   (_MOD + "right_stuff_modifier_factory.rs", "find_applicable", _GM),
   ("ffb-model/src/factory/game_option_id_factory.rs", "for_name", "GameOptionId::values().iter()"),
   ("ffb-model/src/option/game_option_id.rs", "for_name", "for .. in Self::values()"),
   ("ffb-model/src/model/block_roll_properties.rs", "init_from", "self.rr_action_to_source.iter_mut()"),
   ("ffb-model/src/model/change/model_change_processor.rs", "java_add_enhancement", "for .. in &e.skills"),
   ("ffb-model/src/model/change/model_change_processor.rs", "java_add_enhancement", "for .. in &e.modifiers"),
   ("ffb-model/src/model/player.rs", "update_position_with_stats", "position.skills.iter()"))
_c(OF, "the set has exactly one element here (len == 1 checked)",
   ("ffb-engine/src/skill_behaviour/bb2025/animal_savagery_behaviour.rs", "execute_hook", "players.into_iter()"))
_c(ORDER, "the player ids of the Animal Savagery choice dialog are listed in hash order (source comment: "
          "DEVIATION, Java uses its own HashSet order); an agent that picks by index picks another player",
   ("ffb-engine/src/skill_behaviour/bb2025/animal_savagery_behaviour.rs", "execute_hook", "players.iter()"))
_c(ORDER, "skill_behaviour/dispatch.rs collects the step hooks from this iterator and sorts them by priority only "
          "(stable sort): two skills hooking the same step with the same priority run in hash order, and hooks can roll dice",
   ("ffb-engine/src/skill_behaviour/registry.rs", "behaviours_iter", "self.behaviours.iter()"))
_c(OF, "the list of moved players is only used for len / is_empty / contains",
   ("ffb-engine/src/step/bb2025/kickoff/step_apply_kickoff_result.rs", "handle_solid_defence_bb2025", "self.players_at_coordinates.iter()"),
   ("ffb-engine/src/step/bb2025/kickoff/step_dwarfen_wisdom.rs", "execute_step", "self.players_at_coordinates.iter()"))
_c(OF, "written into a JSON object; serde_json's Map is a BTreeMap here (no preserve_order feature), so keys come out sorted",
   ("ffb-engine/src/step/bb2025/mutliblock/step_apothecary_multiple.rs", "json_fields", "for .. in &self.available_keywords_map"),
   ("ffb-model/src/dialog/dialog_block_roll_properties_parameter.rs", "to_json_value", "self.rr_action_to_source.iter()"),
   ("ffb-model/src/dialog/dialog_select_weather_parameter.rs", "to_json_value", "self.options.iter()"),
   ("ffb-model/src/model/acting_player.rs", "to_json_value", "for .. in &self.skills_granted_by"),
   (_FM, "to_json_value", "for .. in &self.chomped"))
_c(OF, "the values are inserted into a HashSet",
   ("ffb-engine/src/step/bb2025/mutliblock/step_block_roll_multiple.rs", "block_roll_from_properties", "for .. in &p.rr_action_to_source"),
   ("ffb-mechanics/src/bb2025/skill_mechanic.rs", "animosity_values", "values.into_iter()"),
   (_PA + "path_finder_extension.rs", "find_possible_path_squares",
    "self.combine_variances(&x_variances, &y_variances, from).into_iter()"))
_c(OF, "per-element update, independent of the others",
   ("ffb-engine/src/step/bb2025/shared/declared_action_change.rs", "withdraw", "for .. in tss.get_used_skills()"),
   (_MX + "blitz/step_select_blitz_target_end.rs", "execute_step", "ts.get_used_skills().iter()"),
   ("ffb-engine/src/step/util_server_steps.rs", "cleanup_granted_skills_on_deselect", ".skills_granted_by.iter()"),
   ("ffb-engine/src/util/server_util_block.rs", "remove_player_block_states", "game.field_model.player_states.iter()"),
   ("ffb-model/src/util/util_player.rs", "refresh_players_for_turn_start", "enhancements_to_remove.iter()"),
   ("ffb-model/src/util/util_player.rs", "refresh_players_for_turn_start", "enhancements_to_remove_when_not_active.iter()"),
   (_PA + "path_finder_with_multi_jump.rs", "get_shortest_path_impl", "field_model.player_coordinates.values()"),
   (_PA + "path_finder_with_pass_block_support.rs", "get_shortest_path_impl", ".player_coordinates.values()"))
_c(ORDER, "the squares of the SwoopTarget prompt are listed in hash order; an agent that picks by index picks another square",
   ("ffb-engine/src/step/bb2025/ttm/step_swoop.rs", "execute_step", "game.field_model.move_squares.keys()"),
   (_MX + "ttm/step_swoop.rs", "execute_swoop", "game.field_model.move_squares.keys()"),
   (_MX + "ttm/step_swoop.rs", "execute_step", "game.field_model.move_squares.keys()"))
_c(OF, "any / all",
   (_MX + "pass/step_pass_block.rs", "check_no_player_active", "for .. in pass_blockers"),
   (_PA + "path_finder_extension.rs", "has_prone_or_stunned_player_on_path",
    "self.find_possible_path_squares(from, to).into_iter()"))
_c(ORDER, "self.player_ids (a Vec) takes the eligible set in hash order and is the id list of the Pick-me-up dialog; "
          "the order of the selected ids is the order of the d6 rolls",
   (_MX + "shared/step_pick_me_up.rs", "execute_step_inner", "eligible.into_iter()"))
_c(ORDER, "first used skill with canAddBlockDie: order-free while at most one used skill of the target selection carries the property",
   ("ffb-engine/src/util/server_util_block.rs", "selection_state_add_block_die_skill", "t.get_used_skills().iter()"))
_c(OF, "counts assists; the inner list is only tested with any",
   ("ffb-engine/src/util/server_util_player.rs", "find_block_strength_core", "for .. in &game.field_model.player_coordinates"))
_c(OF, "rebuilt into another hash map",
   ("ffb-mechanics/src/mechanics/path_probability.rs", "find_all_paths", "for .. in &best_node_idx"))
_c(ORDER, "SkillFactory::new() builds a fresh HashMap, so the registered modifiers come out in another order every call; "
          "their sum is order-free, but the list order reaches whatever prints the modifier names (reports) unless the caller sorts",
   (_MOD + "catch_modifier_factory.rs", "find_registered_modifiers", _GS),
   (_MOD + "dodge_modifier_factory.rs", "find_registered_modifiers", _GS),
   (_MOD + "jump_modifier_factory.rs", "find_registered_modifiers", _GS),
   (_MOD + "pickup_modifier_factory.rs", "find_registered_modifiers", _GS),
   ("ffb-model/src/factory/skill_factory.rs", "get_skills", "self.skills.values()"))
_c(OF, "at most one skill matches, the result has one element at most",
   (_MOD + "go_for_it_modifier_factory.rs", "find_registered_modifiers", _GS),
   (_MOD + "right_stuff_modifier_factory.rs", "find_registered_modifiers", _GS))
_c(ORDER, "JSON ARRAY written in hash order: the serialised game state differs between runs (the canonical form sorts "
          "these arrays); no effect on dice or rules",
   ("ffb-model/src/model/acting_player.rs", "to_json_value", "for .. in &self.used_skills"),
   (_FM, "to_json_value", "self.move_squares.values()"),
   (_IS, "to_json_value", "self.inducements.values()"),
   (_IS, "to_json_value", ".prayers.iter()"),
   (_IS, "get_star_player_position_ids", "self.star_player_position_ids.iter()"),
   ("ffb-model/src/model/player.rs", "to_json_value", "self.used_skills.iter()"),
   ("ffb-model/src/model/target_selection_state.rs", "to_json_value", "for .. in &self.used_skills"))
_c(OF, "max by (arrival number, id): the key is unique",
   (_FM, "player_at", "self.player_coordinates.iter()"))
_c(OF, "returns hash order, but the only caller outside bb2016/bb2020 and the tests counts or has none",
   (_FM, "players_on_pitch", "self.player_coordinates.iter()"),
   (_FM, "find_players_with_card_effect", "self.card_effects.iter()"),
   (_IS, "get_inducement_types", "self.inducements.keys()"))
_c(ORDER, "returns the inducements in hash order. Callers that sum or sort are safe; the callers that take the first "
          "inducement with a usage (step_bribes.rs:295, step_dwarfen_wisdom.rs:137, state_mechanic.rs, roll_mechanic.rs:284) "
          "depend on the order when one team holds two inducement types with the same usage",
   (_IS, "get_inducements", "self.inducements.values()"))
_c(ORDER, "first inducement with the usage: depends on the order when one team holds two inducement types with the same "
          "usage (several wizard types carry SPELL)",
   (_IS, "value", "self.inducements.values()"),
   (_IS, "for_usage", "self.inducements.values()"))
_c(ORDER, "prayer names in hash order: prayer_handler_factory.rs deactivate_prayers / deactivate_prayers_for_duration call "
          "remove_effect and write the prayer-end reports in this order when a team holds two or more prayers",
   (_IS, "get_prayers", "self.prayers.iter()"))
_c(OF, "BB2025 has no cards: these collections are empty on the live path (BB2016: card deactivation events follow this order)",
   (_IS, "get_available_cards", "self.cards_available.iter()"),
   (_IS, "get_active_cards", "self.cards_active.keys()"),
   (_IS, "get_active_card_objects", "self.cards_active.values()"),
   (_IS, "get_deactivated_cards", "self.cards_deactivated.iter()"))
_c(OF, "sum",
   (_IS, "total_inducements", "self.inducements.values()"))
_c(OF, "max / min over integers",
   ("ffb-model/src/model/skill/skill_value_evaluator.rs", "int_value", "temp_values.iter()"),
   (_PA + "path_find_node.rs", "new", "for .. in targets"),
   (_PA + "path_find_node.rs", "get_non_diagonal_weight", "for .. in targets"))

# ── Rust source scanning (shared by the fast_inv_* scripts, copied, not imported) ──────────

_TOKEN = re.compile(
    r'//[^\n]*|/\*.*?\*/|b?"(?:\\.|[^"\\])*"|b?r(#*)".*?"\1|\'(?:\\.[^\']*|[^\\\'])\'', re.S)


def strip_code(src):
    def blank(m):
        return "".join(c if c == "\n" else " " for c in m.group(0))
    return _TOKEN.sub(blank, src)


_TEST_HDR = re.compile(r"cfg\(\s*(?:test\b|all\(\s*test\b|any\(\s*test\b)|#\[\s*test\s*\]|#\[tokio::test")
_FN = re.compile(r"\bfn\s+(\w+)")
_IMPL = re.compile(r"(?:^|\s)impl\b\s*(?:<[^{]*?>\s*)?(?:[\w:]+(?:<[^{]*?>)?\s+for\s+)?(?:&\s*)?((?:\w+::)*)(\w+)", re.S)


class Block:
    __slots__ = ("start", "end", "header", "parent")

    def __init__(self, start, header, parent):
        self.start, self.end, self.header, self.parent = start, None, header, parent


def parse_blocks(code):
    blocks, stack = [], []
    last, depth, saved = 0, 0, []
    for m in re.finditer(r"[{};()\[\]]", code):
        ch, i = m.group(0), m.start()
        if ch in "([":
            depth += 1
        elif ch in ")]":
            depth = max(0, depth - 1)
        elif ch == ";":
            if depth == 0:
                last = i + 1
        elif ch == "{":
            b = Block(i, code[last:i].strip(), stack[-1] if stack else None)
            blocks.append(b)
            stack.append(b)
            saved.append(depth)
            depth, last = 0, i + 1
        else:
            if stack:
                stack.pop().end = i
                depth = saved.pop()
            last = i + 1
    for b in blocks:
        if b.end is None:
            b.end = len(code)
    return blocks


def is_fn(b):
    return bool(_FN.search(b.header)) and not b.header.rstrip().endswith("=>")


class Source:
    def __init__(self, rel):
        self.rel = rel
        with open(os.path.join(ROOT, rel), encoding="utf-8") as f:
            self.text = f.read()
        self.code = strip_code(self.text)
        self.blocks = parse_blocks(self.code)
        self.starts = [0]
        for m in re.finditer(r"\n", self.text):
            self.starts.append(m.end())
        self.lines = self.text.split("\n")

    def line_of(self, off):
        lo, hi = 0, len(self.starts) - 1
        while lo < hi:
            mid = (lo + hi + 1) // 2
            if self.starts[mid] <= off:
                lo = mid
            else:
                hi = mid - 1
        return lo + 1

    def chain(self, off):
        best = None
        for b in self.blocks:
            if b.start < off < b.end and (best is None or b.start > best.start):
                best = b
        out = []
        while best is not None:
            out.append(best)
            best = best.parent
        return out

    def in_test(self, off):
        return any(_TEST_HDR.search(b.header) for b in self.chain(off))

    def fn_of(self, off):
        for b in self.chain(off):
            if is_fn(b):
                return _FN.search(b.header).group(1), b
        return "-", None

    def impl_type(self, off):
        for b in self.chain(off):
            if not is_fn(b):
                m = _IMPL.search(b.header)
                if m and re.match(r"\s*(?:unsafe\s+)?impl\b", b.header.split("]")[-1]):
                    return m.group(2)
        return None


def rust_files():
    out = []
    for crate in CRATES:
        for base, _dirs, files in os.walk(os.path.join(ROOT, crate)):
            for f in files:
                if f.endswith(".rs"):
                    out.append(os.path.relpath(os.path.join(base, f), ROOT).replace("\\", "/"))
    return sorted(out)


def test_only_files(sources):
    out = set()
    decl = re.compile(r"#\[cfg\(test\)\]\s*(?:pub(?:\([a-z]+\))?\s+)?mod\s+(\w+)\s*;")
    for rel, src in sources.items():
        if "cfg(test)" not in src.text:
            continue
        d = os.path.dirname(rel)
        stem = os.path.basename(rel)[:-3]
        homes = [d] if stem in ("mod", "lib", "main") else [d + "/" + stem, d]
        for m in decl.finditer(src.code):
            for h in homes:
                for cand in (h + "/" + m.group(1) + ".rs", h + "/" + m.group(1) + "/mod.rs"):
                    if cand in sources:
                        out.add(cand)
    for rel in sources:
        if any(t.endswith("/mod.rs") and rel.startswith(os.path.dirname(t) + "/") for t in out):
            out.add(rel)
    return out


# ── Types ────────────────────────────────────────────────────────────────────────────────

HASH_NAMES = {"HashMap", "HashSet", "FxHashMap", "FxHashSet", "AHashMap", "AHashSet"}
WRAP = {"Option", "Box", "Rc", "Arc", "RefCell", "Mutex", "RwLock", "MutexGuard", "Ref", "RefMut",
        "Cell", "Cow", "Lazy", "OnceLock", "LazyLock", "OnceCell", "Result"}
PASS = {"clone", "lock", "unwrap", "borrow", "borrow_mut", "as_ref", "as_mut", "read", "write",
        "to_owned", "expect", "unwrap_or_default", "deref", "cloned", "copied", "as_deref",
        "unwrap_or_else", "unwrap_or", "get_or_insert_with", "get_or_init", "take"}


def split_top(text, sep=","):
    parts, depth, cur = [], 0, []
    prev = ""
    for ch in text:
        if ch in "<([{":
            depth += 1
        elif ch in ")]}" or (ch == ">" and prev != "-" and prev != "="):
            depth -= 1
        if ch == sep and depth <= 0:
            parts.append("".join(cur))
            cur = []
            depth = 0
        else:
            cur.append(ch)
        prev = ch
    parts.append("".join(cur))
    return parts


def split_dots(expr):
    parts, depth, cur = [], 0, []
    for ch in expr:
        if ch in "([":
            depth += 1
        elif ch in ")]":
            depth -= 1
        if ch == "." and depth == 0:
            parts.append("".join(cur))
            cur = []
        else:
            cur.append(ch)
    parts.append("".join(cur))
    return parts


def squash(s):
    return " ".join(s.split())


def peel(ty):
    """(name, generic args) of a type with references and wrapper types removed, or None."""
    t = ty.strip()
    for _ in range(8):
        t = re.sub(r"^(?:&\s*(?:'\w+\s+)?(?:mut\s+)?|mut\s+|dyn\s+|impl\s+)+", "", t).strip()
        m = re.match(r"((?:\w+::)*)(\w+)\s*(?:<(.*)>)?$", t, re.S)
        if not m:
            return None
        name = m.group(2)
        args = [a.strip() for a in split_top(m.group(3))] if m.group(3) else []
        args = [a for a in args if a and not a.startswith("'")]
        if name in WRAP and args:
            t = args[-1] if name in ("MutexGuard", "Ref", "RefMut", "Cow") else args[0]
            continue
        return name, args
    return None


class Types:
    def __init__(self, sources):
        self.fields = {}        # field name -> list of (struct, type)
        self.methods = {}       # (type, fn) -> list of return types ("" when none)
        self.fn_rets = {}       # fn name -> list of return types of every definition
        self.statics = {}
        self.aliases = {}
        for src in sources.values():
            for m in re.finditer(r"\btype\s+(\w+)(?:<[^=]*>)?\s*=\s*([^;]+);", src.code):
                self.aliases[m.group(1)] = squash(m.group(2))
        for src in sources.values():
            code = src.code
            for b in src.blocks:
                h = b.header
                sm = re.search(r"\bstruct\s+(\w+)", h)
                if sm and not _FN.search(h):
                    body = re.sub(r"#\[[^\]]*\]", " ", code[b.start + 1:b.end])
                    for part in split_top(body):
                        fm = re.match(r"\s*(?:pub(?:\([^)]*\))?\s+)?(\w+)\s*:\s*(.+)$", part, re.S)
                        if fm:
                            self.fields.setdefault(fm.group(1), []).append((sm.group(1), squash(fm.group(2))))
                if is_fn(b):
                    self._add_fn(src, b.start, h)
            # bodiless declarations (trait methods)
            for m in re.finditer(r"\bfn\s+\w+[^;{}]*;", code):
                self._add_fn(src, m.start() + 1, m.group(0)[:-1])
            for m in re.finditer(r"\b(?:static|const)\s+(?:mut\s+)?(\w+)\s*:\s*([^=;]+)=", code):
                self.statics[m.group(1)] = squash(m.group(2))

    def _add_fn(self, src, off, header):
        name = _FN.search(header).group(1)
        rm = re.search(r"\)\s*->\s*(.+?)(?:\bwhere\b.*)?$", header, re.S)
        ret = squash(rm.group(1)) if rm else ""
        self.fn_rets.setdefault(name, []).append(ret)
        owner = src.impl_type(off)
        if owner is None:
            for b in src.chain(off):
                tm = re.search(r"\btrait\s+(\w+)", b.header)
                if tm:
                    owner = tm.group(1)
                    break
        if owner:
            self.methods.setdefault((owner, name), []).append(ret.replace("Self", owner) if ret else "")

    def is_hash(self, ty):
        """True / False, or None when the type cannot be read."""
        p = peel(ty)
        if p is None:
            return None
        name = p[0]
        if name in HASH_NAMES:
            return True
        if name in self.aliases:
            return self.is_hash(self.aliases[name])
        return False

    def field_type(self, owner, field):
        cands = [t for (s, t) in self.fields.get(field, []) if s == owner]
        if not cands:
            return None
        kinds = {self.is_hash(t) for t in cands}
        return cands[0] if len(kinds) == 1 else None

    def method_ret(self, owner, name):
        cands = [t for t in self.methods.get((owner, name), []) if t]
        if not cands:
            return None
        kinds = {self.is_hash(t) for t in cands}
        return cands[0] if len(kinds) == 1 else None

    def type_of(self, expr, env, self_type):
        """The type (a string) of a field / call chain, or None when it cannot be resolved."""
        e = expr.strip()
        e = re.sub(r"^(?:&\s*mut\s+|&|\*)+", "", e).strip()
        while e.startswith("(") and e.endswith(")") and split_dots(e) == [e]:
            e = re.sub(r"^(?:&\s*mut\s+|&|\*)+", "", e[1:-1].strip()).strip()
        if not e:
            return None
        comps = [c.strip().rstrip("?").strip() for c in split_dots(e)]
        first = comps[0]
        cur = None
        if first == "self":
            cur = self_type
        elif re.fullmatch(r"\w+", first):
            cur = env.get(first) or (self.statics.get(first) if first.isupper() else None)
        else:
            m = re.fullmatch(r"((?:\w+::)*)(\w+)\s*(?:::<.*>)?\s*\((.*)\)", first, re.S)
            im = re.fullmatch(r"(\w+)\s*\[.*\]", first, re.S)
            pm = re.fullmatch(r"(?:\w+::)+(\w+)", first)
            if m:
                path, fn = m.group(1).rstrip(":"), m.group(2)
                owner = path.split("::")[-1] if path else ""
                if owner == "Self":
                    owner = self_type or ""
                if owner and (owner[:1].isupper()):
                    if owner in HASH_NAMES:
                        cur = owner + "<_>"
                    elif fn in ("new", "default", "with_capacity") and (owner, fn) not in self.methods:
                        cur = owner
                    else:
                        cur = self.method_ret(owner, fn)
                else:
                    rets = [r for r in self.fn_rets.get(fn, [])]
                    if rets and len({self.is_hash(r) if r else False for r in rets}) == 1 and rets[0]:
                        cur = rets[0]
            elif im:
                cur = self._index(env.get(im.group(1)))
            elif pm:
                cur = self.statics.get(pm.group(1))
        for c in comps[1:]:
            if cur is None:
                return None
            p = peel(cur)
            if p is None:
                return None
            owner = p[0]
            if owner in self.aliases and owner not in HASH_NAMES:
                p = peel(self.aliases[owner]) or p
                owner = p[0]
            if re.fullmatch(r"\w+", c):
                if c.isdigit():
                    return None
                cur = self.field_type(owner, c)
                continue
            im = re.fullmatch(r"(\w+)\s*\[.*\]", c, re.S)
            if im:
                cur = self._index(self.field_type(owner, im.group(1)))
                continue
            m = re.fullmatch(r"(\w+)\s*(?:::<.*>)?\s*\((.*)\)", c, re.S)
            if not m:
                return None
            name = m.group(1)
            if (owner, name) in self.methods:
                cur = self.method_ret(owner, name)
            elif name in PASS:
                continue
            elif name in ("get", "get_mut", "remove") and owner in ("HashMap", "BTreeMap") and len(p[1]) == 2:
                cur = p[1][1]
            elif name in ("entry",):
                return None
            else:
                return None
        return cur

    def _index(self, ty):
        if not ty:
            return None
        p = peel(ty)
        if not p or not p[1]:
            return None
        if p[0] in ("Vec", "VecDeque"):
            return p[1][0]
        if p[0] in ("HashMap", "BTreeMap") and len(p[1]) == 2:
            return p[1][1]
        return None


ITER = ("iter|iter_mut|keys|values|values_mut|into_iter|into_keys|into_values|drain|retain|"
        "union|intersection|difference|symmetric_difference|extract_if")
ITER_CALL = re.compile(r"\.\s*(%s)\s*\(" % ITER)
FEED = re.compile(r"\.\s*(extend|chain|zip|from_iter)\s*\(\s*")
COLLECT_HASH = re.compile(r"collect\s*::\s*<\s*(?:std::collections::)?((?:Fx)?Hash(?:Map|Set)\b[^;()]*)>\s*\(\s*\)\s*$")


def receiver(code, end):
    """The receiver expression that ends just before offset `end` (the `.` of a method call)."""
    i = end - 1
    while i >= 0 and code[i].isspace():
        i -= 1
    stop = i + 1
    while i >= 0:
        ch = code[i]
        if ch in ")]":
            depth, j = 0, i
            while j >= 0:
                if code[j] in ")]":
                    depth += 1
                elif code[j] in "([":
                    depth -= 1
                    if depth == 0:
                        break
                j -= 1
            i = j - 1
        elif ch.isalnum() or ch == "_" or ch == "." or ch == "?":
            i -= 1
        elif ch == ":" and i > 0 and code[i - 1] == ":":
            i -= 2
        elif ch == ">" and COLLECT_HASH.search(code[max(0, i - 200):i + 1] + "()") is None:
            # turbofish: ::<..>
            depth, j = 0, i
            while j >= 0:
                if code[j] == ">":
                    depth += 1
                elif code[j] == "<":
                    depth -= 1
                    if depth == 0:
                        break
                j -= 1
            if j > 1 and code[j - 2:j] == "::":
                i = j - 3
            else:
                break
        elif ch.isspace():
            j = i
            while j >= 0 and code[j].isspace():
                j -= 1
            if j >= 0 and code[j] == ".":
                i = j
            else:
                break
        else:
            break
    return code[i + 1:stop]


def last_component(expr):
    """(kind, name) of what the expression ends in once pass-through calls are removed:
    'field' (x.name), 'ident' (bare name), 'path' (a::NAME), 'call' (name(..)) or None."""
    e = expr.strip()
    while True:
        e = e.rstrip("?").rstrip()
        m = re.search(r"\.\s*(\w+)\s*\(([^()]*)\)$", e)
        if m and m.group(1) in PASS:
            e = e[:m.start()]
            continue
        break
    while e.startswith("(") and e.endswith(")"):
        e = e[1:-1].strip()
    e = re.sub(r"^(?:&\s*mut\s+|&|\*)+", "", e).strip()
    if e.endswith(")"):
        depth = 0
        for j in range(len(e) - 1, -1, -1):
            if e[j] == ")":
                depth += 1
            elif e[j] == "(":
                depth -= 1
                if depth == 0:
                    m = re.search(r"(\w+)\s*(?:::<[^()]*>)?\s*$", e[:j])
                    return ("call", m.group(1)) if m else (None, "")
        return (None, "")
    m = re.search(r"(?:(\.|::)\s*)?(\w+)$", e)
    if not m:
        return (None, "")
    if m.group(1) == ".":
        return ("field", m.group(2))
    if m.group(1) == "::":
        return ("path", m.group(2))
    return ("ident", m.group(2))


def build_env(src, fb, types, self_type, outer):
    """Types of the parameters and `let` bindings of a function block: name -> type string."""
    env = dict(outer)
    code = src.code
    pm = re.search(r"\bfn\s+\w+\s*(?:<.*?>)?\s*\((.*)\)", fb.header, re.S)
    if pm:
        for part in split_top(pm.group(1)):
            m = re.match(r"\s*(?:mut\s+)?(\w+)\s*:\s*(.+)$", part, re.S)
            if m:
                env[m.group(1)] = squash(m.group(2))
    body = code[fb.start:fb.end]
    binds = []
    for m in re.finditer(r"\blet\s+(?:mut\s+)?(\w+)\s*(?::\s*([^=;]+?))?\s*=(?!=)\s*([^;]*)", body):
        binds.append((m.start(), m.group(1), m.group(2), m.group(3)))
    for m in re.finditer(r"\b(?:if|while)\s+let\s+(?:Some|Ok)\s*\(\s*(?:ref\s+)?(?:mut\s+)?(\w+)\s*\)\s*=(?!=)\s*([^{;]*)", body):
        binds.append((m.start(), m.group(1), None, m.group(2)))
    for m in re.finditer(r"\blet\s+(?:Some|Ok)\s*\(\s*(?:mut\s+)?(\w+)\s*\)\s*=(?!=)\s*([^;{]*?)\s*else\b", body):
        binds.append((m.start(), m.group(1), None, m.group(2)))
    for m in re.finditer(r"\blet\s+(?:mut\s+)?(\w+)\s*:\s*([^=;]+);", body):
        binds.append((m.start(), m.group(1), m.group(2), ""))
    for _off, name, ann, rhs in sorted(binds, key=lambda b: b[0]):
        if ann:
            env[name] = squash(ann)
            continue
        r = rhs.strip()
        t = None
        cm = COLLECT_HASH.search(r)
        if cm:
            t = squash(cm.group(1))
        elif re.match(r"(?:std::collections::)?((?:Fx)?Hash(?:Map|Set))\b", r):
            t = re.match(r"(?:std::collections::)?((?:Fx)?Hash(?:Map|Set))\b", r).group(1) + "<_>"
        elif r.startswith("vec!") or r.startswith("Vec::"):
            t = "Vec<_>"
        elif not ITER_CALL.search(r) and "|" not in r and len(r) < 300:
            t = types.type_of(r, env, self_type)
        if t:
            env[name] = t
        else:
            env.pop(name, None)
    return env


def by_name(kind, name, types, env):
    """Fallback when the chain cannot be typed: (description, certain) or None."""
    if kind == "field":
        cands = types.fields.get(name, [])
        hashes = [(s, t) for (s, t) in cands if types.is_hash(t)]
        if not hashes:
            return None
        others = sorted({s for (s, t) in cands if not types.is_hash(t)})
        text = "by field name: " + "; ".join(sorted({"`%s.%s: %s`" % (s, name, t) for s, t in hashes}))
        if others:
            text += " -- also a non-hash field of " + ", ".join(others[:5])
        return text, not others
    if kind == "call":
        rets = types.fn_rets.get(name, [])
        hashes = sorted({r for r in rets if r and types.is_hash(r)})
        if not hashes:
            return None
        n_other = len([r for r in rets if not (r and types.is_hash(r))])
        text = "by function name: `fn %s() -> %s`" % (name, " / ".join(hashes))
        if n_other:
            text += " -- %d other `fn %s` return no hash collection" % (n_other, name)
        return text, not n_other
    if kind in ("ident", "path") and name in types.statics and types.is_hash(types.statics[name]):
        return "static `%s: %s`" % (name, types.statics[name]), True
    return None


def statement(src, off):
    code = src.code
    a, depth = off, 0
    while a > 0:
        ch = code[a - 1]
        if ch in ")]":
            depth += 1
        elif ch in "([":
            depth = max(0, depth - 1)
        elif ch in ";{}" and depth == 0:
            break
        a -= 1
    b, depth = off, 0
    while b < len(code):
        ch = code[b]
        if ch in "([":
            depth += 1
        elif ch in ")]":
            depth -= 1
        elif ch in ";{}" and depth <= 0:
            break
        b += 1
    return squash(src.text[a:b])


def collect():
    sources = {rel: Source(rel) for rel in rust_files()}
    tests = test_only_files(sources)
    types = Types({r: s for r, s in sources.items() if r not in tests})
    rows = []
    for rel, src in sources.items():
        if rel in tests or rel.endswith("_tests.rs") or rel.endswith("/tests.rs"):
            continue
        code = src.code
        if "Hash" not in code and not ITER_CALL.search(code):
            continue
        env_cache = {}

        def env_at(off):
            self_type = src.impl_type(off)
            env = {}
            for b in reversed(src.chain(off)):
                if is_fn(b):
                    if b.start not in env_cache:
                        env_cache[b.start] = build_env(src, b, types, self_type, env)
                    env = env_cache[b.start]
            return env, self_type

        def judge(expr, off):
            """Description of the collection when `expr` is (or may be) a hash collection."""
            e = expr.strip()
            cm = COLLECT_HASH.search(e)
            if cm:
                return "temporary `collect::<%s>()`" % squash(cm.group(1))
            env, self_type = env_at(off)
            t = types.type_of(e, env, self_type)
            if t is not None:
                h = types.is_hash(t)
                if h:
                    return "`%s`" % t
                if h is False:
                    return None
            kind, name = last_component(e)
            if kind is None:
                return None
            if kind == "ident" and name in env:
                return "`%s`" % env[name] if types.is_hash(env[name]) else None
            fb = by_name(kind, name, types, env)
            if fb is None:
                return None
            return fb[0] + ("" if fb[1] else " (RECEIVER TYPE NOT RESOLVED)")

        hits = []
        for m in ITER_CALL.finditer(code):
            recv = receiver(code, m.start())
            if not recv.strip():
                continue
            what = judge(recv, m.start())
            if what:
                hits.append((m.start(), squash(recv) + "." + m.group(1) + "()", what))
        for b in src.blocks:
            h = b.header
            fm = re.search(r"(?:^|[\s:])for\s+(.+?)\s+in\s+(.+)$", h, re.S)
            if not fm or _FN.search(h) or re.search(r"\bimpl\b", h):
                continue
            expr = fm.group(2).strip()
            if re.search(r"\.\s*\w+\s*\(", expr):
                e2 = expr
                while True:
                    m2 = re.search(r"\.\s*(\w+)\s*\(([^()]*)\)\s*$", e2)
                    if m2 and m2.group(1) in PASS:
                        e2 = e2[:m2.start()]
                        continue
                    break
                if ITER_CALL.search(e2) or re.search(r"\.\s*\w+\s*\([^()]*\)\s*$", e2) is None and "(" in e2 and "." in e2.split("(")[-1]:
                    continue
            what = judge(expr, b.start + 1)
            if what:
                hits.append((b.start - len(expr), "for .. in " + squash(expr), what))
        for m in FEED.finditer(code):
            depth, j = 1, m.end()
            while j < len(code) and depth:
                if code[j] in "([{":
                    depth += 1
                elif code[j] in ")]}":
                    depth -= 1
                j += 1
            arg = code[m.end():j - 1]
            if ITER_CALL.search(arg) or "|" in arg or "," in arg or not arg.strip():
                continue
            what = judge(arg, m.start())
            if what:
                hits.append((m.start(), "." + m.group(1) + "(" + squash(arg) + ")", what))
        for off, expr, what in sorted(hits):
            if src.in_test(off):
                continue
            fn, _fb = src.fn_of(off)
            rows.append({"file": rel, "line": src.line_of(off), "fn": fn, "expr": expr, "what": what,
                         "stmt": statement(src, off), "live": not re.search(r"/bb20(16|20)/", "/" + rel)})
    return rows, sources


def esc(s):
    return s.replace("|", "\\|").replace("\n", " ")


def key_of(r):
    return (r["file"].replace("crates/", ""), r["fn"], r["expr"])


def render(rows):
    live = [r for r in rows if r["live"]]
    dead = [r for r in rows if not r["live"]]
    counts = {}
    for r in live:
        c = CLASSES.get(key_of(r), ("UNCLASSIFIED", ""))[0]
        counts[c] = counts.get(c, 0) + 1
    o = []
    o.append("# F2.7 Nondeterminism: HashMap / HashSet iteration (BB2025)\n\n")
    o.append("Generated by `scripts/fast_inv_nondeterminism.py`; `--check` fails when the source and this file differ or a site "
             "has no class. The site list is generated; the class and reason of each live site are kept in the script's `CLASSES` "
             "table (key: file, function, expression) and were set by reading the code.\n\n")
    o.append("Scope: `ffb-engine`, `ffb-model`, `ffb-mechanics`, outside `#[cfg(test)]`. A site is an iterating method "
             "(`iter`, `iter_mut`, `keys`, `values`, `values_mut`, `into_iter`, `into_keys`, `into_values`, `drain`, `retain`, "
             "`union`, `intersection`, `difference`, `symmetric_difference`), a `for .. in` over the collection, or the collection "
             "passed whole to `extend` / `chain` / `zip` / `from_iter`, on a receiver whose type resolves to a hash collection. "
             "The type is resolved from the root of the field / call chain (`self`, a typed parameter, a `let`) through struct "
             "field declarations and method return types. Where that fails the last field or function name decides; if the same "
             "name is also declared with a non-hash type the row says RECEIVER TYPE NOT RESOLVED and was settled by hand.\n\n")
    o.append("Not found by this script: a hash collection reached through a tuple field, an enum payload, a closure parameter "
             "or a generic when its field name is not declared as a hash field anywhere; serialisation of a hash collection "
             "(`serde`, `{:?}`); crates outside the three above.\n\n")
    o.append("Classes: **order-free** (the result is a set, a count, any / all, a lookup, a per-element update that does not "
             "depend on the others, or a max / min over a total order); **ordered by a later sort** (the order is fixed before it "
             "can be observed); **ORDER MAY MATTER** (the iteration order can reach dice, state, reports or events); "
             "**not a hash collection** (matched by name only; the receiver is a `Vec`, a slice or a `BTreeMap`).\n\n")
    o.append("## Counts\n\n| class | live sites |\n|---|---|\n")
    for c in (OF, SORT, ORDER, NOT, "UNCLASSIFIED"):
        o.append("| %s | %d |\n" % (c, counts.get(c, 0)))
    o.append("| not live (path under `bb2016/` or `bb2020/`) | %d |\n\n" % len(dead))
    o.append("## ORDER MAY MATTER\n\n")
    hot = [r for r in live if CLASSES.get(key_of(r), ("", ""))[0] == ORDER]
    if hot:
        o.append("| file | line | function | expression | why |\n|---|---|---|---|---|\n")
        for r in hot:
            o.append("| `%s` | %d | `%s` | `%s` | %s |\n" % (key_of(r)[0], r["line"], r["fn"], esc(r["expr"]),
                                                              esc(CLASSES[key_of(r)][1])))
    else:
        o.append("None.\n")
    o.append("\n## Live sites\n\n")
    o.append("| file | line | function | expression | collection | class | reason |\n|---|---|---|---|---|---|---|\n")
    for r in live:
        c, why = CLASSES.get(key_of(r), ("UNCLASSIFIED", ""))
        o.append("| `%s` | %d | `%s` | `%s` | %s | %s | %s |\n" % (
            key_of(r)[0], r["line"], r["fn"], esc(r["expr"]), esc(r["what"]),
            "**" + c + "**" if c in (ORDER, "UNCLASSIFIED") else c, esc(why) or "-"))
    o.append("\n## Not live under BB2025\n\n")
    o.append("Sites in files under `bb2016/` or `bb2020/`; not classified.\n\n")
    o.append("| file | line | function | expression | collection |\n|---|---|---|---|---|\n")
    for r in dead:
        o.append("| `%s` | %d | `%s` | `%s` | %s |\n" % (key_of(r)[0], r["line"], r["fn"], esc(r["expr"]), esc(r["what"])))
    stale = sorted(set(CLASSES) - {key_of(r) for r in live})
    o.append("\n## Stale classes\n\nKeys of `CLASSES` that match no live site (the code moved or changed).\n\n")
    o.append("".join("- `%s` `%s` `%s`\n" % k for k in stale) if stale else "None.\n")
    return "".join(o), stale


def main():
    if hasattr(sys.stdout, "reconfigure"):
        sys.stdout.reconfigure(encoding="utf-8", errors="replace")
    rows, sources = collect()
    live = [r for r in rows if r["live"]]
    missing = [r for r in live if key_of(r) not in CLASSES]
    if "--list" in sys.argv:
        seen = set()
        for r in missing:
            if key_of(r) not in seen:
                seen.add(key_of(r))
                print("%s:%d %s | %s\n      %s" % (key_of(r)[0], r["line"], r["fn"], r["expr"], r["stmt"][:260]))
        print("%d unclassified live sites, %d keys" % (len(missing), len(seen)))
        return 0
    if "--context" in sys.argv:
        seen = set()
        want = [a for a in sys.argv[1:] if not a.startswith("--")]
        for r in missing:
            if key_of(r) in seen or (want and not any(w in r["file"] for w in want)):
                continue
            seen.add(key_of(r))
            src = sources[r["file"]]
            print("=" * 100)
            print("    (%r, %r,\n     %r):" % key_of(r))
            print("    # %s" % r["what"])
            lo, hi = max(1, r["line"] - 2), min(len(src.lines), r["line"] + 7)
            for n in range(lo, hi + 1):
                print("%s%5d  %s" % (">" if n == r["line"] else " ", n, src.lines[n - 1][:160]))
        print("%d unclassified live sites, %d keys shown" % (len(missing), len(seen)))
        return 0
    text, stale = render(rows)
    if "--check" in sys.argv:
        try:
            with open(OUT, encoding="utf-8") as f:
                old = f.read()
        except FileNotFoundError:
            print("missing " + OUT)
            return 1
        bad = False
        if old != text:
            a, b = old.split("\n"), text.split("\n")
            sa, sb = set(a), set(b)
            for line in a:
                if line not in sb:
                    print("- " + line)
            for line in b:
                if line not in sa:
                    print("+ " + line)
            print("nondeterminism.md differs from the source")
            bad = True
        for r in missing:
            print("UNCLASSIFIED %s:%d %s %s" % (r["file"], r["line"], r["fn"], r["expr"]))
            bad = True
        for k in stale:
            print("STALE CLASS %s %s %s" % k)
            bad = True
        if not bad:
            print("nondeterminism.md is up to date")
        return 1 if bad else 0
    os.makedirs(os.path.dirname(OUT), exist_ok=True)
    with open(OUT, "w", encoding="utf-8", newline="\n") as f:
        f.write(text)
    print("wrote %s: %d live sites, %d unclassified, %d not live" % (
        OUT, len(live), len(missing), len(rows) - len(live)))
    return 0


if __name__ == "__main__":
    sys.exit(main())
