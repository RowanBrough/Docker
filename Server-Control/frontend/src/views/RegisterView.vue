<script setup lang="ts">
import { onMounted, ref } from 'vue'
import { useRoute, useRouter } from 'vue-router'
import { NCard, NForm, NFormItem, NInput, NButton, NAlert, NText, useMessage } from 'naive-ui'
import { api, type Invite } from '../api'
import { useAuth } from '../stores/auth'

const auth = useAuth()
const route = useRoute()
const router = useRouter()
const message = useMessage()
const token = route.params.token as string
const invite = ref<Invite | null>(null)
const invalid = ref(false)
const username = ref('')
const password = ref('')
const busy = ref(false)

onMounted(async () => {
  try {
    invite.value = await api.get<Invite>(`/invites/${token}`)
  } catch {
    invalid.value = true
  }
})

async function submit() {
  busy.value = true
  try {
    await auth.register(token, username.value, password.value)
    router.push('/dashboard')
  } catch (e) {
    message.error((e as Error).message)
  } finally {
    busy.value = false
  }
}
</script>

<template>
  <n-card title="Create your account" class="auth-card">
    <n-alert v-if="invalid" type="error">This invite link is invalid, used or expired. Ask for a new one.</n-alert>
    <template v-else-if="invite">
      <n-text depth="3">You've been invited as a <b>{{ invite.role }}</b>.</n-text>
      <n-form style="margin-top: 16px" @submit.prevent="submit">
        <n-form-item label="Username"><n-input v-model:value="username" autofocus /></n-form-item>
        <n-form-item label="Password (8+ characters)">
          <n-input v-model:value="password" type="password" show-password-on="click" />
        </n-form-item>
        <n-button type="primary" block :loading="busy" @click="submit">Create account</n-button>
      </n-form>
    </template>
  </n-card>
</template>
