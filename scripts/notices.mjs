// Writes THIRD-PARTY-NOTICES.txt: the licenses of everything in the installers, for all three systems.
// Usage: node scripts/notices.mjs     Needs cargo, pnpm and the installed interface packages.
import { execFileSync } from 'node:child_process';
import { readdirSync, readFileSync, statSync, writeFileSync } from 'node:fs';
import { dirname, join } from 'node:path';
import { fileURLToPath } from 'node:url';

const root = fileURLToPath(new URL('..', import.meta.url));
const run = (program, args, cwd = root) => JSON.parse(execFileSync(program, args, { cwd, maxBuffer: 1 << 28, encoding: 'utf8', stdio: ['ignore', 'pipe', 'inherit'] }));
const clean = (text) => text.replace(/^\uFEFF/, '').replace(/\r/g, '').split('\n').map((line) => line.trimEnd()).join('\n').trim();

/** License files at the top of a package, and one folder down. */
function files(folder, deeper = true) {
  return readdirSync(folder).sort().flatMap((name) => {
    const path = join(folder, name);
    if (statSync(path).isDirectory()) return deeper && name !== 'node_modules' ? files(path, false) : [];
    return /^(licen[cs]e|copying|copyright|notice|unlicense)/i.test(name) && !/\.(rs|py|m?js|ts|json|toml|c|h|cmake|html)$/i.test(name) ? [path] : [];
  });
}

const parts = []; // { name, license, url, texts }
const seen = new Set();
for (const target of ['x86_64-pc-windows-msvc', 'aarch64-apple-darwin', 'x86_64-unknown-linux-gnu']) {
  const data = run('cargo', ['metadata', '--format-version', '1', '--locked', '--filter-platform', target]);
  const nodes = new Map(data.resolve.nodes.map((node) => [node.id, node]));
  const packages = new Map(data.packages.map((p) => [p.id, p]));
  // What is only used by tests is left out. Build helpers stay, because some carry C code that ships.
  const queue = data.packages.filter((p) => p.name === 'zdr-note-taker').map((p) => p.id);
  const visited = new Set(queue);
  while (queue.length) {
    const id = queue.pop();
    const p = packages.get(id);
    const name = `${p.name} ${p.version}`;
    if (p.source && !seen.has(name)) {
      seen.add(name);
      parts.push({ name, license: p.license ?? 'see the text', url: p.repository ?? `https://crates.io/crates/${p.name}`, authors: p.authors, texts: files(dirname(p.manifest_path)).map((f) => clean(readFileSync(f, 'utf8'))) });
    }
    for (const dep of nodes.get(id).deps) {
      if (!visited.has(dep.pkg) && dep.dep_kinds.some((k) => k.kind !== 'dev')) {
        visited.add(dep.pkg);
        queue.push(dep.pkg);
      }
    }
  }
}
for (const list of Object.values(run('pnpm', ['licenses', 'list', '--prod', '--json'], join(root, 'frontend')))) {
  for (const p of list) {
    // Image and compiler programs for one system. They run during the build and are not shipped.
    if (/^@img\/|^@next\/swc-/.test(p.name)) continue;
    parts.push({ name: `${p.name} ${p.versions.join(', ')}`, license: p.license, url: p.homepage ?? `https://www.npmjs.com/package/${p.name}`, authors: p.author ? [p.author] : [], texts: p.paths.flatMap((f) => files(f)).map((f) => clean(readFileSync(f, 'utf8'))) });
  }
}
const order = (a, b) => (a < b ? -1 : a > b ? 1 : 0);
parts.sort((a, b) => order(a.name, b.name));

