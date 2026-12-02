#!/usr/bin/env python3
"""One-off helper for docs/FINISH_BACKLOG.md R4.2g: give a bb2025 sequence generator the bb2020
shape for the fall steps.

    gate_sequence_steady_footing.py FILE START_MARKER END_MARKER

Between the two markers every `GotoLabelOnFailure(labels::STEADY_FOOTING.into())` becomes
`GotoLabelOnFailure(fall_label.into())` and every labelled STEADY_FOOTING step (the three-line
`seq.add_labelled(StepId::SteadyFooting, labels::STEADY_FOOTING, vec![ GotoLabelOnFailure(FALL_DOWN) ]);`)
is wrapped in `if steady_footing { .. }`. The two bindings are inserted before START_MARKER.
Reads the whole file before writing.
"""
import io
import sys


def main():
    path, start, end = sys.argv[1], sys.argv[2], sys.argv[3]
    with io.open(path, encoding="utf-8", newline="") as fh:
        s = fh.read()
    if not s:
        print("empty file")
        return 2
    nl = "\r\n" if "\r\n" in s else "\n"
    a, b = s.index(start), s.index(end)
    seg = s[a:b]
    old_label = "StepParameter::GotoLabelOnFailure(labels::STEADY_FOOTING.into())"
    n1 = seg.count(old_label)
    seg = seg.replace(old_label, "StepParameter::GotoLabelOnFailure(fall_label.into())")
    blk = ("        seq.add_labelled(StepId::SteadyFooting, labels::STEADY_FOOTING, vec![" + nl
           + "            StepParameter::GotoLabelOnFailure(labels::FALL_DOWN.into())," + nl
           + "        ]);" + nl)
    n2 = seg.count(blk)
    seg = seg.replace(blk, "        if steady_footing {" + nl
                      + "            seq.add_labelled(StepId::SteadyFooting, labels::STEADY_FOOTING, vec![" + nl
                      + "                StepParameter::GotoLabelOnFailure(labels::FALL_DOWN.into())," + nl
                      + "            ]);" + nl + "        }" + nl)
    pre = ("        // Java's bb2020 generator has no STEADY_FOOTING step here: the fall steps go to FALL_DOWN" + nl
           + "        // and the bb2020 step classes publish INJURY_TYPE for StepFallDown." + nl
           + "        let steady_footing = params.rules != ffb_model::enums::Rules::Bb2020;" + nl
           + "        let fall_label = if steady_footing { labels::STEADY_FOOTING } else { labels::FALL_DOWN };" + nl)
    with io.open(path, "w", encoding="utf-8", newline="") as fh:
        fh.write(s[:a] + pre + seg + s[b:])
    print("%d labels, %d steady-footing steps gated in %s" % (n1, n2, path))
    return 0


if __name__ == "__main__":
    sys.exit(main())
