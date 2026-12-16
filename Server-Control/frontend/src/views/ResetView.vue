<script setup lang="ts">
import { onMounted, ref } from 'vue'
import { useRoute, useRouter } from 'vue-router'
import { NAlert, NButton, NCard, NForm, NFormItem, NInput, NText, useMessage } from 'naive-ui'
import { api, type User } from '../api'
import { useAuth } from '../stores/auth'

const auth = useAuth()
const route = useRoute()
const router = useRouter()
const message = useMessage()
const token = route.params.token as string
const username = ref<string | null>(null)
const invalid = ref(false)
const password = ref('')
const confirm = ref('')
const busy = ref(false)

onMounted(async () => {
  try {
    username.value = (await api.get<{ username: string }>(`/reset/${token}`)).username
  } catch {
    invalid.value = true
  }
})

async function submit() {
  if (password.value !== confirm.value) {
    message.error("The two passwords don't match")
    return
  }
  busy.value = true
  try {
    auth.user = await api.post<User>('/reset', { token, password: password.value })
    await auth.loadSite().catch(() => {})
    message.success('Password changed. You are signed in.')
    router.push('/dashboard')
  } catch (e) {
    message.error((e as Error).message)
  } finally {
    busy.value = false
  }
}
</script>

<template>
  <n-card title="Choose a new password" class="auth-card">
    <n-alert v-if="invalid" type="error">This reset link is invalid, used or expired. Ask the owner for a new one.</n-alert>
    <template v-else-if="username">
      <n-text depth="3">Setting a new password for <b>{{ username }}</b>.</n-text>
      <n-form style="margin-top: 16px" @submit.prevent="submit">
        <n-form-item label="New password (8+ characters)">
          <n-input v-model:value="password" type="password" show-password-on="click" autofocus />
        </n-form-item>
        <n-form-item label="Type it again">
          <n-input v-model:value="confirm" type="password" show-password-on="click" @keyup.enter="submit" />
        </n-form-item>
        <n-button type="primary" block :loading="busy" @click="submit">Save and sign in</n-button>
      </n-form>
    </template>
  </n-card>
</template>
