"""Generate TRANSLATION_TRACKER.md from the Java sources AND the Rust tree (HARDENING_BACKLOG §Q6.1).

Run from anywhere:
    python -I scripts/gen_translation_tracker.py

For every Java class in ffb-common / ffb-server / ffb-client-logic (ffb-java/ffb/<module>) it finds the
Rust file ON DISK and derives the row from the filesystem, so the tracker can no longer claim a file
that does not exist:

* Rust target: the predicted path if it exists, else the file with the same snake_case name in the
  same crate (preferring the same edition folder: bb2016 / bb2020 / bb2025 / mixed), else none.
* Status: `—` for excluded layers; `○` when no Rust file exists (this OVERRIDES any older hand-set
  status -- the old tracker had 77 `✓` rows naming files that did not exist); otherwise the previous
  hand-set `✓`/`~` is kept, defaulting to `~`.
* Driver (step files only, i.e. files with `impl Step for`): `live` when `step/driver.rs` dispatches
  the module (named by path, or glob-imported folder + module name), else `dead twin` -- an edition
  copy the engine never runs because the driver serves that edition from a shared step.
"""
import os
import re
from collections import defaultdict
from pathlib import Path

SCRIPT_DIR = Path(__file__).resolve().parent
REPO_ROOT = SCRIPT_DIR.parent.parent  # repo root (holds ffb-java/ and ffb-rust/)
JAVA_BASE = REPO_ROOT / "ffb-java" / "ffb"
RUST_BASE = REPO_ROOT / "ffb-rust" / "crates"
OUT_PATH = REPO_ROOT / "ffb-rust" / "TRANSLATION_TRACKER.md"
DRIVER = RUST_BASE / "ffb-engine" / "src" / "step" / "driver.rs"
EDITIONS = ("bb2016", "bb2020", "bb2025", "mixed")


def java_to_snake(name: str) -> str:
    s1 = re.sub('(.)([A-Z][a-z]+)', r'\1_\2', name)
    return re.sub('([a-z0-9])([A-Z])', r'\1_\2', s1).lower()


def get_ffb_rel(java_rel: str):
    """Strip com/fumbbl/ffb/ prefix, return list of path parts."""
    parts = list(Path(java_rel).parts)
    try:
        idx = parts.index('ffb') + 1
    except ValueError:
        return None
    return parts[idx:]


# Only Java's own JSON plumbing is excluded: serde replaces it. Everything else is tracked since the
# 2026-12-02 decision that the Rust server gets what the Java server has (FINISH_BACKLOG §R5); before
# that, db / handler / net / admin / commandline / request and report / stats / xml were all "—".
EXCLUDED_PREFIXES = ['ffb/json/']
EXCLUDED_PACKAGES_COMMON = {'json'}
SERVER_CRATE_PACKAGES = {'db', 'handler', 'net', 'admin', 'commandline', 'request'}
RUST_KEYWORDS = {'move', 'loop', 'match', 'type', 'mod', 'use', 'impl', 'trait', 'box', 'ref', 'in'}


