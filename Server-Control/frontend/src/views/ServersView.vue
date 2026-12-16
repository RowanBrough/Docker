<script setup lang="ts">
import { computed, onMounted, onUnmounted, ref, watch } from 'vue'
import { useRouter } from 'vue-router'
import {
  NButton, NButtonGroup, NEmpty, NIcon, NInput, NProgress, NSelect, NSpin, NText, NTooltip, useMessage,
} from 'naive-ui'
import { GridOutline, ListOutline, PeopleOutline, Play, RefreshOutline, SearchOutline, SettingsOutline, Stop } from '@vicons/ionicons5'
import { api, type MyLimits, type Server, type Stats, type Template } from '../api'
import GameArt from '../components/GameArt.vue'
import UserAvatar from '../components/UserAvatar.vue'
import { formatBytes, formatPercent, playersText, usageStatus } from '../format'
import { useAuth } from '../stores/auth'
import { statusTag, connectAddress } from '../status'

const auth = useAuth()
const router = useRouter()
const message = useMessage()

const servers = ref<Server[]>([])
const stats = ref<Stats | null>(null)
const pictures = ref<Record<string, string | null | undefined>>({})
const loading = ref(true)
const mine = ref<MyLimits | null>(null)
const busy = ref<Record<string, string>>({})
let timer: number | undefined

// Creators at their server limit can't make another one.
const atLimit = computed(() => {
  const max = mine.value?.limits.max_servers
  return max != null && mine.value!.servers >= max
})

// ---- view mode and filters (remembered in this browser) ----
type ViewMode = 'grid' | 'list'
const view = ref<ViewMode>((localStorage.getItem('sc.view') as ViewMode) || 'grid')
watch(view, (v) => localStorage.setItem('sc.view', v))

const search = ref('')
const game = ref<string | null>(null)
const owner = ref<string | null>(null)
type StatusFilter = 'running' | 'stopped' | 'installing' | 'problem'
const status = ref<StatusFilter | null>(null)

/** Groups the many Docker states into the four the filter offers. */
function category(s: Server): StatusFilter {
  if (s.state === 'installing') return 'installing'
  if (s.state === 'error') return 'problem'
  if (s.status === 'running') return 'running'
  if (s.status === 'exited' || s.status === 'created') return 'stopped'
  return 'problem'
}

const uniqueOptions = (pairs: [string, string][]) =>
  [...new Map(pairs).entries()].map(([value, label]) => ({ value, label })).sort((a, b) => a.label.localeCompare(b.label))
const gameOptions = computed(() => uniqueOptions(servers.value.map((s) => [s.template_id, s.template_name])))
const ownerOptions = computed(() => uniqueOptions(servers.value.map((s) => [s.owner_id, s.owner_name])))
const statusOptions = [
  { value: 'running', label: 'Running' },
  { value: 'stopped', label: 'Stopped' },
  { value: 'installing', label: 'Installing' },
  { value: 'problem', label: 'Needs attention' },
]

const shown = computed(() => {
  const q = search.value.trim().toLowerCase()
  return servers.value.filter(
    (s) =>
      (!q || `${s.name} ${s.template_name} ${s.owner_name}`.toLowerCase().includes(q)) &&
      (!game.value || s.template_id === game.value) &&
      (!owner.value || s.owner_id === owner.value) &&
      (!status.value || category(s) === status.value),
  )
})
function clearFilters() {
  search.value = ''
  game.value = owner.value = status.value = null
}

// ---- data ----
async function refresh() {
  const [list, st] = await Promise.all([api.get<Server[]>('/servers'), api.get<Stats>('/stats').catch(() => null)])
  servers.value = list
  stats.value = st
  if (auth.user?.role === 'creator') mine.value = await api.get<MyLimits>('/me/limits')
  loading.value = false
}

async function loadPictures() {
  const templates = await api.get<Template[]>('/templates')
  pictures.value = Object.fromEntries(templates.map((t) => [t.id, t.picture]))
}

/** CSS background for a card's banner, or null to use the initials tile. */
function banner(s: Server): string | null {
  const p = pictures.value[s.template_id]
  if (!p) return null
  return /^https?:\/\//.test(p) ? p : `/${p.replace(/^\/+/, '')}`
}

