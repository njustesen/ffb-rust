#!/usr/bin/env python3
"""Fast-core inventory F2.3: flow controls (docs/fast/flow.md).

    python -I scripts/fast_inv_flow.py           regenerate docs/fast/flow.md
    python -I scripts/fast_inv_flow.py --check   compare with the checked-in table, exit 1 on drift

Every use of Repeat, push_self, re_pushed, self_on_stack, clear_stack, cleanup_to_label,
NextStepAndRepeat / GotoLabelAndRepeat and every goto, in the BB2025 live step files and the
helper files in scope. The source model lives in fast_inv_params.py.
"""
import os
import re
import sys

sys.path.insert(0, os.path.dirname(os.path.abspath(__file__)))
import fast_inv_params as inv  # noqa: E402

# kind -> regex; group 'arg' (when present) opens the label argument
PATTERNS = [
    ('repeat', re.compile(r'\bStepOutcome::repeat\s*\(')),
    ('repeat', re.compile(r'\bStepAction::Repeat\b')),
    ('next_and_repeat', re.compile(r'\bStepOutcome::next_and_repeat\s*\(')),
    ('next_and_repeat', re.compile(r'\bStepAction::NextStepAndRepeat\b')),
    ('goto_and_repeat', re.compile(r'\bStepAction::GotoLabelAndRepeat\b')),
    ('goto', re.compile(r'\bStepOutcome::goto\s*(?P<arg>\()')),
    ('goto', re.compile(r'\bStepAction::GotoLabel\b(?!AndRepeat)')),
    ('push_self', re.compile(r'\.push_self\s*\(')),
    ('push_self', re.compile(r'\bpush_self\s*:\s*(?P<val>[^\s,}][^,}\n]*)')),
    ('push_self', re.compile(r'\.push_self\b(?!\s*\()')),
    ('re_pushed', re.compile(r'\bre_pushed\b')),
    ('self_on_stack', re.compile(r'\bself_on_stack\b')),
    ('clear_stack', re.compile(r'\.with_clear_stack\s*\(')),
    ('clear_stack', re.compile(r'\bclear_stack\s*:\s*(?P<val>[^\s,}][^,}\n]*)')),
    ('clear_stack', re.compile(r'\.clear_stack\b')),
    ('cleanup_to_label', re.compile(r'\.with_cleanup_step_stack\s*(?P<arg>\()')),
    ('cleanup_to_label', re.compile(r'\bcleanup_to_label\s*:\s*(?P<val>[^\s,}][^,}\n]*)')),
    ('cleanup_to_label', re.compile(r'\.cleanup_to_label\b')),
    ('cleanup_to_label', re.compile(r'\bcleanup_step_stack\s*(?P<arg>\()')),
]
KINDS = ['repeat', 'next_and_repeat', 'goto_and_repeat', 'goto', 'push_self', 're_pushed', 'self_on_stack',
         'clear_stack', 'cleanup_to_label']
MECHANISM = (inv.DRIVER, inv.FRAMEWORK)


def is_pattern_use(src, end):
    """`StepAction::X` used as a pattern (match arm / matches!) rather than built."""
    rest = src.san[end:end + 200]
    if re.match(r'[\s)]*(?:=>|\|(?!\|))', rest):
        return True
    for opener in src.enclosing(end - 1)[:3]:
        if src.callee(opener).endswith('matches!'):
            return True
    return False


def label_expr(src, model, rel, fn, opener):
    """The text of a label argument, plus what a local or a field stands for."""
    close = src.close_of[opener]
    raw = inv.squash(src.raw[opener + 1:close])
    notes = []
    core = re.fullmatch(r'&?\s*(\w+)(?:\.clone\(\))?(?:\.as_str\(\))?', raw)
    if core and fn is not None:
        var = core.group(1)
        body_start = fn.open
        best = None
        for lm in re.finditer(r'\blet\s+(?:mut\s+)?' + re.escape(var) + r'\b[^=;]*=', src.san[body_start:opener]):
            best = lm
        if best:
            s = body_start + best.end()
            e = s
            depth = 0
            while e < len(src.san):
                ch = src.san[e]
                if ch in inv.OPEN:
                    depth += 1
                elif ch in inv.CLOSE:
                    depth -= 1
                elif ch == ';' and depth == 0:
                    break
                e += 1
            val = inv.squash(src.raw[s:e])
            notes.append('= ' + (val if len(val) <= 110 else val[:107] + '...'))
        elif re.search(r'\b' + re.escape(var) + r'\s*:', fn.sig):
            notes.append('fn argument')
    return raw, notes


