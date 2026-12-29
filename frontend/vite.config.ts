import { defineConfig } from 'vitest/config'
import { loadEnv } from 'vite'
import react from '@vitejs/plugin-react'
import tailwindcss from '@tailwindcss/vite'

// Dev: the browser talks to this server only (same origin keeps the SameSite=Strict session
// cookie working); /api is proxied to the panel (VITE_API_BASE_URL, default http://127.0.0.1:8080).
export default defineConfig(({ mode }) => {
  const env = loadEnv(mode, '.', '')
  const backend = env.VITE_API_BASE_URL || 'http://127.0.0.1:8080'
  return {
    plugins: [react(), tailwindcss()],
    resolve: { alias: { '@': new URL('./src', import.meta.url).pathname } },
    server: {
      port: 5173,
      proxy: {
        '/api': { target: backend, changeOrigin: true },
        '/healthz': { target: backend, changeOrigin: true },
      },
    },
    // Relative asset URLs: the panel serves index.html with a <base href> pointing to where the UI
    // lives (the root, or the secret admin path), see crates/control-plane/src/http/static_files.rs.
    base: './',
    build: { outDir: 'dist', sourcemap: false, chunkSizeWarningLimit: 900 },
    test: { environment: 'node', include: ['src/**/*.test.ts'] },
  }
})
