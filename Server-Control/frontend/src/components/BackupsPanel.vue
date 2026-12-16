<script setup lang="ts">
import { onMounted, ref } from 'vue'
import { NButton, NCard, NDataTable, NPopconfirm, NSpace, NTag, NText, useMessage } from 'naive-ui'
import type { DataTableColumns } from 'naive-ui'
import { h } from 'vue'
import { api, type BackupInfo } from '../api'
import { formatBytes } from '../format'

const props = defineProps<{ serverId: string; ready: boolean }>()
const emit = defineEmits<{ changed: [] }>()
const message = useMessage()

const list = ref<BackupInfo[]>([])
const loading = ref(false)
const busy = ref<string | null>(null)

const reasons: Record<string, { label: string; type: 'default' | 'info' | 'success' | 'warning' }> = {
  manual: { label: 'Manual', type: 'success' },
  auto: { label: 'Scheduled', type: 'info' },
  'before-edit': { label: 'Before edit', type: 'warning' },
  'before-restore': { label: 'Before restore', type: 'warning' },
}

async function load() {
  loading.value = true
  try {
    list.value = await api.get<BackupInfo[]>(`/servers/${props.serverId}/backups`)
  } catch (e) {
    message.error((e as Error).message)
  } finally {
    loading.value = false
  }
}

async function backupNow() {
  busy.value = 'create'
  try {
    await api.post(`/servers/${props.serverId}/backups`)
    message.success('Backup made')
    await load()
  } catch (e) {
    message.error((e as Error).message)
  } finally {
    busy.value = null
  }
}

async function restore(name: string) {
  busy.value = name
  try {
    await api.post(`/servers/${props.serverId}/backups/${encodeURIComponent(name)}/restore`)
    message.success('Restored. A backup of how it was just before is in the list too.')
    emit('changed')
    await load()
  } catch (e) {
    message.error((e as Error).message)
  } finally {
    busy.value = null
  }
}

async function remove(name: string) {
  try {
    await api.del(`/servers/${props.serverId}/backups/${encodeURIComponent(name)}`)
    await load()
  } catch (e) {
    message.error((e as Error).message)
  }
}

const columns: DataTableColumns<BackupInfo> = [
  {
    title: 'When',
    key: 'created_at',
    render: (b) => new Date(b.created_at).toLocaleString(),
  },
  {
    title: 'Kind',
    key: 'reason',
    render: (b) => {
      const r = reasons[b.reason] ?? { label: b.reason, type: 'default' as const }
      return h(NTag, { size: 'small', round: true, type: r.type, bordered: false }, () => r.label)
    },
  },
  { title: 'Size', key: 'size', render: (b) => formatBytes(b.size) },
  {
    title: '',
    key: 'actions',
    align: 'right',
    render: (b) =>
      h('div', { class: 'row-actions' }, [
        h(
          NButton,
          { size: 'small', tag: 'a', href: `/api/servers/${props.serverId}/backups/${encodeURIComponent(b.name)}`, quaternary: true },
          () => 'Download',
        ),
        h(
          NPopconfirm,
          { onPositiveClick: () => restore(b.name) },
          {
            trigger: () => h(NButton, { size: 'small', quaternary: true, disabled: !props.ready, loading: busy.value === b.name }, () => 'Restore'),
            default: () => 'Put the server back to this point? It stops while restoring, and a backup of how it is now is made first.',
          },
        ),
        h(
          NPopconfirm,
          { onPositiveClick: () => remove(b.name) },
          {
            trigger: () => h(NButton, { size: 'small', quaternary: true, type: 'error' }, () => 'Delete'),
            default: () => 'Delete this backup for good?',
          },
        ),
      ]),
  },
]

onMounted(load)
</script>

<template>
  <n-card>
    <n-space justify="space-between" align="center" style="margin-bottom: 12px">
      <n-text depth="3">
        Backups hold the world and settings. Scheduled ones are pruned automatically; manual ones stay until you delete them.
      </n-text>
      <n-button type="primary" :disabled="!ready" :loading="busy === 'create'" @click="backupNow">Back up now</n-button>
    </n-space>
    <n-data-table :columns="columns" :data="list" :loading="loading" :bordered="false" size="small" :pagination="{ pageSize: 15 }" />
  </n-card>
</template>

<style scoped>
:deep(.row-actions) { display: flex; gap: 4px; justify-content: flex-end; flex-wrap: wrap; }
</style>
