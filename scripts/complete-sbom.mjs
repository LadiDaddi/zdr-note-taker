// Adds what the Rust tool cannot see to a software bill of materials: the answering engine, the
// speech library and the models. Then asks OSV.dev whether the two libraries have known vulnerabilities.
// Usage: node scripts/complete-sbom.mjs <windows|macos|linux> <file>     or: --audit
import { readFileSync, writeFileSync } from 'node:fs';

const read = (path) => readFileSync(new URL(`../${path}`, import.meta.url), 'utf8');
const LLAMA = { tag: 'b13842', commit: '627e27c65c9c6aa9f737683cecba7d93dff4b99b' };
const ONNX = { tag: '1.28.3', commit: '0d68ff6b3b72b04aac578decd6c4c45d322bb962' };
const llama = read('frontend/src-tauri/build/llama.rs');
const onnx = read('frontend/src-tauri/build/onnxruntime.rs');
if (!llama.includes(`/${LLAMA.tag}"`) || !onnx.includes(`/v${ONNX.tag}"`)) {
  throw new Error('The engine versions in this file differ from the ones that are built in.');
}

if (process.argv[2] === '--audit') {
  let found = 0;
  for (const [name, { tag, commit }] of Object.entries({ 'llama.cpp': LLAMA, 'ONNX Runtime': ONNX })) {
    const reply = await fetch('https://api.osv.dev/v1/query', { method: 'POST', body: JSON.stringify({ commit }) });
    if (!reply.ok) throw new Error(`OSV.dev answered ${reply.status}`);
    const ids = ((await reply.json()).vulns ?? []).map((v) => v.id);
    console.log(`${name} ${tag} (${commit}): ${ids.length ? ids.join(', ') : 'no known vulnerabilities'}`);
    found += ids.length;
  }
  process.exit(found ? 1 : 0);
}

const [system, file] = process.argv.slice(2);
const target = { windows: 'x86_64-pc-windows-msvc', macos: 'aarch64-apple-darwin', linux: 'x86_64-unknown-linux-gnu' }[system];
const engine = llama.slice(llama.indexOf(`target: "${target}"`)).match(/archive: "([^"]+)"[\s\S]*?sha256: "([0-9a-f]{64})"/);
const component = (type, name, version, url, sha256, license) => ({
  type, name, version, 'bom-ref': `${name}@${version}`,
  ...(sha256 && { hashes: [{ alg: 'SHA-256', content: sha256 }] }),
  ...(license && { licenses: [{ license: { id: license } }] }),
  externalReferences: [{ type: 'distribution', url }],
});
const sbom = JSON.parse(readFileSync(file, 'utf8'));
sbom.components.push(
  component('application', 'llama.cpp', LLAMA.tag, `https://github.com/ggml-org/llama.cpp/releases/download/${LLAMA.tag}/${engine[1]}`, engine[2], 'MIT'),
  component('library', 'onnxruntime', ONNX.tag, `https://github.com/microsoft/onnxruntime/releases/tag/v${ONNX.tag}`, null, 'MIT'),
);
// The models are listed once, in SECURITY.md, with their checksums.
let source = '';
const rows = [...read('SECURITY.md').matchAll(/^\| `([^`]+)` \| `([0-9a-f]{64})` \| (.+) \|$/gm)];
if (rows.length !== 8) throw new Error(`Expected 8 models in SECURITY.md, found ${rows.length}`);
for (const [, name, sha256, where] of rows) {
  source = where.match(/\((https:[^)]+)\)/)?.[1] ?? source;
  sbom.components.push(component('machine-learning-model', name, sha256.slice(0, 12), source, sha256));
}
writeFileSync(file, JSON.stringify(sbom, null, 2));
