<script setup lang="ts">
import { computed, h, onMounted, reactive, ref } from 'vue'
import {
  NButton, NCard, NDataTable, NSelect, NSpace, NText, NPopconfirm, NInputNumber, NModal, NForm, NFormItem,
  NTag, NSwitch, NDropdown, NInput, NDivider, useMessage, type DataTableColumns,
} from 'naive-ui'
import { api, FEATURES, type CreatorDefaults, type Invite, type Limits, type Role, type UserRow } from '../api'
import UserAvatar from '../components/UserAvatar.vue'
import { useAuth } from '../stores/auth'
import { dashboardLink } from '../status'

const auth = useAuth()
const message = useMessage()
const users = ref<UserRow[]>([])
const invites = ref<Invite[]>([])
const inviteRole = ref<Role>('player')
const roleOptions = [
  { label: 'Creator (can make servers)', value: 'creator' },
  { label: 'Player', value: 'player' },
]

// Default limits for every creator. null = unlimited.
const defaults = reactive<Limits>({ max_servers: null, max_running: null })
// Default feature switches: key -> allowed.
const defaultAllowed = reactive<Record<string, boolean>>(Object.fromEntries(FEATURES.map((f) => [f.key, true])))
const defaultOffLabels = computed(() =>
  FEATURES.filter((f) => !defaultAllowed[f.key]).map((f) => f.label.toLowerCase()),
)

const canInvite = computed(() => auth.isOwner || !auth.user?.disabled_features?.includes('invites'))

// The owner sees everyone; a creator sees the people they invited.
const shownUsers = computed(() => (auth.isOwner ? users.value : users.value.filter((u) => u.can_manage)))

async function refresh() {
  users.value = await api.get<UserRow[]>('/users')
  invites.value = await api.get<Invite[]>('/invites')
  if (auth.isOwner) {
    const d = await api.get<CreatorDefaults>('/limits')
    defaults.max_servers = d.max_servers
    defaults.max_running = d.max_running
    for (const f of FEATURES) defaultAllowed[f.key] = !d.disabled_features.includes(f.key)
  }
}

async function saveDefaults() {
  const disabled_features = FEATURES.filter((f) => !defaultAllowed[f.key]).map((f) => f.key)
  await run(() => api.put('/limits', { max_servers: defaults.max_servers, max_running: defaults.max_running, disabled_features }))
  message.success('Creator defaults saved')
}

// Per-person override dialog. null = use the default.
const editing = ref<UserRow | null>(null)
const override = reactive<Limits>({ max_servers: null, max_running: null })
// Feature switches: key -> allowed.
const allowed = reactive<Record<string, boolean>>({})
// true = their own switches; false = follow the default.
const ownFeatures = ref(false)
function editLimits(u: UserRow) {
  editing.value = u
  override.max_servers = u.max_servers
  override.max_running = u.max_running
  ownFeatures.value = u.features_override
  const off = u.disabled_features ? u.disabled_features.split(',') : []
  for (const f of FEATURES) allowed[f.key] = !off.includes(f.key)
}
// While following the default, the switches show the default and can't be changed.
function shownAllowed(key: string) {
  return ownFeatures.value ? allowed[key] : defaultAllowed[key]
}
function toggleOwn(v: boolean) {
  if (v) for (const f of FEATURES) allowed[f.key] = !!defaultAllowed[f.key]
  ownFeatures.value = v
}
async function saveOverride() {
  if (!editing.value) return
  const id = editing.value.id
  const disabled = FEATURES.filter((f) => !allowed[f.key]).map((f) => f.key)
  await run(async () => {
    if (editing.value!.role === 'creator') await api.put(`/users/${id}/limits`, { ...override })
    await api.put(`/users/${id}/features`, { disabled: ownFeatures.value ? disabled : null })
  })
  editing.value = null
  message.success('Saved')
}

