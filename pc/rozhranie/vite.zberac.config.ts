import { defineConfig, mergeConfig } from 'vite'
import program from './vite.program.config.ts'

/* Okno zberača: druhá stránka toho istého programu. Zostavuje sa zvlášť, aby hlavné okno neniesolo jej kód. */
export default defineConfig(mergeConfig(program, {
  publicDir: false,
  build: { emptyOutDir: false, rollupOptions: { input: 'zberac.html', output: { entryFileNames: 'zberac.js' } } },
}))
