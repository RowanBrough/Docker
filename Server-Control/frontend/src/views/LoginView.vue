<script setup lang="ts">
import { ref } from 'vue'
import { useRoute, useRouter } from 'vue-router'
import { NCard, NForm, NFormItem, NInput, NButton, useMessage } from 'naive-ui'
import { useAuth } from '../stores/auth'

const auth = useAuth()
const route = useRoute()
const router = useRouter()
const message = useMessage()
const username = ref('')
const password = ref('')
const busy = ref(false)

async function submit() {
  busy.value = true
  try {
    await auth.login(username.value, password.value)
    router.push((route.query.next as string) || '/dashboard')
  } catch (e) {
    message.error((e as Error).message)
  } finally {
    busy.value = false
  }
}
</script>

<template>
  <n-card title="Sign in" class="auth-card">
    <n-form @submit.prevent="submit">
      <n-form-item label="Username"><n-input v-model:value="username" autofocus /></n-form-item>
      <n-form-item label="Password">
        <n-input v-model:value="password" type="password" show-password-on="click" @keyup.enter="submit" />
      </n-form-item>
      <n-button type="primary" block :loading="busy" @click="submit">Sign in</n-button>
    </n-form>
  </n-card>
</template>