def collect(model):
    rows = []
    for rel in sorted(model.tree.files):
        if not model.in_scope(rel) or rel.startswith('step/generator/'):
            continue
        src = model.tree.files[rel]
        san = src.san
        seen = set()
        for kind, rx in PATTERNS:
            for m in rx.finditer(san):
                key = (kind, m.start())
                if key in seen:
                    continue
                fn = src.fn_at(m.start())
                text = inv.squash(m.group())
                how = 'call'
                label = ''
                gd = m.groupdict()
                if 'StepAction::' in text:
                    how = 'matched' if is_pattern_use(src, m.end()) else 'built'
                    if how == 'built' and kind in ('goto', 'goto_and_repeat'):
                        # the goto_label of the same struct literal, when there is one
                        for opener in src.enclosing(m.start()):
                            if san[opener] == '{':
                                lit = san[opener:src.close_of[opener]]
                                gm = re.search(r'\bgoto_label\s*:\s*', lit)
                                if gm:
                                    s = opener + gm.end()
                                    e = s
                                    depth = 0
                                    while e < src.close_of[opener]:
                                        ch = san[e]
                                        if ch in inv.OPEN:
                                            depth += 1
                                        elif ch in inv.CLOSE:
                                            depth -= 1
                                        elif ch == ',' and depth == 0:
                                            break
                                        e += 1
                                    label = inv.squash(src.raw[s:e])
                                break
                    if how == 'built' and kind in ('goto', 'goto_and_repeat') and not label:
                        # `out.action = StepAction::GotoLabel; out.goto_label = Some(label);`
                        lo = max(fn.open if fn else 0, m.start() - 400)
                        hi = min(fn.close if fn else len(san), m.end() + 400)
                        best = None
                        for gm in re.finditer(r'\.goto_label\s*=\s*([^;]+);', san[lo:hi]):
                            d = abs(lo + gm.start() - m.start())
                            if best is None or d < best[0]:
                                best = (d, lo + gm.start(1), lo + gm.end(1))
                        if best:
                            label = inv.squash(src.raw[best[1]:best[2]])
                elif gd.get('val') is not None:
                    how = 'field set'
                    label = inv.squash(src.raw[m.start('val'):m.end('val')])
                    if label in ('false', 'None', 'bool', 'Option<String>'):
                        continue
                elif text.startswith('.') and not text.endswith('('):
                    how = 'field read'
                    am = re.match(r'\s*=(?!=)\s*([^;]+);', san[m.end():m.end() + 200])
                    if am:
                        how = 'field set'
                        label = inv.squash(src.raw[m.end() + am.start(1):m.end() + am.end(1)])
                        if label in ('false', 'None'):
                            continue
                elif kind in ('re_pushed', 'self_on_stack'):
                    how = 'field'
                notes = []
                if gd.get('arg') is not None:
                    label, notes = label_expr(src, model, rel, fn, m.start('arg'))
                seen.add(key)
                gated = inv.other_edition_only(src, m.start())
                rows.append({
                    'rel': rel, 'line': src.line(m.start()), 'off': m.start(), 'fn': fn, 'kind': kind,
                    'how': how, 'label': label, 'notes': notes, 'gated': gated,
                })
    # drop the "field read" duplicate that a `.push_self()` call also produces, and bare
    # re_pushed / clear_stack words already reported at the same offset by another pattern
    out = []
    taken = set()
    for r in sorted(rows, key=lambda r: (r['rel'], r['off'], KINDS.index(r['kind']), r['how'] != 'call')):
        k = (r['rel'], r['line'], r['kind'], r['off'] // 1)
        if (r['rel'], r['off'], r['kind']) in taken:
            continue
        taken.add((r['rel'], r['off'], r['kind']))
        out.append(r)
    return out


def build_flow(model):
    rows = collect(model)
    fmaps = {}
    L = []
    L.append('# F2.3 Flow controls (BB2025 live steps)')
    L.append('')
    L.append('Generated by `scripts/fast_inv_flow.py` from `crates/ffb-engine/src`. Do not edit; '
             'run `python -I scripts/fast_inv_flow.py --check` to test for drift.')
    L.append('')
    L.append('## How to read it, and the parsing limits')
    L.append('')
    L.append('- Scope and the live step map are those of `docs/fast/params.md` (same model, '
             '`scripts/fast_inv_params.py`): live BB2025 step files, the files that hold no step, and '
             'other-edition files a file in scope refers to. Generators hold no flow control and are not '
             'read. Test code is dropped. Paths under `step/` are written without the prefix; `~/` is '
             '`crates/ffb-engine/src/`.')
    L.append('- **Kinds**: `repeat` = `StepOutcome::repeat()` / `StepAction::Repeat`; `next_and_repeat` = '
             '`StepOutcome::next_and_repeat()` / `StepAction::NextStepAndRepeat`; `goto_and_repeat` = '
             '`StepAction::GotoLabelAndRepeat`; `goto` = `StepOutcome::goto(label)` / a built '
             '`StepAction::GotoLabel`; `push_self` = `.push_self()` / `push_self: true`; `clear_stack` = '
             '`.with_clear_stack()` / `clear_stack: true`; `cleanup_to_label` = '
             '`.with_cleanup_step_stack(label)`; `re_pushed`, `self_on_stack` = the two '
             '`DriverStepEntry` flags.')
    L.append('- **How**: `call` a constructor / builder call; `built` the `StepAction` variant written as a '
             'value; `matched` the variant in a pattern (a step or helper looking at an outcome); '
             '`field set` / `field read` the `StepOutcome` field written or read directly.')
    L.append('- **Label**: the argument as written. For a local variable the nearest earlier `let` of the '
             'same fn is shown after `=`; for `self.<field>` the parameter variants whose '
             '`set_parameter` / `init_parameter` arm writes that field are shown after `←` (the generator '
             'that sets them, with the label constant, is in `params.md`, column "init sites", and in the '
             'generator source). Whether a goto leaves its sequence needs the F2.2 generator table: a label '
             'held in a field is whatever the pushing generator passed.')
    L.append('- `bb2016/bb2020 only` marks a use under a branch that only another edition takes (see '
             '`params.md`, "Left out"); it is kept here, marked, and not counted in the per-step summary.')
    L.append('- **Limits.** Regex and bracket matching. A `StepOutcome` built by a helper in another file is '
             'listed at the helper, not at the step that returns it. An outcome whose action is changed '
             'after it is built (`out.action = ..`) is found only through the `StepAction::X` it names.')
    L.append('')

    def owner_of(r):
        fn = r['fn']
        o = model.owner(r['rel'], fn)
        if o:
            for s in model.by_file[r['rel']]:
                if s.struct == o:
                    return model.step_label(s), s
            return o, None
        return None, None

    FIELD_LABEL = re.compile(r'(?:Some\()?&?\s*self\.(\w+)(?:\.clone\(\))?(?:\.as_str\(\))?'
                             r'(?:\.as_deref\(\)\S*)?\)?')

    def resolved(r, step):
        """(normalised label expression, parameter variants behind a `self.<field>` label)."""
        lab = r['label']
        for note in r['notes']:
            if note.startswith('= '):
                lab = note[2:]
        fm = FIELD_LABEL.fullmatch(lab)
        if not fm:
            return lab, None
        vs = []
        if step is not None and step.file:
            key = (step.file, step.struct)
            if key not in fmaps:
                fmaps[key] = inv.field_param_map(model, step.file, step.struct)
            vs = fmaps[key].get(fm.group(1), [])
        return 'self.' + fm.group(1), vs

    def label_cell(r, step):
        lab = r['label']
        if not lab:
            return '—'
        extra = list(r['notes'])
        norm, vs = resolved(r, step)
        if vs is not None and step is not None:
            extra.append('← ' + (', '.join(vs) if vs else 'no parameter arm writes it'))
        text = '`' + inv.md_escape(lab) + '`'
        if extra:
            text += ' ' + inv.md_escape('; '.join(extra))
        return text

    step_rows, helper_rows, mech_rows = [], [], []
    for r in rows:
        if r['rel'] in MECHANISM:
            mech_rows.append(r)
        elif r['rel'] in model.by_file:
            step_rows.append(r)
        else:
            helper_rows.append(r)

    live_by_id = {s.step_id: s for s in model.steps}
    hook_of = {}
    for sid, rels in inv.hook_files(model).items():
        if sid in live_by_id:
            for rel in rels:
                hook_of.setdefault(rel, []).append(model.step_label(live_by_id[sid]))

    def table(rs, with_step):
        head = '| file | line | ' + ('step | ' if with_step else '') + 'fn | kind | how | label / value | |'
        L.append(head)
        L.append('|---|---|' + ('---|' if with_step else '') + '---|---|---|---|---|')
        for r in rs:
            name, step = owner_of(r)
            cells = ['`' + model.short(r['rel']) + '`', str(r['line'])]
            if with_step:
                cells.append(name or '—')
            last = []
            if r['gated']:
                last.append('bb2016/bb2020 only')
            if not with_step and r['rel'] in hook_of:
                last.append('hook of ' + ', '.join(sorted(hook_of[r['rel']])))
            cells += [r['fn'].name if r['fn'] else '—', r['kind'], r['how'], label_cell(r, step),
                      '; '.join(last)]
            L.append('| ' + ' | '.join(cells) + ' |')
        if not rs:
            L.append('| — |' + ' |' * (7 if with_step else 6))
        L.append('')

    L.append('## Uses in live step files')
    L.append('')
    L.append(f'{len(step_rows)} rows.')
    L.append('')
    table(step_rows, True)
    L.append('## Uses in helper files')
    L.append('')
    L.append(f'{len(helper_rows)} rows. A helper is called from steps; the step that returns its outcome is '
             'resolved only for skill-behaviour hooks (`hook of <step>`: the behaviour\'s `applies_to` names '
             'that StepId, and the step returns the hook\'s outcome as its own).')
    L.append('')
    table(helper_rows, False)
    L.append('## The mechanism: `driver.rs` and `framework.rs`')
    L.append('')
    L.append(f'{len(mech_rows)} rows: where the driver and the `StepOutcome` builders define and apply each '
             'control (not uses by a step).')
    L.append('')
    table(mech_rows, False)

    L.append('## Summary per live step')
    L.append('')
    L.append('Count of uses per kind in the step\'s own file (built or called, not `matched`, not '
             '`bb2016/bb2020 only`). Steps with no row use none of the controls: they only return '
             '`next()` or `cont()`.')
    L.append('')
    L.append('| StepId | struct | ' + ' | '.join(KINDS) + ' | goto labels |')
    L.append('|---|---|' + '---|' * len(KINDS) + '---|')
    per = {}
    labels = {}
    for r in step_rows:
        if r['how'] == 'matched' or r['gated']:
            continue
        name, step = owner_of(r)
        if step is None:
            continue
        per.setdefault(step.step_id, {}).setdefault(r['kind'], 0)
        per[step.step_id][r['kind']] += 1
        if r['kind'] in ('goto', 'goto_and_repeat', 'cleanup_to_label') and r['label']:
            norm, vs = resolved(r, step)
            if len(norm) > 70:
                norm = norm[:67] + '...'
            labels.setdefault(step.step_id, set()).add(norm + (' ← ' + ', '.join(vs) if vs else ''))
    n_steps = 0
    for s in model.steps:
        if s.step_id not in per:
            continue
        n_steps += 1
        counts = per[s.step_id]
        L.append(f'| {s.step_id} | {model.step_label(s)} | '
                 + ' | '.join(str(counts.get(k, '')) for k in KINDS) + ' | '
                 + '<br>'.join(inv.md_escape(x) for x in sorted(labels.get(s.step_id, ()))) + ' |')
    L.append('')
    none = [model.step_label(s) for s in model.steps if s.step_id not in per]
    L.append(f'Live steps with no flow control in their own file ({len(none)}): ' + ', '.join(none) + '.')
    L.append('')
    L.append('## Counts')
    L.append('')
    tot = {}
    for r in step_rows + helper_rows:
        if r['how'] != 'matched' and not r['gated']:
            tot[r['kind']] = tot.get(r['kind'], 0) + 1
    L.append(f'- rows: {len(step_rows)} in live step files, {len(helper_rows)} in helper files, '
             f'{len(mech_rows)} in the mechanism')
    L.append('- built / called uses outside the mechanism: '
             + ', '.join(f'{k} {tot.get(k, 0)}' for k in KINDS))
    L.append(f'- live steps using at least one control: {n_steps} of {len(model.steps)}')
    return '\n'.join(L), {'rows': len(rows), 'steps': n_steps}


def main(argv):
    check = '--check' in argv
    model = inv.Model()
    text, info = build_flow(model)
    return inv.emit(os.path.join(inv.DOCS, 'flow.md'), text, check,
                    f'{info["rows"]} rows, {info["steps"]} steps with a flow control')


if __name__ == '__main__':
    sys.exit(main(sys.argv[1:]))
