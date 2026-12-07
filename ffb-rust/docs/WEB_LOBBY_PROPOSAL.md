# FFB Web Lobby: design proposal

Status: proposal, 2026-12-07. Nothing here is built. It does not change the engine or the Java
client path: the Swing client keeps working against the Rust server as it does today.

## 1. Goal

A small website, served by the Rust server, where anyone can:

- make an account and log in;
- create a BB2025 team;
- see a lobby of open, running and finished games;
- start a game against an AI agent that runs on the server, and play it in the browser;
- start a game between two AI agents and watch it;
- watch any running game as a spectator.

It must look good: clean, readable, pleasant. It should not try to be advanced: no 3D, no
animation system, no chat, no leagues, no tournaments.

## 2. The key decision: the browser plays through the agent interface, not the Java protocol

The Java client speaks 128 commands and handles about 150 dialogs. Rebuilding that in a browser
is the opposite of lightweight.

The server already has a much smaller interface for its built-in bots (`bot.rs`). The engine
stops at an `AgentPrompt` (what it is waiting for), and a bot answers with one `Action`. The
browser can play the same way:

1. The server sends a **view**: the pitch, the players, the ball, the score, the turn, the last
   events, and the **current prompt with its options**.
2. The coach picks an option, by clicking a square or player on the pitch or an option button.
3. The server checks that the option is one it offered, applies it, and sends the next view.

Consequences:

- The client stays small. It is a pitch renderer, an option panel and a log.
- Every move is legal by construction. The server only accepts what it offered.
- Bots and humans share one code path. A human seat is a bot seat whose answer comes from a
  WebSocket.
- The cost moves to the server. There is no single "options for this prompt" function today:
  activation uses `legal_actions`, and most other prompts already carry their choices (block
  dice, yes/no, player lists). A new module maps each `AgentPrompt` variant to a list of
  options with labels. That module is the main server-side work (section 7, M1).
- Complex choices such as block dice, re-rolls and skill uses appear as clear option buttons
  next to the pitch, not as Java's dialogs. This is simpler and fits "not advanced".

## 3. Architecture

```
 Browser (static files: HTML, CSS, one JS module, no build step)
    |  HTTPS: REST JSON (accounts, teams, lobby)
    |  WSS:   /web/game/{id}  (views out, choices in)
    v
 ffb-server
    +- src/web/        NEW: routes, sessions, the view builder, the prompt -> options mapping
    +- GameCache       existing: hosts the games
    +- bot.rs          existing: the AI seats (heuristic, random, model)
    +- engine          unchanged
    v
 MariaDB (existing pool): NEW tables web_user, web_team, web_player, web_game
```

- **One binary.** The server also serves the static site, so there is no Node and no second
  service.
- **A separate module, `src/web/`**, marked "no Java counterpart" like `bot.rs`. This keeps
  the rest of `ffb-server` a 1:1 port of Java.
- **Views, not deltas.** After each step the server sends a full snapshot of a few KB. This
  avoids porting the client's model-change logic, and a reconnect is simply the next snapshot.
- **The front end has no framework.** It is plain ES modules plus one small library for the
  pitch canvas, or none at all: SVG is enough for a 26 x 15 grid.

## 4. Features

### Accounts
- Sign up with a name and password, then log in and log out.
- Passwords are hashed with argon2. The session lives in an HttpOnly cookie.
- Sign-up is rate-limited. There is no email at first (an open question in section 9).

### Teams
- Pick a BB2025 roster (the 30 audited rosters in `data/rosters/bb2025`) and buy players within
  the 1,000k budget, plus re-rolls, apothecary and the other team extras.
- The server validates the team with the same roster data the engine loads. A team that cannot
  be loaded is rejected at save time, not at kick-off.
- First version: start from the hand-drafted parity teams (`data/teams/`) as presets and allow
  renaming and player names only. The full team builder comes next (section 7, M3).

### Lobby
- Three lists: **open** (waiting for an opponent), **live** (watchable) and **finished** (the
  result).
- Each row shows: teams, races, score, turn and half, coach or agent names, and a Watch / Play
  button.
- The lists update live over the WebSocket or by polling every 5 seconds. Either is fine at
  this scale.

### Play against an AI
- Choose your team, the opponent agent (Heuristic, Random, or Model when it is deployed) and
  the opponent team, then start.
- The game opens in the game view. The AI moves with a short delay (`FFB_BOT_DELAY_MS`, default
  300 ms) so the human can follow.

### AI vs AI and spectating
- Choose two teams and two agents, then start. The game opens in watch mode.
- Anyone can watch a live game. Spectators get the same views without the option panel.
- Server limit: at most N concurrent AI-vs-AI games (config), so bots cannot eat the machine.

