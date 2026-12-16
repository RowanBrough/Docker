<script setup lang="ts">
// A tiny line chart of recent values, drawn as an SVG.
import { computed } from 'vue'

const props = withDefaults(
  defineProps<{ values: number[]; max?: number; color?: string; height?: number }>(),
  { color: '#a855f7', height: 36 },
)

const WIDTH = 100
const points = computed(() => {
  const v = props.values
  if (v.length < 2) return ''
  const top = props.max ?? Math.max(...v, 1)
  return v
    .map((y, i) => {
      const px = (i / (v.length - 1)) * WIDTH
      const py = props.height - (Math.min(y, top) / top) * (props.height - 2) - 1
      return `${px.toFixed(1)},${py.toFixed(1)}`
    })
    .join(' ')
})
// The same line closed along the bottom, for the soft fill underneath.
const area = computed(() => (points.value ? `0,${props.height} ${points.value} ${WIDTH},${props.height}` : ''))
</script>

<template>
  <svg :viewBox="`0 0 ${WIDTH} ${height}`" preserveAspectRatio="none" :style="{ width: '100%', height: `${height}px` }">
    <polygon v-if="area" :points="area" :fill="color" fill-opacity="0.15" />
    <polyline v-if="points" :points="points" fill="none" :stroke="color" stroke-width="1.5" vector-effect="non-scaling-stroke" />
  </svg>
</template>
