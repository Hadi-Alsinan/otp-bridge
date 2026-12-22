'use strict';

/*
 * Builds the Windows app: one file to download, OTP-Bridge-<version>-windows.exe.
 * It brings its own Node.js and installs OTP Bridge with one click;
 * windows/src/installer.rs says what it does.
 *
 *   npm run windows-app
 *
 * Needs Windows with Rust (rustup's MSVC toolchain) and Visual Studio's C++
 * build tools. Everything is written to windows/build.
 *
 * The file is not signed. Windows' SmartScreen therefore warns before it
 * opens it for the first time ("More info", then "Run anyway").
 */

const crypto = require('node:crypto');
const fs = require('node:fs');
const path = require('node:path');
const zlib = require('node:zlib');
const { execFileSync } = require('node:child_process');
const { INSTALL_ITEMS } = require('../companion/lib/autostart');

// The Node.js that goes into the app, for 64-bit Intel and AMD processors
// (Windows on Arm runs it too). The checksum is from
// https://nodejs.org/dist/v24.24.0/SHASUMS256.txt; a download that does not
// match it is refused.
const NODE_VERSION = '24.24.0';
const NODE_SHA256 = '97cde0e6f2bfc44422cdb37ea507ca06f257b8bd70852ee532d44684e46561fc';
const TARGET = 'x86_64-pc-windows-msvc';

const root = path.resolve(__dirname, '..');
const windowsDir = path.join(root, 'windows');
const buildDir = path.join(windowsDir, 'build');
const cacheDir = path.join(buildDir, 'cache');
const payloadDir = path.join(buildDir, 'payload');
const payloadFile = path.join(buildDir, 'payload.gz');

function run(command, args, options = {}) {
  return execFileSync(command, args, { encoding: 'utf8', stdio: ['ignore', 'pipe', 'inherit'], maxBuffer: 64 * 1024 * 1024, ...options });
}

function sha256(file) {
  return crypto.createHash('sha256').update(fs.readFileSync(file)).digest('hex');
}

/** Downloads Node.js for Windows and returns the folder with node.exe and its licence. */
async function fetchNode() {
  const name = `node-v${NODE_VERSION}-win-x64`;
  const archive = path.join(cacheDir, `${name}.zip`);
  if (!fs.existsSync(archive) || sha256(archive) !== NODE_SHA256) {
    const url = `https://nodejs.org/dist/v${NODE_VERSION}/${name}.zip`;
    console.log(`Downloading ${url}`);
    const response = await fetch(url);
    if (!response.ok) throw new Error(`${url} answered ${response.status}`);
    fs.writeFileSync(archive, Buffer.from(await response.arrayBuffer()));
    const actual = sha256(archive);
    if (actual !== NODE_SHA256) {
      fs.rmSync(archive);
      throw new Error(`${name}.zip does not match its checksum (got ${actual}).`);
    }
  }
  // Windows' own tar reads zip files (another tar earlier on the PATH may not).
  const tar = process.platform === 'win32' ? path.join(process.env.SystemRoot || 'C:\\Windows', 'System32', 'tar.exe') : 'tar';
  run(tar, ['-xf', archive, '-C', cacheDir, `${name}/node.exe`, `${name}/LICENSE`]);
  return path.join(cacheDir, name);
}

const MIT_LICENSE = `MIT License

Permission is hereby granted, free of charge, to any person obtaining a copy
of this software and associated documentation files (the "Software"), to deal
in the Software without restriction, including without limitation the rights
to use, copy, modify, merge, publish, distribute, sublicense, and/or sell
copies of the Software, and to permit persons to whom the Software is
furnished to do so, subject to the following conditions:

The above copyright notice and this permission notice shall be included in all
copies or substantial portions of the Software.

THE SOFTWARE IS PROVIDED "AS IS", WITHOUT WARRANTY OF ANY KIND, EXPRESS OR
IMPLIED, INCLUDING BUT NOT LIMITED TO THE WARRANTIES OF MERCHANTABILITY,
FITNESS FOR A PARTICULAR PURPOSE AND NONINFRINGEMENT. IN NO EVENT SHALL THE
AUTHORS OR COPYRIGHT HOLDERS BE LIABLE FOR ANY CLAIM, DAMAGES OR OTHER
LIABILITY, WHETHER IN AN ACTION OF CONTRACT, TORT OR OTHERWISE, ARISING FROM,
OUT OF OR IN CONNECTION WITH THE SOFTWARE OR THE USE OR OTHER DEALINGS IN THE
SOFTWARE.`;