# FINISH_BACKLOG R0.2b. A Java class with no Rust file of its own whose job a named Rust item does.
# Java's ffb-common factories are name -> constant lookups (`forName`, used by JSON decoding); Rust
# keeps the lookup on the type itself. A row listed here reads `—` with "replaced by ...".
# Checked 2026-12-04: each Rust item exists and has the lookup named.
REPLACED_BY = {
    'factory/AnimationTypeFactory.java': 'AnimationType::for_name (ffb-model model/animation_type.rs)',
    'factory/ApothecaryModeFactory.java': 'ApothecaryMode::from_name (ffb-model enums/apothecary.rs)',
    'factory/ApothecaryStatusFactory.java': 'ApothecaryStatus::from_name (ffb-model enums/apothecary.rs)',
    'factory/CardEffectFactory.java': 'CardEffect::from_name (ffb-model enums/card.rs)',
    'factory/CatchScatterThrowInModeFactory.java': 'CatchScatterThrowInMode::for_name (ffb-model model/catch_scatter_throw_in_mode.rs)',
    'factory/ClientStateIdFactory.java': 'ClientStateId::from_name (ffb-model enums/client.rs)',
    'factory/ConcedeGameStatusFactory.java': 'ConcedeGameStatus::from_name (ffb-model model/concede_game_status.rs)',
    'factory/DialogIdFactory.java': 'DialogId::for_name (ffb-model dialog/dialog_id.rs)',
    'factory/DirectionFactory.java': 'Direction::from_name (ffb-model enums/direction.rs)',
    'factory/GameStatusFactory.java': 'GameStatus::from_name (ffb-model enums/game.rs)',
    'factory/KickoffResultFactory.java': 'KickoffResult::from_name (ffb-model enums/kickoff_result.rs)',
    'factory/LeaderStateFactory.java': 'LeaderState::for_name (ffb-model model/leader_state.rs)',
    'factory/MechanicsFactory.java': 'mechanic::game_mechanic_for / roll_mechanic_for (ffb-engine mechanic/mod.rs)',
    'factory/ModelChangeDataTypeFactory.java': 'ModelChangeDataType::for_name (ffb-model enums/model_change.rs)',
    'factory/ModelChangeIdFactory.java': 'ModelChangeId::for_name (ffb-model enums/model_change.rs)',
    'factory/PassingDistanceFactory.java': 'PassingDistance::from_name (ffb-model enums/pass.rs)',
    'factory/PlayerActionFactory.java': 'PlayerAction::from_name (ffb-model enums/player.rs)',
    'factory/PlayerChoiceModeFactory.java': 'PlayerChoiceMode::for_name (ffb-model model/player_choice_mode.rs)',
    'factory/PushbackModeFactory.java': 'PushbackMode::for_name (ffb-model model/pushback_mode.rs)',
    'factory/ReportIdFactory.java': 'ReportId::for_name (ffb-model report/report_id.rs)',
    'factory/ReRollPropertyFactory.java': 'ReRollProperty::from_name (ffb-model enums/reroll.rs)',
    'factory/SendToBoxReasonFactory.java': 'SendToBoxReason::for_name (ffb-model model/send_to_box_reason.rs)',
    'factory/SkillUseFactory.java': 'SkillUse::for_name (ffb-model model/skill_use.rs)',
    'factory/SpecialEffectFactory.java': 'SpecialEffect::for_name (ffb-model model/special_effect.rs)',
    'factory/TeamStatusFactory.java': 'TeamStatus::from_name / from_id (ffb-model enums/team.rs)',
    'factory/TurnModeFactory.java': 'TurnMode::for_name (ffb-model model/turn_mode.rs)',
    'factory/application/NetCommandIdFactory.java': 'NetCommandId::from_name (ffb-model enums/net.rs)',
    'inducement/InducementDuration.java': 'enum InducementDuration (ffb-model enums/card.rs, all seven variants)',
}
# R4.6 (checked 12-08): server skill behaviours whose whole body is `registerModifier(new
# XModification())`. Rust keeps that registry in one place, keyed by SkillId and edition:
# `injury::modification::modification_for_skill` (ffb-engine injury/modification/mod.rs).
_MOD_REGISTRY = 'injury::modification::modification_for_skill (ffb-engine injury/modification/mod.rs) -> '
REPLACED_BY.update({
    'server/skillbehaviour/bb2020/BrutalBlockBehaviour.java': _MOD_REGISTRY + 'BrutalBlockModification',
    'server/skillbehaviour/bb2020/DwarfenScourgeBehaviour.java': _MOD_REGISTRY + 'AvOrInjModification',
    'server/skillbehaviour/bb2020/GhostlyFlamesBehaviour.java': _MOD_REGISTRY + 'GhostlyFlamesModification',
    'server/skillbehaviour/bb2020/MasterAssassinBehaviour.java': _MOD_REGISTRY + 'MasterAssassinModification',
    'server/skillbehaviour/bb2020/SlayerBehaviour.java': _MOD_REGISTRY + 'bb2020 SlayerModification',
    'server/skillbehaviour/bb2020/ToxinConnoisseurBehaviour.java': _MOD_REGISTRY + 'bb2020 ToxinConnoisseurModification',
    'server/skillbehaviour/bb2025/DwarvenScourgeBehaviour.java': _MOD_REGISTRY + 'AvOrInjModification',
    'server/skillbehaviour/bb2025/KrumpAndSmashBehaviour.java': _MOD_REGISTRY + 'bb2025 KrumpAndSmashModification',
    'server/skillbehaviour/bb2025/LoneFoulerBehaviour.java': _MOD_REGISTRY + 'bb2025 LoneFoulerModification',
    'server/skillbehaviour/bb2025/MasterAssassinBehaviour.java': _MOD_REGISTRY + 'bb2025 MasterAssassinModification',
    'server/skillbehaviour/bb2025/SlayerBehaviour.java': _MOD_REGISTRY + 'bb2025 SlayerModification',
    'server/skillbehaviour/bb2025/ToxinConnoisseurBehaviour.java': _MOD_REGISTRY + 'bb2025 ToxinConnoisseurModification',
    'server/skillbehaviour/mixed/CrushingBlowBehaviour.java': _MOD_REGISTRY + 'CrushingBlowModification',
    'server/skillbehaviour/mixed/OldProBehaviour.java': _MOD_REGISTRY + 'OldProModification',
    'server/skillbehaviour/mixed/RamBehaviour.java': _MOD_REGISTRY + 'AvOrInjModification',
    'server/skillbehaviour/mixed/SavageMaulingBehaviour.java': _MOD_REGISTRY + 'SavageMaulingModification',
    # The stat increases register a player modifier each; Rust has one file per edition with all of them.
    'server/skillbehaviour/bb2016/AgilityIncreaseBehaviour.java': 'AgilityIncreaseModifier (ffb-engine skill_behaviour/bb2016/stat_increase_behaviours.rs)',
    'server/skillbehaviour/bb2016/StrengthIncreaseBehaviour.java': 'StrengthIncreaseModifier (ffb-engine skill_behaviour/bb2016/stat_increase_behaviours.rs)',
    'server/skillbehaviour/bb2020/AgilityIncreaseBehaviour.java': 'AgilityIncreaseModifier (ffb-engine skill_behaviour/bb2020/stat_increase_behaviours.rs)',
    'server/skillbehaviour/bb2020/PassingIncreaseBehaviour.java': 'PassingIncreaseModifier (ffb-engine skill_behaviour/bb2020/stat_increase_behaviours.rs)',
    'server/skillbehaviour/bb2020/StrengthIncreaseBehaviour.java': 'StrengthIncreaseModifier (ffb-engine skill_behaviour/bb2020/stat_increase_behaviours.rs)',
    'server/skillbehaviour/bb2025/AgilityIncreaseBehaviour.java': 'AgilityIncreaseModifier (ffb-engine skill_behaviour/bb2025/stat_increase_behaviours.rs)',
    'server/skillbehaviour/bb2025/PassingIncreaseBehaviour.java': 'PassingIncreaseModifier (ffb-engine skill_behaviour/bb2025/stat_increase_behaviours.rs)',
    'server/skillbehaviour/bb2025/StrengthIncreaseBehaviour.java': 'StrengthIncreaseModifier (ffb-engine skill_behaviour/bb2025/stat_increase_behaviours.rs)',
    # Behaviours that only register a hook step: Rust's hook registry is step_hook::hooked_steps.
    'server/skillbehaviour/bb2016/SafeThrowBehaviour.java': 'step_hook::hooked_steps, bb2016 PassIntercept -> SAFE_THROW (ffb-engine skill_behaviour/step_hook.rs)',
    'server/skillbehaviour/bb2020/CloudBursterBehaviour.java': 'step_hook::hooked_steps, bb2020 PassIntercept -> CLOUD_BURSTER; the nested StepCloudBurster is step/bb2020/pass/step_cloud_burster.rs',
    # Java bb2020 and bb2025 AnimosityBehaviour differ only in their package; one Rust file serves both
    # (skill_behaviour/registry.rs routes bb2020 to it; test in animosity_behaviour.rs).
    'server/skillbehaviour/bb2020/AnimosityBehaviour.java': 'bb2025 AnimosityBehaviour (ffb-engine skill_behaviour/bb2025/animosity_behaviour.rs), identical Java body',
    # The abstract StepPass modifier base of PassBehaviour / TheBallistaBehaviour.
    'server/skillbehaviour/bb2020/AbstractPassBehaviour.java': 'the shared StepPass modifier in ffb-engine skill_behaviour/bb2020/pass_behaviour.rs (used by the_ballista_behaviour.rs)',
    'server/skillbehaviour/bb2025/AbstractPassBehaviour.java': 'the shared StepPass modifier in ffb-engine skill_behaviour/bb2025/pass_behaviour.rs (used by the_ballista_behaviour.rs)',
    # Server classes whose Rust home is another crate or another name (checked 12-08).
    'server/factory/InjuryTypeServerFactory.java': 'injury::make_injury_type (ffb-engine injury.rs)',
    # R4.6, 12-08: factories ported beside their type in another crate.
    'factory/PassResultFactory.java': 'ffb-mechanics pass_result_factory.rs (PassResult is a mechanics type)',
    'factory/ServerStatusFactory.java': 'ffb-protocol server_status_factory.rs (ServerStatus is a protocol type)',
    'factory/GazeModifierFactory.java': 'ffb-mechanics modifiers/gaze_modifier_factory.rs (beside the gaze modifiers)',
    'model/ISkillBehaviour.java': 'its three methods on ffb-engine model/skill_behaviour.rs SkillBehaviour; its one common-code caller (RosterPlayer.applyPlayerModifiersFromBehaviours) is skill_behaviour/registry.rs apply_player_modifiers_from_behaviours (behaviours sit above the model in the crate order)',
    'factory/GenerifiedModifierFactory.java': 'no generic base: each modifier factory carries its findModifiers (ffb-mechanics modifiers/*_modifier_factory.rs)',
    'server/util/UtilServerHttpClient.java': 'trait HttpClient + ReqwestHttpClient, the five methods (ffb-server request/fumbbl/util_fumbbl_request.rs)',
    'server/util/UtilServerReplay.java': 'ffb-server util/server_replay.rs (the server owns the replay sessions)',
    'server/util/UtilSkillBehaviours.java': 'skill_behaviour::registry::registry_for (ffb-engine skill_behaviour/registry.rs), the per-edition behaviour registry',
})

