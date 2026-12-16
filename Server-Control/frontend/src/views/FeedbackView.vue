<script setup lang="ts">
import { computed, onMounted, ref, watch, type Component } from 'vue'
import {
  NButton, NDrawer, NDrawerContent, NEmpty, NIcon, NInput, NPopconfirm, NSelect, NSpin, NTag, NText, useMessage,
} from 'naive-ui'
import { BugOutline, BulbOutline, ChatbubbleEllipsesOutline, ChatbubblesOutline, GameControllerOutline } from '@vicons/ionicons5'
import { api, ApiError, type FeedbackDetail, type FeedbackItem, type FeedbackKind, type FeedbackStatus } from '../api'
import UserAvatar from '../components/UserAvatar.vue'
import { feedbackSent, kindLabel, showFeedback, statusInfo, timeAgo } from '../feedback'
import { useAuth } from '../stores/auth'

const auth = useAuth()
const message = useMessage()
const items = ref<FeedbackItem[]>([])
const loading = ref(true)

const kindIcon: Record<FeedbackKind, Component> = {
  game: GameControllerOutline, bug: BugOutline, idea: BulbOutline, other: ChatbubbleEllipsesOutline,
}
const statuses = Object.keys(statusInfo) as FeedbackStatus[]
const statusOptions = statuses.map((s) => ({ value: s, label: statusInfo[s].label }))
const kindOptions = (Object.keys(kindLabel) as FeedbackKind[]).map((k) => ({ value: k, label: kindLabel[k] }))

// ---- filters ----
// The owner starts on the items that still need something done.
const statusFilter = ref<FeedbackStatus | 'active' | null>(auth.isOwner ? 'active' : null)
const kindFilter = ref<FeedbackKind | null>(null)
const search = ref('')
const isActive = (s: FeedbackStatus) => s === 'open' || s === 'planned' || s === 'in_progress'
const counts = computed(() => {
  const c: Record<string, number> = { active: 0 }
  for (const s of statuses) c[s] = 0
  for (const i of items.value) {
    c[i.status]++
    if (isActive(i.status)) c.active++
  }
  return c
})
const shown = computed(() => {
  const q = search.value.trim().toLowerCase()
  return items.value.filter(
    (i) =>
      (statusFilter.value === null ||
        (statusFilter.value === 'active' ? isActive(i.status) : i.status === statusFilter.value)) &&
      (!kindFilter.value || i.kind === kindFilter.value) &&
      (!q || `${i.title} ${i.body} ${i.author_name}`.toLowerCase().includes(q)),
  )
})

async function load() {
  items.value = await api.get<FeedbackItem[]>('/feedback')
  loading.value = false
}
onMounted(load)
watch(feedbackSent, load)

// ---- detail drawer ----
const open = ref<FeedbackDetail | null>(null)
const showDrawer = ref(false)
const reply = ref('')
const busy = ref<string | null>(null)

async function view(i: FeedbackItem) {
  open.value = await api.get<FeedbackDetail>(`/feedback/${i.id}`)
  reply.value = ''
  showDrawer.value = true
}
async function run(key: string, fn: () => Promise<void>) {
  busy.value = key
  try {
    await fn()
  } catch (e) {
    message.error(e instanceof ApiError ? e.message : 'Something went wrong')
  } finally {
    busy.value = null
  }
}
const setStatus = (status: FeedbackStatus) =>
  run('status', async () => {
    const item = await api.patch<FeedbackItem>(`/feedback/${open.value!.id}`, { status })
    open.value = { ...open.value!, ...item }
    await load()
  })
const sendReply = () =>
  run('reply', async () => {
    open.value = await api.post<FeedbackDetail>(`/feedback/${open.value!.id}/comments`, { body: reply.value })
    reply.value = ''
    await load()
  })
const remove = () =>
  run('delete', async () => {
    await api.del(`/feedback/${open.value!.id}`)
    showDrawer.value = false
    await load()
  })

const drawerWidth = computed(() => Math.min(560, window.innerWidth))
</script>