const usage = (s: Server) => stats.value?.servers[s.id]

// ---- quick actions ----
type Action = 'start' | 'stop' | 'restart'
function actionsFor(s: Server): Action[] {
  if (s.state !== 'ready') return []
  const want: Action[] = s.status === 'running' ? ['stop', 'restart'] : s.status === 'restarting' ? ['stop'] : ['start']
  return want.filter((a) => s.perms.includes(a))
}
async function act(s: Server, action: Action) {
  busy.value = { ...busy.value, [s.id]: action }
  try {
    await api.post(`/servers/${s.id}/${action}`)
    message.success(`${s.name}: ${action === 'stop' ? 'stopped' : action === 'start' ? 'started' : 'restarted'}`)
    await refresh()
  } catch (e) {
    message.error((e as Error).message)
  } finally {
    const { [s.id]: _, ...rest } = busy.value
    busy.value = rest
  }
}
const open = (s: Server) => router.push(`/servers/${s.id}`)

// Refresh every 5 seconds so status changes show up without reloading.
onMounted(() => {
  refresh()
  loadPictures().catch(() => {})
  timer = window.setInterval(refresh, 5000)
})
onUnmounted(() => window.clearInterval(timer))
</script>

<template>
  <div class="head">
    <h2>Servers</h2>
    <div v-if="auth.canCreate" class="head-right">
      <n-text v-if="mine" depth="3">
        {{ mine.servers }} of {{ mine.limits.max_servers ?? 'unlimited' }} servers ·
        {{ mine.running }} of {{ mine.limits.max_running ?? 'unlimited' }} running
      </n-text>
      <n-button v-if="!atLimit" type="primary" @click="router.push('/servers/new')">+ New server</n-button>
      <n-button v-else type="primary" disabled>Server limit reached</n-button>
    </div>
  </div>

  <!-- Search, filters and the grid / list switch. -->
  <div v-if="servers.length" class="toolbar">
    <n-input v-model:value="search" placeholder="Search servers…" clearable class="search">
      <template #prefix><n-icon :component="SearchOutline" /></template>
    </n-input>
    <n-select v-model:value="game" :options="gameOptions" placeholder="All games" clearable class="filter" />
    <n-select v-if="auth.user?.role !== 'player'" v-model:value="owner" :options="ownerOptions" placeholder="All owners" clearable class="filter" />
    <n-select v-model:value="status" :options="statusOptions" placeholder="Any status" clearable class="filter" />
    <n-button-group>
      <n-tooltip>
        <template #trigger>
          <n-button :type="view === 'grid' ? 'primary' : 'default'" :secondary="view === 'grid'" @click="view = 'grid'">
            <template #icon><n-icon :component="GridOutline" /></template>
          </n-button>
        </template>
        Cards
      </n-tooltip>
      <n-tooltip>
        <template #trigger>
          <n-button :type="view === 'list' ? 'primary' : 'default'" :secondary="view === 'list'" @click="view = 'list'">
            <template #icon><n-icon :component="ListOutline" /></template>
          </n-button>
        </template>
        List
      </n-tooltip>
    </n-button-group>
  </div>

  <n-spin :show="loading">
    <n-empty v-if="!loading && servers.length === 0" description="No servers yet" style="margin-top: 48px" />
    <n-empty v-else-if="!loading && shown.length === 0" description="No servers match" style="margin-top: 48px">
      <template #extra><n-button size="small" @click="clearFilters">Clear filters</n-button></template>
    </n-empty>

    <!-- Cards: a big game banner on top. -->
    <div v-if="view === 'grid'" class="grid">
      <div v-for="s in shown" :key="s.id" class="card" :class="category(s)" @click="open(s)">
        <div class="banner" :style="banner(s) ? { backgroundImage: `url(${banner(s)})` } : undefined">
          <GameArt v-if="!banner(s)" :name="s.template_name" :width="460" class="banner-fallback" />
          <div class="banner-shade" />
          <span class="pill" :class="statusTag(s).type">{{ statusTag(s).label }}</span>
          <span v-if="playersText(usage(s)?.players)" class="players-chip">
            <n-icon :component="PeopleOutline" /> {{ playersText(usage(s)?.players) }}
          </span>
          <div class="banner-text">
            <div class="name">{{ s.name }}</div>
            <div class="sub by">
              {{ s.template_name }} ·
              <UserAvatar :name="s.owner_name" :src="s.owner_avatar" :size="18" /> {{ s.owner_name }}
            </div>
          </div>
        </div>
        <div class="body">
          <div class="stat wide">
            <span class="label">Connect</span>
            <span class="value mono">{{ s.connect_code ?? connectAddress(s) ?? '—' }}</span>
          </div>
          <div class="stat">
            <span class="label">CPU</span>
            <span class="value">{{ usage(s)?.running ? formatPercent(usage(s)!.cpu_percent) : '—' }}</span>
          </div>
          <div class="stat">
            <span class="label">Memory</span>
            <span class="value">{{ usage(s)?.running ? formatBytes(usage(s)!.memory_used) : '—' }}</span>
          </div>
          <div class="stat">
            <span class="label">Disk</span>
            <span class="value">{{ usage(s) ? formatBytes(usage(s)!.disk_used) : '—' }}</span>
          </div>
        </div>
        <div class="foot" @click.stop>
          <n-button size="small" secondary @click="open(s)">
            <template #icon><n-icon :component="SettingsOutline" /></template>
            Details
          </n-button>
          <n-button
            v-for="a in actionsFor(s)"
            :key="a"
            size="small"
            :type="a === 'start' ? 'primary' : a === 'stop' ? 'error' : 'default'"
            ghost
            :loading="busy[s.id] === a"
            :disabled="!!busy[s.id] && busy[s.id] !== a"
            @click="act(s, a)"
          >
            <template #icon><n-icon :component="a === 'start' ? Play : a === 'stop' ? Stop : RefreshOutline" /></template>
            {{ a === 'start' ? 'Start' : a === 'stop' ? 'Stop' : 'Restart' }}
          </n-button>
        </div>
      </div>
    </div>

    <!-- List: one compact row per server. -->
    <div v-else class="list">
      <div v-for="s in shown" :key="s.id" class="row" :class="category(s)" @click="open(s)">
        <GameArt :picture="pictures[s.template_id]" :name="s.template_name" :width="128" />
        <div class="row-main">
          <div class="name">{{ s.name }}</div>
          <n-text depth="3" class="sub by">
            {{ s.template_name }} · <UserAvatar :name="s.owner_name" :src="s.owner_avatar" :size="18" /> {{ s.owner_name }}
          </n-text>
          <div class="row-status">
            <span class="pill small" :class="statusTag(s).type">{{ statusTag(s).label }}</span>
            <template v-if="usage(s)?.running">
              <n-progress
                type="line"
                :percentage="Math.min(100, Math.round(usage(s)!.cpu_percent))"
                :status="usageStatus(usage(s)!.cpu_percent)"
                :show-indicator="false"
                :height="6"
                class="cpu-bar"
              />
              <n-text depth="3" class="sub">
                CPU {{ formatPercent(usage(s)!.cpu_percent) }} · {{ formatBytes(usage(s)!.memory_used) }}<template v-if="playersText(usage(s)?.players)"> · {{ playersText(usage(s)?.players) }}</template>
              </n-text>
            </template>
          </div>
          <n-text depth="3" class="sub mono">{{ s.connect_code ?? connectAddress(s) ?? '' }}</n-text>
        </div>
        <div class="row-actions" @click.stop>
          <n-button
            v-for="a in actionsFor(s)"
            :key="a"
            size="small"
            :type="a === 'start' ? 'primary' : a === 'stop' ? 'error' : 'info'"
            :loading="busy[s.id] === a"
            :disabled="!!busy[s.id] && busy[s.id] !== a"
            @click="act(s, a)"
          >{{ a === 'start' ? 'Start' : a === 'stop' ? 'Stop' : 'Restart' }}</n-button>
          <n-button size="small" secondary @click="open(s)">Manage</n-button>
        </div>
      </div>
    </div>
  </n-spin>
