<script setup lang="ts">
import { computed, onMounted, ref } from 'vue'
import { useRoute } from 'vue-router'
import { NAlert, NCollapse, NCollapseItem, NTag } from 'naive-ui'
import { api, type Template } from '../api'
import GameArt from '../components/GameArt.vue'
import JoinSteps from '../components/JoinSteps.vue'
import { useAuth } from '../stores/auth'
import { gameHost } from '../status'

const auth = useAuth()
const route = useRoute()
const templates = ref<Template[]>([])
const openGames = ref<string[]>(route.query.game ? [String(route.query.game)] : [])
const tab = ref(route.query.tab ? String(route.query.tab) : 'play')
const tabs = computed(() => [
  { key: 'play', label: 'Joining a server' },
  { key: 'create', label: 'Setting up a server' },
  { key: 'roles', label: 'Who can do what' },
  ...(auth.isOwner ? [{ key: 'owner', label: 'Running the dashboard' }] : []),
])
const example = computed(() => `${gameHost()}:27000`)

onMounted(async () => {
  templates.value = (await api.get<Template[]>('/templates').catch(() => [])).sort((a, b) => a.name.localeCompare(b.name))
})
</script>

<template>
  <div class="help">
    <h2 style="margin-top: 0">Help</h2>

    <div class="tabs" role="tablist">
      <button
        v-for="t in tabs"
        :key="t.key"
        role="tab"
        :aria-selected="tab === t.key"
        :class="{ on: tab === t.key }"
        @click="tab = t.key"
      >{{ t.label }}</button>
    </div>

    <!-- ------------------------------------------------------------ play -->
    <template v-if="tab === 'play'">
      <section class="card">
        <h3>The short version</h3>
        <ol class="big-steps">
          <li>Open <router-link to="/servers">Servers</router-link> and click the server you want to play on.</li>
          <li>Next to <b>Connect to</b>, click <b>Copy</b>. It looks like <code>{{ example }}</code>.</li>
          <li>Make sure the server says <n-tag size="small" round type="success" :bordered="false">Running</n-tag>. If it's stopped and you're allowed, press <b>Start</b> and give it a minute.</li>
          <li>In the game, find the multiplayer or direct connect screen and paste the address. Each game's steps are below.</li>
        </ol>
        <n-alert type="info" :bordered="false" style="margin-top: 14px">
          The address is usually the same for everyone, at home or away. Only the number after the colon (the port) is different for each server.
        </n-alert>
      </section>

      <section class="card">
        <h3>Steps for each game</h3>
        <n-collapse v-model:expanded-names="openGames" :default-expanded-names="openGames">
          <n-collapse-item v-for="t in templates" :key="t.id" :name="t.id">
            <template #header>
              <div class="game-head">
                <GameArt :picture="t.picture" :name="t.name" :width="72" />
                <span>{{ t.name }}</span>
              </div>
            </template>
            <JoinSteps :template-id="t.id" :address="null" />
          </n-collapse-item>
        </n-collapse>
        <p class="muted" style="margin-top: 12px">
          On a server's own page, the <b>How to join</b> box shows these steps with its real address filled in.
        </p>
      </section>

      <section class="card">
        <h3>If you can't connect</h3>
        <ul class="list">
          <li><b>Is it running?</b> A server that says Starting or Setting up isn't ready yet. Big games can take 5 to 10 minutes the first time.</li>
          <li><b>Right version?</b> Your game must be the same version as the server. After a game update, the server may need a restart to update too.</li>
          <li><b>Right port?</b> Copy the address from the server's page rather than typing it, so the port is right.</li>
          <li><b>Password?</b> Some servers need a join password. Ask whoever made the server.</li>
          <li><b>Mods?</b> Modded servers need the same mods on your side, unless the game downloads them for you.</li>
          <li><b>Still stuck?</b> Use the <b>Feedback</b> button at the bottom right and pick <b>Report a bug</b>, with the server's name.</li>
        </ul>
      </section>
    </template>

    <!-- ---------------------------------------------------------- create -->
    <template v-else-if="tab === 'create'">
      <n-alert v-if="!auth.canCreate" type="warning" :bordered="false" style="margin-bottom: 16px">
        Your account can join servers but not make them. Ask the owner if you'd like to set one up, or use Feedback to request a game.
      </n-alert>
      <section class="card">
        <h3>Making a new server</h3>
        <ol class="big-steps">
          <li>Click <router-link to="/servers/new">New server</router-link> in the menu.</li>
          <li>Pick the game from the list.</li>
          <li>Give the server a name your friends will recognise, like "Saturday Valheim".</li>
          <li>Fill in the settings. The defaults are fine to start with. Anything marked required, such as a password, must be filled in.</li>
          <li>Click <b>Create server</b>. The server shows <b>Setting up</b> while the game downloads. This can take from a minute to 15 minutes, depending on the game. Big games such as ARK and Counter-Strike 2 can take an hour the first time.</li>
          <li>When it's ready, press <b>Start</b>. Watch the <b>Console</b> tab: once the log goes quiet or says the server is ready, people can join.</li>
          <li>Share the <b>Connect to</b> address (or the join code, for Core Keeper and Windrose) with your friends, or point them to this Help page.</li>
        </ol>
      </section>

      <section class="card">
        <h3>Games with extra needs</h3>
        <dl class="defs">
          <dt>Counter-Strike 2 and The Forest</dt>
          <dd>Need a free Steam game server token. Sign in at <code>steamcommunity.com/dev/managegameservers</code>, enter app ID 730 (CS2) or 242760 (The Forest), and paste the token into the server's settings.</dd>
          <dt>The Forest, Sons of the Forest and The Isle</dt>
          <dd>The settings form only shapes a brand-new server. To change things later, edit the game's config file in the <b>Files</b> tab, then restart.</dd>
          <dt>The Isle</dt>
          <dd>Put your SteamID64 in <b>Admin Steam IDs</b> to be an admin in game.</dd>
          <dt>Heavy games</dt>
          <dd>ARK: Survival Ascended, Sons of the Forest, The Isle and Windrose need 12 to 16 GB of memory each. Check the Dashboard before running several at once.</dd>
          <dt>DayZ</dt>
          <dd>Not available: its server only downloads with a Steam account that owns the game.</dd>
        </dl>
      </section>

      <section class="card">
        <h3>Looking after your server</h3>
        <dl class="defs">
          <dt>Start, Stop, Restart, Save</dt>
          <dd>Stop and Restart save the world first where the game allows it. Save writes the world to disk without stopping.</dd>
          <dt>Edit</dt>
          <dd>Changes the name and settings. A backup is made first, then the server is rebuilt with the new settings. Worlds and files are kept.</dd>
          <dt>Console</dt>
          <dd>Shows the live log. If the game has a remote console, you can type commands at the bottom, such as <code>say hello</code> or <code>list</code>. Use the up and down arrows to repeat earlier commands.</dd>
          <dt>Files</dt>
          <dd>Browse and edit the server's files: open config files, upload mods or a world as a zip, then unzip. Restart the server after changing configs.</dd>
          <dt>Backups</dt>
          <dd>Backups are made on a schedule and before every edit or restore. <b>Back up now</b> makes one by hand, and those are kept until you delete them. <b>Restore</b> puts the server back to that point.</dd>
          <dt>Delete</dt>
          <dd>Removes the server. Its files are kept in a deleted folder for a while, so the owner can still rescue them.</dd>
        </dl>
      </section>

      <section class="card">
        <h3>Letting friends start it</h3>
        <p>
          On the server's <b>Overview</b> tab, under <b>Players with access</b>, add a person. Then tick what they may do:
          Start, Stop, Restart, Save, See console and Send commands. For example, tick only Start so friends can
          wake the server up but can't turn it off on others.
        </p>
        <p class="muted">Anyone can join a running server with the address. Access here is only about controlling it from this dashboard.</p>
      </section>
    </template>

    <!-- ----------------------------------------------------------- roles -->
    <template v-else-if="tab === 'roles'">
      <section class="card">
        <h3>The three kinds of account</h3>
        <dl class="defs">
          <dt>Player</dt>
          <dd>Sees the servers they were given access to and can do what was ticked for them there, such as Start. Can send feedback and requests.</dd>
          <dt>Creator</dt>
          <dd>Everything a player can do, plus making their own servers and fully running them. Creators can also invite new creators and players from <b>My people</b>, and look after the accounts of the people they invited. The owner may set limits, such as how many servers they can have or have running at once, and may switch off some tools like the file manager.</dd>
          <dt>Owner</dt>
          <dd>Can do everything on every server, manage accounts and invites, see the Activity log and change settings.</dd>
        </dl>
      </section>
      <section class="card">
        <h3>Your account</h3>
        <ul class="list">
          <li>Change your display name, picture and password from your name at the top right, then <router-link to="/profile">My profile</router-link>.</li>
          <li>Forgot your password? Ask the owner for a reset link. It works once, for 24 hours.</li>
          <li>Have an idea, a bug or a game you'd like? Use the <b>Feedback</b> button at the bottom right. You'll see replies under <router-link to="/feedback">Requests</router-link>.</li>
        </ul>
      </section>
    </template>

    <!-- ----------------------------------------------------------- owner -->
    <template v-else-if="tab === 'owner' && auth.isOwner">
      <section class="card">
        <h3>Letting players reach your servers</h3>
        <ol class="big-steps">
          <li>Make a DNS record (for example <code>play.yourdomain</code>) that points at your home IP. Turn any proxy or "orange cloud" off for it, because game traffic can't go through a web proxy.</li>
          <li>On your router, forward the game port range (27000 to 27100 by default, both TCP and UDP) to this PC.</li>
          <li>In <router-link to="/settings">Settings</router-link>, set the address players connect to, so every server shows <code>play.yourdomain:port</code>.</li>
          <li>Allow the port range through Windows Firewall if players at home can connect but friends outside can't.</li>
        </ol>
        <n-alert type="info" :bordered="false" style="margin-top: 14px">
          Players on your home network can usually use the same address. If your router doesn't support that ("NAT loopback"), they can use this PC's local IP with the same port instead.
        </n-alert>
      </section>
      <section class="card">
        <h3>Accounts</h3>
        <ul class="list">
          <li>Set the <b>Dashboard address</b> in <router-link to="/settings">Settings</router-link> (your nginx domain), so invite and reset links work from anywhere.</li>
          <li>On <router-link to="/users">Users</router-link>, make an invite link for a creator or player and send it. Each link works once, for 7 days. Creators can make links too, and manage only the people who joined through theirs. You see everyone, with who invited them.</li>
          <li><b>Creator defaults</b> on Users set how many servers every creator can have and run, and which tools they get (file manager, console commands, editing, deleting, backups, inviting people).</li>
          <li><b>Limits &amp; features</b> on a creator overrides those defaults for that person. Keep <b>Use the creator defaults</b> on to have them follow any later change to the defaults.</li>
          <li><b>More</b> can make a password reset link, sign someone out on every device, or suspend the account. Suspended people can't sign in, but their servers keep running.</li>
          <li><router-link to="/activity">Activity</router-link> shows who started, stopped, changed or typed what.</li>
        </ul>
      </section>
      <section class="card">
        <h3>Backups and updates</h3>
        <ul class="list">
          <li>The backup schedule, how many to keep and how long deleted servers are kept are in <router-link to="/settings">Settings</router-link>. Backups are zip files in <code>data/backups</code>.</li>
          <li>After changing the dashboard's own code, run <code>docker compose up -d --build</code> and then <code>docker compose run --rm ui</code>. Game servers keep running.</li>
          <li>To add or change a game, edit the YAML files in <code>templates/</code>, then run <code>docker compose restart</code>.</li>
        </ul>
      </section>
    </template>
  </div>
