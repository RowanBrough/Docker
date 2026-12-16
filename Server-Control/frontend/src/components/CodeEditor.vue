<script setup lang="ts">
// A code editor (CodeMirror 6) with syntax colours picked from the file name.
// Use it like an input: <CodeEditor v-model="text" filename="server.properties" @save="..." />
// Ctrl+F searches, Ctrl+S saves.
import { onBeforeUnmount, onMounted, ref, watch } from 'vue'
import { basicSetup } from 'codemirror'
import { EditorState, type Extension } from '@codemirror/state'
import { EditorView, keymap } from '@codemirror/view'
import { StreamLanguage } from '@codemirror/language'
import { json } from '@codemirror/lang-json'
import { xml } from '@codemirror/lang-xml'
import { yaml } from '@codemirror/lang-yaml'
import { properties } from '@codemirror/legacy-modes/mode/properties'
import { toml } from '@codemirror/legacy-modes/mode/toml'
import { shell } from '@codemirror/legacy-modes/mode/shell'
import { lua } from '@codemirror/legacy-modes/mode/lua'
import { javascript } from '@codemirror/legacy-modes/mode/javascript'
import { oneDark } from '@codemirror/theme-one-dark'

const props = defineProps<{ modelValue: string; filename: string }>()
const emit = defineEmits<{ 'update:modelValue': [value: string]; save: [] }>()

const host = ref<HTMLDivElement | null>(null)
let view: EditorView | null = null

/** Chooses syntax colouring from the file's extension. */
function languageFor(name: string): Extension {
  const ext = name.toLowerCase().split('.').pop() ?? ''
  switch (ext) {
    case 'json': return json()
    case 'xml': return xml()
    case 'yaml': case 'yml': return yaml()
    case 'properties': case 'ini': case 'cfg': case 'conf': case 'txt': return StreamLanguage.define(properties)
    case 'toml': return StreamLanguage.define(toml)
    case 'sh': return StreamLanguage.define(shell)
    case 'lua': return StreamLanguage.define(lua)
    case 'js': return StreamLanguage.define(javascript)
    default: return []
  }
}

function build() {
  view?.destroy()
  view = new EditorView({
    parent: host.value!,
    state: EditorState.create({
      doc: props.modelValue,
      extensions: [
        basicSetup, // line numbers, search, undo, bracket matching...
        oneDark,
        languageFor(props.filename),
        EditorView.lineWrapping,
        keymap.of([{ key: 'Mod-s', preventDefault: true, run: () => { emit('save'); return true } }]),
        EditorView.updateListener.of((u) => {
          if (u.docChanged) emit('update:modelValue', u.state.doc.toString())
        }),
      ],
    }),
  })
}

onMounted(build)
onBeforeUnmount(() => view?.destroy())

// A different file was opened: start a fresh editor.
watch(() => props.filename, build)
// Text replaced from outside (not by typing): update the editor.
watch(() => props.modelValue, (v) => {
  if (view && v !== view.state.doc.toString()) {
    view.dispatch({ changes: { from: 0, to: view.state.doc.length, insert: v } })
  }
})
</script>

<template>
  <div ref="host" class="code-editor" />
</template>

<style scoped>
.code-editor { border-radius: 6px; overflow: hidden; border: 1px solid #333; }
.code-editor :deep(.cm-editor) { height: 65vh; font-size: 13px; }
.code-editor :deep(.cm-scroller) { font-family: ui-monospace, 'Cascadia Mono', Consolas, monospace; }
</style>
