<script setup lang="ts">
// The suggestion box: opens from the button in the corner of every page.
import { reactive, ref, type Component } from 'vue'
import { useRoute, useRouter } from 'vue-router'
import { NButton, NForm, NFormItem, NIcon, NInput, NModal, useMessage } from 'naive-ui'
import { BugOutline, BulbOutline, ChatbubbleEllipsesOutline, GameControllerOutline } from '@vicons/ionicons5'
import { api, ApiError, type FeedbackItem, type FeedbackKind } from '../api'

const show = defineModel<boolean>('show', { required: true })
const emit = defineEmits<{ sent: [FeedbackItem] }>()
const route = useRoute()
const router = useRouter()
const message = useMessage()

const kinds: { value: FeedbackKind; label: string; hint: string; icon: Component }[] = [
  { value: 'game', label: 'Request a game', hint: 'Which game, and anything we should know (mods, version)', icon: GameControllerOutline },
  { value: 'bug', label: 'Report a bug', hint: 'What happened, and what you expected to happen', icon: BugOutline },
  { value: 'idea', label: 'Suggestion', hint: 'What would make this better?', icon: BulbOutline },
  { value: 'other', label: 'Other feedback', hint: 'Anything else on your mind', icon: ChatbubbleEllipsesOutline },
]
const form = reactive({ kind: 'game' as FeedbackKind, title: '', body: '' })
const sending = ref(false)
const hint = () => kinds.find((k) => k.value === form.kind)!.hint

async function send() {
  sending.value = true
  try {
    const item = await api.post<FeedbackItem>('/feedback', { ...form, page: route.fullPath })
    emit('sent', item)
    message.success('Thanks! You can follow it under My requests.')
    form.title = ''
    form.body = ''
    show.value = false
  } catch (e) {
    message.error(e instanceof ApiError ? e.message : 'Could not send')
  } finally {
    sending.value = false
  }
}
</script>

<template>
  <n-modal v-model:show="show" preset="card" title="Feedback and requests" style="max-width: 560px; width: calc(100vw - 24px)">
    <div class="kinds">
      <button
        v-for="k in kinds"
        :key="k.value"
        type="button"
        class="kind"
        :class="{ active: form.kind === k.value }"
        @click="form.kind = k.value"
      >
        <n-icon :component="k.icon" class="kind-icon" />
        <span>{{ k.label }}</span>
      </button>
    </div>
    <n-form @submit.prevent="send">
      <n-form-item :label="form.kind === 'game' ? 'Game name' : 'Title'">
        <n-input v-model:value="form.title" :placeholder="form.kind === 'game' ? 'e.g. Rust, ARK, Abiotic Factor' : 'A short summary'" maxlength="120" />
      </n-form-item>
      <n-form-item label="Details">
        <n-input v-model:value="form.body" type="textarea" :placeholder="hint()" :autosize="{ minRows: 4, maxRows: 10 }" maxlength="5000" />
      </n-form-item>
      <div class="actions">
        <n-button quaternary @click="show = false; router.push('/feedback')">My requests</n-button>
        <n-button type="primary" attr-type="submit" :loading="sending" :disabled="form.title.trim().length < 3">Send</n-button>
      </div>
    </n-form>
  </n-modal>
</template>

<style scoped>
.kinds { display: grid; grid-template-columns: repeat(4, 1fr); gap: 8px; margin-bottom: 18px; }
.kind {
  display: flex; flex-direction: column; align-items: center; gap: 6px; padding: 12px 6px;
  background: var(--surface-2); border: 1px solid var(--border); border-radius: 10px; color: var(--muted);
  font: inherit; font-size: 12px; cursor: pointer; text-align: center; transition: all 0.15s;
}
.kind:hover { color: #e6e6ef; }
.kind.active { border-color: var(--accent); color: #fff; background: rgba(168, 85, 247, 0.15); }
.kind-icon { font-size: 24px; }
.kind.active .kind-icon { color: var(--accent); }
.actions { display: flex; justify-content: space-between; }
@media (max-width: 480px) { .kinds { grid-template-columns: repeat(2, 1fr); } }
</style>
