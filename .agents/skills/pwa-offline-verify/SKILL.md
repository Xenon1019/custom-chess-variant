---
name: pwa-offline-verify
description: Use in Phase G5 and before any static HTTPS GUI release to verify offline PWA packaging, Service Worker precaching, zero external CDN URLs, and relative base path portability.
---

# PWA Offline Verification Runbook

1. Build `gui/web/dist/` with default relative base (`npm --prefix gui/web run build`) and verify subpath build (`VITE_BASE=/chess-variant/ npm --prefix gui/web run build`), then restore default build.
2. Inspect `gui/web/dist/manifest.webmanifest`: verify app name, `display: standalone`, and `192x192`, `512x512`, and `maskable` icons exist in `dist/`.
3. Inspect the generated Service Worker precache manifest in `gui/web/dist/` to confirm `vanguard_wasm_bg.wasm`, JS/CSS bundles, and icons are all precached.
4. Search `gui/web/dist/` to confirm zero external `http://`/`https://` CDN/font/image/audio URLs and zero `SharedArrayBuffer` / COOP-COEP requirements.
5. Run `npm --prefix gui/web run preview` and verify in browser DevTools (Application -> Manifest & Service Workers -> Offline toggle) that full Play vs Vanguard and Analysis Mode work with network disabled.
