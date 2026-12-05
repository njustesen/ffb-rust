"""Emit Java-side XML mirrors of the hand-drafted parity teams.

The source of truth is checked-in data the teams were drafted into ONCE:
  data/rosters/<edition>/roster_<race>.json   (audited roster data)
  data/teams/<edition>/team_<race>.json       (hand-drafted team specs)

This script only CONVERTS that data into the XML formats the Java engine
loads (it makes no drafting decisions):
  <server>/rosters/roster_<race>_<edition>.xml   roster id "<race>.<edition>"
  <server>/teams/team_<race>_parity{25|20|16}_{home|away}.xml
                                                 team id  team<Race>Parity{25|20|16}{Home|Away}

Team special rules: only names Java's SpecialRule enum resolves are emitted,
and the same filtered list is written back into the team JSON so the Rust
side uses the identical set ("Favoured of..." maps to "Favoured of Chaos
Undivided"; unknown rules like "Team Captain"/"Favoured of Hashut" are
dropped on both sides).

Usage: python scripts/gen_java_parity_data.py [--check]
"""

import json
import re
import sys
from pathlib import Path
from xml.sax.saxutils import escape

ROOT = Path(__file__).parent.parent
SERVER_DIRS = [
    # IN-REPO ONLY. `niels/ffb` is a non-touched reference checkout (ffb-rust/CLAUDE.md); the
    # harness resolves rosters/teams under ffb-java/ffb/ffb-server and nothing else.
    ROOT.parent / "ffb-java" / "ffb" / "ffb-server",
]
SPECIAL_RULE_JAVA = (ROOT.parent / "ffb-java" / "ffb" / "ffb-common" / "src" / "main"
                     / "java" / "com" / "fumbbl" / "ffb" / "model" / "SpecialRule.java")

EDITIONS = {"bb2016": "16", "bb2020": "20", "bb2025": "25"}
SPECIAL_RULE_ALIASES = {"Favoured of...": "Favoured of Chaos Undivided"}


def java_special_rules() -> set[str]:
    text = SPECIAL_RULE_JAVA.read_text(encoding="utf-8")
    return {m.lower() for m in re.findall(r'\("([^"]+)"\)', text)}


def pascal(race: str) -> str:
    return "".join(w.capitalize() for w in race.split("_"))


def skill_xml(s) -> str:
    if isinstance(s, dict):
        return f'<skill value="{escape(str(s["value"]))}">{escape(s["name"])}</skill>'
    return f"<skill>{escape(s)}</skill>"


def roster_xml(d: dict, roster_id: str, drafted_star_ids: set = frozenset()) -> str:
    L = ['<?xml version="1.0" encoding="UTF-8"?>', "", f'<roster id="{roster_id}">']
    L.append(f"\t<name>{escape(d['name'])}</name>")
    L.append(f"\t<reRollCost>{d['reroll_cost']}</reRollCost>")
    L.append(f"\t<maxReRolls>{d.get('max_rerolls', 8)}</maxReRolls>")
    L.append(f"\t<apothecary>{'true' if d.get('apothecary') else 'false'}</apothecary>")
    if d.get("undead"):
        L.append("\t<undead>true</undead>")
    if d.get("necromancer"):
        L.append("\t<necromancer>true</necromancer>")
    rp = d.get("raised_position_id")
    if rp and any(p["id"] == rp for p in d["positions"]):
        L.append(f"\t<raisedPositionId>{escape(rp)}</raisedPositionId>")
    # ROSTER-level keywords. Java `Roster.hasVampireLord()` reads them, and the bb2016/bb2020
    # `InjuryMechanic.canRaiseDead` treats a Vampire Lord roster like Masters of Undeath. Only the
    # POSITION keywords were emitted until 2026-11-11, so Java's vampire rosters silently lost the
    # keyword the JSON (and FUMBBL's original roster_vampire.xml) carry: Rust raised a Thrall from a
    # killed opponent and Java did not (dark_elf_league_fumbbl vs vampire bb2020 seed 2, BACKLOG §I.4).
    rkws = d.get("keywords") or []
    if rkws:
        L.append("\t<keywords>")
        for k in rkws:
            L.append(f"\t\t<keyword>{escape(k)}</keyword>")
        L.append("\t</keywords>")
    # The roster JSON keeps Infamous Staff in their own list; Java has them as ordinary
    # <position>s. Only a drafted one is emitted (§M 2b(n), Josef Bugman on halfling_sk).
    staff = [p for p in d.get("infamous_staff") or [] if p["id"] in drafted_star_ids]
    for p in d["positions"] + staff:
        if p.get("type") in ("Star", "Infamous Staff") and p["id"] not in drafted_star_ids:
            continue
        L.extend(position_xml_lines(p))
    L.append("</roster>")
    return "\n".join(L) + "\n"


