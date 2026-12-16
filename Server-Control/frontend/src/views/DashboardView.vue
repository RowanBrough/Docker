<script setup lang="ts">
import { computed, onMounted, onUnmounted, ref, type Component } from 'vue'
import { useRouter } from 'vue-router'
import { NButton, NEmpty, NIcon } from 'naive-ui'
import {
  AddCircleOutline, ChatbubblesOutline, GlobeOutline, PersonCircleOutline, PeopleOutline, PersonAddOutline, ServerOutline, WarningOutline,
} from '@vicons/ionicons5'
import { api, type MyLimits, type Server, type Stats, type Template } from '../api'
import GameArt from '../components/GameArt.vue'
import SystemCard from '../components/SystemCard.vue'
import UserAvatar from '../components/UserAvatar.vue'
import { formatBytes, formatPercent, playersText } from '../format'
import { useAuth } from '../stores/auth'
import { statusTag, connectAddress } from '../status'

const auth = useAuth()
const router = useRouter()

const servers = ref<Server[]>([])
const stats = ref<Stats | null>(null)
const mine = ref<MyLimits | null>(null)
const pictures = ref<Record<string, string | null | undefined>>({})
let timer: number | undefined

async function refresh() {
  const [list, st] = await Promise.all([api.get<Server[]>('/servers'), api.get<Stats>('/stats').catch(() => null)])
  servers.value = list
  stats.value = st
  if (auth.user?.role === 'creator') mine.value = await api.get<MyLimits>('/me/limits')
}
onMounted(() => {
  refresh()
  api.get<Template[]>('/templates').then((t) => (pictures.value = Object.fromEntries(t.map((x) => [x.id, x.picture])))).catch(() => {})
  timer = window.setInterval(refresh, 5000)
})
onUnmounted(() => window.clearInterval(timer))

const running = computed(() => servers.value.filter((s) => s.state === 'ready' && s.status === 'running'))
const attention = computed(() =>
  servers.value.filter((s) => s.state === 'error' || s.state === 'installing' || ['missing', 'restarting', 'dead'].includes(s.status)),
)
const system = computed(() => stats.value?.system ?? null)
const pct = (used: number, total: number) => (total > 0 ? Math.round((used / total) * 100) : 0)

interface Tile { label: string; value: string; tone?: 'good' | 'warn' | 'bad'; to?: string }
const tiles = computed<Tile[]>(() => {
  const t: Tile[] = [
    { label: 'Running servers', value: String(running.value.length), tone: running.value.length ? 'good' : undefined, to: '/servers' },
    { label: auth.user?.role === 'player' ? 'Your servers' : 'All servers', value: String(servers.value.length), to: '/servers' },
  ]
  if (system.value) {
    const cpu = system.value.cpu_percent
    const mem = pct(system.value.memory_used, system.value.memory_total)
    t.push({ label: 'Machine CPU', value: formatPercent(cpu), tone: cpu > 90 ? 'bad' : cpu > 70 ? 'warn' : undefined })
    t.push({ label: 'Machine memory', value: `${mem}%`, tone: mem > 90 ? 'bad' : mem > 70 ? 'warn' : undefined })
  } else {
    t.push({ label: 'Need attention', value: String(attention.value.length), tone: attention.value.length ? 'bad' : undefined })
  }
  return t
})

const roleText = computed(() => {
  switch (auth.user?.role) {
    case 'owner': return 'Owner · full access to everything'
    case 'creator': return 'Creator · can make and manage servers'
    default: return 'Player · can start, stop and save your servers'
  }
})
const shownName = computed(() => auth.user?.display_name || auth.user?.username || '?')

interface Shortcut { label: string; to: string; icon: Component; show: boolean }
const shortcuts = computed<Shortcut[]>(() => [
  { label: 'Create a new server', to: '/servers/new', icon: AddCircleOutline, show: auth.canCreate },
  { label: 'Browse all servers', to: '/servers', icon: ServerOutline, show: true },
  { label: 'Invite someone', to: '/users', icon: PersonAddOutline, show: auth.isOwner },
  { label: 'Manage people and limits', to: '/users', icon: PeopleOutline, show: auth.isOwner },
  { label: 'Address players connect to', to: '/settings', icon: GlobeOutline, show: auth.isOwner },
  { label: auth.isOwner ? 'Feedback and requests' : 'My requests', to: '/feedback', icon: ChatbubblesOutline, show: true },
  { label: 'Edit my profile', to: '/profile', icon: PersonCircleOutline, show: true },
].filter((s) => s.show))

const usage = (s: Server) => stats.value?.servers[s.id]
const open = (s: Server) => router.push(`/servers/${s.id}`)
async function logout() {
  await auth.logout()
  router.push('/login')
}
</script>

