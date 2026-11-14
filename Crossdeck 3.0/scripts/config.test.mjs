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

test('shared foreground tokens meet AA on content surfaces', () => {
  const tokens=JSON.parse(readFileSync(new URL('design/tokens.json',root),'utf8'));
  const luminance=color=>color.slice(1).match(/../g).map(v=>parseInt(v,16)/255).map(v=>v<=0.04045?v/12.92:((v+0.055)/1.055)**2.4).reduce((sum,v,i)=>sum+v*[0.2126,0.7152,0.0722][i],0);
  for(const theme of ['light','dark','amoled'])for(const foreground of ['text','muted','warning','success']) {
    const a=luminance(tokens[theme][foreground]), b=luminance(tokens[theme].surface);
    assert((Math.max(a,b)+0.05)/(Math.min(a,b)+0.05)>=4.5,`${theme}/${foreground} fails contrast`);
  }
});