def position_xml_lines(p: dict) -> list[str]:
    """One roster <position> as Java's roster XML has it (tab-indented lines)."""
    L = []
    L.append(f'\t<position id="{escape(p["id"])}">')
    L.append(f"\t\t<quantity>{p['quantity']}</quantity>")
    L.append(f"\t\t<name>{escape(p['name'])}</name>")
    if p.get("display_name"):
        L.append(f"\t\t<displayName>{escape(p['display_name'])}</displayName>")
    L.append(f"\t\t<type>{escape(p.get('type', 'Regular'))}</type>")
    L.append(f"\t\t<cost>{p['cost']}</cost>")
    L.append(f"\t\t<movement>{p['ma']}</movement>")
    L.append(f"\t\t<strength>{p['st']}</strength>")
    L.append(f"\t\t<agility>{p['ag']}</agility>")
    L.append(f"\t\t<passing>{p.get('pa', 0)}</passing>")
    L.append(f"\t\t<armour>{p['av']}</armour>")
    skills = p.get("skills", [])
    if skills:
        L.append("\t\t<skillList>")
        for s in skills:
            L.append(f"\t\t\t{skill_xml(s)}")
        L.append("\t\t</skillList>")
    else:
        L.append("\t\t<skillList/>")
    cats = p.get("skill_categories") or {}
    L.append("\t\t<skillCategoryList>")
    for c in cats.get("normal", []):
        L.append(f"\t\t\t<normal>{escape(c)}</normal>")
    for c in cats.get("double", []):
        L.append(f"\t\t\t<double>{escape(c)}</double>")
    L.append("\t\t</skillCategoryList>")
    kws = p.get("keywords") or []
    if kws:
        L.append("\t\t<keywords>")
        for k in kws:
            L.append(f"\t\t\t<keyword>{escape(k)}</keyword>")
        L.append("\t\t</keywords>")
    L.append("\t</position>")
    return L