<template>
  <div class="page-head">
    <h1>My Dashboard</h1>
    <div class="crumbs">Server Control / Dashboard</div>
  </div>

  <div class="layout">
    <!-- Left column: who you are, and quick links. -->
    <aside class="left">
      <div class="profile">
        <UserAvatar :name="shownName" :src="auth.user?.avatar_url" :size="64" class="profile-avatar" />
        <div class="profile-name">{{ shownName }}</div>
        <div class="profile-role">{{ roleText }}</div>
        <div v-if="mine" class="profile-limits">
          {{ mine.servers }} of {{ mine.limits.max_servers ?? '∞' }} servers ·
          {{ mine.running }} of {{ mine.limits.max_running ?? '∞' }} running
        </div>
        <div class="profile-actions">
          <n-button size="small" color="#ffffff33" text-color="#fff" @click="router.push('/profile')">Edit profile</n-button>
          <n-button size="small" ghost color="#fff" @click="logout">Sign out</n-button>
        </div>
      </div>

      <h3 class="side-title">Shortcuts</h3>
      <router-link v-for="s in shortcuts" :key="s.label" :to="s.to" class="shortcut">
        <n-icon :component="s.icon" /> {{ s.label }}
      </router-link>
    </aside>

    <!-- Right: summary, numbers, machine, and what's running. -->
    <section class="right">
      <div class="hero">
        <div class="hero-text">
          <div class="hero-kicker">Welcome back, {{ shownName }}</div>
          <h2>
            <template v-if="running.length">{{ running.length }} of {{ servers.length }} servers running.</template>
            <template v-else-if="servers.length">All quiet. No servers running.</template>
            <template v-else>Let's get your first game server up.</template>
          </h2>
          <div class="hero-actions">
            <n-button v-if="auth.canCreate" type="primary" @click="router.push('/servers/new')">+ New server</n-button>
            <n-button secondary @click="router.push('/servers')">Open servers</n-button>
          </div>
        </div>
        <img src="/logo.png" alt="" class="hero-art" />
      </div>

      <div class="tiles">
        <component
          :is="t.to ? 'router-link' : 'div'"
          v-for="t in tiles"
          :key="t.label"
          :to="t.to"
          class="tile"
          :class="[t.tone, { link: t.to }]"
        >
          <div class="tile-value">{{ t.value }}</div>
          <div class="tile-label">{{ t.label }}</div>
        </component>
      </div>

      <SystemCard v-if="system" :stats="system" />

      <div class="panels">
        <div class="panel">
          <div class="panel-head">Running now</div>
          <n-empty v-if="!running.length" description="Nothing running right now" class="panel-empty" />
          <div v-for="s in running" :key="s.id" class="item" @click="open(s)">
            <GameArt :picture="pictures[s.template_id]" :name="s.template_name" :width="72" />
            <div class="item-main">
              <div class="item-name">{{ s.name }}</div>
              <div class="item-sub mono">{{ s.connect_code ?? connectAddress(s) }}</div>
              <div v-if="playersText(usage(s)?.players)" class="item-sub players">{{ playersText(usage(s)?.players) }}</div>
            </div>
            <div v-if="usage(s)?.running" class="item-usage">
              <span>{{ formatPercent(usage(s)!.cpu_percent) }}</span>
              <span>{{ formatBytes(usage(s)!.memory_used) }}</span>
            </div>
          </div>
        </div>

        <div class="panel">
          <div class="panel-head">Needs attention</div>
          <n-empty v-if="!attention.length" description="Everything looks fine" class="panel-empty" />
          <div v-for="s in attention" :key="s.id" class="item" @click="open(s)">
            <n-icon :component="WarningOutline" class="warn-icon" />
            <div class="item-main">
              <div class="item-name">{{ s.name }}</div>
              <div class="item-sub">{{ statusTag(s).label }}<template v-if="s.state_message"> · {{ s.state_message }}</template></div>
            </div>
          </div>
        </div>
      </div>
    </section>
  </div>
</template>

<style scoped>
.page-head h1 { margin: 0; font-size: 30px; }
.crumbs { color: var(--muted); font-size: 12px; margin: 4px 0 24px; }

.layout { display: grid; grid-template-columns: 280px 1fr; gap: 24px; align-items: start; }
.left { display: flex; flex-direction: column; gap: 4px; }
.right { display: flex; flex-direction: column; gap: 16px; min-width: 0; }