# Java classes nothing in ffb-java uses: not ported, with the evidence. Read `—`, "not needed: ...".
_NO_STATS_CALLER = 'IReport.addStats, the only user, has no caller in ffb-java (dice statistics for an outside consumer)'
NOT_NEEDED = {
    'stats/DicePoolStat.java': _NO_STATS_CALLER,
    'stats/DieBase.java': _NO_STATS_CALLER,
    'stats/DieStat.java': _NO_STATS_CALLER,
    'stats/DoubleDiceStat.java': _NO_STATS_CALLER,
    'stats/SingleDieStat.java': _NO_STATS_CALLER,
    'stats/TeamMapping.java': _NO_STATS_CALLER,
}

# Java classes with no Rust file and no Rust item doing their job yet: the backlog item that owns
# them (shown in the Driver column of the ○ row).
OWNED_BY = {
    'factory/ReportFactory.java': 'R5.1: report decoding by id',
}


def rust_ident(snake: str) -> str:
    """A Java name that is a Rust keyword carries a trailing underscore (Move.java -> move_.rs)."""
    return snake + '_' if snake in RUST_KEYWORDS else snake


def get_rust_target(java_rel: str, module_name: str):
    """The predicted (crate, path) -- the convention the port was written to."""
    for ex in EXCLUDED_PREFIXES:
        if ex in java_rel:
            return "—", "—"
    rel = get_ffb_rel(java_rel)
    if rel is None:
        return "—", "—"
    rel = [rust_ident(p) for p in rel[:-1]] + [rel[-1]]
    filename = rel[-1].replace('.java', '')
    snake = rust_ident(java_to_snake(filename))
    pkg = rel[0] if rel else 'root'

    if module_name == 'ffb-common':
        if len(rel) == 1:
            return "ffb-model", f"src/model/{snake}.rs"
        if pkg in EXCLUDED_PACKAGES_COMMON:
            return "—", "—"
        subpath = '/'.join(rel[1:-1])
        sub = f"{subpath}/{snake}.rs" if subpath else f"{snake}.rs"
        mapping = {
            'model': ("ffb-model", f"src/model/{sub}"),
            'skill': ("ffb-model", f"src/skill/{sub}"),
            'mechanics': ("ffb-mechanics", f"src/{sub}"),
            'modifiers': ("ffb-mechanics", f"src/modifiers/{sub}"),
            'net': ("ffb-protocol", f"src/{sub}"),
            'injury': ("ffb-model", f"src/injury/{sub}"),
            'inducement': ("ffb-model", f"src/inducement/{sub}"),
            'dialog': ("ffb-model", f"src/dialog/{sub}"),
            'kickoff': ("ffb-model", f"src/kickoff/{sub}"),
            'marking': ("ffb-model", f"src/marking/{sub}"),
            'factory': ("ffb-model", f"src/factory/{sub}"),
            'util': ("ffb-model", f"src/util/{sub}"),
            'option': ("ffb-model", f"src/option/{sub}"),
        }
        if pkg in mapping:
            return mapping[pkg]
        return "ffb-model", f"src/{pkg}/{sub}"

    if module_name == 'ffb-server':
        server_parts = rel[1:] if rel[0] == 'server' else rel
        if not server_parts:
            return "ffb-engine", f"src/{snake}.rs"
        server_pkg = server_parts[0]
        subpath = '/'.join(server_parts[1:-1])
        sub = f"{subpath}/{snake}.rs" if subpath else f"{snake}.rs"
        if server_pkg == 'step':
            return "ffb-engine", f"src/step/{sub}"
        if server_pkg == 'skillbehaviour':
            return "ffb-engine", f"src/skill_behaviour/{sub}"
        mapping = {
            'mechanic': ("ffb-engine", f"src/mechanic/{sub}"),
            'util': ("ffb-engine", f"src/util/{sub}"),
            'model': ("ffb-engine", f"src/model/{sub}"),
            'inducements': ("ffb-engine", f"src/inducements/{sub}"),
            'injury': ("ffb-engine", f"src/injury/{sub}"),
            'marking': ("ffb-engine", f"src/marking/{sub}"),
            'factory': ("ffb-engine", f"src/factory/{sub}"),
        }
        if server_pkg in mapping:
            return mapping[server_pkg]
        if server_pkg in SERVER_CRATE_PACKAGES:
            return "ffb-server", f"src/{server_pkg}/{sub}"
        if len(server_parts) == 1:
            return "ffb-engine", f"src/{snake}.rs"
        return "ffb-server", f"src/{server_pkg}/{sub}"

    if module_name == 'ffb-client-logic':
        return "ffb-client", "src/" + '/'.join(rel[:-1] + [snake + '.rs'])

    return "—", "—"