def team_xml(team: dict, roster: dict, roster_id: str, side: str, suffix: str,
             squad: str | None = None) -> str:
    # The team id must be the SQUAD name (the team_<squad>.json stem), not the roster race:
    # ffb-parity passes runner::java_team_id(<CLI matchup name>, ..) = the squad name in
    # PascalCase, and the CLI matchup name IS the file stem. For an R3 VARIANT
    # (team_chaos_chaostroll.json, race "chaos") the two differ, and keying off `race` gave
    # every variant of a cell the SAME <team id=..> -- so Java either could not find the id
    # ffb-parity asked for, or loaded the wrong variant.
    race = squad if squad is not None else team["race"]
    team_id = f"team{pascal(race)}Parity{suffix}{side.capitalize()}"
    pos_by_id = {p["id"]: p for p in roster["positions"] + (roster.get("infamous_staff") or [])}
    L = ['<?xml version="1.0" encoding="UTF-8"?>', "", f'<team id="{team_id}">', ""]
    L.append(f"\t<coach>{side.capitalize()}</coach>")
    L.append(f"\t<name>{escape(roster['name'])} Parity{suffix} {side.capitalize()}</name>")
    L.append(f"\t<race>{escape(roster['name'])}</race>")
    L.append(f"\t<rosterId>{escape(roster_id)}</rosterId>")
    L.append(f"\t<reRolls>{team['rerolls']}</reRolls>")
    L.append(f"\t<fanFactor>{team['fan_factor']}</fanFactor>")
    L.append(f"\t<dedicatedFans>{team['dedicated_fans']}</dedicatedFans>")
    L.append(f"\t<apothecaries>{team['apothecaries']}</apothecaries>")
    # Sideline Staff, 0-6 each at 10,000 gold. Hardcoded to 0 here until 2026-09-10, so no
    # parity team ever had a single member of staff and the Brilliant Coaching / Cheering
    # Fans kick-off results were decided 0-against-0 in every game ever measured. See
    # docs/PARITY_COVERAGE_REQUIREMENTS.md sec.19 defect 3.
    L.append(f"\t<cheerleaders>{team['cheerleaders']}</cheerleaders>")
    L.append(f"\t<assistantCoaches>{team['assistant_coaches']}</assistantCoaches>")
    L.append(f"\t<currentTeamValue>{team['team_value']}</currentTeamValue>")
    L.append("\t<division>[X]</division>")
    L.append(f"\t<treasury>{team['treasury']}</treasury>")
    rules = team.get("special_rules") or []
    if rules:
        L.append("\t<specialRules>")
        for r in rules:
            L.append(f"\t\t<rule>{escape(r)}</rule>")
        L.append("\t</specialRules>")
    else:
        L.append("\t<specialRules/>")
    L.append("")
    for pl in team["players"]:
        pos = pos_by_id[pl["position_id"]]
        pname = pos.get("display_name") or pos["name"]
        L.append(f'\t<player nr="{pl["nr"]}" id="{team_id}{pl["nr"]}">')
        L.append(f"\t\t<name>{escape(pname)} {pl['nr']}</name>")
        L.append("\t\t<gender>male</gender>")
        L.append(f"\t\t<positionId>{escape(pl['position_id'])}</positionId>")
        # BACKLOG §M phase 2: a skilled squad (data/teams_skills) carries advancement skills per
        # player. Java's RosterPlayer reads them into its skill list (with the `value`
        # attribute), then adds the position's own skills; Rust loads them as `extra_skills`.
        if pl.get("skills"):
            L.append("\t\t<skillList>")
            for s in pl["skills"]:
                L.append(f"\t\t\t{skill_xml(s)}")
            L.append("\t\t</skillList>")
        else:
            L.append("\t\t<skillList/>")
        L.append('\t\t<playerStatistics currentSpps="0"/>')
        L.append("\t</player>")
    L.append("</team>")
    return "\n".join(L) + "\n"