<template>
  <div class="head">
    <div>
      <h1>{{ auth.isOwner ? 'Feedback' : 'My requests' }}</h1>
      <n-text depth="3">
        {{ auth.isOwner ? 'Everything people have sent: game requests, bugs and suggestions.' : 'Things you have sent, their status and any replies.' }}
      </n-text>
    </div>
    <n-button type="primary" @click="showFeedback = true">+ New request</n-button>
  </div>

  <!-- Status chips double as filters. -->
  <div class="chips">
    <button v-if="auth.isOwner" class="chip" :class="{ on: statusFilter === 'active' }" @click="statusFilter = 'active'">
      Needs action <b>{{ counts.active }}</b>
    </button>
    <button class="chip" :class="{ on: statusFilter === null }" @click="statusFilter = null">All <b>{{ items.length }}</b></button>
    <button v-for="s in statuses" :key="s" class="chip" :class="{ on: statusFilter === s }" @click="statusFilter = s">
      {{ statusInfo[s].label }} <b>{{ counts[s] }}</b>
    </button>
  </div>
  <div class="toolbar">
    <n-input v-model:value="search" placeholder="Search…" clearable class="search" />
    <n-select v-model:value="kindFilter" :options="kindOptions" placeholder="All types" clearable class="kind-filter" />
  </div>

  <n-spin :show="loading">
    <n-empty v-if="!loading && !shown.length" :description="items.length ? 'Nothing matches' : 'Nothing sent yet'" style="margin-top: 40px">
      <template v-if="!items.length" #extra>
        <n-button size="small" @click="showFeedback = true">Send the first one</n-button>
      </template>
    </n-empty>
    <div class="list">
      <div v-for="i in shown" :key="i.id" class="row" @click="view(i)">
        <div class="kind" :class="i.kind"><n-icon :component="kindIcon[i.kind]" /></div>
        <div class="main">
          <div class="title-line">
            <span class="title">{{ i.title }}</span>
            <n-tag v-if="!auth.isOwner && i.last_reply_by_owner" size="tiny" type="primary" round>Reply from owner</n-tag>
          </div>
          <div class="meta">
            <template v-if="auth.isOwner">
              <UserAvatar :name="i.author_name" :src="i.author_avatar" :size="18" />
              {{ i.author_name }} ·
            </template>
            {{ kindLabel[i.kind] }} · {{ timeAgo(i.created_at) }}
            <span v-if="i.comment_count" class="replies"><n-icon :component="ChatbubblesOutline" /> {{ i.comment_count }}</span>
          </div>
        </div>
        <n-tag :type="statusInfo[i.status].type" size="small" round>{{ statusInfo[i.status].label }}</n-tag>
      </div>
    </div>
  </n-spin>

  <n-drawer v-model:show="showDrawer" :width="drawerWidth" placement="right">
    <n-drawer-content v-if="open" :title="open.title" closable>
      <div class="d-meta">
        <UserAvatar :name="open.author_name" :src="open.author_avatar" :size="28" />
        <span><b>{{ open.author_name }}</b> · {{ kindLabel[open.kind] }} · {{ timeAgo(open.created_at) }}</span>
      </div>

      <div class="d-status">
        <span class="label">Status</span>
        <n-select
          v-if="auth.isOwner"
          :value="open.status"
          :options="statusOptions"
          :loading="busy === 'status'"
          style="width: 180px"
          @update:value="setStatus"
        />
        <n-tag v-else :type="statusInfo[open.status].type" round>{{ statusInfo[open.status].label }}</n-tag>
      </div>

      <p class="d-body">{{ open.body || 'No details given.' }}</p>
      <n-text v-if="auth.isOwner && open.page" depth="3" class="small">Sent from {{ open.page }}</n-text>

      <h4 class="d-sub">Conversation</h4>
      <n-text v-if="!open.comments.length" depth="3">No replies yet.</n-text>
      <div v-for="c in open.comments" :key="c.id" class="msg" :class="{ owner: c.author_role === 'owner' }">
        <UserAvatar :name="c.author_name" :src="c.author_avatar" :size="30" />
        <div class="bubble">
          <div class="msg-head"><b>{{ c.author_name }}</b><span v-if="c.author_role === 'owner'" class="badge">Owner</span> · {{ timeAgo(c.created_at) }}</div>
          <div class="msg-body">{{ c.body }}</div>
        </div>
      </div>

      <n-input v-model:value="reply" type="textarea" :placeholder="auth.isOwner ? 'Reply to them…' : 'Add more detail or reply…'" :autosize="{ minRows: 2, maxRows: 6 }" style="margin-top: 14px" />

      <template #footer>
        <div class="d-foot">
          <n-popconfirm v-if="auth.isOwner" @positive-click="remove">
            <template #trigger><n-button type="error" quaternary :loading="busy === 'delete'">Delete</n-button></template>
            Delete this item and its replies?
          </n-popconfirm>
          <span v-else />
          <n-button type="primary" :disabled="!reply.trim()" :loading="busy === 'reply'" @click="sendReply">Send reply</n-button>
        </div>
      </template>
    </n-drawer-content>
  </n-drawer>
