<script setup lang="ts">
import { computed, nextTick, onMounted, onUnmounted, ref, watch } from 'vue'
import { useRoute, useRouter } from 'vue-router'
import {
  NAlert, NButton, NCard, NDescriptions, NDescriptionsItem, NSelect, NSpace, NTag, NText, NPopconfirm,
  NList, NListItem, NTabs, NTabPane, NInput, NCheckbox, NCheckboxGroup, useMessage,
} from 'naive-ui'
import FileManager from '../components/FileManager.vue'
import BackupsPanel from '../components/BackupsPanel.vue'
import JoinSteps from '../components/JoinSteps.vue'
import UsageMeter from '../components/UsageMeter.vue'
import UserAvatar from '../components/UserAvatar.vue'
import { formatBytes, formatPercent } from '../format'
import { api, wsUrl, MEMBER_PERMS, type Member, type Server, type ServerStats, type Stats, type UserRow } from '../api'
import { statusTag, connectAddress, isLocalAddress } from '../status'
import { useAuth } from '../stores/auth'

const route = useRoute()
const router = useRouter()
const message = useMessage()
const id = route.params.id as string

const server = ref<Server | null>(null)
const usage = ref<ServerStats | null>(null)
const machineMemory = ref<number | null>(null)
// The bar is out of the server's own memory limit if it has one,
// otherwise out of the whole machine (not shown to players).
const memTotal = computed(() => usage.value?.memory_limit ?? machineMemory.value)
const busy = ref<string | null>(null)
const logLines = ref<string[]>([])
const logBox = ref<HTMLElement | null>(null)
const members = ref<Member[]>([])
const users = ref<UserRow[]>([])
const addUserId = ref<string | null>(null)
let socket: WebSocket | null = null
let timer: number | undefined

const running = computed(() => server.value?.state === 'ready' && server.value.status === 'running')

const auth = useAuth()
const can = (perm: string) => !!server.value?.perms.includes(perm)

// ----------------------------------------------------------- console input
const command = ref('')
const sending = ref(false)
const history: string[] = []
let historyAt = 0
async function sendCommand() {
  const cmd = command.value.trim()
  if (!cmd || sending.value) return
  sending.value = true
  history.push(cmd)
  historyAt = history.length
  logLines.value.push(`> ${cmd}`)
  command.value = ''
  try {
    const res = await api.post<{ output: string }>(`/servers/${id}/command`, { command: cmd })
    const out = (res.output ?? '').trim()
    if (out) logLines.value.push(...out.split('\n'))
  } catch (e) {
    logLines.value.push(`! ${(e as Error).message}`)
  } finally {
    sending.value = false
    await nextTick()
    if (logBox.value) logBox.value.scrollTop = logBox.value.scrollHeight
  }
}
function historyKey(e: KeyboardEvent) {
  if (!history.length) return
  if (e.key === 'ArrowUp') historyAt = Math.max(0, historyAt - 1)
  else if (e.key === 'ArrowDown') historyAt = Math.min(history.length, historyAt + 1)
  else return
  e.preventDefault()
  command.value = history[historyAt] ?? ''
}

/** Copies text, falling back to a prompt where the clipboard isn't allowed (plain http). */
async function copy(text: string) {
  try {
    await navigator.clipboard.writeText(text)
    message.success('Copied')
  } catch {
    window.prompt('Copy this:', text)
  }
}

async function refresh() {
  try {
    server.value = await api.get<Server>(`/servers/${id}`)
  } catch {
    message.error('Server not found')
    router.push('/servers')
    return
  }
  try {
    const st = await api.get<Stats>('/stats')
    usage.value = st.servers[id] ?? null
    machineMemory.value = st.system?.memory_total ?? null
  } catch {
    // Usage numbers are a nice-to-have; leave the old ones up.
  }
}