# ── the Rust tree, indexed by crate and by file name ──────────────────────────────────────────────
by_name = defaultdict(list)  # (crate, "file.rs") -> ["src/...", ...]
for crate_dir in RUST_BASE.iterdir():
    if not crate_dir.is_dir():
        continue
    for f in crate_dir.rglob("*.rs"):
        rel = f.relative_to(crate_dir).as_posix()
        if rel.startswith("target/"):
            continue
        by_name[(crate_dir.name, f.name)].append(rel)


def pick(cands, predicted):
    """One candidate path: the only one, or the one in the predicted edition folder; else None."""
    if len(cands) == 1:
        return cands[0]
    wanted = [p for p in Path(predicted).parts if p in EDITIONS]
    hits = [c for c in cands if wanted and wanted[0] in Path(c[1]).parts]
    if not wanted:
        hits = [c for c in cands if not any(e in Path(c[1]).parts for e in EDITIONS)]
    return hits[0] if len(hits) == 1 else None


def locate(crate: str, predicted: str):
    """(crate, path) of the Rust file actually on disk for a predicted target, or None. Falls back to
    the same file name in the predicted crate, then in any crate (several ports moved, e.g. the
    modifier factories live in ffb-mechanics)."""
    if crate == "—":
        return None
    if (RUST_BASE / crate / predicted).exists():
        return crate, predicted
    name = Path(predicted).name
    same = [(crate, p) for p in by_name.get((crate, name), [])]
    if same:
        return pick(same, predicted)
    anywhere = [(c, p) for (c, n), ps in by_name.items() if n == name for p in ps]
    return pick(anywhere, predicted) if anywhere else None