/* profile card */
.profile {
  background: var(--brand-gradient); border-radius: 12px; padding: 22px 20px; color: #fff; margin-bottom: 20px;
  box-shadow: 0 10px 30px rgba(167, 30, 172, 0.25);
}
.profile-avatar { border: 2px solid rgba(255, 255, 255, 0.6); margin-bottom: 14px; background: rgba(255, 255, 255, 0.18); }
.profile-name { font-weight: 700; font-size: 18px; }
.profile-role { font-size: 13px; opacity: 0.85; margin-top: 4px; }
.profile-limits { font-size: 12px; opacity: 0.85; margin-top: 8px; }
.profile-actions { display: flex; gap: 8px; margin-top: 16px; }

.side-title { font-size: 15px; margin: 4px 0 8px; }
.shortcut { display: flex; align-items: center; gap: 10px; padding: 7px 4px; color: #c4b5fd; font-size: 14px; border-radius: 6px; }
.shortcut:hover { color: #fff; background: var(--surface-2); }

/* hero */
.hero {
  position: relative; overflow: hidden; display: flex; align-items: center; justify-content: space-between; gap: 16px;
  background: var(--surface); border: 1px solid var(--border); border-radius: 12px; padding: 26px 28px; min-height: 150px;
}
.hero::after {
  content: ''; position: absolute; right: -80px; top: -80px; width: 320px; height: 320px; border-radius: 50%;
  background: radial-gradient(circle, rgba(168, 85, 247, 0.28), transparent 65%); pointer-events: none;
}
.hero-kicker { color: var(--accent); font-size: 13px; font-weight: 600; }
.hero h2 { margin: 6px 0 16px; font-size: 26px; line-height: 1.25; max-width: 460px; }
.hero-actions { display: flex; gap: 10px; flex-wrap: wrap; }
.hero-art { width: 130px; height: 130px; position: relative; z-index: 1; filter: drop-shadow(0 10px 24px rgba(224, 6, 74, 0.35)); }

/* number tiles */
.tiles { display: grid; grid-template-columns: repeat(4, 1fr); gap: 16px; }
.tile {
  background: var(--surface); border: 1px solid var(--border); border-radius: 12px; padding: 22px 12px;
  text-align: center; transition: border-color 0.15s, transform 0.15s;
}
.tile.link:hover { border-color: #a855f788; transform: translateY(-2px); }
.tile-value { font-size: 44px; font-weight: 300; line-height: 1.1; color: #c4b5fd; }
.tile-label { margin-top: 8px; font-size: 14px; color: #d4d4de; }
.tile.good .tile-value { color: #3fb950; }
.tile.warn .tile-value { color: #d29922; }
.tile.bad .tile-value { color: #f85149; }

/* panels */
.panels { display: grid; grid-template-columns: 1fr 1fr; gap: 16px; }
.panel { background: var(--surface); border: 1px solid var(--border); border-radius: 12px; overflow: hidden; }
.panel-head { padding: 14px 18px; font-weight: 600; border-bottom: 1px solid var(--border); }
.panel-empty { padding: 28px 0; }
.item { display: flex; align-items: center; gap: 12px; padding: 10px 18px; cursor: pointer; border-bottom: 1px solid var(--border); }
.item:last-child { border-bottom: 0; }
.item:hover { background: var(--surface-2); }
.item-main { flex: 1; min-width: 0; }
.item-name { font-weight: 600; white-space: nowrap; overflow: hidden; text-overflow: ellipsis; }
.item-sub { font-size: 12px; color: var(--muted); white-space: nowrap; overflow: hidden; text-overflow: ellipsis; }
.item-sub.players { color: #c084fc; }
.item-usage { display: flex; flex-direction: column; align-items: flex-end; font-size: 12px; color: var(--muted); }
.mono { font-family: ui-monospace, SFMono-Regular, Consolas, monospace; }
.warn-icon { font-size: 22px; color: #d29922; }

/* narrower screens: stack everything */
@media (max-width: 1100px) {
  .layout { grid-template-columns: 1fr; }
  .left { display: grid; grid-template-columns: 1fr 1fr; gap: 4px 24px; }
  .profile { grid-row: span 6; margin-bottom: 0; }
}
@media (max-width: 760px) {
  /* On phones the numbers come first; profile and shortcuts go below. */
  .layout { display: flex; flex-direction: column; }
  .left { display: flex; order: 2; width: 100%; }
  .right { width: 100%; }
  .profile { margin-bottom: 16px; }
  .tiles { grid-template-columns: repeat(2, 1fr); gap: 10px; }
  .tile { padding: 16px 8px; }
  .tile-value { font-size: 34px; }
  .panels { grid-template-columns: 1fr; }
  .hero { padding: 20px; }
  .hero h2 { font-size: 21px; }
  .hero-art { display: none; }
}
</style>