def main() -> int:
    check = "--check" in sys.argv
    known_rules = java_special_rules()
    wrote, mismatched = 0, 0

    def emit(path: Path, content: str):
        nonlocal wrote, mismatched
        if check:
            if not path.exists() or path.read_text(encoding="utf-8") != content:
                print(f"MISMATCH {path}")
                mismatched += 1
            return
        # Never rewrite an identical file: a parity run in flight reads these at JVM start, and a
        # rewrite could hand it a half-written file.
        if path.exists() and path.read_text(encoding="utf-8") == content:
            return
        path.parent.mkdir(parents=True, exist_ok=True)
        path.write_text(content, encoding="utf-8")
        wrote += 1

    # data/teams_skills holds the §M phase-2 SKILLED variants (scripts/draft_skill_squads.py),
    # kept out of data/teams so the certified mirror/cross/star sweeps never pick them up.
    for edition, suffix in EDITIONS.items():
        # R3.4d: the Infamous Coaching Staff each squad's roster offers but did not draft, as
        # (roster JSON position, Java roster-XML position) pairs. ffb-parity's hire gate splices
        # them into both engines' rosters, as it does the stars (src/stars.rs).
        staff_catalog = {}
        # data/teams_stats: the §M phase-2b(h) stat-increase squads (scripts/draft_stat_squads.py).
        team_files = sorted((ROOT / "data" / "teams" / edition).glob("team_*.json")) \
            + sorted((ROOT / "data" / "teams_skills" / edition).glob("team_*.json")) \
            + sorted((ROOT / "data" / "teams_stats" / edition).glob("team_*.json"))
        for tf in team_files:
            race = tf.stem.replace("team_", "")
            team = json.loads(tf.read_text(encoding="utf-8"))
            # A squad normally shares its name with its roster file. R3 VARIANTS
            # (docs/PARITY_COVERAGE_REQUIREMENTS.md §8) do not: `team_old_world_alliance_ogre`
            # reuses `roster_old_world_alliance`, naming it through its own `roster_id` field —
            # exactly how the Rust side resolves it (make_team_from_file matches on roster_id).
            rpath = ROOT / "data" / "rosters" / edition / f"roster_{race}.json"
            if rpath.exists():
                roster = json.loads(rpath.read_text(encoding="utf-8"))
            else:
                roster = None
                for cand in sorted((ROOT / "data" / "rosters" / edition).glob("roster_*.json")):
                    d = json.loads(cand.read_text(encoding="utf-8"))
                    if d["id"] == team["roster_id"]:
                        roster = d
                        break
                if roster is None:
                    raise SystemExit(
                        f"{tf}: no roster_{race}.json and no roster with id "
                        f"{team['roster_id']!r} in data/rosters/{edition}")
            # filter special rules to the Java-resolvable set; persist into the
            # team JSON so Rust uses the identical list
            raw = roster.get("special_rules") or []
            filtered = []
            for r in raw:
                r = SPECIAL_RULE_ALIASES.get(r, r)
                if r.lower() in known_rules:
                    filtered.append(r)
            if team.get("special_rules") != filtered:
                team["special_rules"] = filtered
                if not check:
                    tf.write_text(json.dumps(team, indent=2) + "\n", encoding="utf-8")
            roster_id = f"{race}.{edition}"
            # No star players. A star on a Team Draft List is an Inducement, needing its
            # gold cost AND 2 Skill Points in Matched Play, and a mirror match has no
            # inducement gold; the squads field none (docs/PARITY_COVERAGE_REQUIREMENTS.md
            # sec.19). Un-drafted Star / Infamous Staff positions in a roster stay filtered
            # out of the emitted roster XML by roster_xml().
            if team.get("stars"):
                raise SystemExit(
                    f"{tf}: spec carries a 'stars' list. Star players are Inducements and"
                    f" are not drafted onto parity squads -- see"
                    f" docs/PARITY_COVERAGE_REQUIREMENTS.md sec.19.")
            # §M 2b(n): a skill squad may field an Infamous Staff member (Josef Bugman,
            # scripts/draft_skill_squads.py INFAMOUS_STAFF); keep exactly the drafted staff /
            # star positions in this squad's own roster XML.
            drafted = {pl["position_id"] for pl in team["players"]}
            offered_staff = [p for p in roster.get("infamous_staff") or [] if p["id"] not in drafted]
            if offered_staff:
                staff_catalog[race] = [
                    {"position": p, "position_xml": "\n".join(position_xml_lines(p)) + "\n"}
                    for p in offered_staff]
            for server in SERVER_DIRS:
                emit(server / "rosters" / f"roster_{race}_{edition}.xml",
                     roster_xml(roster, roster_id, drafted))
                for side in ("home", "away"):
                    emit(server / "teams" / f"team_{race}_parity{suffix}_{side}.xml",
                         team_xml(team, roster, roster_id, side, suffix, squad=race))
        emit(ROOT / "data" / "infamous_staff" / f"{edition}.json",
             json.dumps({"edition": edition, "squads": staff_catalog}, indent=1) + "\n")
    if check:
        print(f"{mismatched} mismatched files")
        return 1 if mismatched else 0
    print(f"wrote {wrote} XML files across {len(SERVER_DIRS)} server dirs")
    return 0


if __name__ == "__main__":
    sys.exit(main())
