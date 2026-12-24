#!/usr/bin/env python3
"""Generate the fast core's copies of the engine's plain enums (FAST_CORE_SPEC F3.2).

Reads the enum definitions in ffb-model and writes
  crates/ffb-fast/src/enums.rs               the same variants in the same order, repr(u8)
  crates/ffb-fast-bridge/src/enum_tests.rs   a test that each pair has equal discriminants

`--check` regenerates in memory and exits 1 when a checked-in file differs (source drift).
No other process is started.
"""
import re
import sys
from pathlib import Path

ROOT = Path(__file__).resolve().parent.parent
MODEL = ROOT / "crates" / "ffb-model" / "src"
OUT_ENUMS = ROOT / "crates" / "ffb-fast" / "src" / "enums.rs"
OUT_TESTS = ROOT / "crates" / "ffb-fast-bridge" / "src" / "enum_tests.rs"
OUT_MAPS = ROOT / "crates" / "ffb-fast-bridge" / "src" / "enum_maps.rs"

# (enum name, source file under ffb-model/src, path of the type as the bridge names it)
ENUMS = [
    ("TurnMode", "enums/turn.rs", "ffb_model::enums::TurnMode"),
    ("PlayerAction", "enums/player.rs", "ffb_model::enums::PlayerAction"),
    ("Weather", "enums/weather.rs", "ffb_model::enums::Weather"),
    ("GameStatus", "enums/game.rs", "ffb_model::enums::GameStatus"),
    ("LeaderState", "enums/reroll.rs", "ffb_model::enums::LeaderState"),
    ("ApothecaryMode", "enums/apothecary.rs", "ffb_model::enums::ApothecaryMode"),
    ("SkillId", "enums/skill_id.rs", "ffb_model::enums::SkillId"),
    ("StepId", "../../ffb-engine/src/step/framework.rs", "ffb_engine::step::StepId"),
]

# Keys of the fast core's `ParamKey` that are not an engine `StepParameter`: (name, doc lines).
# They come after the engine's keys, so the engine's keys keep their numbers.
FAST_ONLY_PARAM_KEYS = [
    ("FoulDoubles", [
        "Not an engine parameter (`FAST_ONLY_PARAM_KEYS` of `scripts/fast_gen_enums.py`). The",
        "engine's `InjuryResult` carries its dice; the fast `Injury` does not, and the referee",
        "reads two facts of them: `StepFoul` publishes them here (bit 0: the armour dice are a",
        "double, bit 1: the injury dice are), and `StepReferee`, the only step that takes the",
        "key, consumes it.",
    ]),
    ("InjuryResultShared", [
        "Not an engine parameter (`FAST_ONLY_PARAM_KEYS` of `scripts/fast_gen_enums.py`). The",
        "engine's steps that took one published `InjuryResult` hold one object",
        "(`DriverStepStack::sync_injury_result`): what the running `StepApothecary` does to it",
        "shows in every other holder. The fast `StepApothecary` publishes its result here after",
        "each execution (`apothecary::share`); the Apothecary entries of the same mode that hold",
        "a result take it, and `StepEndBlocking`, the one step that consumes INJURY_RESULT (no",
        "step below it holds the same result), consumes it.",
    ]),
]


def variants(name, rel):
    text = (MODEL / rel).read_text(encoding="utf-8")
    m = re.search(r"pub enum %s\s*\{" % re.escape(name), text)
    if not m:
        sys.exit(f"{rel}: enum {name} not found")
    depth, i = 1, m.end()
    while depth:
        c = text[i]
        depth += (c == "{") - (c == "}")
        i += 1
    body = text[m.end():i - 1]
    out = []
    for line in body.splitlines():
        code = line.split("//")[0].strip()
        if not code or code.startswith("#"):
            continue
        # Several variants may share a line.
        for token in code.split(","):
            token = token.strip()
            if not token:
                continue
            if not re.fullmatch(r"[A-Z][A-Za-z0-9_]*", token):
                sys.exit(f"{rel}: enum {name}: not a plain variant: {line.strip()!r}")
            out.append(token)
    if len(out) > 256:
        sys.exit(f"{name}: {len(out)} variants do not fit a byte")
    return out


def enum_body(name, rel):
    text = (MODEL / rel).read_text(encoding="utf-8")
    m = re.search(r"pub enum %s\s*\{" % re.escape(name), text)
    if not m:
        sys.exit(f"{rel}: enum {name} not found")
    depth, i = 1, m.end()
    while depth:
        c = text[i]
        depth += (c == "{") - (c == "}")
        i += 1
    return text[m.end():i - 1]


