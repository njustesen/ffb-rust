#!/usr/bin/env python3
"""Fast-core inventory F2.4: step-local fields (docs/fast/step_fields.md).

    python -I scripts/fast_inv_step_fields.py           regenerate docs/fast/step_fields.md
    python -I scripts/fast_inv_step_fields.py --check   compare with the checked-in table, exit 1 on drift

Per live BB2025 step struct: its fields, which are written by set_parameter / init_parameter,
which are written while the step runs (start / handle_command and what they call in the same
file), and whether the step can wait for a command or repeat. The source model lives in
fast_inv_params.py.
"""
import os
import re
import sys

sys.path.insert(0, os.path.dirname(os.path.abspath(__file__)))
import fast_inv_params as inv  # noqa: E402

PARAM_FNS = ('set_parameter', 'init_parameter', 'set_parameter_in_game')
RUN_FNS = ('start', 'handle_command')
NOT_RUN = set(PARAM_FNS) | {'consumes_parameter', 'json_fields', 'init_json_fields', 'unsaved_json',
                            'init_unsaved_json', 'new', 'default', 'id', 'type_name', 'default_next_action'}
OUTCOMES = [
    ('cont', re.compile(r'\bStepOutcome::cont\s*\(|\bStepAction::Continue\b')),
    ('repeat', re.compile(r'\bStepOutcome::repeat\s*\(|\bStepAction::Repeat\b')),
    ('push_self', re.compile(r'\.push_self\s*\(|\bpush_self\s*[:=]\s*true\b')),
    ('next_and_repeat', re.compile(r'\bStepOutcome::next_and_repeat\s*\(|\bStepAction::NextStepAndRepeat\b')),
    ('goto', re.compile(r'\bStepOutcome::goto\s*\(|\bStepAction::GotoLabel\b')),
    ('next', re.compile(r'\bStepOutcome::next\s*\(|\bStepAction::NextStep\b(?!AndRepeat)')),
]
GENERIC = {'new', 'start', 'handle_command', 'execute', 'default', 'build', 'next', 'cont', 'repeat', 'goto',
           'get', 'push', 'insert', 'from', 'into', 'clone', 'map', 'ok', 'run', 'apply', 'handle', 'init',
           'set_parameter', 'init_parameter', 'consumes_parameter', 'publish', 'with_prompt', 'with_event',
           'push_seq', 'then_push', 'then_publish', 'push_self'}


def run_closure(src, struct):
    roots = []
    for n in RUN_FNS:
        roots += src.fns_of(struct, n, trait=True)
    fns = [f for f in inv.closure(src, roots, struct) if f.name not in NOT_RUN]
    return roots, fns


def param_closure(src, struct):
    roots = []
    for n in PARAM_FNS:
        roots += src.fns_of(struct, n, trait=True)
    return inv.closure(src, roots, struct)


def is_pattern(src, end):
    rest = src.san[end:end + 120]
    if re.match(r'[\s)]*(?:=>|\|(?!\|))', rest):
        return True
    for opener in src.enclosing(end - 1)[:3]:
        if src.callee(opener).endswith('matches!'):
            return True
    return False


def outcome_counts(src, fns):
    counts = {}
    for f in fns:
        for kind, rx in OUTCOMES:
            for m in rx.finditer(src.san, f.open, f.close):
                if 'StepAction::' in m.group() and is_pattern(src, m.end()):
                    continue
                if inv.other_edition_only(src, m.start()):
                    continue
                counts[kind] = counts.get(kind, 0) + 1
    return counts


def helper_index(model):
    """fn name -> [(file, kinds)] for fns outside the Step trait impls that build a waiting or
    repeating outcome themselves (`StepOutcome::cont()` / `repeat()`)."""
    index = {}
    for rel in sorted(model.tree.files):
        if not model.in_scope(rel) or rel in (inv.FRAMEWORK,):
            continue
        src = model.tree.files[rel]
        for f in src.fns:
            if f.name in GENERIC:
                continue
            inner = [g for g in src.fns if g is not f and f.open < g.open and g.close < f.close]
            kinds = set()
            for kind, rx in OUTCOMES[:4]:
                for m in rx.finditer(src.san, f.open, f.close):
                    if any(g.open <= m.start() <= g.close for g in inner):
                        continue
                    if 'StepAction::' in m.group() and is_pattern(src, m.end()):
                        continue
                    kinds.add(kind)
            if kinds:
                index.setdefault(f.name, []).append((rel, sorted(kinds)))
    return index