# ── driver.rs liveness for step files ─────────────────────────────────────────────────────────────
driver = DRIVER.read_text(encoding="utf-8") if DRIVER.exists() else ""
globbed = set(re.findall(r"use crate::(step(?:::\w+)+)::\*;", driver))


def driver_verdict(crate: str, rust_path: str) -> str:
    if crate != "ffb-engine" or not rust_path.startswith("src/step/"):
        return ""
    full = RUST_BASE / crate / rust_path
    if "impl Step for" not in full.read_text(encoding="utf-8", errors="replace"):
        return ""
    module = rust_path[len("src/"):-len(".rs")].replace("/", "::")  # step::bb2025::block::step_x
    parent, name = module.rsplit("::", 1)
    if module in driver or (parent in globbed and re.search(rf"\b{name}::", driver)):
        return "live"
    # The driver also names a step by its re-exported struct: `crate::step::bb2016::StepPushback`,
    # or a bare `StepMasterChef::new()` under a glob import of the folder (or of a parent folder).
    struct = "".join(p.capitalize() for p in name.split("_"))
    parts = parent.split("::")
    ancestors = ["::".join(parts[:k]) for k in range(len(parts), 0, -1)]
    if any(re.search(rf"\b{re.escape(a)}::{struct}\b", driver) for a in ancestors):
        return "live"
    if any(a in globbed for a in ancestors) and re.search(rf"(?<![:\w]){struct}::", driver):
        return "live"
    return "dead twin"