</template>

<style scoped>
.head { display: flex; justify-content: space-between; align-items: center; margin-bottom: 16px; gap: 12px; flex-wrap: wrap; }
.head h2 { margin: 0; }
.head-right { display: flex; align-items: center; gap: 12px; }

.toolbar { display: flex; gap: 10px; margin-bottom: 16px; flex-wrap: wrap; }
.search { flex: 1 1 220px; }
.filter { width: 160px; }

/* ---------- shared ---------- */
.name { font-weight: 600; font-size: 16px; }
.sub { font-size: 12px; }
.by { display: flex; align-items: center; gap: 5px; }
.mono { font-family: ui-monospace, SFMono-Regular, Consolas, monospace; }
.pill {
  font-size: 11px; font-weight: 600; letter-spacing: 0.04em; text-transform: uppercase;
  padding: 3px 9px; border-radius: 999px; border: 1px solid currentColor; background: rgba(0, 0, 0, 0.55);
  white-space: nowrap;
}
.pill.small { padding: 1px 7px; font-size: 10px; background: transparent; }
.pill.success { color: #3fb950; }
.pill.warning { color: #d29922; }
.pill.error { color: #f85149; }
.pill.info { color: #58a6ff; }
.pill.default { color: #8b949e; }

/* ---------- cards ---------- */
.grid { display: grid; grid-template-columns: repeat(auto-fill, minmax(300px, 1fr)); gap: 16px; }
.card {
  background: var(--surface); border: 1px solid var(--border); border-radius: 10px; overflow: hidden; cursor: pointer;
  transition: border-color 0.15s, transform 0.15s, box-shadow 0.15s;
}
.card:hover { border-color: #a855f788; transform: translateY(-2px); box-shadow: 0 6px 20px rgba(0, 0, 0, 0.35); }
.card.running { border-color: #3fb95055; }
.banner { position: relative; height: 128px; background-size: cover; background-position: center; overflow: hidden; }
.banner-fallback { position: absolute; inset: 0; width: 100% !important; height: 100% !important; border-radius: 0; }
.banner-shade { position: absolute; inset: 0; background: linear-gradient(180deg, rgba(0, 0, 0, 0.05) 30%, rgba(22, 24, 33, 0.95) 100%); }
.banner .pill { position: absolute; top: 10px; right: 10px; }
.players-chip {
  position: absolute; top: 10px; left: 10px; display: inline-flex; align-items: center; gap: 5px;
  font-size: 12px; font-weight: 600; color: #fff; padding: 3px 9px; border-radius: 999px;
  background: rgba(0, 0, 0, 0.55); border: 1px solid rgba(255, 255, 255, 0.25);
}
.banner-text { position: absolute; left: 14px; right: 14px; bottom: 10px; color: #fff; text-shadow: 0 1px 3px #000; }
.banner-text .name { font-size: 18px; white-space: nowrap; overflow: hidden; text-overflow: ellipsis; }
.banner-text .sub { opacity: 0.8; }
.body { display: grid; grid-template-columns: repeat(3, 1fr); gap: 12px; padding: 14px; }
.stat { display: flex; flex-direction: column; gap: 2px; min-width: 0; }
.stat.wide { grid-column: 1 / -1; }
.label { font-size: 11px; text-transform: uppercase; letter-spacing: 0.06em; color: #8b949e; }
.value { font-size: 14px; white-space: nowrap; overflow: hidden; text-overflow: ellipsis; }
.foot { display: flex; gap: 8px; padding: 12px 14px; border-top: 1px solid var(--border); cursor: default; }

/* ---------- list ---------- */
.list { display: flex; flex-direction: column; gap: 8px; }
.row {
  display: flex; align-items: center; gap: 16px; padding: 10px 14px; cursor: pointer;
  background: var(--surface); border: 1px solid var(--border); border-radius: 10px; transition: border-color 0.15s;
}
.row:hover { border-color: #a855f788; }
.row.running { border-color: #3fb95066; box-shadow: inset 3px 0 0 #3fb950; }
.row-main { flex: 1; min-width: 0; display: flex; flex-direction: column; gap: 3px; }
.row-status { display: flex; align-items: center; gap: 10px; }
.cpu-bar { width: 140px; }
.row-actions { display: flex; gap: 8px; cursor: default; }
@media (max-width: 640px) {
  .row { flex-wrap: wrap; }
  .row-actions { width: 100%; justify-content: flex-end; }
}
</style>
