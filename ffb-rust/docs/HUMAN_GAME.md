# Playing a human game on the Rust server (R8.1)

R8.1's last check: one person plays a whole game in the **unmodified Java Swing client**, two
windows (one per coach), against the **Rust** `ffb-server`. Every other GUI check drives the
client with an agent; this one shows that a human can play: dialogs at the right moment, the
board updating, no hangs.

## 1. What the computer needs (once)

| tool | version used here | check |
|---|---|---|
| git | any | `git --version` |
| Rust (rustup, stable toolchain) | rustc 1.95 | `rustc --version` |
| Java JDK | Temurin 21 (any JDK 17+) | `java -version` |
| Maven | 3.9 | `mvn --version` |
| Python | 3.10+ (standard library only) | `python --version` |

Windows, Linux and macOS all work; the commands below are the same in Git Bash, PowerShell or a
Unix shell. About 3 GB of disk for the two builds, and an internet connection for the first
Maven build (it downloads the Java dependencies).

## 2. Get the code and build (about 15-25 minutes the first time)

```bash
git clone https://github.com/njustesen/ffb-rust.git
cd ffb-rust
git checkout cert13            # or main, once the final certification is merged

# the Java client (and the Java engine the harness uses) -> ffb-java/ffb/ffb-ai/target/ffb-ai-jar-with-dependencies.jar
cd ffb-java/ffb
mvn -q -DskipTests package
cd ../../ffb-rust

# the Rust server -> ffb-rust/target/release/ffb-server(.exe)
cargo build --release -p ffb-server --bin ffb-server
```

## 3. Start the game

From `ffb-rust/` (the folder with `Cargo.toml`):

```bash
python scripts/play_two.py            # add --mute for no sound
```

It starts the Rust server on `localhost:22227` and opens two client windows:

1. **Window 1, coach Kalimar (home):** type a game name (anything, e.g. `test`), any password,
   press **Create**, pick a team.
2. **Window 2, coach BattleLore (away):** type the **same** game name, any password, press
   **Join**, pick a team.

The game starts when both coaches have a team. Each coach has 11 teams (amazon, chaos dwarf,
dark elf, elf, goblin, human, lizardman, norse, undead, underworld, wood elf). Rules are BB2025.

## 4. Play

Play it as a normal game, switching between the windows: setup, kick-off, both halves to the
final whistle. A shorter game is fine too: play a few turns in each half and concede from the
game menu. Things worth trying on the way: a block with a re-roll choice, a blitz, a pass or hand-off,
a dodge, a foul, a touchdown, an injury with the apothecary.

## 5. What to report

- anything that looked wrong: a dialog that did not appear or appeared twice, a player in the
  wrong place, a missing report line, a hang (nothing happens after a click), an error window;
- roughly when it happened (half, turn, what you clicked);
- the server log: `ffb-rust/target/play_two/server.log` (copy it before the next run, the next
  run overwrites it).

Closing both windows stops the server. If a window hangs, close it; the script stops the server.

## Troubleshooting

- **"missing Rust server" / "missing Java client jar":** step 2 did not finish; rerun the build
  that is named.
- **"the server did not start":** another program uses port 22227. Run
  `python scripts/play_two.py --port 22300`.
- **Players drawn as blank squares:** the client loads its icons from its own jar; rebuild the jar
  (step 2) if the clone is older than the client changes.
- **Java errors about the version:** use a JDK 17 or newer (`java -version`).