def helper_waits(model, src, rel, fns, index):
    own = {f.name for f in src.fns}
    found = {}
    for f in fns:
        for m in inv.CALL_RE.finditer(src.san, f.open, f.close):
            name = m.group(1)
            if name in own or name not in index:
                continue
            before = src.san[max(0, m.start() - 200):m.start()]
            pm = re.search(r'((?:\w+::)+)$', before)
            cands = index[name]
            if pm:
                segs = [s for s in pm.group(1).split('::') if s and s not in ('crate', 'self', 'super')]
                if segs:
                    narrowed = [c for c in cands if c[0][:-3].replace('/', '::').endswith('::'.join(segs[-2:]))
                                or c[0][:-3].split('/')[-1] == segs[-1]]
                    if narrowed:
                        cands = narrowed
            for crel, kinds in cands:
                if crel != rel:
                    found.setdefault((name, crel), set()).update(kinds)
    return found


class StepInfo:
    pass


def analyse(model, rel, struct, index, depth=0):
    src = model.tree.files[rel]
    info = StepInfo()
    info.rel, info.struct = rel, struct
    st = src.structs.get(struct)
    info.kind = st.kind if st else 'missing'
    info.fields = list(st.fields) if st else []
    info.fmap = inv.field_param_map(model, rel, struct)
    roots, run_fns = run_closure(src, struct)
    info.run_fn_names = sorted({f.name for f in run_fns})
    pfns = param_closure(src, struct)
    info.param_writes = {}
    for f in pfns:
        for field, how, _ in inv.field_writes(src, f.open, f.close):
            info.param_writes.setdefault(field, set()).add(how)
    info.run_writes = {}
    for f in run_fns:
        for field, how, off in inv.field_writes(src, f.open, f.close):
            if inv.other_edition_only(src, off):
                continue
            info.run_writes.setdefault(field, {}).setdefault(how, set()).add(f.name)
    info.whole_self = any(re.search(r'\*self\s*=(?!=)', src.san[f.open:f.close]) for f in run_fns)
    info.outcomes = outcome_counts(src, run_fns)
    info.helpers = helper_waits(model, src, rel, run_fns, index)
    info.delegates = []
    info.hooks = {}
    info.calls_hooks = any(inv.HOOK_CALL_RE.search(src.san, f.open, f.close) for f in run_fns)
    info.missing_roots = [n for n in RUN_FNS if not src.fns_of(struct, n, trait=True)]
    if depth < 2:
        seen = set()
        for f in roots + pfns:
            for m in re.finditer(r'self\.(\w+)\.(start|handle_command|set_parameter|init_parameter)\s*\(',
                                 src.san[f.open:f.close]):
                field = m.group(1)
                if field in seen:
                    continue
                seen.add(field)
                ftype = dict(info.fields).get(field)
                target = model.resolve_type(rel, ftype) if ftype else None
                if target:
                    info.delegates.append((field, target, analyse(model, target[0], target[1], index, depth + 1)))
                else:
                    info.delegates.append((field, None, ftype))
    return info


def can(info, kind):
    if info.outcomes.get(kind):
        return True
    return any(can(d[2], kind) for d in info.delegates if d[1])


def file_outcomes(src):
    """Outcome kinds built anywhere in a (hook) file, tests left out."""
    counts = {}
    for kind, rx in OUTCOMES:
        for m in rx.finditer(src.san):
            if 'StepAction::' in m.group() and is_pattern(src, m.end()):
                continue
            if inv.other_edition_only(src, m.start()):
                continue
            counts[kind] = counts.get(kind, 0) + 1
    return counts


def via_helpers(info, kind):
    res = sorted({name for (name, _), kinds in info.helpers.items() if kind in kinds})
    res += ['hook ' + rel.split('/')[-1] for rel, counts in info.hooks.items() if counts.get(kind)]
    for d in info.delegates:
        if d[1]:
            res += via_helpers(d[2], kind)
    return sorted(set(res))


def yes_no(info, kind):
    if can(info, kind):
        return 'yes'
    via = via_helpers(info, kind)
    if via:
        return 'hook' if all(v.startswith('hook ') for v in via) else 'helper'
    return 'no'


def field_rows(info):
    rows = []
    for name, typ in info.fields:
        variants = info.fmap.get(name, [])
        phow = sorted(info.param_writes.get(name, ()))
        if variants:
            pcell = ', '.join(variants)
        elif phow:
            pcell = 'written (' + ', '.join(phow) + '), variant not resolved'
        else:
            pcell = '—'
        rw = info.run_writes.get(name, {})
        if rw:
            parts = []
            for how in sorted(rw):
                fns = sorted(rw[how])
                parts.append(f'`{how}` in ' + ', '.join(fns[:4]) + (f' +{len(fns) - 4}' if len(fns) > 4 else ''))
            rcell = '; '.join(parts)
        else:
            rcell = '—'
        if rw and (variants or phow):
            cls = 'parameter + run state'
        elif rw:
            cls = 'run state'
        elif variants or phow:
            cls = 'parameter'
        else:
            cls = 'no write found'
        rows.append((name, typ, pcell, rcell, cls))
    return rows


