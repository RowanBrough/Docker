<script setup lang="ts">
// A round profile picture, or the person's initials on the brand gradient.
import { computed, ref, watch } from 'vue'

const props = withDefaults(defineProps<{ name: string; src?: string | null; size?: number }>(), { size: 32 })
const failed = ref(false)
watch(() => props.src, () => (failed.value = false))
const initials = computed(() =>
  props.name.split(/\s+/).filter(Boolean).slice(0, 2).map((w) => w[0]).join('').toUpperCase() || '?',
)
</script>

<template>
  <img
    v-if="src && !failed"
    :src="src"
    :alt="name"
    class="avatar"
    :style="{ width: `${size}px`, height: `${size}px` }"
    @error="failed = true"
  />
  <span
    v-else
    class="avatar initials"
    :style="{ width: `${size}px`, height: `${size}px`, fontSize: `${Math.round(size * 0.38)}px` }"
    :title="name"
  >{{ initials }}</span>
</template>

<style scoped>
.avatar { border-radius: 50%; object-fit: cover; flex-shrink: 0; display: inline-block; vertical-align: middle; }
.initials {
  display: inline-grid; place-items: center; color: #fff; font-weight: 700;
  background: var(--brand-gradient);
}
</style>