/**
 * The licences of the Rust libraries built into the app, which their
 * licences ask to be passed on with it: each library's name, version and
 * licence, then each licence text once, with the libraries it belongs to.
 */
function rustNotices() {
  const manifest = path.join(windowsDir, 'Cargo.toml');
  run('cargo', ['fetch', '--locked', '--manifest-path', manifest, '--target', TARGET]);
  const meta = JSON.parse(run('cargo', ['metadata', '--format-version', '1', '--locked', '--manifest-path', manifest,
    '--filter-platform', TARGET]));
  const packages = new Map(meta.packages.map((p) => [p.id, p]));
  const nodes = new Map(meta.resolve.nodes.map((n) => [n.id, n]));
  // What the app is built from: its dependencies, theirs and so on, but not
  // what only builds it or tests it.
  const shipped = new Set();
  const queue = [meta.resolve.root];
  while (queue.length) {
    const id = queue.pop();
    for (const dep of nodes.get(id).deps) {
      if (shipped.has(dep.pkg) || !dep.dep_kinds.some((k) => k.kind === null)) continue;
      shipped.add(dep.pkg);
      queue.push(dep.pkg);
    }
  }
  const list = [...shipped].map((id) => packages.get(id)).sort((a, b) => a.name.localeCompare(b.name) || a.version.localeCompare(b.version));
  const texts = new Map();   // licence text → the libraries with it
  const lines = [];
  const bare = [];           // published without a licence file
  for (const p of list) {
    const folder = path.dirname(p.manifest_path);
    const files = fs.readdirSync(folder).sort()
      .filter((file) => /^(licen[cs]e|copying|notice)/i.test(file) && fs.statSync(path.join(folder, file)).isFile());
    for (const file of files) {
      const text = fs.readFileSync(path.join(folder, file), 'utf8').replace(/\r\n/g, '\n').trim();
      if (!texts.has(text)) texts.set(text, []);
      texts.get(text).push(`${p.name} ${p.version}`);
    }
    if (files.length === 0) bare.push(`${p.name} ${p.version}`);
    const authors = files.length === 0 && p.authors.length ? `; copyright ${p.authors.join(', ')}` : '';
    lines.push(`${p.name} ${p.version}: ${p.license || p.license_file || 'licence not stated'}${authors}${p.repository ? `, ${p.repository}` : ''}`);
  }
  const rule = '-'.repeat(72);
  return [
    `Rust libraries built into the app (${list.length})`,
    rule,
    ...lines,
    '',
    'Their licence texts',
    rule,
    ...[...texts].map(([text, names]) => `For ${names.join(', ')}:\n\n${text}\n\n${rule}`),
    ...(bare.length ? [`For ${bare.join(', ')}, which were published without a licence file: the MIT License below, `
      + 'with the copyright holders listed above, and, for those under Apache-2.0, the Apache License 2.0 given above.'
      + `\n\n${MIT_LICENSE}\n\n${rule}`] : []),
  ].join('\n');
}

