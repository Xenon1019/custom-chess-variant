#!/usr/bin/env node
/**
 * Automated offline PWA verification for gui/web/dist/ (Phase G5).
 * Checks manifest, icons (existence + PNG dimensions), SW precache coverage
 * (including WASM, worker, bundles, and icons), base/subpath portability,
 * zero external CDN URLs, and zero SharedArrayBuffer / COOP-COEP requirements.
 */

import fs from 'node:fs';
import path from 'node:path';
import process from 'node:process';
import { fileURLToPath } from 'node:url';

const SCRIPT_DIR = path.dirname(fileURLToPath(import.meta.url));
const DIST_DIR = path.resolve(SCRIPT_DIR, '../web/dist');

const PNG_SIG = Buffer.from([0x89, 0x50, 0x4e, 0x47, 0x0d, 0x0a, 0x1a, 0x0a]);
const TEXT_EXTS = new Set(['.html', '.js', '.mjs', '.css', '.webmanifest', '.svg', '.json']);

const ALLOWED_URL_PREFIXES = [
  'http://www.w3.org/2000/svg',
  'http://www.w3.org/1999/xlink',
  'http://www.w3.org/1998/Math/MathML',
  'http://www.w3.org/XML/1998/namespace',
  'https://react.dev/errors/',
  'https://tailwindcss.com',
  'https://bit.ly/wb-',
];

const FORBIDDEN_PATTERNS = [
  { label: 'SharedArrayBuffer', re: /\bSharedArrayBuffer\b/ },
  { label: 'Atomics.wait', re: /\bAtomics\.wait\b/ },
  { label: 'Cross-Origin-Opener-Policy', re: /Cross-Origin-Opener-Policy/i },
  { label: 'Cross-Origin-Embedder-Policy', re: /Cross-Origin-Embedder-Policy/i },
];

function parseBaseArg(argv) {
  let base = './';
  for (let i = 0; i < argv.length; i++) {
    if (argv[i] === '--base' && argv[i + 1]) {
      base = argv[i + 1];
      i++;
    } else if (argv[i].startsWith('--base=')) {
      base = argv[i].slice('--base='.length);
    }
  }
  if (!base.endsWith('/')) {
    base = `${base}/`;
  }
  return base;
}

function fail(msg) {
  console.error(`[verify-pwa] FAIL: ${msg}`);
  process.exit(1);
}

function walkFiles(dir) {
  const out = [];
  for (const entry of fs.readdirSync(dir, { withFileTypes: true })) {
    const full = path.join(dir, entry.name);
    if (entry.isDirectory()) {
      out.push(...walkFiles(full));
    } else if (entry.isFile()) {
      out.push(full);
    }
  }
  return out;
}

function readPngSize(filePath) {
  const buf = fs.readFileSync(filePath);
  if (buf.length < 24 || !buf.subarray(0, 8).equals(PNG_SIG)) {
    fail(`Invalid PNG signature: ${path.relative(DIST_DIR, filePath)}`);
  }
  const chunkType = buf.subarray(12, 16).toString('ascii');
  if (chunkType !== 'IHDR') {
    fail(`Missing PNG IHDR chunk: ${path.relative(DIST_DIR, filePath)}`);
  }
  return {
    width: buf.readUInt32BE(16),
    height: buf.readUInt32BE(20),
  };
}

