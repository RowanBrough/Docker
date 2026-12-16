<script setup lang="ts">
import { ref } from 'vue'
import { useRouter } from 'vue-router'
import { NCard, NForm, NFormItem, NInput, NButton, NText, useMessage } from 'naive-ui'
import { useAuth } from '../stores/auth'

const auth = useAuth()
const router = useRouter()
const message = useMessage()
const username = ref('')
const password = ref('')
const busy = ref(false)

if (!auth.needsSetup) router.replace('/servers')

async function submit() {
  busy.value = true
  try {
    await auth.setup(username.value, password.value)
    router.push('/dashboard')
  } catch (e) {
    message.error((e as Error).message)
  } finally {
    busy.value = false
  }
}
</script>

<template>
  <n-card title="Welcome to Server Control" class="auth-card">
    <n-text depth="3">Create the owner account. It can manage every server and invite other people.</n-text>
    <n-form style="margin-top: 16px" @submit.prevent="submit">
      <n-form-item label="Username"><n-input v-model:value="username" autofocus /></n-form-item>
      <n-form-item label="Password (8+ characters)">
        <n-input v-model:value="password" type="password" show-password-on="click" />
      </n-form-item>
      <n-button type="primary" block :loading="busy" @click="submit">Create owner account</n-button>
    </n-form>
  </n-card>
</template>
