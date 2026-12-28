import { svelte } from '@sveltejs/vite-plugin-svelte'
import { defineConfig } from 'vite'

/* Skutočný program (okno v pc/okno). Návrh s vymyslenými údajmi zostavuje vite.config.ts. */
export default defineConfig({
  plugins: [svelte(), { name: 'bez-crossorigin', transformIndexHtml: (h) => h.replaceAll(' crossorigin', '') }],
  base: './',
  build: {
    target: 'es2022',
    outDir: '../okno/stranka',
    emptyOutDir: true,
    assetsInlineLimit: 0,
    reportCompressedSize: false,
    modulePreload: false,
    rollupOptions: { input: 'program.html', output: { entryFileNames: 'orchidea.js', assetFileNames: 'subory/[name][extname]' } },
  },
})