// Some packages name a license but come without its text, so the standard text stands in.
const MIT = `Permission is hereby granted, free of charge, to any person obtaining a copy of this software and associated documentation files (the "Software"), to deal in the Software without restriction, including without limitation the rights to use, copy, modify, merge, publish, distribute, sublicense, and/or sell copies of the Software, and to permit persons to whom the Software is furnished to do so, subject to the following conditions:

The above copyright notice and this permission notice shall be included in all copies or substantial portions of the Software.

THE SOFTWARE IS PROVIDED "AS IS", WITHOUT WARRANTY OF ANY KIND, EXPRESS OR IMPLIED, INCLUDING BUT NOT LIMITED TO THE WARRANTIES OF MERCHANTABILITY, FITNESS FOR A PARTICULAR PURPOSE AND NONINFRINGEMENT. IN NO EVENT SHALL THE AUTHORS OR COPYRIGHT HOLDERS BE LIABLE FOR ANY CLAIM, DAMAGES OR OTHER LIABILITY, WHETHER IN AN ACTION OF CONTRACT, TORT OR OTHERWISE, ARISING FROM, OUT OF OR IN CONNECTION WITH THE SOFTWARE OR THE USE OR OTHER DEALINGS IN THE SOFTWARE.`;
const find = (license, start) => parts.filter((p) => p.license === license).flatMap((p) => p.texts).find((t) => start.test(t));
const standard = {
  MIT,
  'MPL-2.0': find('MPL-2.0', /^Mozilla Public License Version 2\.0/),
  'Apache-2.0': parts.flatMap((p) => p.texts).find((t) => /^Apache License\s+Version 2\.0/.test(t) && t.includes('END OF TERMS')),
  'BSD-3-Clause': parts.flatMap((p) => p.texts).find((t) => /Redistribution and use/.test(t) && /Neither the name/.test(t)),
};
for (const p of parts.filter((p) => p.texts.length === 0)) {
  const id = ['MIT', 'Apache-2.0', 'MPL-2.0', 'BSD-3-Clause'].find((id) => p.license.includes(id));
  if (!id || !standard[id]) throw new Error(`No license text for ${p.name} (${p.license})`);
  p.texts = [standard[id]];
  p.stand = id;
}

const line = '='.repeat(80);
const texts = new Map(); // text -> names
for (const p of parts) for (const text of new Set(p.texts)) texts.set(text, [...(texts.get(text) ?? []), p.name]);

const engines = readdirSync(join(root, 'packaging/licenses')).sort().map((file) => `${line}\n${file.replace(/\.txt$/, '')}\n${line}\n\n${clean(readFileSync(join(root, 'packaging/licenses', file), 'utf8'))}`);
const out = `THIRD-PARTY NOTICES

ZDR Note Taker has its own license in LICENSE.txt. It includes the software below.
Made by scripts/notices.mjs. Part 1: the two engines. Part 2: list of packages. Part 3: their licenses.

Source code of the packages under the Mozilla Public License 2.0 is at the address next to each one.
None of them was changed.

The models are not in the installer. The app downloads them, under these licenses:
NVIDIA Parakeet TDT 0.6B v3 by NVIDIA, CC BY 4.0 (https://creativecommons.org/licenses/by/4.0/), converted to ONNX and reduced to 8-bit by others. https://huggingface.co/nvidia/parakeet-tdt-0.6b-v3
NVIDIA Nemotron 3 Diarization by NVIDIA, OpenMDW 1.1, converted to ONNX by altunenes. https://huggingface.co/nvidia/Nemotron-3-Diarization
pii-redactor-small by Horizon Labs, Apache 2.0. https://huggingface.co/Horizon-Labs/pii-redactor-small
Granite 4.2 3B by IBM, Apache 2.0. https://huggingface.co/ibm-granite/granite-4.2-3b-GGUF


PART 1: ENGINES

llama.cpp b13842 with the libraries inside it, and ONNX Runtime 1.28.3 with the libraries inside it.

${engines.join('\n\n')}


PART 2: PACKAGES

${parts.map((p) => `${p.name} | ${p.license} | ${p.url}${p.stand ? ` | came without a license file, so the standard ${p.stand} text is used${p.authors.length ? `. Authors: ${p.authors.join(', ')}` : ''}` : ''}`).join('\n')}


PART 3: LICENSES

${[...texts].map(([text, names]) => `${line}\n${names.join(', ')}\n${line}\n\n${text}`).join('\n\n')}
`;
writeFileSync(join(root, 'THIRD-PARTY-NOTICES.txt'), out);
console.log(`${parts.length} packages, ${texts.size} license texts, ${parts.filter((p) => p.stand).length} without their own.`);
