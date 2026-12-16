<script setup lang="ts">
import { computed, h, onMounted, ref, watch } from 'vue'
import { useRouter } from 'vue-router'
import { NButton, NCard, NDataTable, NSelect, NSpace, NTag, NText, useMessage, type DataTableColumns } from 'naive-ui'
import { api, type AuditEntry, type Server, type UserRow } from '../api'
import UserAvatar from '../components/UserAvatar.vue'

const router = useRouter()
const message = useMessage()
const rows = ref<AuditEntry[]>([])
const loading = ref(false)
const more = ref(false)
const userId = ref<string | null>(null)
const serverId = ref<string | null>(null)
const action = ref<string | null>(null)
const users = ref<UserRow[]>([])
const servers = ref<Server[]>([])

// Grouped by what the first part of the action name says.
const actionOptions = [
  { label: 'All server actions', value: 'server.' },
  { label: 'Console commands', value: 'server.command' },
  { label: 'Files', value: 'file.' },
  { label: 'Backups', value: 'backup' },
  { label: 'Members and permissions', value: 'member.' },
  { label: 'Accounts', value: 'user.' },
  { label: 'Limits and settings', value: 'limits.' },
  { label: 'Invites and sign-ups', value: 'invite.' },
  { label: 'Feedback', value: 'feedback.' },
]

const labels: Record<string, string> = {
  'server.create': 'Created server',
  'server.edit': 'Changed settings',
  'server.delete': 'Deleted server',
  'server.start': 'Started',
  'server.stop': 'Stopped',
  'server.restart': 'Restarted',
  'server.save': 'Saved world',
  'server.command': 'Console command',
  'file.upload': 'Uploaded file',
  'file.write': 'Edited file',
  'file.delete': 'Deleted file',
  'file.rename': 'Renamed file',
  'file.unzip': 'Unzipped',
  'backup.create': 'Made backup',
  'backup.delete': 'Deleted backup',
  'backup.restore': 'Restored backup',
  'backups.settings': 'Backup schedule',
  'member.add': 'Gave access',
  'member.remove': 'Took access away',
  'member.perms': 'Changed permissions',
  'user.role': 'Changed role',
  'user.delete': 'Deleted account',
  'user.suspend': 'Suspended account',
  'user.unsuspend': 'Turned account on',
  'user.signout': 'Signed out everywhere',
  'user.features': 'Changed features',
  'user.reset_link': 'Made reset link',
  'user.password': 'Changed own password',
  'user.password_reset': 'Reset password by link',
  'invite.create': 'Made invite',
  register: 'Joined',
  setup: 'First setup',
  'limits.defaults': 'Default limits',
  'limits.user': 'Personal limits',
  'site.game_host': 'Player address',
  'site.dashboard_url': 'Dashboard address',
  'feedback.create': 'Sent feedback',
  'feedback.delete': 'Deleted feedback',
}

function tagType(a: string): 'default' | 'success' | 'error' | 'warning' | 'info' {
  if (a === 'user.unsuspend') return 'success'
  if (/delete|remove|stop|suspend|signout/.test(a)) return 'error'
  if (/start|create|add|register|setup/.test(a)) return 'success'
  if (/command|restore|reset|password|role|perms|features/.test(a)) return 'warning'
  return 'default'
}

const params = computed(() => {
  const p = new URLSearchParams()
  if (userId.value) p.set('user_id', userId.value)
  if (serverId.value) p.set('server_id', serverId.value)
  if (action.value) p.set('action', action.value)
  return p
})

async function load(append = false) {
  loading.value = true
  try {
    const p = new URLSearchParams(params.value)
    if (append && rows.value.length) p.set('before', String(rows.value[rows.value.length - 1]!.id))
    const page = await api.get<AuditEntry[]>(`/audit?${p}`)
    rows.value = append ? [...rows.value, ...page] : page
    more.value = page.length === 100
  } catch (e) {
    message.error((e as Error).message)
  } finally {
    loading.value = false
  }
}
watch(params, () => load())

const columns: DataTableColumns<AuditEntry> = [
  {
    title: 'When',
    key: 'at',
    width: 200,
    render: (r) => h('span', { title: r.at, style: 'white-space:nowrap' }, new Date(r.at).toLocaleString()),
  },
  {
    title: 'Who',
    key: 'user_name',
    width: 180,
    render: (r) =>
      r.user_name
        ? h('div', { style: 'display:flex;align-items:center;gap:8px' }, [
          h(UserAvatar, { name: r.user_name, src: r.user_avatar, size: 24 }),
          h('span', r.user_name),
        ])
        : h(NText, { depth: 3 }, () => 'system'),
  },
  {
    title: 'What',
    key: 'action',
    width: 190,
    render: (r) => h(NTag, { size: 'small', bordered: false, round: true, type: tagType(r.action) }, () => labels[r.action] ?? r.action),
  },
  {
    title: 'Server',
    key: 'server_name',
    width: 170,
    render: (r) =>
      r.server_name
        ? h('a', { class: 'link', onClick: () => router.push(`/servers/${r.server_id}`) }, r.server_name)
        : r.server_id
          ? h(NText, { depth: 3 }, () => 'deleted')
          : null,
  },
  {
    title: 'Details',
    key: 'detail',
    ellipsis: { tooltip: true },
    render: (r) => h('span', { class: r.action === 'server.command' ? 'mono' : '' }, r.detail),
  },
]

onMounted(async () => {
  load()
  users.value = await api.get<UserRow[]>('/users').catch(() => [])
  servers.value = await api.get<Server[]>('/servers').catch(() => [])
})
</script>

<template>
  <h2 style="margin-top: 0">Activity</h2>
  <n-card>
    <n-space style="margin-bottom: 12px">
      <n-select
        v-model:value="userId"
        clearable
        filterable
        placeholder="Anyone"
        :options="users.map((u) => ({ label: u.display_name || u.username, value: u.id }))"
        style="width: 200px"
      />
      <n-select
        v-model:value="serverId"
        clearable
        filterable
        placeholder="Any server"
        :options="servers.map((s) => ({ label: s.name, value: s.id }))"
        style="width: 200px"
      />
      <n-select v-model:value="action" clearable placeholder="Anything" :options="actionOptions" style="width: 260px" />
    </n-space>
    <n-data-table :columns="columns" :data="rows" :loading="loading" :bordered="false" size="small" :scroll-x="880" />
    <div v-if="more" style="text-align: center; margin-top: 12px">
      <n-button :loading="loading" @click="load(true)">Load more</n-button>
    </div>
  </n-card>
</template>

<style scoped>
:deep(.link) { color: #c084fc; cursor: pointer; }
:deep(.mono) { font-family: ui-monospace, Consolas, monospace; font-size: 12px; }
</style>