</template>

<style scoped>
.help { max-width: 920px; }
.tabs { display: flex; flex-wrap: wrap; gap: 6px; margin-bottom: 18px; }
.tabs button {
  background: var(--surface); border: 1px solid var(--border); color: #c8cad6; border-radius: 999px;
  padding: 7px 16px; font: inherit; font-size: 14px; cursor: pointer;
}
.tabs button:hover { border-color: #3a3f4e; color: #fff; }
.tabs button.on { background: var(--brand-gradient); border-color: transparent; color: #fff; font-weight: 600; }
.card {
  background: var(--surface); border: 1px solid var(--border); border-radius: 12px;
  padding: 18px 22px; margin-bottom: 16px; line-height: 1.6;
}
.card h3 { margin: 0 0 12px; font-size: 17px; }
.card p { margin: 0 0 10px; }
.big-steps { margin: 0; padding-left: 22px; display: flex; flex-direction: column; gap: 8px; }
.big-steps li::marker { color: var(--accent); font-weight: 700; }
.list { margin: 0; padding-left: 18px; display: flex; flex-direction: column; gap: 6px; }
.defs { margin: 0; display: grid; grid-template-columns: 180px 1fr; gap: 10px 18px; }
.defs dt { font-weight: 600; }
.defs dd { margin: 0; color: #c8cad6; }
@media (max-width: 640px) {
  .defs { grid-template-columns: 1fr; gap: 2px; }
  .defs dd { margin-bottom: 10px; }
  .card { padding: 14px 16px; }
}
.muted { color: var(--muted); font-size: 13px; }
code {
  font-family: ui-monospace, Consolas, monospace; font-size: 0.9em; padding: 1px 6px; border-radius: 5px;
  background: rgba(168, 85, 247, 0.15); color: #e9d5ff;
}
a { color: #c084fc; }
.game-head { display: flex; align-items: center; gap: 12px; font-weight: 600; }
.game-head :deep(.art), .game-head :deep(img) { border-radius: 4px; flex: none; }
</style>