def render_info(model, info, L, indent=''):
    oc = info.outcomes
    order = ['next', 'cont', 'repeat', 'goto', 'next_and_repeat', 'push_self']
    L.append(f'{indent}- outcomes built in its own file, reachable from `start` / `handle_command`: '
             + (', '.join(f'{k} ×{oc[k]}' for k in order if oc.get(k)) or 'none found'))
    if info.missing_roots:
        L.append(f'{indent}- no `{"` / `".join(info.missing_roots)}` in an `impl Step for {info.struct}` block of '
                 'this file')
    if info.helpers:
        L.append(f'{indent}- calls helpers that build a waiting / repeating outcome: '
                 + '; '.join(f'`{name}` (`{model.short(rel)}`: {", ".join(sorted(kinds))})'
                             for (name, rel), kinds in sorted(info.helpers.items())))
    if info.calls_hooks:
        order2 = ['next', 'cont', 'repeat', 'goto', 'next_and_repeat', 'push_self']
        if info.hooks:
            L.append(f'{indent}- runs skill-behaviour hooks; outcomes built in the hook files: '
                     + '; '.join(f'`{model.short(rel)}`: '
                                 + (', '.join(f'{k} ×{c[k]}' for k in order2 if c.get(k)) or 'none')
                                 for rel, c in sorted(info.hooks.items())))
        else:
            L.append(f'{indent}- runs skill-behaviour hooks; no BB2025 behaviour in scope names this StepId in '
                     '`applies_to`')
    if info.whole_self:
        L.append(f'{indent}- assigns `*self = ..` while running: every field is run state')
    for field, target, sub in info.delegates:
        if target:
            L.append(f'{indent}- delegates to field `{field}`: {target[1]} in `{target[0]}` (its fields follow)')
        else:
            L.append(f'{indent}- delegates to field `{field}`: `{sub}` (type not resolved)')
    L.append('')
    rows = field_rows(info)
    if rows:
        L.append('| field | type | written by `set_parameter` / `init_parameter` for | written while running '
                 '(`start` / `handle_command` and same-file callees) | class |')
        L.append('|---|---|---|---|---|')
        for name, typ, pcell, rcell, cls in rows:
            L.append(f'| `{name}` | `{inv.md_escape(inv.short_type(typ))}` | {pcell} | {rcell} | {cls} |')
    else:
        L.append('No fields (' + ('unit struct' if info.kind == 'unit' else info.kind) + ').')
    L.append('')
    for field, target, sub in info.delegates:
        if target:
            L.append(f'Field `{field}`: {target[1]} (`{target[0]}`)')
            L.append('')
            render_info(model, sub, L, indent)


def state_fields(info):
    n = sum(1 for r in field_rows(info) if 'run state' in r[4])
    for d in info.delegates:
        if d[1]:
            n += state_fields(d[2])
    return n


def all_fields(info):
    n = len(info.fields)
    for d in info.delegates:
        if d[1]:
            n += len(d[2].fields) - 0
    return n