def data_variant_names(name, rel):
    """Variant names of an enum whose variants carry data: the identifiers at nesting depth 0."""
    body = "\n".join(line.split("//")[0] for line in enum_body(name, rel).splitlines())
    out, depth, token, expect = [], 0, "", True
    for c in body:
        if c in "({[<":
            depth += 1
        elif c in ")}]>":
            depth -= 1
        if depth == 0 and expect and (c.isalnum() or c == "_"):
            token += c
            continue
        if token:
            out.append(token)
            token, expect = "", False
        if depth == 0 and c == ",":
            expect = True
    if token:
        out.append(token)
    bad = [t for t in out if not re.fullmatch(r"[A-Z][A-Za-z0-9]*", t)]
    if bad:
        sys.exit(f"{rel}: enum {name}: unexpected variant names {bad}")
    return out


def label_consts():
    """(constant name, string value) of `step::generator::sequence::labels`, in source order."""
    rel = "../../ffb-engine/src/step/generator/sequence.rs"
    text = (MODEL / rel).read_text(encoding="utf-8")
    start = text.index("pub mod labels {")
    end = text.index("pub fn from_java", start)
    return re.findall(r'pub const (\w+): &str = "(\w+)";', text[start:end])


def generate():
    enums = [(name, path, variants(name, rel)) for name, rel, path in ENUMS]
    e = ["//! Generated by `scripts/fast_gen_enums.py` from the enums of `ffb-model`. Do not edit.",
         "//!",
         "//! Same variants, same order, one byte each, so the bridge converts by number;",
         "//! `ffb-fast-bridge/src/enum_tests.rs` holds the pairs equal.",
         ""]
    for name, _, vs in enums:
        e.append("#[allow(non_camel_case_types, clippy::upper_case_acronyms)]")
        e.append("#[derive(Clone, Copy, PartialEq, Eq, Debug)]")
        e.append("#[repr(u8)]")
        e.append(f"pub enum {name} {{")
        for v in vs:
            e.append(f"    {v},")
        e.append("}")
        e.append("")
        e.append(f"impl {name} {{")
        e.append(f"    pub const COUNT: usize = {len(vs)};")
        e.append(f"    pub const ALL: [{name}; {len(vs)}] = [")
        for v in vs:
            e.append(f"        {name}::{v},")
        e.append("    ];")
        e.append("")
        e.append("    /// The variant of a discriminant; panics above `COUNT`.")
        e.append("    #[inline]")
        e.append(f"    pub const fn from_u8(n: u8) -> {name} {{")
        e.append("        Self::ALL[n as usize]")
        e.append("    }")
        e.append("}")
        e.append("")
    # Goto labels: `Label::None` (0) is "no label", then the engine's constants in source order.
    labels = label_consts()
    e.append("/// A goto label of the step stack (`step::generator::sequence::labels`); `None` = no label.")
    e.append("#[allow(non_camel_case_types, clippy::upper_case_acronyms)]")
    e.append("#[derive(Clone, Copy, PartialEq, Eq, Debug)]")
    e.append("#[repr(u8)]")
    e.append("pub enum Label {")
    e.append("    None,")
    for const, _ in labels:
        e.append(f"    {const},")
    e.append("}")
    e.append("")
    e.append("impl Label {")
    e.append(f"    pub const COUNT: usize = {len(labels) + 1};")
    e.append(f"    pub const ALL: [Label; {len(labels) + 1}] = [")
    e.append("        Label::None,")
    for const, _ in labels:
        e.append(f"        Label::{const},")
    e.append("    ];")
    e.append("    /// The engine's label string; empty for `None`.")
    e.append(f"    pub const NAMES: [&'static str; {len(labels) + 1}] = [")
    e.append('        "",')
    for _, value in labels:
        e.append(f'        "{value}",')
    e.append("    ];")
    e.append("")
    e.append("    #[inline]")
    e.append("    pub const fn from_u8(n: u8) -> Label {")
    e.append("        Self::ALL[n as usize]")
    e.append("    }")
    e.append("")
    e.append("    #[inline]")
    e.append("    pub const fn name(self) -> &'static str {")
    e.append("        Self::NAMES[self as usize]")
    e.append("    }")
    e.append("}")
    e.append("")
    # Step parameter keys: the variant names of the engine's `StepParameter`.
    keys = data_variant_names("StepParameter", "../../ffb-engine/src/step/framework.rs")
    if len(keys) > 256:
        sys.exit("StepParameter: too many variants for a byte")
    e.append("/// The key of a step parameter: the variant names of the engine's `StepParameter`.")
    e.append("#[derive(Clone, Copy, PartialEq, Eq, Debug)]")
    e.append("#[repr(u8)]")
    e.append("pub enum ParamKey {")
    for k in keys:
        e.append(f"    {k},")
    for k, doc in FAST_ONLY_PARAM_KEYS:
        if k in keys:
            sys.exit(f"ParamKey: the fast-only key {k} is now an engine StepParameter")
        for line in doc:
            e.append(f"    /// {line}")
        e.append(f"    {k},")
    e.append("}")
    e.append("")
    e.append("impl ParamKey {")
    e.append(f"    pub const COUNT: usize = {len(keys) + len(FAST_ONLY_PARAM_KEYS)};")
    e.append("}")
    e.append("")
    t = ["//! Generated by `scripts/fast_gen_enums.py`. Do not edit.",
         "//! Each fast-core enum has the discriminants of the engine enum it copies.",
         ""]
    t.append("#[test]")
    t.append("fn labels_have_the_engine_strings() {")
    t.append("    use ffb_engine::step::generator::sequence::labels as l;")
    t.append("    use ffb_fast::enums::Label;")
    t.append("    assert_eq!(Label::None.name(), \"\");")
    for const, _ in labels:
        t.append(f"    assert_eq!(Label::{const}.name(), l::{const});")
    t.append("}")
    t.append("")
    for name, path, vs in enums:
        fn = re.sub(r"(?<!^)(?=[A-Z])", "_", name).lower()
        t.append("#[test]")
        t.append("#[allow(non_snake_case)]")
        t.append(f"fn {fn}_has_the_engine_discriminants() {{")
        t.append(f"    let pairs: [(u8, u8, &str); {len(vs)}] = [")
        for v in vs:
            t.append(f"        ({path}::{v} as u8, ffb_fast::enums::{name}::{v} as u8, \"{v}\"),")
        t.append("    ];")
        t.append("    for (engine, fast, name) in pairs {")
        t.append("        assert_eq!(engine, fast, \"{name}\");")
        t.append("    }")
        t.append("}")
        t.append("")
    step_ids = next(vs for name, _, vs in enums if name == "StepId")
    m = ["//! Generated by `scripts/fast_gen_enums.py`. Do not edit.",
         "//! Tables the bridge needs to go from an engine value to the fast-core one.",
         "",
         "use ffb_engine::step::StepId as EngineStepId;",
         "use ffb_fast::enums::StepId;",
         "",
         "/// Every engine step id with its fast-core copy.",
         f"pub const STEP_IDS: [(EngineStepId, StepId); {len(step_ids)}] = ["]
    for v in step_ids:
        m.append(f"    (EngineStepId::{v}, StepId::{v}),")
    m.append("];")
    m.append("")
    skill_ids = next(vs for name, _, vs in enums if name == "SkillId")
    m.append("/// Every engine skill id with its fast-core copy.")
    m.append(f"pub const SKILL_IDS: [(ffb_model::enums::SkillId, ffb_fast::enums::SkillId); {len(skill_ids)}] = [")
    for v in skill_ids:
        m.append(f"    (ffb_model::enums::SkillId::{v}, ffb_fast::enums::SkillId::{v}),")
    m.append("];")
    m.append("")
    return "\n".join(e), "\n".join(t), "\n".join(m)


def main():
    enums_rs, tests_rs, maps_rs = generate()
    if "--check" in sys.argv:
        bad = [str(p) for p, want in ((OUT_ENUMS, enums_rs), (OUT_TESTS, tests_rs), (OUT_MAPS, maps_rs))
               if not p.exists() or p.read_text(encoding="utf-8").replace("\r\n", "\n") != want]
        if bad:
            print("fast_gen_enums: out of date:", ", ".join(bad))
            sys.exit(1)
        print("fast_gen_enums: up to date")
        return
    OUT_ENUMS.write_text(enums_rs, encoding="utf-8", newline="\n")
    OUT_TESTS.write_text(tests_rs, encoding="utf-8", newline="\n")
    OUT_MAPS.write_text(maps_rs, encoding="utf-8", newline="\n")
    print(f"fast_gen_enums: wrote {OUT_ENUMS.name}, {OUT_TESTS.name}, {OUT_MAPS.name}")


if __name__ == "__main__":
    main()
