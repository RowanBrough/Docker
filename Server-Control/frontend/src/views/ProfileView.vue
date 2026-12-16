<script setup lang="ts">
import { reactive, ref } from 'vue'
import { NButton, NCard, NForm, NFormItem, NInput, NText, useMessage } from 'naive-ui'
import { api, ApiError, uploadFile, type User } from '../api'
import UserAvatar from '../components/UserAvatar.vue'
import { useAuth } from '../stores/auth'

const auth = useAuth()
const message = useMessage()
const displayName = ref(auth.user?.display_name ?? '')
const busy = ref<string | null>(null)
const fileInput = ref<HTMLInputElement | null>(null)
const pw = reactive({ current: '', next: '', again: '' })

async function run(key: string, fn: () => Promise<void>, done: string) {
  busy.value = key
  try {
    await fn()
    message.success(done)
  } catch (e) {
    message.error(e instanceof ApiError ? e.message : 'Something went wrong')
  } finally {
    busy.value = null
  }
}

const saveName = () =>
  run('name', async () => {
    auth.user = await api.put<User>('/me/profile', { display_name: displayName.value })
  }, 'Name saved')

function pickPicture() {
  fileInput.value?.click()
}
function onPicked(e: Event) {
  const input = e.target as HTMLInputElement
  const file = input.files?.[0]
  input.value = ''
  if (!file) return
  if (file.size > 2 * 1024 * 1024) return message.error('Pictures can be up to 2 MB')
  run('picture', async () => {
    auth.user = await uploadFile<User>('/me/avatar', file)
  }, 'Picture updated')
}
const removePicture = () =>
  run('remove', async () => {
    auth.user = await api.del<User>('/me/avatar')
  }, 'Picture removed')

const changePassword = () => {
  if (pw.next !== pw.again) return message.error("The new passwords don't match")
  run('password', async () => {
    await api.put('/me/password', { current: pw.current, new: pw.next })
    pw.current = pw.next = pw.again = ''
  }, 'Password changed')
}
</script>

<template>
  <h1 class="title">My profile</h1>
  <div class="grid">
    <n-card title="How others see you">
      <div class="who">
        <UserAvatar :name="auth.user?.display_name || auth.user?.username || '?'" :src="auth.user?.avatar_url" :size="96" />
        <div>
          <div class="who-name">{{ auth.user?.display_name || auth.user?.username }}</div>
          <n-text depth="3">@{{ auth.user?.username }} · {{ auth.user?.role }}</n-text>
          <div class="who-actions">
            <input ref="fileInput" type="file" accept="image/png,image/jpeg,image/gif,image/webp" hidden @change="onPicked" />
            <n-button size="small" type="primary" :loading="busy === 'picture'" @click="pickPicture">Upload picture</n-button>
            <n-button v-if="auth.user?.avatar_url" size="small" quaternary :loading="busy === 'remove'" @click="removePicture">Remove</n-button>
          </div>
          <n-text depth="3" class="small">PNG, JPG, GIF or WebP, up to 2 MB. Square pictures look best.</n-text>
        </div>
      </div>
      <n-form style="margin-top: 20px" @submit.prevent="saveName">
        <n-form-item label="Display name">
          <n-input v-model:value="displayName" :placeholder="auth.user?.username" maxlength="40" clearable />
        </n-form-item>
        <n-text depth="3" class="small">Shown on your servers, requests and the users list. Leave empty to use your username.</n-text>
        <div style="margin-top: 12px"><n-button type="primary" attr-type="submit" :loading="busy === 'name'">Save name</n-button></div>
      </n-form>
    </n-card>

    <n-card title="Password">
      <n-form @submit.prevent="changePassword">
        <n-form-item label="Current password">
          <n-input v-model:value="pw.current" type="password" show-password-on="click" />
        </n-form-item>
        <n-form-item label="New password">
          <n-input v-model:value="pw.next" type="password" show-password-on="click" placeholder="At least 8 characters" />
        </n-form-item>
        <n-form-item label="New password again">
          <n-input v-model:value="pw.again" type="password" show-password-on="click" />
        </n-form-item>
        <n-button attr-type="submit" :loading="busy === 'password'" :disabled="!pw.current || pw.next.length < 8">Change password</n-button>
      </n-form>
    </n-card>
  </div>
</template>

<style scoped>
.title { margin: 0 0 20px; font-size: 30px; }
.grid { display: grid; grid-template-columns: 3fr 2fr; gap: 16px; align-items: start; }
.who { display: flex; gap: 20px; align-items: center; }
.who-name { font-size: 20px; font-weight: 700; }
.who-actions { display: flex; gap: 8px; margin: 10px 0 6px; }
.small { font-size: 12px; }
@media (max-width: 900px) { .grid { grid-template-columns: 1fr; } }
@media (max-width: 480px) { .who { flex-direction: column; align-items: flex-start; } }
</style>
