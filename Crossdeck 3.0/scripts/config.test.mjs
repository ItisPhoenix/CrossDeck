import { test } from 'node:test';
import assert from 'node:assert/strict';
import { readFileSync } from 'node:fs';
const root = new URL('../', import.meta.url);
test('brand reaches native host and shared assets without drift', () => {
  const read = path => JSON.parse(readFileSync(new URL(path, root), 'utf8'));
  const brand = read('brand.json');
  const config = read('apps/windows/src-tauri/tauri.conf.json');
  assert.equal(config.productName, brand.name);
  assert.equal(config.identifier, brand.windowsId);
  assert.deepEqual(read('apps/android/app/src/main/assets/brand.json'), brand);
  assert.deepEqual(read('apps/android/app/src/main/assets/tokens.json'), read('design/tokens.json'));
  for (const theme of ['light', 'dark', 'amoled']) {
    for (const color of Object.values(read('design/tokens.json')[theme])) assert.match(color, /^#[0-9a-f]{6}$/i);
  }
});
