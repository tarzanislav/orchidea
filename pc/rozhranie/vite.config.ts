import { svelte } from '@sveltejs/vite-plugin-svelte'
import { defineConfig } from 'vite'

export default defineConfig({
  plugins: [svelte(), { name: 'bez-crossorigin', transformIndexHtml: (h) => h.replaceAll(' crossorigin', '') }],
  base: './',
  build: {
    target: 'es2022',
    assetsInlineLimit: 0,
    reportCompressedSize: false,
    modulePreload: false,
    // stále mená súborov – vydanie aj porovnanie dvoch zostavení sú prehľadné
    rollupOptions: { output: { entryFileNames: 'orchidea.js', assetFileNames: 'subory/[name][extname]' } },
  },
})