</template>

<style scoped>
.head { display: flex; justify-content: space-between; align-items: flex-start; gap: 12px; margin-bottom: 18px; flex-wrap: wrap; }
.head h1 { margin: 0 0 4px; font-size: 30px; }
.chips { display: flex; gap: 8px; flex-wrap: wrap; margin-bottom: 12px; }
.chip {
  background: var(--surface); border: 1px solid var(--border); color: var(--muted); border-radius: 999px;
  padding: 6px 12px; font: inherit; font-size: 13px; cursor: pointer;
}
.chip b { color: #e6e6ef; margin-left: 4px; }
.chip.on { border-color: var(--accent); color: #fff; background: rgba(168, 85, 247, 0.15); }
.toolbar { display: flex; gap: 10px; margin-bottom: 16px; flex-wrap: wrap; }
.search { flex: 1 1 240px; }
.kind-filter { width: 180px; }

.list { display: flex; flex-direction: column; gap: 8px; }
.row {
  display: flex; align-items: center; gap: 14px; padding: 12px 16px; cursor: pointer;
  background: var(--surface); border: 1px solid var(--border); border-radius: 10px; transition: border-color 0.15s;
}
.row:hover { border-color: #a855f788; }
.kind { width: 38px; height: 38px; border-radius: 10px; display: grid; place-items: center; font-size: 20px; flex-shrink: 0; }
.kind.game { background: rgba(168, 85, 247, 0.16); color: #c084fc; }
.kind.bug { background: rgba(248, 81, 73, 0.14); color: #f85149; }
.kind.idea { background: rgba(210, 153, 34, 0.15); color: #e3b341; }
.kind.other { background: rgba(88, 166, 255, 0.14); color: #58a6ff; }
.main { flex: 1; min-width: 0; }
.title-line { display: flex; align-items: center; gap: 8px; }
.title { font-weight: 600; white-space: nowrap; overflow: hidden; text-overflow: ellipsis; }
.meta { display: flex; align-items: center; gap: 6px; font-size: 12px; color: var(--muted); margin-top: 3px; flex-wrap: wrap; }
.replies { display: inline-flex; align-items: center; gap: 3px; margin-left: 6px; }

.d-meta { display: flex; align-items: center; gap: 10px; color: var(--muted); font-size: 13px; }
.d-meta b { color: #e6e6ef; }
.d-status { display: flex; align-items: center; gap: 12px; margin: 16px 0; }
.label { color: var(--muted); font-size: 13px; }
.d-body { white-space: pre-wrap; line-height: 1.55; background: var(--surface-2); padding: 14px; border-radius: 10px; margin: 0 0 6px; }
.small { font-size: 12px; }
.d-sub { margin: 22px 0 10px; }
.msg { display: flex; gap: 10px; margin-bottom: 12px; }
.bubble { background: var(--surface-2); border: 1px solid var(--border); border-radius: 10px; padding: 8px 12px; flex: 1; min-width: 0; }
.msg.owner .bubble { border-color: #a855f766; background: rgba(168, 85, 247, 0.08); }
.msg-head { font-size: 12px; color: var(--muted); margin-bottom: 4px; }
.msg-head b { color: #e6e6ef; }
.badge { margin-left: 6px; font-size: 10px; padding: 1px 6px; border-radius: 999px; background: var(--accent); color: #fff; }
.msg-body { white-space: pre-wrap; line-height: 1.5; }
@media (max-width: 600px) {
  .title-line { flex-wrap: wrap; }
  .title { white-space: normal; }
}
.d-foot { display: flex; justify-content: space-between; width: 100%; }
</style>