// Account actions from the "More" menu.
const resetLink = ref<{ user: string; link: string; expires: string } | null>(null)
async function copyText(text: string) {
  try {
    await navigator.clipboard.writeText(text)
    message.success('Copied')
  } catch {
    window.prompt('Copy this:', text)
  }
}
async function accountAction(u: UserRow, key: string) {
  if (key === 'suspend' || key === 'unsuspend') {
    const suspended = key === 'suspend'
    if (suspended && !window.confirm(`Suspend ${u.display_name || u.username}? They are signed out and can't sign in until you turn the account back on. Their servers keep running.`)) return
    await run(() => api.put(`/users/${u.id}/suspend`, { suspended }))
    message.success(suspended ? 'Account suspended' : 'Account turned back on')
  } else if (key === 'signout') {
    await run(() => api.post(`/users/${u.id}/signout`))
    message.success('Signed out on every device')
  } else if (key === 'reset') {
    try {
      const res = await api.post<{ token: string; expires_at: string }>(`/users/${u.id}/reset`)
      resetLink.value = {
        user: u.display_name || u.username,
        link: dashboardLink(`/reset/${res.token}`),
        expires: new Date(res.expires_at).toLocaleString(),
      }
      await refresh()
    } catch (e) {
      message.error((e as Error).message)
    }
  }
}
function moreOptions(u: UserRow) {
  return [
    { label: 'Reset password…', key: 'reset' },
    { label: `Sign out everywhere${u.sessions ? ` (${u.sessions})` : ''}`, key: 'signout', disabled: !u.sessions },
    u.suspended ? { label: 'Turn account back on', key: 'unsuspend' } : { label: 'Suspend account', key: 'suspend' },
  ]
}

const show = (own: number | null, fallback: number | null) =>
  own !== null ? String(own) : `default (${fallback ?? 'no limit'})`
onMounted(refresh)

function inviteLink(token: string) {
  return dashboardLink(`/invite/${token}`)
}

async function createInvite() {
  const inv = await api.post<Invite>('/invites', { role: inviteRole.value })
  await navigator.clipboard?.writeText(inviteLink(inv.token)).catch(() => {})
  message.success('Invite link created and copied')
  await refresh()
}

async function run(fn: () => Promise<unknown>) {
  try {
    await fn()
    await refresh()
  } catch (e) {
    message.error((e as Error).message)
  }
}

const allUserColumns: DataTableColumns<UserRow> = [
  {
    title: 'Name',
    key: 'username',
    render: (u) =>
      h('div', { style: 'display:flex;align-items:center;gap:10px' }, [
        h(UserAvatar, { name: u.display_name || u.username, src: u.avatar, size: 30 }),
        h('div', { style: 'line-height:1.25' }, [
          h('div', { style: 'font-weight:600;display:flex;gap:6px;align-items:center' }, [
            u.display_name || u.username,
            u.suspended ? h(NTag, { size: 'tiny', type: 'error', round: true, bordered: false }, () => 'Suspended') : null,
          ]),
          h('div', { style: 'font-size:12px;color:var(--muted)' }, `@${u.username}`),
          u.disabled_features && u.role === 'creator'
            ? h('div', { style: 'font-size:11px;color:#d29922' }, `${u.features_override ? 'Off' : 'Off (default)'}: ${u.disabled_features.split(',').map((k) => FEATURES.find((f) => f.key === k)?.label ?? k).join(', ')}`)
            : null,
        ]),
      ]),
  },
  {
    title: 'Role',
    key: 'role',
    render: (u) =>
      u.role === 'owner' || !u.can_manage
        ? u.role
        : h(NSelect, {
            value: u.role,
            options: roleOptions,
            size: 'small',
            style: 'width: 190px',
            onUpdateValue: (role: Role) => run(() => api.patch(`/users/${u.id}`, { role })),
          }),
  },
  {
    title: 'Servers',
    key: 'server_count',
    render: (u) =>
      u.role === 'creator' && auth.isOwner ? `${u.server_count} of ${show(u.max_servers, defaults.max_servers)}` : String(u.server_count),
  },
  {
    title: 'Running at once',
    key: 'max_running',
    render: (u) => (u.role === 'creator' && auth.isOwner ? show(u.max_running, defaults.max_running) : '—'),
  },
  {
    title: 'Invited by',
    key: 'invited_by_name',
    render: (u) => (u.invited_by === auth.user?.id ? 'You' : u.invited_by_name ?? '—'),
  },
  {
    title: 'Joined',
    key: 'created_at',
    render: (u) => h('span', { style: 'white-space:nowrap' }, new Date(u.created_at).toLocaleDateString()),
  },
  {
    title: '',
    key: 'actions',
    render: (u) =>
      !u.can_manage
        ? null
        : h(NSpace, { size: 4, wrap: false }, () => [
          auth.isOwner && u.role === 'creator' && h(NButton, { size: 'small', quaternary: true, onClick: () => editLimits(u) }, () => 'Limits & features'),
          h(NDropdown, { options: moreOptions(u), trigger: 'click', onSelect: (k: string) => accountAction(u, k) }, () =>
            h(NButton, { size: 'small', quaternary: true }, () => 'More'),
          ),
          h(NPopconfirm, { onPositiveClick: () => run(() => api.del(`/users/${u.id}`)) }, {
            trigger: () => h(NButton, { size: 'small', quaternary: true, type: 'error' }, () => 'Delete'),
            default: () => `Delete ${u.username}?`,
          }),
        ]),
  },
]

