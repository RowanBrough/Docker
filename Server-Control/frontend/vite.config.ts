import { defineConfig } from 'vite'
import vue from '@vitejs/plugin-vue'

// During development (`npm run dev`) the Vue app runs on port 5173 and
// forwards /api calls, including the log WebSockets, to the Rust back end.
export default defineConfig({
  plugins: [vue()],
  server: {
    proxy: {
      '/api': { target: 'http://localhost:8090', ws: true },
    },
  },
})
