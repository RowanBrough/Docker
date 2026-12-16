<script setup lang="ts">
import { computed, onMounted, reactive, ref } from 'vue'
import { NAlert, NButton, NCard, NForm, NFormItem, NInput, NInputNumber, NSpace, NText, useMessage } from 'naive-ui'
import { api, ApiError, type BackupSettings } from '../api'
import { useAuth } from '../stores/auth'

const auth = useAuth()
const message = useMessage()
const gameHost = ref(auth.gameHost)
const saving = ref(false)
const example = computed(() => `${gameHost.value.trim() || location.hostname}:27000`)

async function save() {
  saving.value = true
  try {
    const res = await api.put<{ game_host: string }>('/site', { game_host: gameHost.value })
    auth.gameHost = res.game_host
    gameHost.value = res.game_host
    message.success('Saved')
  } catch (e) {
    message.error(e instanceof ApiError ? e.message : 'Could not save')
  } finally {
    saving.value = false
  }
}

// Outside address of the dashboard, used in invite and reset links.
const dashboardUrl = ref(auth.dashboardUrl)
const savingUrl = ref(false)
async function saveUrl() {
  savingUrl.value = true
  try {
    const res = await api.put<{ dashboard_url: string }>('/site', { dashboard_url: dashboardUrl.value })
    auth.dashboardUrl = res.dashboard_url
    dashboardUrl.value = res.dashboard_url
    message.success('Saved')
  } catch (e) {
    message.error(e instanceof ApiError ? e.message : 'Could not save')
  } finally {
    savingUrl.value = false
  }
}
const linkExample = computed(() => {
  const v = dashboardUrl.value.trim().replace(/\/+$/, '')
  if (!v) return location.origin
  return /^https?:\/\//.test(v) ? v : `https://${v}`
})
function useThisPage() {
  dashboardUrl.value = location.origin
}

const backups = reactive<BackupSettings>({ interval_hours: 24, keep: 7, deleted_keep_days: 14 })
const savingBackups = ref(false)
onMounted(async () => {
  try {
    Object.assign(backups, await api.get<BackupSettings>('/backup-settings'))
  } catch {
    // keep the defaults on screen
  }
})
async function saveBackups() {
  savingBackups.value = true
  try {
    await api.put('/backup-settings', { ...backups })
    message.success('Backup schedule saved')
  } catch (e) {
    message.error(e instanceof ApiError ? e.message : 'Could not save')
  } finally {
    savingBackups.value = false
  }
}
</script>

<template>
  <h2 style="margin-top: 0">Settings</h2>
  <n-card title="Dashboard address" style="margin-bottom: 16px">
    <n-text depth="2">
      The web address people use to open this dashboard from outside, such as your nginx domain.
      Invite links and password reset links are made with it, so they work no matter where you made them from.
    </n-text>
    <n-form style="margin-top: 16px; max-width: 480px" @submit.prevent="saveUrl">
      <n-form-item label="Web address">
        <n-input v-model:value="dashboardUrl" placeholder="https://panel.example.com" clearable />
      </n-form-item>
      <n-text depth="3">
        Links will look like: <n-text code>{{ linkExample }}/invite/…</n-text>
      </n-text>
      <div style="margin-top: 16px; display: flex; gap: 8px">
        <n-button type="primary" attr-type="submit" :loading="savingUrl">Save</n-button>
        <n-button v-if="!dashboardUrl" @click="useThisPage">Use this page's address</n-button>
      </div>
    </n-form>
  </n-card>
  <n-card title="Address players connect to">
    <n-text depth="2">
      The domain name shown to players next to each server, with that server's port.
      Leave it empty to use the address this dashboard was opened on.
    </n-text>
    <n-form style="margin-top: 16px; max-width: 480px" @submit.prevent="save">
      <n-form-item label="Domain or IP">
        <n-input v-model:value="gameHost" placeholder="play.example.com" clearable />
      </n-form-item>
      <n-text depth="3">Players will see: <n-text code>{{ example }}</n-text></n-text>
      <div style="margin-top: 16px">
        <n-button type="primary" attr-type="submit" :loading="saving">Save</n-button>
      </div>
    </n-form>
    <n-alert type="info" style="margin-top: 20px" title="How to set it up">
      Point a DNS record (for example <b>play</b>) at your home IP, with any proxy or "orange cloud" turned off:
      game traffic is not web traffic, so it can't go through nginx or a web proxy.
      Then forward the game port range on your router to this PC.
      A domain is easier to remember and keeps working if your IP changes,
      but anyone can still look up the IP behind it.
    </n-alert>
  </n-card>
  <n-card title="Backups" style="margin-top: 16px">
    <n-text depth="2">
      Every server is backed up on this schedule, plus just before its settings are changed or a backup is restored.
      Backups are zip files in <n-text code>data/backups</n-text>. Manual backups are never removed automatically.
    </n-text>
    <n-space align="end" style="margin-top: 16px" :wrap="true">
      <n-form-item label="Back up every (hours, 0 = off)" :show-feedback="false">
        <n-input-number v-model:value="backups.interval_hours" :min="0" :max="720" style="width: 200px" />
      </n-form-item>
      <n-form-item label="Scheduled backups to keep" :show-feedback="false">
        <n-input-number v-model:value="backups.keep" :min="1" :max="100" style="width: 200px" />
      </n-form-item>
      <n-form-item label="Keep deleted servers (days)" :show-feedback="false">
        <n-input-number v-model:value="backups.deleted_keep_days" :min="0" :max="365" style="width: 200px" />
      </n-form-item>
      <n-button type="primary" :loading="savingBackups" @click="saveBackups">Save</n-button>
    </n-space>
    <n-text depth="3" style="display: block; margin-top: 10px; font-size: 12px">
      Deleted servers and their backups are erased for good after that many days (0 = keep forever).
    </n-text>
  </n-card>
</template>
