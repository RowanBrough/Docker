<script setup lang="ts">
// Numbered "how to join" steps for one game, with the real address filled in.
import { computed } from 'vue'
import { guideFor } from '../help'

const props = defineProps<{ templateId: string; address: string | null; code?: string | null }>()
const guide = computed(() => guideFor(props.templateId))

/** Splits a step into text and highlighted values. */
function parts(step: string): { text: string; value: boolean }[] {
  const addr = props.address
  const i = addr ? addr.lastIndexOf(':') : -1
  const values: Record<string, string | null> = {
    address: addr,
    host: addr && i > 0 ? addr.slice(0, i) : addr,
    port: addr && i > 0 ? addr.slice(i + 1) : null,
  }
  const fallback: Record<string, string> = { address: 'the server address', host: 'the address', port: 'the port number' }
  return step.split(/(\{address\}|\{host\}|\{port\})/).filter(Boolean).map((p) => {
    const key = p.match(/^\{(\w+)\}$/)?.[1]
    if (!key) return { text: p, value: false }
    const v = values[key]
    return v ? { text: v, value: true } : { text: fallback[key] ?? p, value: false }
  })
}
</script>

<template>
  <ol class="steps">
    <li v-for="(s, n) in guide.steps" :key="n">
      <template v-for="(p, k) in parts(s)" :key="k">
        <code v-if="p.value" class="val">{{ p.text }}</code>
        <template v-else>{{ p.text }}</template>
      </template>
    </li>
  </ol>
  <div v-if="guide.usesCode && code" class="code-line">{{ guide.codeLabel ?? 'Game ID' }}: <code class="val">{{ code }}</code></div>
  <ul v-if="guide.notes?.length" class="notes">
    <li v-for="(n, k) in guide.notes" :key="k">{{ n }}</li>
  </ul>
</template>

<style scoped>
.steps { margin: 0; padding-left: 22px; display: flex; flex-direction: column; gap: 6px; line-height: 1.5; }
.steps li::marker { color: var(--accent); font-weight: 700; }
.val {
  font-family: ui-monospace, Consolas, monospace; font-size: 0.92em; padding: 1px 6px; border-radius: 5px;
  background: rgba(168, 85, 247, 0.15); color: #e9d5ff; white-space: nowrap;
}
.code-line { margin-top: 10px; }
.notes { margin: 12px 0 0; padding-left: 18px; color: var(--muted); font-size: 13px; line-height: 1.5; }
</style>