// ------------------------------------------------------------------ logs
function connectLogs() {
  if (!can('logs') || server.value?.state !== 'ready' || socket) return
  socket = new WebSocket(wsUrl(`/servers/${id}/logs`))
  logLines.value = []
  socket.onmessage = async (ev) => {
    // Keep the last 2000 lines so the page stays fast.
    logLines.value.push(...String(ev.data).split('\n').filter((l) => l.length))
    if (logLines.value.length > 2000) logLines.value.splice(0, logLines.value.length - 2000)
    const box = logBox.value
    const atBottom = box && box.scrollHeight - box.scrollTop - box.clientHeight < 40
    await nextTick()
    if (box && atBottom) box.scrollTop = box.scrollHeight
  }
  socket.onclose = () => { socket = null }
}

type Action = 'start' | 'stop' | 'restart' | 'save'
const actions = computed(() => {
  const list: { key: Action; label: string; primary?: boolean }[] = []
  if (!running.value) {
    if (can('start')) list.push({ key: 'start', label: 'Start', primary: true })
  } else {
    if (can('stop')) list.push({ key: 'stop', label: 'Stop' })
    if (can('restart')) list.push({ key: 'restart', label: 'Restart' })
    if (server.value?.has_save && can('save')) list.push({ key: 'save', label: 'Save' })
  }
  return list
})

// Reconnect the log stream when the server starts again.
watch(running, (now) => { if (now) connectLogs() })

// --------------------------------------------------------------- actions
async function act(action: Action) {
  busy.value = action
  try {
    const res = await api.post<{ output?: string } | undefined>(`/servers/${id}/${action}`)
    message.success(action === 'save' ? `Saved. ${res?.output ?? ''}` : `Server ${action === 'stop' ? 'stopped' : action + 'ed'}`)
    await refresh()
    if (action !== 'stop') connectLogs()
  } catch (e) {
    message.error((e as Error).message)
  } finally {
    busy.value = null
  }
}

async function remove() {
  busy.value = 'delete'
  try {
    await api.del(`/servers/${id}`)
    message.success('Server deleted. Its files were kept in the data/deleted folder.')
    router.push('/servers')
  } catch (e) {
    message.error((e as Error).message)
    busy.value = null
  }
}

// --------------------------------------------------------------- members
async function loadMembers() {
  members.value = await api.get<Member[]>(`/servers/${id}/members`)
  if (server.value?.can_manage) users.value = await api.get<UserRow[]>('/users')
}
const addable = computed(() =>
  users.value
    .filter((u) => u.id !== server.value?.owner_id && !members.value.some((m) => m.id === u.id))
    .map((u) => ({ label: `${u.display_name || u.username} (${u.role})`, value: u.id })),
)
async function addMember() {
  if (!addUserId.value) return
  await api.post(`/servers/${id}/members`, { user_id: addUserId.value })
  addUserId.value = null
  await loadMembers()
}
async function setPerms(m: Member, perms: string[]) {
  const old = m.perms
  m.perms = perms.join(',')
  try {
    await api.put(`/servers/${id}/members/${m.id}/perms`, { perms })
  } catch (e) {
    m.perms = old
    message.error((e as Error).message)
  }
}
async function removeMember(userId: string) {
  await api.del(`/servers/${id}/members/${userId}`)
  await loadMembers()
}

onMounted(async () => {
  await refresh()
  connectLogs()
  loadMembers()
  timer = window.setInterval(refresh, 4000)
})
onUnmounted(() => {
  window.clearInterval(timer)
  socket?.close()
})
</script>

