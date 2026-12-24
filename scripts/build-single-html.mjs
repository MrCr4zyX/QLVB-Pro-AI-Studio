import { execSync } from 'node:child_process';
import fs from 'node:fs';
import path from 'node:path';
import { fileURLToPath } from 'node:url';
import esbuild from 'esbuild';

const __dirname = path.dirname(fileURLToPath(import.meta.url));
const rootDir = path.resolve(__dirname, '..');
const outDir = path.join(rootDir, 'dist-html');

console.log('[build-single-html] Building standalone Vite production bundle...');
execSync('npx vite build', {
  cwd: rootDir,
  stdio: 'inherit',
  env: {
    ...process.env,
    NODE_ENV: 'production',
    SINGLE_HTML: 'true',
  },
});

const indexPath = path.join(outDir, 'index.html');
if (!fs.existsSync(indexPath)) {
  throw new Error(`Missing built index.html at ${indexPath}`);
}

let html = fs.readFileSync(indexPath, 'utf8');

const mimeMap = {
  '.png': 'image/png',
  '.jpg': 'image/jpeg',
  '.jpeg': 'image/jpeg',
  '.svg': 'image/svg+xml',
  '.ico': 'image/x-icon',
  '.webp': 'image/webp',
};

function toDataUri(relPath) {
  const clean = relPath.replace(/^\.\//, '').replace(/^\//, '');
  const candidates = [
    path.join(outDir, clean),
    path.join(rootDir, 'public', clean),
    path.join(rootDir, clean),
  ];
  for (const file of candidates) {
    if (fs.existsSync(file) && fs.statSync(file).isFile()) {
      const ext = path.extname(file).toLowerCase();
      const mime = mimeMap[ext] || 'application/octet-stream';
      const b64 = fs.readFileSync(file).toString('base64');
      return `data:${mime};base64,${b64}`;
    }
  }
  return null;
}

const inlineRefs = [
  './app-logo.png',
  './pwa-192x192.png',
  './apple-touch-icon.png',
  './favicon.ico',
  './icon.svg',
];
const refUris = inlineRefs
  .map((ref) => [ref, toDataUri(ref)])
  .filter(([, uri]) => Boolean(uri));

function inlineAssetRefs(text) {
  let out = text;
  for (const [ref, uri] of refUris) {
    out = out.split(ref).join(uri);
  }
  return out;
}

// 1. Inline stylesheets cleanly
html = html.replace(
  /<link\b[^>]*rel=["']stylesheet["'][^>]*href=["']([^"']+)["'][^>]*\/?>/gi,
  (_match, href) => {
    const clean = href.replace(/^\.\//, '').replace(/^\//, '');
    const cssFile = path.join(outDir, clean);
    if (!fs.existsSync(cssFile)) return '';
    const css = fs.readFileSync(cssFile, 'utf8').replace(/<\/style/gi, '<\\/style');
    return `<style>\n${css}\n</style>`;
  },
);

// Remove modulepreload links since everything is inlined
html = html.replace(/<link\b[^>]*rel=["']modulepreload["'][^>]*\/?>\s*/gi, '');

// 2. Inline image assets referenced in index.html
html = inlineAssetRefs(html);

// 3. Inline JS bundle as a classic deferred IIFE script so it runs cleanly on file:// without CORS errors
const scriptMatches = [...html.matchAll(/<script\b[^>]*src=["']([^"']+)["'][^>]*><\/script>/gi)];
const inlinedScripts = [];

for (const m of scriptMatches) {
  const src = m[1];
  const clean = src.replace(/^\.\//, '').replace(/^\//, '');
  const jsFile = path.join(outDir, clean);
  if (!fs.existsSync(jsFile)) {
    throw new Error(`Missing built JS asset: ${jsFile}`);
  }

  let jsCode = fs.readFileSync(jsFile, 'utf8');
  jsCode = inlineAssetRefs(jsCode)
    .replace(/\bimport\.meta\.url\b/g, 'window.location.href')
    .replace(/\bimport\.meta\.env\b/g, '({})');

  const bundled = await esbuild.build({
    stdin: {
      contents: jsCode,
      resolveDir: path.dirname(jsFile),
      loader: 'js',
    },
    bundle: false,
    minify: true,
    format: 'iife',
    target: ['es2020'],
    write: false,
  });

  const safeJs = bundled.outputFiles[0].text.replace(/<\/script/gi, '<\\/script');
  inlinedScripts.push(safeJs);
  html = html.replace(m[0], '');
}

const scriptBlock = inlinedScripts.map((code) => `<script>\n${code}\n</script>`).join('\n');
if (html.includes('</body>')) {
  html = html.replace('</body>', `${scriptBlock}\n</body>`);
} else {
  html += `\n${scriptBlock}\n`;
}

const finalHtmlPath = path.join(outDir, 'QLVB-PRO-App.html');
fs.writeFileSync(finalHtmlPath, html, 'utf8');
const sizeMb = (Buffer.byteLength(html, 'utf8') / (1024 * 1024)).toFixed(2);
console.log(`[build-single-html] Created standalone single-file app: ${finalHtmlPath} (${sizeMb} MB)`);
