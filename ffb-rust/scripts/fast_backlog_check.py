"""F0.5: checks the §F backlog in docs/FAST_CORE_SPEC.md against the source.

Run from ffb-rust/:  python -I scripts/fast_backlog_check.py
Exit code 0 when every check holds. Reads files only.

Checks:
- every live BB2025 StepId (step/java_step_dispatch.tsv) is in exactly one `Steps:` field;
- every BB2025 skill name (RULESET_SKILL_NAMES) is in exactly one `Skills:` field;
- item ids are unique; every item has `Dep:`; every item outside F9 / F10 has `Done:`;
- every `Dep:` names items or groups that exist (forward references are listed, not refused:
  the backlog has a few on purpose);
- no forbidden tool name (ground rule 2) appears in a `Done:` field.
"""
import os
import re
import sys

ROOT = os.path.dirname(os.path.dirname(os.path.abspath(__file__)))
SPEC = os.path.join(ROOT, 'docs', 'FAST_CORE_SPEC.md')
MARK = '\n## 15. Backlog (§F)\n'
FORBIDDEN = ['mvn', 'cert_chain', 'final_cert', 'gate.py', 'sksweep', 'options_gate',
             'view_suite', 'replay_suite', 'bc_set', 'ffb-java']


def source_steps():
    out = set()
    path = os.path.join(ROOT, 'crates', 'ffb-engine', 'src', 'step', 'java_step_dispatch.tsv')
    for line in open(path, encoding='utf-8'):
        p = line.rstrip('\n').split('\t')
        if len(p) > 3 and p[2] == 'bb2025':
            out.add(p[0])
    return out


def source_skills():
    path = os.path.join(ROOT, 'crates', 'ffb-model', 'src', 'factory', 'ruleset_skill_names.rs')
    src = open(path, encoding='utf-8').read()
    return {n for r, n, _ in re.findall(r'\(Rules::(\w+),\s*"([^"]+)",\s*SkillId::(\w+)\)', src)
            if '2025' in r}


def main():
    text = open(SPEC, encoding='utf-8').read()
    assert text.count(MARK) == 1, 'backlog heading not found exactly once'
    body = text[text.index(MARK):]
    end = body.find('\n### Risks carried by group')
    if end > 0:
        body = body[:end]
    flat = re.sub(r'\s+', ' ', body)
    bad = 0

    def report(name, got, want):
        nonlocal bad
        dup = sorted({x for x in got if got.count(x) > 1})
        missing = sorted(want - set(got))
        extra = sorted(set(got) - want)
        print(f'{name}: listed {len(got)}, source {len(want)}, missing {missing}, extra {extra}, dup {dup}')
        if dup or missing or extra:
            bad += 1

    steps = []
    for m in re.finditer(r'\*\*Steps:\*\* (.*?)\.(?= \*\*| \(|$| [A-Z])', flat):
        steps += re.findall(r'`([A-Z_]+)`', m.group(1))
    report('steps', steps, source_steps())

    skills = []
    for m in re.finditer(r'\*\*Skills:\*\* (.*?)\. (?=\*\*|One row)', flat):
        skills += [s.strip() for s in m.group(1).split(';')]
    report('skills', skills, source_skills())

    items = re.split(r'- \[[ x~]\] ', body)[1:]
    ids = []
    for it in items:
        m = re.match(r'\*\*(F\d+\.\d+)', it)
        if m:
            ids.append(m.group(1))
    dup_ids = sorted({x for x in ids if ids.count(x) > 1})
    groups = {}
    for x in ids:
        g = x.split('.')[0]
        groups[g] = groups.get(g, 0) + 1
    print(f'items: {len(ids)}, duplicate ids {dup_ids}')
    print('groups:', ' '.join(f'{g}:{n}' for g, n in groups.items()))
    if dup_ids:
        bad += 1

    order = {x: i for i, x in enumerate(ids)}
    forward = []
    for it in items:
        m = re.match(r'\*\*(F\d+\.\d+)', it)
        if not m:
            continue
        me = m.group(1)
        one = re.sub(r'\s+', ' ', it)
        dep = re.search(r'\*\*Dep:\*\* (.*?)\.(?= \*\*| \(|$)', one)
        if not dep:
            print('no Dep:', me)
            bad += 1
            continue
        if '**Done:**' not in one and not re.match(r'F(9|10)\.', me):
            print('no Done:', me)
            bad += 1
        for ref in re.findall(r'F\d+(?:\.\d+)?', dep.group(1)):
            if '.' in ref:
                if ref not in order:
                    print(f'{me}: Dep names unknown item {ref}')
                    bad += 1
                elif order[ref] > order[me]:
                    forward.append(f'{me}->{ref}')
            elif ref not in groups:
                print(f'{me}: Dep names unknown group {ref}')
                bad += 1
        done = re.search(r'\*\*Done:\*\* (.*)', one)
        if done:
            for word in FORBIDDEN:
                if word in done.group(1):
                    print(f'{me}: forbidden tool in Done: {word}')
                    bad += 1
    print('forward Dep references (allowed, listed):', ' '.join(forward) or 'none')
    print('OK' if bad == 0 else f'FAILED: {bad} check(s)')
    return 1 if bad else 0


if __name__ == '__main__':
    sys.exit(main())