<template>
  <template v-if="server">
    <n-space justify="space-between" align="center" style="margin-bottom: 16px">
      <n-space align="center">
        <h2 style="margin: 0">{{ server.name }}</h2>
        <n-tag :type="statusTag(server).type" round>{{ statusTag(server).label }}</n-tag>
      </n-space>
      <!-- A plain flex row: naive-ui's n-space can leave stale buttons behind
           when children appear and disappear with v-if. -->
      <div v-if="server.state === 'ready' && (actions.length || can('edit') || can('delete'))" class="actions">
        <!-- One keyed list of buttons. Separate v-if buttons with no keys can
             get mixed up by Vue when the server flips between running and
             stopped, which showed up as several "Start" buttons. -->
        <n-button
          v-for="a in actions"
          :key="a.key"
          :type="a.primary ? 'primary' : 'default'"
          :loading="busy === a.key"
          @click="act(a.key)"
        >{{ a.label }}</n-button>
        <n-button v-if="can('edit')" @click="router.push(`/servers/${id}/edit`)">Edit</n-button>
        <n-popconfirm v-if="can('delete')" @positive-click="remove">
          <template #trigger>
            <n-button type="error" ghost :loading="busy === 'delete'">Delete</n-button>
          </template>
          Delete this server? Its files are moved to the deleted folder, not erased.
        </n-popconfirm>
      </div>
    </n-space>

    <n-alert v-if="server.state === 'installing'" type="info" title="Setting up" style="margin-bottom: 16px">
      {{ server.state_message || 'Working…' }}
    </n-alert>
    <n-alert v-if="server.state === 'error'" type="error" title="Setup failed" style="margin-bottom: 16px">
      {{ server.state_message }}
    </n-alert>

    <n-card v-if="usage" title="Resources" size="small" style="margin-bottom: 16px">
      <template #header-extra>
        <n-text depth="3" style="font-size: 12px">last 5 minutes</n-text>
      </template>
      <div class="usage">
        <UsageMeter
          label="CPU"
          :value="usage.running ? formatPercent(usage.cpu_percent) : 'Stopped'"
          :percent="usage.running ? usage.cpu_percent : null"
          detail="Share of the whole machine"
          :history="usage.history.map((h) => h[0])"
          :history-max="100"
        />
        <UsageMeter
          label="Memory"
          :value="usage.running ? formatBytes(usage.memory_used) + (memTotal ? ` of ${formatBytes(memTotal)}` : '') : 'Stopped'"
          :percent="usage.running && memTotal ? (usage.memory_used / memTotal) * 100 : null"
          :detail="usage.memory_limit ? 'This server\'s own limit' : memTotal ? 'Of the machine\'s memory' : undefined"
          :history="usage.history.map((h) => h[1])"
          :history-max="memTotal ?? undefined"
        />
        <UsageMeter label="Disk" :value="formatBytes(usage.disk_used)" :percent="null" detail="Game files, saves and mods (updated every 2 minutes)" />
      </div>
    </n-card>

    <n-alert v-if="isLocalAddress() && auth.isOwner" type="warning" style="margin-bottom: 16px">
      Players can't use a localhost address. Set the address they should use in
      <router-link to="/settings" style="text-decoration: underline">Settings</router-link>.
    </n-alert>

    <n-tabs type="line" animated>
      <n-tab-pane name="overview" tab="Overview">
        <n-card style="margin-bottom: 16px">
          <n-descriptions :column="2" label-placement="left">
            <n-descriptions-item label="Game">{{ server.template_name }}</n-descriptions-item>
            <n-descriptions-item v-if="usage?.players" label="Players online">
              <b>{{ usage.players.online }}</b><span v-if="usage.players.max"> / {{ usage.players.max }}</span>
            </n-descriptions-item>
            <n-descriptions-item label="Connect to">
              <n-text code>{{ connectAddress(server) ?? '—' }}</n-text>
              <n-button v-if="connectAddress(server)" size="tiny" quaternary style="margin-left: 6px" @click="copy(connectAddress(server)!)">Copy</n-button>
            </n-descriptions-item>
            <n-descriptions-item v-if="server.connect_code" label="Join code">
              <n-text code>{{ server.connect_code }}</n-text>
              <n-button size="tiny" quaternary style="margin-left: 6px" @click="copy(server.connect_code!)">Copy</n-button>
            </n-descriptions-item>
            <n-descriptions-item label="Created by">
              <UserAvatar :name="server.owner_name" :src="server.owner_avatar" :size="22" style="margin-right: 6px" />{{ server.owner_name }}
            </n-descriptions-item>
            <n-descriptions-item label="Ports">
              <span v-for="p in server.ports" :key="p.name" style="margin-right: 8px">{{ p.host }}/{{ p.protocol }}</span>
            </n-descriptions-item>
            <n-descriptions-item v-for="(v, k) in server.settings" :key="k" :label="String(k)">
              {{ Array.isArray(v) ? v.join(', ') : v }}
            </n-descriptions-item>
          </n-descriptions>
        </n-card>

        <n-card title="How to join" style="margin-bottom: 16px">
          <template #header-extra>
            <router-link :to="`/help?game=${server.template_id}`" class="help-link">More help</router-link>
          </template>
          <JoinSteps :template-id="server.template_id" :address="server.connect_code ? null : connectAddress(server)" :code="server.connect_code" />
        </n-card>

        <n-card title="Players with access">
          <n-list v-if="members.length">
            <n-list-item v-for="m in members" :key="m.id">
              <div class="member-row">
              <UserAvatar :name="m.display_name || m.username" :src="m.avatar" :size="30" />
              <div class="member">
                <div>{{ m.display_name || m.username }} <n-text depth="3">(@{{ m.username }}, {{ m.role }})</n-text></div>
                <n-checkbox-group
                  v-if="server.can_manage"
                  :value="m.perms ? m.perms.split(',') : []"
                  @update:value="(v: (string | number)[]) => setPerms(m, v.map(String))"
                >
                  <n-checkbox v-for="p in MEMBER_PERMS" :key="p.key" :value="p.key" :label="p.label" size="small" />
                </n-checkbox-group>
                <n-text v-else depth="3" style="font-size: 12px">Can: {{ m.perms ? m.perms.split(',').join(', ') : 'nothing yet' }}</n-text>
              </div>
              </div>
              <template v-if="server.can_manage" #suffix>
                <n-button size="small" quaternary @click="removeMember(m.id)">Remove</n-button>
              </template>
            </n-list-item>
          </n-list>
          <n-text v-else depth="3">Only the creator and the owner can control this server.</n-text>
          <n-space v-if="server.can_manage" style="margin-top: 12px">
            <n-select v-model:value="addUserId" :options="addable" placeholder="Add a person" style="width: 260px" filterable />
            <n-button :disabled="!addUserId" @click="addMember">Add</n-button>
          </n-space>
        </n-card>
      </n-tab-pane>
      <n-tab-pane v-if="can('logs') || (can('console') && server.has_console)" name="console" tab="Console" display-directive="show">
        <n-card style="margin-bottom: 16px">
          <pre v-if="can('logs') || logLines.length" ref="logBox" class="logs">{{ logLines.join('\n') || 'No output yet.' }}</pre>
          <div v-if="can('console') && server.has_console" class="cmd">
            <span class="prompt">&gt;</span>
            <n-input
              v-model:value="command"
              :disabled="!running"
              :placeholder="running ? 'Type a command and press Enter (up and down for history)' : 'Start the server to send commands'"
              maxlength="1000"
              @keyup.enter="sendCommand"
              @keydown="historyKey"
            />
            <n-button type="primary" :loading="sending" :disabled="!running || !command.trim()" @click="sendCommand">Send</n-button>
          </div>
          <n-text v-else-if="can('console')" depth="3" style="font-size: 12px">This game has no remote console, so commands can't be sent from here.</n-text>
        </n-card>

      </n-tab-pane>
      <n-tab-pane v-if="can('files')" name="files" tab="Files">
        <FileManager :server-id="server.id" :config-files="server.config_files" />
      </n-tab-pane>
      <n-tab-pane v-if="can('backups')" name="backups" tab="Backups">
        <BackupsPanel :server-id="server.id" :ready="server.state === 'ready'" @changed="refresh" />
      </n-tab-pane>
    </n-tabs>
  </template>
</template>

<style scoped>
.usage { display: grid; grid-template-columns: repeat(auto-fit, minmax(220px, 1fr)); gap: 24px; }
.actions { display: flex; gap: 8px; flex-wrap: wrap; }
.help-link { color: #c084fc; font-size: 13px; }
.member-row { display: flex; gap: 12px; align-items: flex-start; }
.member { display: flex; flex-direction: column; gap: 4px; }
.cmd { display: flex; gap: 8px; align-items: center; margin-top: 10px; }
.cmd .prompt { color: var(--accent); font-family: ui-monospace, Consolas, monospace; font-weight: 700; }
.logs {
  background: #0b0b0e;
  color: #c9d1d9;
  font: 12px/1.45 ui-monospace, 'Cascadia Mono', Consolas, monospace;
  height: 420px;
  overflow: auto;
  margin: 0;
  padding: 12px;
  border-radius: 6px;
  white-space: pre-wrap;
  word-break: break-all;
}
</style>
