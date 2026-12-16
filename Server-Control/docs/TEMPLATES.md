# Game templates

Each game is one YAML file in `templates/`. To add a game, copy a similar
file, change it, and run `docker compose restart`. Pictures can be a web
address or a file in `templates/art/`.

A short example:

```yaml
id: my-game                 # unique, lowercase, used in URLs
name: My Game
description: One line shown in the game picker.
picture: art/my-game.jpg    # or https://...; 460 x 215 looks best

source:
  image: someone/my-game-server:latest
  # or, for games installed with SteamCMD:
  # steamcmd: { app_id: 123456, start: "./MyGameServer -port $PORT" }

ports:
  - { name: game, container: 7777, protocol: udp }
  - { name: rcon, container: 25575, protocol: tcp, public: false }

data_path: /data            # where the game keeps its files in the container

env:                        # fixed environment variables
  PORT: "{{port:game}}"
  RCON_PASSWORD: "{{console_password}}"

settings:                   # fields on the create/edit form
  - { key: SERVER_PASSWORD, label: Join password, type: string, required: true }
  - { key: MAX_PLAYERS, label: Max players, type: number, default: 10 }

config_files: [/data/config.ini]   # shown at the top of the Files tab

control:                    # the console
  type: rcon                # rcon, telnet or exec
  port: rcon
  password_env: RCON_PASSWORD
  save_command: save
  stop_command: shutdown

players: { type: a2s, port: game }   # optional, see below

backup_paths: [saves, config.ini]    # optional, see below
```

## Fields

| Field | What it is |
|---|---|
| `id`, `name`, `description` | Identity and the text in the game picker. |
| `picture` | Banner picture: a web address or `art/<file>`. |
| `source.image` | A ready-made Docker image for the game. |
| `source.steamcmd` | Install with SteamCMD instead: `app_id`, `start` (shell commands to start the game), optional `image`, `steamcmd_path`, `validate`, and `beta` (a Steam beta branch, e.g. `x86-64`). |
| `ports` | `name`, `container` port, `protocol` (tcp/udp, default tcp), `public` (default true). Private ports such as RCON are never opened to the internet. Each server gets free host ports from `PORT_RANGE`. |
| `match_host_ports` | `true` makes the container listen on the same port numbers as the host. Needed by games that tell players which port to use. |
| `data_path` | The folder inside the container that is kept in `data/servers/<id>`. |
| `volumes` | Instead of `data_path`, several folders: `{ name, path }`. Each gets its own subfolder. |
| `env` | Fixed environment variables. Placeholders: `{{server_name}}`, `{{console_password}}`, `{{port:NAME}}`, `{{setting:KEY}}` (a setting's value, or its default). The dashboard also sets `SERVER_NAME`, `CONSOLE_PASSWORD` and `SC_PORT_<NAME>` for every port; these win over `env`. |
| `settings` | Form fields. Each one becomes an environment variable named `key`. `type` is string, number, boolean, select (with `options` or `options_from`) or list. `default`, `description`, `required`, and `show_if: { OTHER_KEY: [values] }` are optional. |
| `write_files` | Files written whenever the server's container is made (first start, and after its settings change): `{ path, content }`, relative to the server's folder. Placeholders work as in `env`. Add `if_missing: true` to write the file only when it doesn't exist yet, so players can edit it afterwards (good for a game's main config). |
| `config_files` | Paths inside the container listed for quick editing in Files. |
| `connect_info_file` | A file whose text players need to join (Core Keeper's Game ID), shown on the server page. |
| `connect_info_json` | When that file is JSON, the JSON pointer of the value to show, e.g. `/ServerDescription_Persistent/InviteCode` (Windrose). |
| `control` | Console: `type` rcon, telnet or exec. rcon/telnet use `port` (a port name). exec runs the `exec` shell command inside the container with the game command in `$SC_CMD`. `password_env`, `save_command` and `stop_command` are optional. |
| `stop_timeout` | Seconds the game gets to save and exit before it is forced to stop (default 60). |
| `limits` | Optional `cpus` (e.g. 2) and `memory` (e.g. `6G`). |

## Player counts (`players`)

| Kind | Use it for |
|---|---|
| `{ type: minecraft, port: game }` | Minecraft Java's server list ping. Gives online and max. |
| `{ type: a2s, port: query }` | Most Steam games (the Steam server query). Gives online and max. |
| `{ type: console, command: lp, count_regex: 'Total of (\d+)' }` | Runs a console command and reads the first number the regex captures. A second capture group, if any, is the max. |
| `{ type: console, command: ShowPlayers, count_lines_after: 1 }` | Counts the reply's lines after skipping the header lines. |

Add `max_setting: MAX_PLAYERS` to take the player limit from one of the
server's settings when the game doesn't report it. Leave `players` out if
the game can't be asked.

## Backups (`backup_paths`, `backup_exclude`)

Paths are relative to the server's folder in `data/servers/<id>`.

- `backup_paths: [saves, config.ini]` backs up only those. Use it when the
  folder also holds a large game install that SteamCMD can download again.
- `backup_exclude: [server]` backs up everything except those.
- With neither, the whole folder is backed up.

## Join steps for the Help page

The steps players see for each game live in `frontend/src/help.ts`, keyed by
the template `id`. A game without an entry gets general steps. After adding
one, run `docker compose run --rm ui`.
