<script setup lang="ts">
// Browse and change a server's files: open text files in an editor, upload
// (e.g. mods), unzip, download, rename, delete and make folders.
import { computed, defineAsyncComponent, h, onMounted, ref, watch } from 'vue'
import {
  NBreadcrumb, NBreadcrumbItem, NButton, NDataTable, NModal, NCard, NSpace, NText, NProgress, NPopconfirm,
  NTag, useMessage, type DataTableColumns,
} from 'naive-ui'
import { api, type FileEntry } from '../api'
// Loaded only when a file is opened, so the page itself stays quick.
const CodeEditor = defineAsyncComponent(() => import('./CodeEditor.vue'))

const props = defineProps<{ serverId: string; configFiles: string[] }>()
const message = useMessage()

const cwd = ref('') // current folder, relative to the server's folder
const entries = ref<FileEntry[]>([])
const loading = ref(false)
const uploadPct = ref<number | null>(null)
const fileInput = ref<HTMLInputElement | null>(null)

// Editor state
const editPath = ref<string | null>(null)
const editText = ref('')
const editDirty = ref(false)
const saving = ref(false)

const base = computed(() => `/servers/${props.serverId}/files`)
const crumbs = computed(() => (cwd.value ? cwd.value.split('/') : []))
const join = (dir: string, name: string) => (dir ? `${dir}/${name}` : name)
const q = (p: string) => `?path=${encodeURIComponent(p)}`

async function refresh() {
  loading.value = true
  try {
    entries.value = await api.get<FileEntry[]>(`${base.value}${q(cwd.value)}`)
  } catch (e) {
    message.error((e as Error).message)
  } finally {
    loading.value = false
  }
}
watch(cwd, refresh)
onMounted(refresh)

function goTo(index: number) {
  cwd.value = crumbs.value.slice(0, index).join('/')
}

async function openFile(path: string) {
  try {
    const res = await api.get<{ content: string }>(`${base.value}/content${q(path)}`)
    editText.value = res.content
    editDirty.value = false
    editPath.value = path
  } catch (e) {
    message.error((e as Error).message)
  }
}

async function saveFile() {
  if (!editPath.value) return
  saving.value = true
  try {
    await api.put(`${base.value}/content${q(editPath.value)}`, { content: editText.value })
    editDirty.value = false
    message.success('Saved. Restart the server for most config changes to apply.')
  } catch (e) {
    message.error((e as Error).message)
  } finally {
    saving.value = false
  }
}

function download(path: string) {
  // A normal link lets the browser handle big files itself.
  window.location.href = `/api${base.value}/download${q(path)}`
}

async function run(fn: () => Promise<unknown>, ok?: string) {
  try {
    await fn()
    if (ok) message.success(ok)
    await refresh()
  } catch (e) {
    message.error((e as Error).message)
  }
}

function newFolder() {
  const name = window.prompt('New folder name')
  if (name) run(() => api.post(`${base.value}/mkdir`, { path: join(cwd.value, name) }))
}

function newFile() {
  const name = window.prompt('New file name')
  if (name) openFileNew(join(cwd.value, name))
}
function openFileNew(path: string) {
  editPath.value = path
  editText.value = ''
  editDirty.value = true
}

function rename(e: FileEntry) {
  const to = window.prompt('Rename to', e.name)
  if (to && to !== e.name) run(() => api.post(`${base.value}/rename`, { from: join(cwd.value, e.name), to: join(cwd.value, to) }))
}

// Uploads with XMLHttpRequest because fetch can't report upload progress.
function upload(files: FileList | null) {
  if (!files?.length) return
  const form = new FormData()
  for (const f of Array.from(files)) form.append('files', f, f.name)
  const xhr = new XMLHttpRequest()
  xhr.open('POST', `/api${base.value}/upload${q(cwd.value)}`)
  xhr.upload.onprogress = (ev) => {
    if (ev.lengthComputable) uploadPct.value = Math.round((ev.loaded / ev.total) * 100)
  }
  xhr.onload = () => {
    uploadPct.value = null
    if (xhr.status >= 200 && xhr.status < 300) {
      message.success(`Uploaded ${files.length} file${files.length > 1 ? 's' : ''}`)
      refresh()
    } else {
      let err = xhr.statusText
      try { err = JSON.parse(xhr.responseText).error } catch { /* not JSON */ }
      message.error(`Upload failed: ${err}`)
    }
  }
  xhr.onerror = () => {
    uploadPct.value = null
    message.error('Upload failed')
  }
  uploadPct.value = 0
  xhr.send(form)
  if (fileInput.value) fileInput.value.value = ''
}

