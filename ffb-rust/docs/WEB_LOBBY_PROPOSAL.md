# FFB Web Lobby: design proposal

Status: proposal, revised 2026-12-07 (user: "You should not be able to play the game on the web
app, only manage teams and games, but to play you follow a link that opens or install the GUI
client with a reference that starts the game, as on FUMBBL"). Nothing here is built.

## 1. Goal

A small website where anyone can:

- make an account and log in;
- create and manage BB2025 teams;
- see a lobby of scheduled, live and finished games;
- create a game against an AI agent that runs on the server;
- create a game between two AI agents;
- **play or watch by following a link** that starts the unmodified Java Swing client
  (installing it first if needed), already pointed at that game.

The website never shows the pitch. It must look good, plain and readable, without trying to be
advanced: no chat, no leagues, no tournaments.

## 2. The key decision: the lobby takes the role fumbbl.com has for the Java server

The Java server already has a mode built for exactly this split: **FUMBBL mode**. In it, a
website (fumbbl.com) owns coaches, teams and scheduling. The server only hosts the games, and
it asks the website, over plain HTTP, whatever it needs:

- is this coach's token valid;
- the team and roster XML;
- may this game start, and register it;
- here is the result.

The contract is the `fumbbl.*` URL templates in `server.ini` (for example
`fumbbl.auth.response=xml:auth?op=response&coach=$1&response=$2`) and the request classes in
`server/request/fumbbl/`.

So the lobby plays fumbbl.com's part, and the Rust server runs in FUMBBL mode with `fumbbl.base`
pointing at the lobby:

- **No new protocol.** The server side is the 1:1 port of Java's FUMBBL mode (FINISH_BACKLOG
  R5.6d), unchanged. Its own work becomes the lobby's test bed: we cannot test it against
  fumbbl.com without FUMBBL admin access, but we can against our own lobby.
- **The client is the unmodified Java client.** It joins with the coach name and a one-time
  token (`-auth`), exactly as it joins FUMBBL games.
- **The lobby is a separate small service.** It holds accounts, teams and games, talks to the
  server's admin API, and answers the server's FUMBBL requests.

## 3. Architecture

```
 Browser ──HTTPS──> Lobby (new; small web app + its DB)
                      │  ▲
   admin API          │  │  FUMBBL contract (XML over HTTP), called BY the server:
   /admin/schedule    │  │  auth?op=response, team?id=, roster?id=, gamestate?op=...,
   /admin/list, close │  │  result, playermarkings
                      ▼  │
                    Rust ffb-server (FUMBBL mode; built-in AI seats, bot.rs)
                      ▲
                      │ WebSocket (the Java protocol, as today)
 Java Swing client ───┘  started by the "Play" / "Watch" link
```