### Game view (the one page that matters)
- **Pitch** in the middle: 26 x 15 squares with a subtle grass pattern, end zones tinted,
  the half-way line and the wide zones marked.
- **Players** as round tokens in team colours, showing the shirt number. Prone players are
  drawn with a ring, stunned with a cross, and the ball carrier with a ball badge. Hovering
  shows name, position, MA/ST/AG/PA/AV and skills.
- **Dugouts** under the pitch: reserves, knocked out, casualties.
- **Header**: score, half, turn, re-rolls left, the side to move, and a turn timer if enabled.
- **Option panel** on the right, showing the current prompt in plain words ("Choose a block
  die", "Use a team re-roll?"). Square and player options are highlighted on the pitch;
  everything else is a button.
- **Log** under the panel, generated from the `GameEvent` stream ("Grak blocks Snik: Pow!").
- Moves are drawn as a short slide of about 150 ms. There is no other animation.

## 5. Look and feel

- One stylesheet with colours as CSS variables, and a light and a dark theme.
- System font stack, generous spacing, rounded cards, one accent colour per team.
- The pitch is the only rich element. Everything else is plain cards and tables.
- Desktop first. It works on a tablet. On a phone it degrades to watch mode.
- Sketch of the game view:

```
+--------------------------------------------------------------+
|  Orcs 1 - 0 Humans     Half 1 . Turn 5      Your move  RR 2|3 |
+----------------------------------------+---------------------+
|                                        | Choose a block die  |
|        26 x 15 pitch (SVG)             | [Pow] [Push] [Skull]|
|                                        |---------------------|
|                                        | Log                 |
|                                        | Grak blocks Snik... |
+----------------------------------------+ Ball scatters 2 N   |
|  Reserves . KO . Casualties            |                     |
+----------------------------------------+---------------------+
```

## 6. API sketch

REST (JSON, cookie session):

| Method | Path | Purpose |
|---|---|---|
| POST | `/web/api/signup`, `/web/api/login`, `/web/api/logout` | accounts |
| GET / POST | `/web/api/teams` | list and create my teams |
| GET / PUT / DELETE | `/web/api/teams/{id}` | one team |
| GET | `/web/api/rosters` | the BB2025 rosters for the team builder |
| GET | `/web/api/agents` | the agents the server offers |
| GET | `/web/api/games?state=open\|live\|finished` | the lobby |
| POST | `/web/api/games` | create: `{homeTeam, away: {team, agent} \| "open"}` or two agents |
| POST | `/web/api/games/{id}/join` | take the open seat with a team |

WebSocket `/web/game/{id}`:

- Server to client: `{"type":"view", "seq":n, "game":{...}, "prompt":{"text":..., "options":[...]}, "log":[...]}`
- Client to server: `{"type":"choose", "seq":n, "option":k}`. `seq` guards against stale
  clicks: a choice for an older view is ignored.
- A spectator socket receives views only.

## 7. Milestones

1. **M1, playable vs AI** (the core): accounts, preset teams, create a game against the
   heuristic agent, the view builder, the prompt-to-options mapping for every `AgentPrompt`,
   and the game view with an option panel. Done when a full game plays to the end in the
   browser. Checked by a script that plays a full game through the web API with a random
   chooser, the way `gui_check.py` checks the Java client.
2. **M2, pitch interaction**: click a player to see its options, click squares to move with
   the path shown, click opponents to block or foul. Sound: none.
3. **M3, team builder**: roster picker, budget, player names, validation.
4. **M4, lobby and spectating**: live lobby, AI vs AI, the concurrency cap, watch mode.
5. **M5, polish**: dark theme, hover cards, log wording, reconnect, a mobile watch layout.

Rough size: M1 is the largest, about 2 to 3 nights. The rest is about 1 night each.

## 8. Risks and how they are handled

| Risk | Handling |
|---|---|
| A prompt with no option mapping stalls a human game | M1's check plays full games with a random chooser across rosters; every prompt variant needs a mapping before M1 closes |
| Option panel UX for the rare prompts (skill choices, inducements) is clunky | acceptable for "not advanced"; the common ones get pitch interaction in M2 |
| Bots use too much CPU on a public server | the cap on concurrent AI games, the bot delay, one game per user at a time |
| Abuse of open sign-up | rate limits, no user content beyond team and player names, a name filter |
| Drift from the Java-faithful server | all new code under `src/web/`; the engine and the Java protocol path are untouched |

## 9. Open questions (yours to decide)

1. Is it public on the internet, or on a local network only? This decides TLS, email
   verification and how strict the rate limits must be.
2. Team building: free rosters within 1,000k only, or also star players and inducements?
3. Which agents to offer? The model agent needs its Python process (`FFB_BOT_MODEL_CMD`)
   running next to the server.
4. Do finished games keep a replay to watch later? The server already stores the game log, so
   it is cheap to add after M4.
