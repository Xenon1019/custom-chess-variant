import { defineConfig } from 'vitest/config';
import react from '@vitejs/plugin-react';
import tailwindcss from '@tailwindcss/vite';
import { VitePWA } from 'vite-plugin-pwa';

function normalizeBase(raw?: string): string {
  const trimmed = raw?.trim() ?? '';
  if (trimmed === '') {
    return './';
  }
  return trimmed.endsWith('/') ? trimmed : `${trimmed}/`;
}

const base = normalizeBase(process.env.VITE_BASE);
const isTest = Boolean(process.env.VITEST);

export default defineConfig({
  base,
  plugins: [
    react(),
    tailwindcss(),
    ...(!isTest
      ? [
          VitePWA({
            registerType: 'autoUpdate',
            injectRegister: 'auto',
            includeAssets: [],
            includeManifestIcons: false,
            manifest: {
              name: 'Vanguard — Custom Chess Variant',
              short_name: 'Vanguard',
              description:
                'Offline chess-variant engine and analysis board powered by Rust/WASM.',
              start_url: '.',
              scope: '.',
              display: 'standalone',
              orientation: 'any',
              background_color: '#161512',
              theme_color: '#161512',
              icons: [
                {
                  src: 'icons/icon-192.png',
                  sizes: '192x192',
                  type: 'image/png',
                  purpose: 'any',
                },
                {
                  src: 'icons/icon-512.png',
                  sizes: '512x512',
                  type: 'image/png',
                  purpose: 'any',
                },
                {
                  src: 'icons/icon-maskable-192.png',
                  sizes: '192x192',
                  type: 'image/png',
                  purpose: 'maskable',
                },
                {
                  src: 'icons/icon-maskable-512.png',
                  sizes: '512x512',
                  type: 'image/png',
                  purpose: 'maskable',
                },
              ],
            },
            workbox: {
              globPatterns: ['**/*.{js,css,html,wasm,svg,png}'],
              cleanupOutdatedCaches: true,
              clientsClaim: true,
              skipWaiting: true,
              maximumFileSizeToCacheInBytes: 5 * 1024 * 1024,
            },
          }),
        ]
      : []),
  ],
  worker: {
    format: 'es',
  },
  test: {
    environment: 'jsdom',
    setupFiles: ['./src/test/setup.ts'],
    globals: true,
  },
});
