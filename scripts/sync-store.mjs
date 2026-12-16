// Refreshes src-tauri/resources/kapps.koplugin from the public koreader-apps repository.
import { mkdir, writeFile } from 'node:fs/promises';
import { dirname, join } from 'node:path';
import { fileURLToPath } from 'node:url';

const raw = 'https://raw.githubusercontent.com/kindle-kapps/koreader-apps/main';
const target = join(dirname(fileURLToPath(import.meta.url)), '../src-tauri/resources/kapps.koplugin');

async function get(url) {
  const response = await fetch(url);
  if (!response.ok) throw new Error(`${url}: HTTP ${response.status}`);
  return Buffer.from(await response.arrayBuffer());
}

const catalog = JSON.parse((await get(`${raw}/apps.json`)).toString('utf8'));
const files = catalog.launcher?.files;
if (!Array.isArray(files) || !files.length) throw new Error('apps.json has no launcher files.');
for (const { path, size } of files) {
  if (path.startsWith('/') || path.split('/').includes('..')) throw new Error(`Unsafe path ${path}`);
  const data = await get(`${raw}/kapps.koplugin/${path}`);
  if (data.length !== size) throw new Error(`${path}: expected ${size} bytes, got ${data.length}`);
  await mkdir(dirname(join(target, path)), { recursive: true });
  await writeFile(join(target, path), data);
  console.log(`${path} (${size} bytes)`);
}
console.log('Done. If the file list changed, update FILES in src-tauri/src/store.rs.');
