<script setup lang="ts">
// A label, a value, a progress bar and (optionally) a recent-history line.
import { NProgress, NText } from 'naive-ui'
import Sparkline from './Sparkline.vue'
import { usageStatus } from '../format'

defineProps<{
  label: string
  value: string
  /** 0–100, or null to show no bar. */
  percent: number | null
  detail?: string
  history?: number[]
  historyMax?: number
}>()
</script>

<template>
  <div class="meter">
    <div class="row">
      <n-text depth="3">{{ label }}</n-text>
      <n-text strong>{{ value }}</n-text>
    </div>
    <n-progress
      v-if="percent != null"
      type="line"
      :percentage="Math.min(100, Math.round(percent))"
      :status="usageStatus(percent)"
      :show-indicator="false"
      :height="8"
    />
    <n-text v-if="detail" depth="3" class="detail">{{ detail }}</n-text>
    <Sparkline v-if="history && history.length > 1" :values="history" :max="historyMax" style="margin-top: 6px" />
  </div>
</template>

<style scoped>
.meter { display: flex; flex-direction: column; gap: 6px; }
.row { display: flex; justify-content: space-between; align-items: baseline; }
.detail { font-size: 12px; }
</style>
