# Server Control

A self-hosted web dashboard for running game servers in Docker, for a group
of friends. Think Crafty Controller, but smaller and for many games.

- Make servers for Minecraft, 7 Days to Die, Valheim, Palworld, V Rising,
  Enshrouded, Satisfactory, Factorio, Project Zomboid, Terraria
  (tModLoader), Core Keeper, Romestead, Garry's Mod, Rust, Counter-Strike 2,
  ARK: Survival Evolved, ARK: Survival Ascended, Conan Exiles, The Forest,
  Sons of the Forest, The Isle (Evrima) and Windrose. More games are a YAML file each.
- Start, stop, restart and save, with a live console you can type into.
- CPU, memory, disk and player counts per server, plus the whole machine.
- File manager with a code editor, uploads and unzip.
- Scheduled backups with one-click restore.
- Invite-only accounts with three roles, per-server permissions, limits,
  an activity log, and a feedback box.
- A built-in **Help** page that tells players how to join each game.

Back end: Rust (axum, bollard, sqlx with SQLite) in `backend/`.
Front end: Vue 3 + TypeScript with Naive UI in `frontend/`.
Games: YAML files in `templates/`. See [docs/TEMPLATES.md](docs/TEMPLATES.md).

## Install (Windows, Docker Desktop)

1. Make sure Docker Desktop is running with Linux containers (the default).
2. In this folder, copy `.env.example` to `.env` and check `HOST_DATA_DIR`.
3. Open a terminal here and run:

   ```
   docker compose up -d --build
   ```

   The first build takes several minutes while Rust compiles. Later builds
   reuse a cache and are much quicker.
4. Open http://localhost:8090 and create the owner account.
5. Go to **Users** and make invite links for creators and players.

### Settings in `.env`

| Setting | Default | What it does |
|---|---|---|
| `DASHBOARD_PORT` | 8090 | Port for the dashboard web page. |
| `HOST_DATA_DIR` | see file | The `data` folder as the Docker engine sees it. |
| `PORT_RANGE` | 27000-27100 | Ports given to game servers. Forward these on your router. |
| `SECURE_COOKIES` | false | Set to `true` once the dashboard is only reached over HTTPS. |

### If a game server fails to start with a mount error

The dashboard tells Docker where each server's files live using
`HOST_DATA_DIR`. If one path form doesn't work with your Docker Desktop,
switch to the other form shown in `.env.example`, run `docker compose up -d`
again, then edit the server and save it so it is rebuilt.

## Updating

| You changed | Run |
|---|---|
| Rust code (`backend/`) | `docker compose up -d --build`, then `docker compose run --rm ui` |
| Only the web page (`frontend/`) | `docker compose run --rm ui`, then refresh the browser (about 30 seconds) |
| Game templates (`templates/`) | `docker compose restart` |

Why the second command after `--build`: the web page you build with
`docker compose run --rm ui` lands in `frontend/dist`, and that folder is
served in place of the copy inside the image. Rebuilding it keeps the two in
step.

Game servers keep running while the dashboard restarts. Database changes
are applied automatically on start.

## Letting players connect

Game traffic is not web traffic, so it goes straight to this PC, not through
nginx.

1. Make a DNS record such as `play.yourdomain` pointing at your home IP,
   with any proxy ("orange cloud") turned off.
2. Forward `PORT_RANGE` (TCP and UDP) on your router to this PC, and allow
   it through Windows Firewall.
3. In **Settings**, set the address players connect to. Every server page
   then shows `play.yourdomain:port`, and a **How to join** box with the
   steps for that game.

Core Keeper and Windrose are the exceptions: players join with a code
(Core Keeper's Game ID, Windrose's invite code) shown on the server page,
and no ports are needed.

### Games with extra needs

| Game | What to know |
|---|---|
| Counter-Strike 2, The Forest | Need a free Steam game server token from steamcommunity.com/dev/managegameservers (app ID 730 for CS2, 242760 for The Forest). |
| ARK: Survival Ascended, Sons of the Forest, The Isle, Windrose | Heavy: plan on 12 to 16 GB of memory per server. |
| Counter-Strike 2, ARK, Windrose | Big first download (20 to 60 GB). |
| The Forest, Sons of the Forest, The Isle | The form's settings only shape a new server. After that, change them in the game's config file (listed in Files). |
| ARK: Survival Ascended, The Isle, Windrose | No player count, because the game can't be asked. |
| DayZ | Not included: its server only downloads with a Steam account that owns the game. |

### The dashboard behind nginx (Nginx Proxy Manager)

Add a proxy host such as `panel.yourdomain` that forwards to this PC on port
8090, with WebSockets turned on (the live console needs them) and an SSL
certificate. Then set `SECURE_COOKIES=true` in `.env`, run
`docker compose up -d`, and remove any router forward for 8090, since nginx
now handles outside access on 443.

Also set **Dashboard address** in **Settings** to that domain (for example
`https://panel.yourdomain`). Invite and password reset links are built from
it, so they work for people outside your network even when you made them
while browsing on `localhost`.