# ── previous hand-set statuses (kept only where the Rust file exists) ─────────────────────────────
existing_status = {}
if OUT_PATH.exists():
    for line in OUT_PATH.read_text(encoding='utf-8').splitlines():
        m = re.match(r'\|\s*`([^`]+\.java)`\s*\|[^|]*\|[^|]*\|\s*([○~✓—])\s*\|', line)
        if m:
            existing_status[m.group(1)] = m.group(2)

modules = [
    ("ffb-common", JAVA_BASE / "ffb-common/src/main/java"),
    ("ffb-server", JAVA_BASE / "ffb-server/src/main/java"),
    ("ffb-client-logic", JAVA_BASE / "ffb-client-logic/src/main/java"),
]

sections = {}
CLIENT_KEPT = "not ported: the Java Swing client is kept (user 2026-12-09)"

demoted = 0
for module_name, java_src in modules:
    if not java_src.exists():
        raise SystemExit(f"missing Java sources: {java_src}")
    entries = []
    for f in sorted(java_src.rglob("*.java")):
        rel = f.relative_to(java_src).as_posix()
        crate, predicted = get_rust_target(rel, module_name)
        display = rel.replace('com/fumbbl/ffb/', '')
        if crate == "—":
            entries.append((display, "—", "—", "—", ""))
            continue
        found = locate(crate, predicted)
        if found is None and display in REPLACED_BY:
            entries.append((display, "—", "replaced by " + REPLACED_BY[display], "—", ""))
            continue
        if found is None and module_name == 'ffb-common' and display in NOT_NEEDED:
            entries.append((display, "—", "not needed: " + NOT_NEEDED[display], "—", ""))
            continue
        if found is None and module_name == 'ffb-client-logic':
            # FINISH_BACKLOG R0.2b. The Java Swing client runs unchanged against the Rust server,
            # so a client-logic class bound to Swing / AWT is GUI and is not ported. The rule reads
            # the class's own imports; everything else stays ○ for ffb-client to hold.
            try:
                src = f.read_text(encoding='utf-8', errors='replace')
            except OSError:
                src = ''
            gui = sorted(set(re.findall(r'^import\s+(java\.awt|javax\.swing)\b', src, re.M)))
            if gui:
                entries.append((display, "—", "not ported: GUI, imports " + " and ".join(gui), "—", ""))
                continue
            # User decision 2026-12-09: the rest of the Java client logic is out of scope -- the
            # Java Swing client is kept and plays on the Rust server; ffb-client stays partial.
            entries.append((display, "—", CLIENT_KEPT, "—", ""))
            continue
        if module_name == 'ffb-client-logic' and found is not None \
                and existing_status.get(display) != "✓":
            # The same decision for a client class ffb-client holds only in part.
            fcrate, fpath = found
            entries.append((display, fcrate, fpath + " (partial; " + CLIENT_KEPT + ")", "—", ""))
            continue
        if found is None:
            if existing_status.get(display) in ("✓", "~"):
                demoted += 1
            owner = OWNED_BY.get(display, "") if module_name == 'ffb-common' else ""
            entries.append((display, crate, predicted, "○", owner))
            continue
        status = existing_status.get(display) if existing_status.get(display) in ("✓", "~") else "~"
        fcrate, fpath = found
        entries.append((display, fcrate, fpath, status, driver_verdict(fcrate, fpath)))
    sections[module_name] = entries
    print(f"{module_name}: {len(entries)} files")