// Creators don't see the owner's limit columns.
const userColumns = computed(() =>
  auth.isOwner ? allUserColumns : allUserColumns.filter((c) => !('key' in c) || c.key !== 'max_running'),
)

const inviteColumns = computed<DataTableColumns<Invite>>(() => [
  { title: 'Role', key: 'role' },
  ...(auth.isOwner
    ? [{ title: 'Made by', key: 'created_by_name', render: (i: Invite) => (i.created_by === auth.user?.id ? 'You' : i.created_by_name ?? '—') }]
    : []),
  { title: 'Link', key: 'token', render: (i) => h(NText, { code: true }, () => inviteLink(i.token)) },
  { title: 'Expires', key: 'expires_at', render: (i) => new Date(i.expires_at).toLocaleDateString() },
  {
    title: '',
    key: 'actions',
    render: (i) => h(NButton, { size: 'small', quaternary: true, onClick: () => run(() => api.del(`/invites/${i.token}`)) }, () => 'Revoke'),
  },
])
</script>

<template>
  <h2>{{ auth.isOwner ? 'Users' : 'My people' }}</h2>
  <n-card :title="auth.isOwner ? 'People' : 'People you invited'" style="margin-bottom: 16px">
    <n-text v-if="!auth.isOwner" depth="3" style="display: block; margin-bottom: 12px">
      You can change the role of people you invited, reset their password, sign them out, suspend or delete them.
      Limits on how many servers creators can have are set by the owner.
    </n-text>
    <n-data-table :columns="userColumns" :data="shownUsers" :bordered="false" :scroll-x="1060" />
  </n-card>
  <n-card v-if="auth.isOwner" title="Creator defaults" style="margin-bottom: 16px">
    <n-text depth="3">
      What every creator gets unless you set something else for them with the Limits &amp; features button above.
      Leave a box empty for no limit.
    </n-text>
    <n-space align="end" style="margin-top: 12px">
      <n-form-item label="Servers each creator can have" :show-feedback="false">
        <n-input-number v-model:value="defaults.max_servers" :min="0" clearable placeholder="No limit" style="width: 200px" />
      </n-form-item>
      <n-form-item label="Servers running at once" :show-feedback="false">
        <n-input-number v-model:value="defaults.max_running" :min="0" clearable placeholder="No limit" style="width: 200px" />
      </n-form-item>
    </n-space>
    <div class="feature-grid">
      <div v-for="f in FEATURES" :key="f.key" class="feature">
        <div>
          <div>{{ f.label }}</div>
          <n-text depth="3" style="font-size: 12px">{{ f.hint }}</n-text>
        </div>
        <n-switch v-model:value="defaultAllowed[f.key]" />
      </div>
    </div>
    <n-space justify="end" style="margin-top: 12px">
      <n-button type="primary" @click="saveDefaults">Save defaults</n-button>
    </n-space>
  </n-card>
  <n-modal :show="!!editing" @update:show="(v: boolean) => { if (!v) editing = null }">
    <n-card :title="`Limits and features for ${editing?.display_name || editing?.username}`" style="width: 460px; max-width: 94vw" closable @close="editing = null">
      <n-text depth="3">Leave a box empty to use the default for creators.</n-text>
      <n-form style="margin-top: 12px">
        <n-form-item :label="`Servers they can have (default: ${defaults.max_servers ?? 'no limit'})`">
          <n-input-number v-model:value="override.max_servers" :min="0" clearable placeholder="Use default" />
        </n-form-item>
        <n-form-item :label="`Running at once (default: ${defaults.max_running ?? 'no limit'})`">
          <n-input-number v-model:value="override.max_running" :min="0" clearable placeholder="Use default" />
        </n-form-item>
      </n-form>
      <n-divider style="margin: 4px 0 12px">What they can use</n-divider>
      <div class="feature" style="padding-bottom: 10px">
        <div>
          <div style="font-weight: 600">Use the creator defaults</div>
          <n-text depth="3" style="font-size: 12px">
            {{ defaultOffLabels.length ? `Default: ${defaultOffLabels.join(', ')} off` : 'Default: everything on' }}
          </n-text>
        </div>
        <n-switch :value="!ownFeatures" @update:value="(v: boolean) => toggleOwn(!v)" />
      </div>
      <div v-for="f in FEATURES" :key="f.key" class="feature" :class="{ dim: !ownFeatures }">
        <div>
          <div>{{ f.label }}</div>
          <n-text depth="3" style="font-size: 12px">{{ f.hint }}</n-text>
        </div>
        <n-switch :value="shownAllowed(f.key)" :disabled="!ownFeatures" @update:value="(v: boolean) => (allowed[f.key] = v)" />
      </div>
      <n-text depth="3" style="font-size: 12px">These apply to the servers they create and to inviting people. You still have everything.</n-text>
      <template #footer>
        <n-space justify="end">
          <n-button @click="editing = null">Cancel</n-button>
          <n-button type="primary" @click="saveOverride">Save</n-button>
        </n-space>
      </template>
    </n-card>
  </n-modal>
  <n-modal :show="!!resetLink" @update:show="(v: boolean) => { if (!v) resetLink = null }">
    <n-card :title="`Reset link for ${resetLink?.user}`" style="width: 520px; max-width: 94vw" closable @close="resetLink = null">
      <n-text depth="2">
        Send them this link. It works once, until {{ resetLink?.expires }}. They were signed out everywhere,
        and their old password stops working when they pick a new one.
      </n-text>
      <n-space style="margin-top: 12px" :wrap="false">
        <n-input :value="resetLink?.link" readonly style="min-width: 0" />
        <n-button type="primary" @click="copyText(resetLink!.link)">Copy</n-button>
      </n-space>
    </n-card>
  </n-modal>
  <n-card v-if="!canInvite" title="Invite links">
    <n-text depth="3">The owner has turned off invites for your account. You can still look after the people you already invited.</n-text>
  </n-card>
  <n-card v-else title="Invite links">
    <n-space style="margin-bottom: 12px">
      <n-select v-model:value="inviteRole" :options="roleOptions" style="width: 240px" />
      <n-button type="primary" @click="createInvite">Create invite link</n-button>
    </n-space>
    <n-text depth="3">Links work once and expire after 7 days.</n-text>
    <n-text v-if="!auth.dashboardUrl" depth="3" style="display: block; margin-top: 4px">
      Links use the address this page is open on.
      Set your outside address (for example https://panel.yourdomain) in <router-link to="/settings" style="color: #c084fc">Settings</router-link> so they work for everyone.
    </n-text>
    <n-data-table v-if="invites.length" :columns="inviteColumns" :data="invites" :bordered="false" style="margin-top: 12px" />
  </n-card>
</template>

<style scoped>
.feature-grid { display: grid; grid-template-columns: repeat(auto-fill, minmax(300px, 1fr)); gap: 4px 32px; margin-top: 16px; }
.feature.dim { opacity: 0.55; }
.feature { display: flex; justify-content: space-between; align-items: center; gap: 12px; padding: 6px 0; }
</style>