## Accounts and permissions

| | Player | Creator | Owner |
|---|---|---|---|
| Join and see servers they were given | yes | yes | all servers |
| Start, stop, console on those servers | what was ticked | what was ticked | yes |
| Make and fully run their own servers | no | yes, within limits | yes |
| Invite creators and players | no | yes | yes |
| Manage accounts | no | only people they invited | everyone |
| Limits, feature switches, activity, settings | no | no | yes |

- **Per-server permissions:** on a server's Overview tab, add a person and
  tick what they may do: start, stop, restart, save, see console, send
  commands. For example, start but not stop.
- **Creator defaults** (on **Users**): what every creator gets unless you
  set something else for them:
  - how many servers they may have, and how many may run at once;
  - which tools they can use: file manager, console commands, editing,
    deleting, backups and inviting people.
- **Per creator** (**Limits & features**): leave a limit empty to use the
  default, or set their own. For tools, keep **Use the creator defaults**
  on to follow the defaults (later changes to the defaults reach them too),
  or turn it off to give them their own switches.
- Turning **Invite people** off, for one creator or in the defaults, also
  cancels the unused links of the creators it applies to. They can still
  look after the people they already invited.
- **Invites:** the owner and creators make invite links on **Users** (for
  creators it's called **My people**). Each link works once, for 7 days.
  A creator sees and manages only the people who joined through their
  links: change their role between creator and player, reset their
  password, sign them out, suspend or delete them. Limits and feature
  switches stay with the owner.
- **Account actions** (Users, **More**): make a one-time password reset link
  (24 hours), sign someone out on every device, or suspend the account.
  Suspended people can't sign in, but their servers keep running.
- **Activity** lists who did what and when: starts, stops, console commands,
  file changes, backups, permission and account changes. Filter by person,
  server or kind.
- **Profiles:** everyone can set a display name, picture and password from
  their name at the top right.
- **Feedback:** the button at the bottom right lets anyone request a game,
  report a bug or suggest something. The owner sees every item on the
  Feedback page, sets its status and replies. Others see their own items
  under Requests.

## Backups

- Each server is backed up on a schedule (every 24 hours by default), and
  also just before its settings are edited or a backup is restored.
- Backups are zip files in `data/backups/<server id>/`. Each game's template
  says which folders matter, so huge game installs that can be downloaded
  again are left out.
- If the server is running, the game is asked to save first.
- On a server's **Backups** tab: Back up now, Download, Restore and Delete.
  Restore stops the server, makes a "before restore" backup, puts the files
  back and starts it again if it was running.
- Scheduled backups beyond the number to keep (7 by default) are removed.
  Manual ones are kept until you delete them.
- A deleted server's files are moved to `data/deleted/`. They and its
  backups are erased after a number of days (14 by default, 0 keeps them
  forever).
- All three numbers are in **Settings**.

## Where things live

```
data/
  server-control.db     accounts, servers, settings, activity
  servers/<id>/         each server's files (worlds, configs, mods)
  backups/<id>/         backup zips
  deleted/              deleted servers' files, until cleaned up
  avatars/              profile pictures
templates/              one YAML file per game, plus art/ for pictures
frontend/dist/          the built web page (from `docker compose run --rm ui`)
```

## How it works

- Creating a server pulls the template's image and creates a container named
  `sc-xxxxxxxx`, with its files in `data/servers/<id>`.
- Consoles (RCON, Telnet, or a command run inside the container) are never
  published to the internet. The dashboard reaches them over the private
  `sc-games` Docker network, so console features only work when the
  dashboard itself runs in Docker.
- Player counts come from the game every 30 seconds: Minecraft's server list
  ping, the Steam server query, or a console command, depending on the game.
- SteamCMD games install and update on every start, so the first start can
  take a while.

## Developing

You need Rust (rustup.rs) and Node.js 22+.

```
# terminal 1: back end on http://localhost:8090
cd backend
cargo run

# terminal 2: front end with hot reload on http://localhost:5173
cd frontend
npm install
npm run dev
```

Run the back-end tests with `cargo test` in `backend/`. The back end reads
`SC_*` environment variables; see `backend/src/config.rs` for the list.

### Where to start reading the Rust code

1. `backend/src/main.rs` lists every URL and which function handles it.
2. `backend/src/auth.rs` shows a custom extractor (`CurrentUser`): adding
   `user: CurrentUser` to a handler makes sign-in required.
3. `backend/src/servers.rs` has the permission check (`require`) that every
   server action goes through.
4. `backend/src/error.rs` shows how `?` turns any error into a JSON reply.
5. `backend/src/console.rs` and `backend/src/players.rs` are small network
   protocols written by hand (RCON, Telnet, Minecraft ping, Steam query).
   Their tests start fake game servers.
6. `backend/src/files.rs` shows how to stop a user escaping a folder with
   paths like `../../` (see `resolve`).
