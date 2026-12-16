<script setup lang="ts">
import { computed, h, onMounted, reactive, ref, watch } from 'vue'
import { useRoute, useRouter } from 'vue-router'
import {
  NButton, NCard, NForm, NFormItem, NInput, NInputNumber, NSelect, NSwitch, NDynamicTags, NText,
  NSpace, NAlert, useMessage, type SelectOption,
} from 'naive-ui'
import GameArt from '../components/GameArt.vue'
import { api, type Server, type SettingDef, type Template } from '../api'

const router = useRouter()
const route = useRoute()
// Editing an existing server when the address is /servers/<id>/edit.
const editId = route.params.id as string | undefined
const editing = ref<Server | null>(null)
const message = useMessage()
const templates = ref<Template[]>([])
const templateId = ref<string | null>(null)
const name = ref('')
const values = reactive<Record<string, unknown>>({})
const liveOptions = reactive<Record<string, string[]>>({})
const busy = ref(false)

const template = computed(() => templates.value.find((t) => t.id === templateId.value))

onMounted(async () => {
  templates.value = await api.get<Template[]>('/templates')
  if (editId) {
    editing.value = await api.get<Server>(`/servers/${editId}`)
    name.value = editing.value.name
    templateId.value = editing.value.template_id
  } else if (templates.value.length) {
    templateId.value = templates.value[0].id
  }
})

// When a game is picked, fill the form with its defaults and fetch any
// live dropdowns (like the Minecraft version list).
watch(template, async (t) => {
  if (!t) return
  for (const k of Object.keys(values)) delete values[k]
  for (const s of t.settings) values[s.key] = s.default ?? (s.type === 'list' ? [] : null)
  // When editing, start from the server's current values.
  if (editing.value) {
    for (const [k, v] of Object.entries(editing.value.settings ?? {})) if (k in values) values[k] = v
  }
  for (const s of t.settings) {
    if (s.options_from && !liveOptions[s.options_from]) {
      try {
        liveOptions[s.options_from] = await api.get<string[]>(`/options/${s.options_from}`)
      } catch {
        message.warning(`Couldn't load the list for ${s.label}. You can still type a value.`)
      }
    }
  }
})

// ------------------------------------------------------------ game picker
const gameOptions = computed(() => templates.value.map((t) => ({ label: t.name, value: t.id })))
const byId = (id: unknown) => templates.value.find((t) => t.id === id)

// Each dropdown row: picture, name and a one-line description.
function renderGame(option: SelectOption) {
  const t = byId(option.value)
  if (!t) return option.label as string
  return h('div', { style: 'display:flex;align-items:center;gap:12px;padding:6px 0' }, [
    h(GameArt, { picture: t.picture, name: t.name, width: 92 }),
    h('div', { style: 'min-width:0' }, [
      h('div', { style: 'font-weight:600' }, t.name),
      h('div', { style: 'font-size:12px;opacity:.65;white-space:normal' }, t.description),
    ]),
  ])
}

// The chosen game, shown inside the closed dropdown.
function renderChosen({ option }: { option: SelectOption }) {
  const t = byId(option.value)
  if (!t) return option.label as string
  return h('div', { style: 'display:flex;align-items:center;gap:10px' }, [
    h(GameArt, { picture: t.picture, name: t.name, width: 48 }),
    h('span', t.name),
  ])
}

function visible(s: SettingDef): boolean {
  if (!s.show_if) return true
  return Object.entries(s.show_if).every(([key, allowed]) => allowed.includes(String(values[key])))
}

function optionsFor(s: SettingDef) {
  const list = s.options ?? (s.options_from ? liveOptions[s.options_from] ?? [] : [])
  return list.map((o) => ({ label: o, value: o }))
}

async function create() {
  if (!template.value) return
  busy.value = true
  try {
    const settings: Record<string, unknown> = {}
    for (const s of template.value.settings) if (visible(s)) settings[s.key] = values[s.key]
    if (editId) {
      await api.put<Server>(`/servers/${editId}`, { name: name.value, settings })
      message.success('Saved. The server is being rebuilt with the new settings; its files are kept.')
      router.push(`/servers/${editId}`)
      return
    }
    const server = await api.post<Server>('/servers', { name: name.value, template_id: template.value.id, settings })
    message.success('Server created. It will start once the download finishes.')
    router.push(`/servers/${server.id}`)
  } catch (e) {
    message.error((e as Error).message)
  } finally {
    busy.value = false
  }
}
</script>

<template>
  <h2>{{ editId ? 'Edit server' : 'New server' }}</h2>
  <n-alert v-if="editId" type="info" style="margin-bottom: 16px">
    Saving stops the server, rebuilds it with the new settings, and starts it again if it was running.
    Its files and worlds are kept. The game can't be changed.
  </n-alert>
  <n-card>
    <n-form label-placement="top">
      <n-form-item label="Game">
        <n-select
          v-model:value="templateId"
          :options="gameOptions"
          :render-label="renderGame"
          :render-tag="renderChosen"
          filterable
          size="large"
          placeholder="Choose a game"
          :disabled="!!editId"
        />
      </n-form-item>
      <div v-if="template" class="chosen">
        <GameArt :picture="template.picture" :name="template.name" :width="230" />
        <n-text depth="3">{{ template.description }}</n-text>
      </div>

      <n-form-item label="Server name" style="margin-top: 16px">
        <n-input v-model:value="name" placeholder="e.g. Friday survival" maxlength="48" />
      </n-form-item>

      <template v-if="template">
        <template v-for="s in template.settings" :key="s.key">
          <n-form-item v-if="visible(s)" :label="s.label" :feedback="s.description">
            <n-select
              v-if="s.type === 'select'"
              v-model:value="values[s.key] as string"
              :options="optionsFor(s)"
              filterable
              :tag="!!s.options_from"
            />
            <n-input-number v-else-if="s.type === 'number'" v-model:value="values[s.key] as number" />
            <n-switch v-else-if="s.type === 'boolean'" v-model:value="values[s.key] as boolean" />
            <n-dynamic-tags v-else-if="s.type === 'list'" v-model:value="values[s.key] as string[]" />
            <n-input v-else v-model:value="values[s.key] as string" />
          </n-form-item>
        </template>
      </template>

      <n-space justify="end">
        <n-button @click="router.back()">Cancel</n-button>
        <n-button type="primary" :loading="busy" :disabled="!name || !template" @click="create">{{ editId ? 'Save and rebuild' : 'Create server' }}</n-button>
      </n-space>
    </n-form>
  </n-card>
</template>

<style scoped>
.chosen { display: flex; gap: 16px; align-items: center; margin-bottom: 8px; }
</style>
