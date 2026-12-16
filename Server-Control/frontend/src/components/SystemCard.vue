<script setup lang="ts">
// The machine's CPU, memory and disk, for the owner and creators.
import { computed } from 'vue'
import { NCard, NGrid, NGi, NText } from 'naive-ui'
import UsageMeter from './UsageMeter.vue'
import type { SystemStats } from '../api'
import { formatBytes, formatPercent } from '../format'

const props = defineProps<{ stats: SystemStats }>()
const s = computed(() => props.stats)
const pct = (used: number, total: number) => (total > 0 ? (used / total) * 100 : 0)
</script>

<template>
  <n-card size="small" style="margin-bottom: 16px">
    <template #header>
      Server machine
      <n-text depth="3" style="font-size: 12px; font-weight: normal; margin-left: 8px">
        {{ s.cpus }} CPU cores · {{ s.host_os }} · Docker {{ s.docker_version }}
      </n-text>
    </template>
    <n-grid cols="1 s:3" responsive="screen" :x-gap="24" :y-gap="16">
      <n-gi>
        <UsageMeter
          label="CPU"
          :value="formatPercent(s.cpu_percent)"
          :percent="s.cpu_percent"
          :history="s.history.map((h) => h[0])"
          :history-max="100"
        />
      </n-gi>
      <n-gi>
        <UsageMeter
          label="Memory"
          :value="`${formatBytes(s.memory_used)} of ${formatBytes(s.memory_total)}`"
          :percent="pct(s.memory_used, s.memory_total)"
          :history="s.history.map((h) => h[1])"
          :history-max="s.memory_total"
        />
      </n-gi>
      <n-gi>
        <UsageMeter
          label="Disk"
          :value="`${formatBytes(s.disk_used)} of ${formatBytes(s.disk_total)}`"
          :percent="pct(s.disk_used, s.disk_total)"
          :detail="`${formatBytes(s.disk_total - s.disk_used)} free · game servers use ${formatBytes(s.servers_disk)}`"
        />
      </n-gi>
    </n-grid>
  </n-card>
</template>
