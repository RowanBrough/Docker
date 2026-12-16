<script setup lang="ts">
// A game's picture. If there's no picture, or it fails to load, shows a
// coloured tile with the game's initials instead.
import { computed, ref, watch } from 'vue'

const props = defineProps<{ picture?: string | null; name: string; width: number }>()
const failed = ref(false)
watch(() => props.picture, () => (failed.value = false))

// Steam header pictures are 460 x 215.
const height = computed(() => Math.round((props.width * 215) / 460))
const src = computed(() => {
  const p = props.picture
  if (!p) return null
  return /^https?:\/\//.test(p) ? p : `/${p.replace(/^\/+/, '')}`
})
const initials = computed(() =>
  props.name.split(/[\s()]+/).filter(Boolean).slice(0, 2).map((w) => w[0]).join('').toUpperCase(),
)
// The same name always gets the same colour.
const hue = computed(() => [...props.name].reduce((h, c) => (h * 31 + c.charCodeAt(0)) % 360, 7))
</script>

<template>
  <img
    v-if="src && !failed"
    :src="src"
    :alt="name"
    :style="{ width: `${width}px`, height: `${height}px` }"
    class="art"
    @error="failed = true"
  />
  <div
    v-else
    class="art tile"
    :style="{ width: `${width}px`, height: `${height}px`, background: `hsl(${hue} 45% 32%)`, fontSize: `${Math.max(11, height / 2.6)}px` }"
  >{{ initials }}</div>
</template>

<style scoped>
.art { border-radius: 6px; object-fit: cover; flex-shrink: 0; display: block; }
.tile { display: flex; align-items: center; justify-content: center; color: #fff; font-weight: 700; }
</style>