def build_fields(model):
    index = helper_index(model)
    infos = []
    hooks = inv.hook_files(model)
    for s in model.steps:
        if s.file:
            info = analyse(model, s.file, s.struct, index)
            if info.calls_hooks:
                info.hooks = {rel: file_outcomes(model.tree.files[rel]) for rel in hooks.get(s.step_id, [])}
            infos.append((s, info))
    L = []
    L.append('# F2.4 Step-local fields (BB2025 live steps)')
    L.append('')
    L.append('Generated by `scripts/fast_inv_step_fields.py` from `crates/ffb-engine/src`. Do not edit; '
             'run `python -I scripts/fast_inv_step_fields.py --check` to test for drift.')
    L.append('')
    L.append('## How to read it, and the parsing limits')
    L.append('')
    L.append('- One section per live step (the map is in `docs/fast/params.md`; `†` = no bb2025 row in '
             '`java_step_dispatch.tsv`). Fields and types are read from the struct definition.')
    L.append('- **written by set_parameter / init_parameter for**: the `StepParameter` variants whose arm in '
             '`set_parameter`, `init_parameter` or `set_parameter_in_game` (and same-file fns those call) '
             'writes the field.')
    L.append('- **written while running**: writes to `self.<field>` in `start`, `handle_command` and the '
             'same-file fns they reach by name (methods of the struct and free fns). `=` is an assignment '
             '(also to a sub-field or an index, and compound `+=`), `&mut` a mutable borrow, `.name()` a '
             'call whose name is on a list of usual mutators (`push`, `insert`, `clear`, `take`, `retain`, '
             '`extend`, `set_*`, ...). A step object lives from the push of its sequence until it is '
             'popped, so a field written while running is state that survives a `Repeat`, a wait for a '
             'command (`cont()`), and a `push_self` re-entry. A field written only by parameters is '
             'context that arrives from other steps; `no write found` fields are written by neither: only by `new`, by the JSON '
             'restore (`init_json_fields`), or by a setter another file calls.')
    L.append('- **waits / repeats**: `yes` when a `StepOutcome::cont()` / `repeat()` (or the `StepAction` '
             'value) is built in the reachable code of the step\'s own file; `helper` when only a called '
             'helper in another file builds one (listed in the section); `hook` when the step runs '
             'skill-behaviour hooks (`execute_step_hooks` / `handle_skill_command`) and a behaviour file in '
             'scope whose `applies_to` names the StepId builds one; `no` otherwise. Hook behaviours also '
             'write the step\'s fields through the hook state they are handed (`&mut` in the table); those '
             'writes are in the behaviour file and are not listed per field.')
    L.append('- A step that delegates `start` / `handle_command` / `set_parameter` to a field holding '
             'another step struct (`self.0.start(..)`) is shown with the inner struct\'s table.')
    L.append('- **Limits.** Regex and bracket matching, no type information. A write through a method not '
             'on the mutator list (`self.state.advance()`), through a `&mut self` helper in another file, or '
             'through a local `let s = &mut self.x;` alias is seen only as the `&mut` borrow, or not at all '
             'when the method takes `&mut self` implicitly. The call closure is by fn name within the '
             'file. Reads are not listed: a field written while running but never read again is still '
             'shown as run state. Re-roll state held in a `ReRollState` field is one field here.')
    L.append('')
    L.append('## Summary')
    L.append('')
    L.append('| StepId | struct | fields | set by parameter | run state | waits (`cont`) | repeats | push_self | '
             'next_and_repeat |')
    L.append('|---|---|---|---|---|---|---|---|---|')
    tot_fields = tot_state = n_wait = n_repeat = n_hold = 0
    for s, info in infos:
        rows = field_rows(info)
        n_param = sum(1 for r in rows if 'parameter' in r[4])
        n_state = state_fields(info)
        tot_fields += all_fields(info)
        tot_state += n_state
        w, rp = yes_no(info, 'cont'), yes_no(info, 'repeat')
        ps = yes_no(info, 'push_self')
        nr = yes_no(info, 'next_and_repeat')
        n_wait += w != 'no'
        n_repeat += rp != 'no'
        if n_state and (w != 'no' or rp != 'no' or ps != 'no'):
            n_hold += 1
        L.append(f'| {s.step_id} | {model.step_label(s)} | {all_fields(info)} | {n_param} | {n_state} | {w} | '
                 f'{rp} | {ps} | {nr} |')
    L.append('')
    L.append(f'{len(infos)} steps, {tot_fields} fields, {tot_state} written while running; '
             f'{n_wait} steps can wait for a command, {n_repeat} can repeat; {n_hold} steps both hold run '
             'state and can wait, repeat or re-push themselves.')
    L.append('')
    L.append('## Steps')
    L.append('')
    for s, info in infos:
        L.append(f'### {s.step_id} — {model.step_label(s)}')
        L.append('')
        L.append(f'`{s.file}`' + (f' · Java `{s.java}`' if s.java else ' · no bb2025 row in the dispatch tsv'))
        L.append('')
        L.append(f'- waits for a command: **{yes_no(info, "cont")}**; repeats: **{yes_no(info, "repeat")}**; '
                 f'push_self: **{yes_no(info, "push_self")}**')
        render_info(model, info, L)
    unresolved = [s for s in model.steps if not s.file]
    if unresolved:
        L.append('## Steps whose file was not resolved')
        L.append('')
        for s in unresolved:
            L.append(f'- {s.step_id}: {s.struct}: ' + (', '.join(s.candidates) or 'not found'))
        L.append('')
    return '\n'.join(L), {'steps': len(infos), 'fields': tot_fields}


def main(argv):
    check = '--check' in argv
    model = inv.Model()
    text, info = build_fields(model)
    return inv.emit(os.path.join(inv.DOCS, 'step_fields.md'), text, check,
                    f'{info["steps"]} steps, {info["fields"]} fields')


if __name__ == '__main__':
    sys.exit(main(sys.argv[1:]))
