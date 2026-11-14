import { execFileSync } from 'node:child_process';
import { readFileSync, writeFileSync, mkdirSync } from 'node:fs';
import { fileURLToPath } from 'node:url';
import { dirname, resolve } from 'node:path';
import assert from 'node:assert/strict';

const root = resolve(dirname(fileURLToPath(import.meta.url)), '..');
const components = new Map();
const edges = new Map();
for (const manifest of ['Cargo.toml', 'apps/windows/src-tauri/Cargo.toml']) {
  const metadata = JSON.parse(execFileSync('cargo', ['metadata', '--format-version', '1', '--locked', '--manifest-path', resolve(root, manifest)], { maxBuffer: 32 * 1024 * 1024 }));
  const refs = new Map(metadata.packages.map(p => [p.id, `pkg:cargo/${p.name}@${p.version}`]));
  for (const p of metadata.packages) {
    const ref = refs.get(p.id);
    components.set(ref, { type: 'library', name: p.name, version: p.version, purl: ref, 'bom-ref': ref, ...(p.license ? { licenses: [{ expression: p.license }] } : {}) });
  }
  for (const node of metadata.resolve.nodes) {
    const ref = refs.get(node.id);
    const deps = edges.get(ref) ?? new Set();
    for (const dep of node.dependencies) deps.add(refs.get(dep));
    edges.set(ref, deps);
  }
}
const lock = JSON.parse(readFileSync(resolve(root, 'apps/windows/package-lock.json'), 'utf8'));
for (const [path, p] of Object.entries(lock.packages)) {
  if (!path || !p.version) continue;
  const name = path.slice(path.lastIndexOf('node_modules/') + 'node_modules/'.length);
  const ref = `pkg:npm/${name.replace('@', '%40')}@${p.version}`;
  components.set(ref, { type: 'library', name, version: p.version, purl: ref, 'bom-ref': ref, ...(p.license ? { licenses: [{ expression: p.license }] } : {}) });
}
const android = readFileSync(resolve(root, 'apps/android/app/gradle.lockfile'), 'utf8');
for (const line of android.split('\n')) {
  const match = /^([^#:=]+):([^:=]+):([^=]+)=/.exec(line);
  if (!match) continue;
  const [, group, name, version] = match;
  const ref = `pkg:maven/${group}/${name}@${version}`;
  components.set(ref, { type: 'library', group, name, version, purl: ref, 'bom-ref': ref });
}
for (const [ref, deps] of edges) {
  assert(components.has(ref));
  for (const dep of deps) assert(components.has(dep), `unresolved SBOM dependency ${dep}`);
}
assert(components.size > 0);
const bom = { bomFormat: 'CycloneDX', specVersion: '1.6', version: 1,
  components: [...components.values()].sort((a, b) => a.purl.localeCompare(b.purl)),
  dependencies: [...edges].map(([ref, deps]) => ({ ref, dependsOn: [...deps].sort() })).sort((a, b) => a.ref.localeCompare(b.ref)) };
const destination = resolve(root, process.argv[2] ?? 'artifacts/sbom.cdx.json');
mkdirSync(dirname(destination), { recursive: true });
writeFileSync(destination, JSON.stringify(bom, null, 2) + '\n');
console.log(`CycloneDX 1.6: ${components.size} components; ${edges.size} Rust dependency nodes. npm/Android inventories have no edge graph; Android licenses require separate POM review.`);
