# Dispatch worklist (generated)

<!-- python -I scripts/dispatch_worklist.py ; source: crates/ffb-engine/src/step/java_step_dispatch_open.txt -->

Every step and edition where `make_step_for` builds another class than Java's `StepFactory`
(FINISH_BACKLOG §R4.2), cheapest first. `java diff` = changed code lines between the Java class of
that edition and the Java class whose port serves it today; `twin` = the Rust file of the edition's
class with its code lines against the Java class's.

**0 open rows: 0 with identical Java code, 0 that differ by 1-20 lines, 0 larger; 0 have no Rust twin file.**

| java diff | step | edition | Java class | served today by the port of | Rust twin | twin / Java lines |
|---:|---|---|---|---|---|---:|