counts = defaultdict(int)
for entries in sections.values():
    for e in entries:
        counts[e[3]] += 1
        if e[4] in ("live", "dead twin"):
            counts[e[4]] += 1

lines = [
    "# FFB Java to Rust 1:1 Translation Tracker\n\n",
    "<!-- Generated from the Java sources and the Rust tree. Regenerate: python -I scripts/gen_translation_tracker.py -->\n\n",
    "Every Java class in ffb-common, ffb-server and ffb-client-logic (`ffb-java/ffb/`) against the Rust file\n",
    "that holds its port, located on disk. A row can only say `~`/`✓` when that file exists.\n\n",
    "## Legend\n\n",
    "- `○` no Rust file found\n",
    "- `~` Rust file exists (not marked done by hand)\n",
    "- `✓` Rust file exists and was marked 1:1 by hand (kept across regenerations)\n",
    "- `—` not translated by design: Java's JSON plumbing (`ffb/json/`, serde replaces it), or\n",
    "  \"replaced by\" a named Rust item that does the class's job (`REPLACED_BY` in the generator), or\n",
    "  client logic: the Java Swing client is kept and plays on the Rust server (user 2026-12-09)\n",
    "- A `○` row may name the backlog item that owns it in the Driver column\n",
    "- **Driver** (step files only): `live` = dispatched by `step/driver.rs`; `dead twin` = an edition copy\n",
    "  the engine never runs (the driver serves that edition from a shared step)\n\n",
    "Not listed, not translated by design: `ffb-ai` (MCTS, simulation, strategy; user decision 2026-12-02,\n",
    "its parity harness stays Java), `ffb-client` (the Swing GUI, which runs unchanged on the Rust server),\n",
    "`ffb-tools`, `ffb-resources`. A row says a file exists, not that it is complete or connected: see\n",
    "`docs/FINISH_BACKLOG.md` §R4 (dead twins, stubs) and §R5 (server features not yet connected).\n\n",
    "## Summary\n\n",
    "| Metric | Count |\n|--------|-------|\n",
    f"| Rust file found, done (✓) | {counts['✓']} |\n",
    f"| Rust file found (~) | {counts['~']} |\n",
    f"| No Rust file (○) | {counts['○']} |\n",
    f"| Not translated (—) | {counts['—']} |\n",
    f"| Step files: live / dead twin | {counts['live']} / {counts['dead twin']} |\n\n",
    "---\n\n",
]
for module_name, entries in sections.items():
    lines.append(f"## Module: {module_name}\n\n")
    by_pkg = defaultdict(list)
    for e in entries:
        parts = e[0].split('/')
        if module_name == 'ffb-server' and len(parts) > 3 and parts[1] in ('step', 'skillbehaviour'):
            key = '/'.join(parts[:3])
        elif len(parts) > 2:
            key = '/'.join(parts[:2])
        else:
            key = parts[0] if len(parts) > 1 else 'root'
        by_pkg[key].append(e)
    for pkg in sorted(by_pkg):
        pe = by_pkg[pkg]
        lines.append(f"### {pkg}/ ({len(pe)} files)\n\n")
        lines.append("| Java File | Rust Crate | Rust Target | Status | Driver |\n")
        lines.append("|-----------|-----------|-------------|--------|--------|\n")
        for display, crate, path, status, drv in pe:
            lines.append(f"| `{display}` | `{crate}` | `{path}` | {status} | {drv} |\n")
        lines.append("\n")

OUT_PATH.write_text(''.join(lines), encoding='utf-8')
names = {"✓": "done", "~": "found", "○": "missing", "—": "excluded"}
print({names.get(k, k): v for k, v in counts.items()}, f"demoted {demoted} rows that claimed a missing Rust file")