function size(n: number) {
  if (n < 1024) return `${n} B`
  if (n < 1024 ** 2) return `${(n / 1024).toFixed(1)} KB`
  if (n < 1024 ** 3) return `${(n / 1024 ** 2).toFixed(1)} MB`
  return `${(n / 1024 ** 3).toFixed(2)} GB`
}

const columns: DataTableColumns<FileEntry> = [
  {
    title: 'Name',
    key: 'name',
    render: (e) =>
      h(
        'a',
        {
          class: 'fm-name',
          onClick: () => (e.is_dir ? (cwd.value = join(cwd.value, e.name)) : openFile(join(cwd.value, e.name))),
        },
        `${e.is_dir ? '📁' : '📄'} ${e.name}`,
      ),
  },
  { title: 'Size', key: 'size', width: 100, render: (e) => (e.is_dir ? '' : size(e.size)) },
  { title: 'Modified', key: 'modified', width: 170, render: (e) => new Date(e.modified * 1000).toLocaleString() },
  {
    title: '',
    key: 'actions',
    width: 290,
    render: (e) => {
      const path = join(cwd.value, e.name)
      const btn = (label: string, onClick: () => void) => h(NButton, { size: 'tiny', quaternary: true, onClick }, () => label)
      return h(NSpace, { size: 4, wrap: false }, () => [
        !e.is_dir && btn('Download', () => download(path)),
        !e.is_dir && e.name.toLowerCase().endsWith('.zip') &&
          btn('Unzip', () => run(() => api.post(`${base.value}/unzip`, { path }), 'Unzipped')),
        btn('Rename', () => rename(e)),
        h(NPopconfirm, { onPositiveClick: () => run(() => api.del(`${base.value}${q(path)}`), 'Deleted') }, {
          trigger: () => h(NButton, { size: 'tiny', quaternary: true, type: 'error' }, () => 'Delete'),
          default: () => `Delete ${e.name}${e.is_dir ? ' and everything in it' : ''}? This can't be undone.`,
        }),
      ])
    },
  },
]
</script>

<template>
  <div>
    <n-space v-if="configFiles.length" align="center" style="margin-bottom: 12px">
      <n-text depth="3">Config files:</n-text>
      <n-tag v-for="f in configFiles" :key="f" size="small" style="cursor: pointer" @click="openFile(f)">{{ f }}</n-tag>
    </n-space>

    <n-space justify="space-between" align="center" style="margin-bottom: 8px">
      <n-breadcrumb>
        <n-breadcrumb-item @click="cwd = ''">Server files</n-breadcrumb-item>
        <n-breadcrumb-item v-for="(c, i) in crumbs" :key="i" @click="goTo(i + 1)">{{ c }}</n-breadcrumb-item>
      </n-breadcrumb>
      <n-space size="small">
        <n-button size="small" @click="newFolder">New folder</n-button>
        <n-button size="small" @click="newFile">New file</n-button>
        <n-button size="small" type="primary" @click="fileInput?.click()">Upload</n-button>
        <input ref="fileInput" type="file" multiple hidden @change="upload(($event.target as HTMLInputElement).files)" />
      </n-space>
    </n-space>
    <n-progress v-if="uploadPct !== null" type="line" :percentage="uploadPct" style="margin-bottom: 8px" />

    <n-data-table :columns="columns" :data="entries" :loading="loading" size="small" :bordered="false" max-height="460" />

    <n-modal :show="editPath !== null" @update:show="(v: boolean) => { if (!v) editPath = null }">
      <n-card :title="editPath ?? ''" style="width: min(1000px, 95vw)" closable @close="editPath = null">
        <CodeEditor
          v-if="editPath !== null"
          v-model="editText"
          :filename="editPath"
          @update:model-value="editDirty = true"
          @save="saveFile"
        />
        <template #footer>
          <n-space justify="end" align="center">
            <n-text depth="3" style="font-size: 12px">Ctrl+F to search, Ctrl+S to save</n-text>
            <n-button @click="editPath = null">Close</n-button>
            <n-button type="primary" :disabled="!editDirty" :loading="saving" @click="saveFile">Save</n-button>
          </n-space>
        </template>
      </n-card>
    </n-modal>
  </div>
</template>

<style scoped>
:deep(.fm-name) { cursor: pointer; }
:deep(.fm-name:hover) { text-decoration: underline; }
</style>