function main() {
  const expectedBase = parseBaseArg(process.argv.slice(2));
  if (!fs.existsSync(DIST_DIR)) {
    fail(`Missing dist directory: ${DIST_DIR}`);
  }

  // 1. Verify manifest.webmanifest & icon PNGs.
  const manifestPath = path.join(DIST_DIR, 'manifest.webmanifest');
  if (!fs.existsSync(manifestPath)) {
    fail('Missing dist/manifest.webmanifest');
  }
  const manifest = JSON.parse(fs.readFileSync(manifestPath, 'utf8'));

  if (manifest.short_name !== 'Vanguard') {
    fail(`Expected short_name 'Vanguard', got '${manifest.short_name}'`);
  }
  if (!manifest.name || !String(manifest.name).includes('Vanguard')) {
    fail(`Unexpected manifest.name: '${manifest.name}'`);
  }
  if (manifest.display !== 'standalone') {
    fail(`Expected display 'standalone', got '${manifest.display}'`);
  }
  if (manifest.theme_color !== '#161512' || manifest.background_color !== '#161512') {
    fail('Expected dark theme_color and background_color (#161512)');
  }
  if (expectedBase === './') {
    if (String(manifest.start_url).startsWith('/') || String(manifest.scope).startsWith('/')) {
      fail(`Relative base build must not use leading '/' in start_url/scope (got start_url='${manifest.start_url}', scope='${manifest.scope}')`);
    }
  }

  const icons = Array.isArray(manifest.icons) ? manifest.icons : [];
  const hasAny192 = icons.some((i) => i.sizes === '192x192' && (i.purpose ?? 'any').includes('any'));
  const hasAny512 = icons.some((i) => i.sizes === '512x512' && (i.purpose ?? 'any').includes('any'));
  const hasMaskable = icons.some((i) => (i.purpose ?? '').includes('maskable'));
  if (!hasAny192 || !hasAny512 || !hasMaskable) {
    fail('Manifest must include 192x192 (any), 512x512 (any), and maskable icons');
  }

  const iconFiles = [];
  for (const icon of icons) {
    const src = String(icon.src ?? '');
    if (!src) {
      fail('Manifest icon entry missing src');
    }
    if (expectedBase === './' && src.startsWith('/')) {
      fail(`Relative base manifest icon src must not start with '/': ${src}`);
    }
    const rel = expectedBase !== './' && src.startsWith(expectedBase)
      ? src.slice(expectedBase.length)
      : src.replace(/^\.\//, '');
    const iconPath = path.join(DIST_DIR, rel);
    if (!fs.existsSync(iconPath)) {
      fail(`Manifest icon missing in dist/: ${rel}`);
    }
    const { width, height } = readPngSize(iconPath);
    if (`${width}x${height}` !== icon.sizes) {
      fail(`Icon dimension mismatch for ${rel}: expected ${icon.sizes}, got ${width}x${height}`);
    }
    iconFiles.push(rel);
  }

  // 2. Verify SW, registerSW, and index.html base paths.
  const swPath = path.join(DIST_DIR, 'sw.js');
  const regPath = path.join(DIST_DIR, 'registerSW.js');
  const indexPath = path.join(DIST_DIR, 'index.html');
  for (const p of [swPath, regPath, indexPath]) {
    if (!fs.existsSync(p)) {
      fail(`Missing expected output file: ${path.relative(DIST_DIR, p)}`);
    }
  }

  const swText = fs.readFileSync(swPath, 'utf8');
  const regText = fs.readFileSync(regPath, 'utf8');
  const indexText = fs.readFileSync(indexPath, 'utf8');

  const regExpectedSw = `${expectedBase}sw.js`;
  if (!regText.includes(regExpectedSw)) {
    fail(`registerSW.js does not reference '${regExpectedSw}': ${regText.trim()}`);
  }
  if (!regText.includes(`scope: '${expectedBase}'`) && !regText.includes(`scope:'${expectedBase}'`)) {
    fail(`registerSW.js does not set scope '${expectedBase}': ${regText.trim()}`);
  }

  for (const ref of [
    `${expectedBase}manifest.webmanifest`,
    `${expectedBase}favicon.svg`,
    `${expectedBase}icons/apple-touch-icon.png`,
    `${expectedBase}registerSW.js`,
  ]) {
    if (!indexText.includes(ref)) {
      fail(`dist/index.html missing expected reference '${ref}'`);
    }
  }

  const allFiles = walkFiles(DIST_DIR).map((f) => path.relative(DIST_DIR, f).replace(/\\/g, '/'));
  const wasmAssets = allFiles.filter((f) => /vanguard_wasm_bg-.*\.wasm$/.test(f));
  const workerAssets = allFiles.filter((f) => /engine\.worker-.*\.js$/.test(f));
  const appJsAssets = allFiles.filter((f) => /assets\/index-.*\.js$/.test(f));
  const appCssAssets = allFiles.filter((f) => /assets\/index-.*\.css$/.test(f));
  const pieceSetAssets = allFiles.filter((f) => /^assets\/piece-set-.*\.js$/.test(f));

  if (wasmAssets.length === 0) fail('Missing hashed vanguard_wasm_bg-*.wasm in dist/');
  if (workerAssets.length === 0) fail('Missing hashed engine.worker-*.js in dist/');
  if (appJsAssets.length === 0) fail('Missing hashed assets/index-*.js in dist/');
  if (appCssAssets.length === 0) fail('Missing hashed assets/index-*.css in dist/');
  if (pieceSetAssets.length < 5) {
    fail(`Expected at least 5 lazy assets/piece-set-*.js chunks in dist/, found ${pieceSetAssets.length}`);
  }

  // Parse precacheAndRoute([...]) URL entries and reject duplicates.
  const precacheMatch = swText.match(/precacheAndRoute\(\[([\s\S]*?)\]/);
  if (!precacheMatch) {
    fail('Could not locate precacheAndRoute([...]) in dist/sw.js');
  }
  const precachedUrls = Array.from(
    precacheMatch[1].matchAll(/url:\s*["']([^"']+)["']/g),
    (m) => m[1],
  );
  const seenUrls = new Set();
  const duplicateUrls = [];
  for (const u of precachedUrls) {
    if (seenUrls.has(u)) {
      duplicateUrls.push(u);
    }
    seenUrls.add(u);
  }
  if (duplicateUrls.length > 0) {
    fail(`Duplicate precache entries in dist/sw.js: ${duplicateUrls.join(', ')}`);
  }

  const requiredPrecache = [
    'index.html',
    'registerSW.js',
    'manifest.webmanifest',
    'favicon.svg',
    'icons/apple-touch-icon.png',
    ...iconFiles,
    ...wasmAssets,
    ...workerAssets,
    ...appJsAssets,
    ...appCssAssets,
  ];
  for (const asset of requiredPrecache) {
    if (!seenUrls.has(asset)) {
      fail(`dist/sw.js precache manifest missing '${asset}'`);
    }
  }

  // Ensure optional lazy piece sets are NOT precached or eagerly preloaded, and SW files are not self-precached.
  for (const asset of pieceSetAssets) {
    if (seenUrls.has(asset)) {
      fail(`Lazy piece set '${asset}' must not be in dist/sw.js precache manifest`);
    }
    if (indexText.includes(asset)) {
      fail(`Lazy piece set '${asset}' must not be referenced/preloaded in dist/index.html`);
    }
  }
  for (const url of seenUrls) {
    if (url === 'sw.js' || /^workbox-.*\.js$/.test(url)) {
      fail(`Service worker file '${url}' must not be in dist/sw.js precache manifest`);
    }
  }
  if (!swText.includes('vanguard-piece-sets-v1')) {
    fail("dist/sw.js missing runtimeCaching cacheName 'vanguard-piece-sets-v1'");
  }

  // 3. Scan dist/ text assets for external URLs & COOP/COEP or SharedArrayBuffer references.
  const urlRe = /https?:\/\/[^\s"'<>()`]+/g;
  const protoRelRe = /(?:src|href|url)\s*[:=]\s*["']?\/\//i;
  const externalFindings = [];
  for (const rel of allFiles) {
    const ext = path.extname(rel).toLowerCase();
    if (!TEXT_EXTS.has(ext)) {
      continue;
    }
    const content = fs.readFileSync(path.join(DIST_DIR, rel), 'utf8');
    for (const pat of FORBIDDEN_PATTERNS) {
      if (pat.re.test(content)) {
        fail(`Forbidden '${pat.label}' found in dist/${rel}`);
      }
    }
    if ((ext === '.html' || ext === '.css' || ext === '.webmanifest' || ext === '.svg') && protoRelRe.test(content)) {
      externalFindings.push(`${rel}: protocol-relative '//' URL`);
    }
    const matches = content.match(urlRe) ?? [];
    for (const url of matches) {
      if (!ALLOWED_URL_PREFIXES.some((prefix) => url.startsWith(prefix))) {
        externalFindings.push(`${rel}: ${url}`);
      }
    }
  }
  if (externalFindings.length > 0) {
    fail(`Unexpected external URL(s) in dist/:\n  ${externalFindings.join('\n  ')}`);
  }

  console.log(
    `[verify-pwa] OK (base='${expectedBase}', icons=${iconFiles.length}, precached=${seenUrls.size}, pieceSets=${pieceSetAssets.length}, duplicates=0, wasm=${wasmAssets[0]}, worker=${workerAssets[0]}, externalUrls=0, coopCoep=0)`,
  );
}

main();