/** Copies what goes into the app into windows/build/payload. */
function stage(nodeFolder) {
  fs.rmSync(payloadDir, { recursive: true, force: true });
  fs.mkdirSync(payloadDir, { recursive: true });
  fs.copyFileSync(path.join(nodeFolder, 'node.exe'), path.join(payloadDir, 'node.exe'));
  fs.copyFileSync(path.join(nodeFolder, 'LICENSE'), path.join(payloadDir, 'Node.js licence.txt'));
  // OTP Bridge itself: the same files that start at login copies.
  for (const item of [...INSTALL_ITEMS, 'LICENSE']) {
    fs.cpSync(path.join(root, item), path.join(payloadDir, 'otp-bridge', item), {
      recursive: true,
      filter: (source) => !['.DS_Store', 'Thumbs.db'].includes(path.basename(source)),
    });
  }
  const notices = fs.readFileSync(path.join(windowsDir, 'THIRD-PARTY-NOTICES.md'), 'utf8');
  fs.writeFileSync(path.join(payloadDir, 'Third-party notices.txt'), `${notices.trim()}\n\n\n${rustNotices()}\n`.replace(/\n/g, '\r\n'));
}

/** Every file under `folder`, as paths with "/" between folders, in a fixed order. */
function filesIn(folder, prefix = '') {
  const found = [];
  for (const entry of fs.readdirSync(folder, { withFileTypes: true }).sort((a, b) => (a.name < b.name ? -1 : 1))) {
    const name = prefix ? `${prefix}/${entry.name}` : entry.name;
    if (entry.isDirectory()) found.push(...filesIn(path.join(folder, entry.name), name));
    else found.push(name);
  }
  return found;
}

/**
 * Packs a folder in the format windows/src/payload.rs unpacks: gzip around
 * "OTPB" 1, then for each file its path's length (u32), its path, its
 * contents' length (u64) and its contents, then a path length of 0.
 */
function pack(folder) {
  const parts = [Buffer.from('OTPB\x01', 'latin1')];
  for (const name of filesIn(folder)) {
    const nameBytes = Buffer.from(name, 'utf8');
    const contents = fs.readFileSync(path.join(folder, ...name.split('/')));
    const head = Buffer.alloc(4 + nameBytes.length + 8);
    head.writeUInt32LE(nameBytes.length, 0);
    nameBytes.copy(head, 4);
    head.writeBigUInt64LE(BigInt(contents.length), 4 + nameBytes.length);
    parts.push(head, contents);
  }
  parts.push(Buffer.alloc(4));
  return zlib.gzipSync(Buffer.concat(parts), { level: 9 });
}

async function main() {
  if (process.platform !== 'win32') throw new Error('The Windows app can only be built on Windows.');
  const version = JSON.parse(fs.readFileSync(path.join(root, 'package.json'), 'utf8')).version;
  fs.mkdirSync(cacheDir, { recursive: true });

  stage(await fetchNode());
  console.log('Packing Node.js and OTP Bridge');
  fs.writeFileSync(payloadFile, pack(payloadDir));

  console.log('Compiling the app');
  run('cargo', ['build', '--release', '--locked', '--target', TARGET], {
    cwd: windowsDir,   // so that windows/.cargo/config.toml applies
    stdio: ['ignore', 'inherit', 'inherit'],
    env: { ...process.env, OTP_BRIDGE_PAYLOAD_FILE: payloadFile },
  });
  const exe = path.join(buildDir, `OTP-Bridge-${version}-windows.exe`);
  fs.copyFileSync(path.join(windowsDir, 'target', TARGET, 'release', 'otp-bridge-windows.exe'), exe);

  const megabytes = (fs.statSync(exe).size / 1024 / 1024).toFixed(0);
  console.log('');
  console.log(`Built ${exe} (${megabytes} MB)`);
  console.log(`  OTP Bridge ${version}, Node.js ${NODE_VERSION}, Windows 10 or 11 (64-bit)`);
  console.log('  Not signed: SmartScreen warns before opening it the first time.');
}

if (require.main === module) {
  main().catch((err) => {
    console.error(err.stderr ? `${err.message}\n${err.stderr}` : err.message);
    process.exitCode = 1;
  });
}

module.exports = { pack, filesIn, rustNotices, NODE_VERSION };
