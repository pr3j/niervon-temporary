import { defineConfig } from 'vite'
import react from '@vitejs/plugin-react'
import path from 'path'

export default defineConfig({
  plugins: [react()],
  resolve: {
    alias: {
      '@': path.resolve(__dirname, './src'),
    },
  },
  build: {
    target: 'es2020',
    minify: 'esbuild',
  },
  server: {
    watch: {
      // Never watch the Rust build output: cargo writes DLLs there while
      // vite runs (Tauri dev), and locked files crash the watcher on Windows.
      ignored: ['**/src-tauri/target/**'],
    },
  },
})