- **Lobby:** a small Rust (axum) binary, matching the rest of the stack. Server-rendered HTML
  templates plus one stylesheet, a little JS, and its own small DB (SQLite is enough; MariaDB
  if it shares a host with the server's).
- **Server:** the existing `ffb-server`, started in FUMBBL mode (`ServerMode::Fumbbl`). It
  needs R5.6d finished (the FUMBBL requests ported).
- **Client:** the Java client, distributed by the lobby (section 5).

## 4. How a game happens

1. **Create.** On the lobby the coach picks a team and an opponent: an AI agent's team, or two
   AI teams for an AI-vs-AI game. The lobby calls the server's `/admin/schedule?teamHomeId=..&
   teamAwayId=..`, which is already ported and answers the new `gameId`.
2. **Play link.** The game page shows a **Play** button. It carries a one-time token (random,
   valid for about 10 minutes, bound to coach and game) and starts the client with:
   `-player -coach <name> -auth <token> -gameId <id> -teamId <id> -teamName <name> -server <host> -port <port>`.
3. **Join.** The client joins with the token as its password. The server asks the lobby
   `auth?op=response&coach=<name>&response=<token>` (Java `FumbblRequestCheckAuthorization`).
   The lobby answers `<response>OK ...</response>` once, then burns the token.
4. **Teams.** The server loads both teams and rosters from the lobby (`team?id=`, `roster?id=`)
   in Java's team / roster XML format. `scripts/gen_java_parity_data.py` already writes that
   format.
5. **AI seat.** When the opponent's team belongs to an AI coach, the server seats its built-in
   agent in that seat (`bot.rs`, today configured by `FFB_BOT`; section 6).
6. **During the game.** The server reports progress (`gamestate?op=update`, score, half, turn)
   so the lobby's "live" list is current.
7. **Result.** The server uploads the result (`fumbbl.result`, Java `FumbblRequestUploadResults`).
   The lobby records it.
8. **Watch link.** Anyone can open a live game in the client as a spectator. The **Watch**
   button carries `-spectator -coach <name> -auth <token> -gameId <id>`. A finished game can be
   replayed the same way (`-replay`), once replays are kept (an open question in section 10).

## 5. The client link: "opens or installs"

FUMBBL serves a per-game launch file with the client's arguments, and the coach installs the
launcher once. Two ways to do the same here:

- **A. Installer plus a custom URL scheme (recommended).** The lobby offers one download per
  OS, built with `jpackage`: the client jar, the icons, and a bundled Java runtime, so nothing
  else needs installing. The installer registers `ffb://`. Play links look like
  `ffb://play?game=123&token=...&server=host:port`. A tiny launcher in the package turns the
  link into the client's arguments.
  - If the client is not installed, the browser does nothing with the link. So the game page
    shows the button together with "Not starting? Install the client", and the link only
    works once installed.
- **B. A launch file (`.jnlp`) for OpenWebStart, the way FUMBBL has worked.** The lobby serves
  `game-123.jnlp` with the arguments filled in, and OpenWebStart fetches and caches the client
  jar.
  - No installer of our own, but the coach must install OpenWebStart first.
  - Version updates come for free.

A gives the smoother "one click" once installed. B needs no packaging work. Either way the
token, not the link, is the secret: it is single-use, short-lived and sent over HTTPS.

**Icons.** The roster XML names `baseIconPath`, which the client fetches player icons from. The
lobby serves `/icons/` and puts its own URL in the roster XML it hands the server.

**Version.** The client must match the server's build. The lobby offers the client built from
the same release as the server it fronts, and passes `-build` if needed.

## 6. AI agents

- Each agent the server offers (Heuristic, Random, and Model when deployed) is a **coach
  account in the lobby**, flagged as an AI. Its teams are ordinary lobby teams.
- **Server change, no Java counterpart (like `bot.rs` today).** The server seats a built-in
  agent for any team whose coach is listed as an AI coach in the server's configuration.
  This replaces the single `FFB_BOT=<teamId>` variable with a list such as
  `bot.coaches=Heuristic:heuristic,Random:random`.
- **AI vs AI.** The lobby schedules a game between two AI teams. The server starts it itself,
  as `FFB_BOT_GAME` does today, and plays it with a short delay between moves so it can be
  watched. A server limit caps how many AI-vs-AI games run at once.

## 7. The website

All pages are server-rendered, with a light and a dark theme, and work on desktop and phone.

- **Sign up / log in:** name and password, hashed with argon2; an HttpOnly session cookie;
  rate-limited sign-up.
- **My teams:** a list, then a team page with roster, value, re-rolls and staff.
  - Create a team from a BB2025 roster within the 1,000k budget. The lobby validates it
    against the same roster data the server loads (`data/rosters/bb2025`).
  - First version: start from the hand-drafted preset teams (`data/teams/`), with renaming
    and player names. The full builder comes next.
- **Lobby:** three tables.
  - Scheduled: waiting to start.
  - Live: score, half, turn and a Watch button.
  - Finished: results.
- **New game:** pick my team, pick the opponent (an AI agent and its team), and press Create;
  or pick two AI teams and press Create for AI vs AI. The game page then shows Play or Watch.
- **Game page:** teams, coaches, status, score, the Play / Watch / Install buttons, and the
  result when finished.

Sketch of the game page:

```
+--------------------------------------------------------------+
|  Orcs (you)  vs  Humans (Heuristic AI)          Scheduled    |
|                                                              |
|   [ Play in client ]   Not starting? Install the client      |
|                                                              |
|  Team value 1,000k . 3 re-rolls . Apothecary                 |
+--------------------------------------------------------------+
```

## 8. What the server must provide (and where it stands)

| Need | Java source | Rust today |
|---|---|---|
| FUMBBL mode: auth, team / roster load, gamestate check / create / update / remove, result upload | `request/fumbbl/*`, `ServerMode.FUMBBL` | R5.6d open: the requests are the next port |
| `/admin/schedule`, `/admin/list`, `/admin/close`, `/admin/concede` | `AdminServlet` | ported (R5.5b), with the challenge / response |
| Player markings for a coach | `FumbblRequestLoadPlayerMarkings` | ported (R5.6b); the lobby answers an empty config |
| AI seats by coach | none (Rust only) | `bot.rs` by team id; generalise to a coach list |

## 9. Milestones

1. **M1, play against an AI through a link.**
   - R5.6d (the FUMBBL requests in the Rust server).
   - Lobby accounts, preset teams, the XML endpoints and the auth endpoint.
   - `/admin/schedule` from the lobby, the AI coach list, and the `.jnlp` link (option B, the
     quicker one).
   - Done when a coach creates a game on the lobby, clicks Play, plays it to the end in the
     Java client, and the lobby shows the result. Checked by a script like `gui_check.py`
     that drives the same flow with the scripted Java client.
2. **M2, watch:** AI vs AI, spectator links and the live list.
3. **M3, the installer** (option A, `ffb://`) for one-click start.
4. **M4, the team builder.**
5. **M5, polish:** themes, history and replays.

Rough size: M1 is about 3 nights including R5.6d. The rest is about 1 night each.

## 10. Open questions (yours to decide)

1. Is it public on the internet, or on a local network only? This decides TLS, sign-up limits
   and code signing for the installer (SmartScreen / Gatekeeper warnings otherwise).
2. Client distribution: the installer with `ffb://` (A), the OpenWebStart launch file (B), or
   both?
3. Games between two human coaches: now (a challenge / accept flow), or later?
4. Team building: rosters within 1,000k only, or also star players and inducements?
5. Which AI agents to offer? The Model agent needs its Python process next to the server.
6. Keep replays of finished games to watch later?
