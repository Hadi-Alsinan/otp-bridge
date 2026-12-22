'use strict';

/*
 * Builds the Mac app, "OTP Bridge.app", and a zip of it to attach to a
 * release. The app brings its own Node.js and installs OTP Bridge with one
 * click; mac/Sources/Installer.swift says what it does.
 *
 *   npm run mac-app                  build, sign and, with a Developer ID, notarize
 *   npm run mac-app -- --no-notarize build and sign only
 *
 * Needs a Mac with Xcode. Everything is written to mac/build.
 *
 * Signing. With a "Developer ID Application" certificate in the keychain the
 * app is signed with it; set OTP_BRIDGE_SIGNING_IDENTITY to choose one when
 * there are several. Without one the app gets an ad-hoc signature: other Macs
 * open it only after "Open Anyway" in System Settings, Privacy & Security.
 *
 * Notarizing. Apple has to check a Developer ID app before other Macs open it
 * without a warning. Store an app-specific password for your Apple Account
 * once, under the name "otp-bridge" (or set OTP_BRIDGE_NOTARY_PROFILE):
 *
 *   xcrun notarytool store-credentials otp-bridge --apple-id <your Apple Account> --team-id <team ID>
 */

const crypto = require('node:crypto');
const fs = require('node:fs');
const path = require('node:path');
const { execFileSync, spawnSync } = require('node:child_process');
const { INSTALL_ITEMS } = require('../companion/lib/autostart');

// The Node.js that goes into the app. The checksums are from
// https://nodejs.org/dist/v24.24.0/SHASUMS256.txt; a download that does not
// match them is refused.
const NODE_VERSION = '24.24.0';
const NODE_SHA256 = {
  arm64: 'a729e07b7a04780eaf657544ab0a6d6c25a64a06f835cbc4caf50d9fe4126e14',
  x64: '584e8ea7a28ae61bd74d550c23883026b6febf7c0def35588a0ff62128875272',
};
// The oldest macOS that this Node.js runs on.
const MINIMUM_MACOS = '13.5';

const root = path.resolve(__dirname, '..');
const macDir = path.join(root, 'mac');
const buildDir = path.join(macDir, 'build');
const cacheDir = path.join(buildDir, 'cache');
const appDir = path.join(buildDir, 'OTP Bridge.app');
const contents = path.join(appDir, 'Contents');

function run(command, args, options = {}) {
  return execFileSync(command, args, { encoding: 'utf8', stdio: ['ignore', 'pipe', 'pipe'], ...options });
}

function sha256(file) {
  return crypto.createHash('sha256').update(fs.readFileSync(file)).digest('hex');
}

/** Downloads Node.js for one kind of processor and returns its folder. */
async function fetchNode(arch) {
  const name = `node-v${NODE_VERSION}-darwin-${arch}`;
  const archive = path.join(cacheDir, `${name}.tar.gz`);
  if (!fs.existsSync(archive) || sha256(archive) !== NODE_SHA256[arch]) {
    const url = `https://nodejs.org/dist/v${NODE_VERSION}/${name}.tar.gz`;
    console.log(`Downloading ${url}`);
    const response = await fetch(url);
    if (!response.ok) throw new Error(`${url} answered ${response.status}`);
    fs.writeFileSync(archive, Buffer.from(await response.arrayBuffer()));
    const actual = sha256(archive);
    if (actual !== NODE_SHA256[arch]) {
      fs.rmSync(archive);
      throw new Error(`${name}.tar.gz does not match its checksum (got ${actual}).`);
    }
  }
  run('tar', ['-xzf', archive, '-C', cacheDir, `${name}/bin/node`, `${name}/LICENSE`]);
  return path.join(cacheDir, name);
}

function signingIdentity() {
  if (process.env.OTP_BRIDGE_SIGNING_IDENTITY) return process.env.OTP_BRIDGE_SIGNING_IDENTITY;
  const found = run('security', ['find-identity', '-v', '-p', 'codesigning']);
  const ids = [...new Set([...found.matchAll(/"(Developer ID Application: [^"]+)"/g)].map((m) => m[1]))];
  if (ids.length > 1) {
    throw new Error(`There is more than one Developer ID certificate:\n  ${ids.join('\n  ')}\n`
      + 'Choose one with OTP_BRIDGE_SIGNING_IDENTITY.');
  }
  return ids[0] || '-';
}

function sign(target, identity, entitlements) {
  const args = ['--force', '--options', 'runtime', '--sign', identity];
  args.push(identity === '-' ? '--timestamp=none' : '--timestamp');
  if (entitlements) args.push('--entitlements', entitlements);
  run('codesign', [...args, target]);
}

function zip(zipPath) {
  fs.rmSync(zipPath, { force: true });
  run('ditto', ['-c', '-k', '--sequesterRsrc', '--keepParent', appDir, zipPath]);
}

function notarize(zipPath) {
  const profile = process.env.OTP_BRIDGE_NOTARY_PROFILE || 'otp-bridge';
  console.log(`Sending the app to Apple to be notarized (profile "${profile}"). This takes a few minutes.`);
  let result;
  try {
    result = run('xcrun', ['notarytool', 'submit', zipPath, '--keychain-profile', profile, '--wait']);
  } catch (err) {
    throw new Error(`Notarizing did not work: ${String(err.stderr || err.message).trim()}\n`
      + 'Store the password first, as the note at the top of scripts/make-mac-app.js says, '
      + 'or build with --no-notarize.');
  }
  if (!/status: Accepted/.test(result)) {
    const id = (result.match(/id: ([0-9a-f-]{36})/) || [])[1];
    throw new Error(`Apple did not accept the app.\n${result.trim()}\n`
      + (id ? `See why with: xcrun notarytool log ${id} --keychain-profile ${profile}` : ''));
  }
  run('xcrun', ['stapler', 'staple', appDir]);
}

async function main() {
  if (process.platform !== 'darwin') throw new Error('The Mac app can only be built on a Mac.');
  const version = JSON.parse(fs.readFileSync(path.join(root, 'package.json'), 'utf8')).version;
  const notarizing = !process.argv.includes('--no-notarize');
  fs.mkdirSync(cacheDir, { recursive: true });
  fs.rmSync(appDir, { recursive: true, force: true });
  for (const folder of ['MacOS', 'Helpers', 'Resources']) fs.mkdirSync(path.join(contents, folder), { recursive: true });

  // The app's description, with this version.
  const plist = fs.readFileSync(path.join(macDir, 'Info.plist'), 'utf8')
    .replace(/__VERSION__/g, version).replace(/__MINIMUM_MACOS__/g, MINIMUM_MACOS);
  fs.writeFileSync(path.join(contents, 'Info.plist'), plist);

  // The window, for both kinds of Mac processor.
  console.log('Compiling the app');
  const sources = fs.readdirSync(path.join(macDir, 'Sources')).filter((f) => f.endsWith('.swift'))
    .map((f) => path.join(macDir, 'Sources', f));
  const slices = [];
  for (const arch of ['arm64', 'x86_64']) {
    const out = path.join(buildDir, `OTP Bridge-${arch}`);
    run('xcrun', ['swiftc', '-O', '-swift-version', '5', '-target', `${arch}-apple-macos${MINIMUM_MACOS}`,
      '-o', out, ...sources]);
    slices.push(out);
  }
  run('lipo', ['-create', ...slices, '-output', path.join(contents, 'MacOS', 'OTP Bridge')]);
  for (const slice of slices) fs.rmSync(slice);

  // Node.js, for both kinds of processor, and its licence.
  const nodes = [await fetchNode('arm64'), await fetchNode('x64')];
  run('lipo', ['-create', ...nodes.map((n) => path.join(n, 'bin', 'node')), '-output', path.join(contents, 'Helpers', 'node')]);
  fs.copyFileSync(path.join(nodes[0], 'LICENSE'), path.join(contents, 'Resources', 'Node.js licence.txt'));

  // OTP Bridge itself: the same files that start at login copies.
  const bundled = path.join(contents, 'Resources', 'otp-bridge');
  for (const item of [...INSTALL_ITEMS, 'LICENSE']) {
    fs.cpSync(path.join(root, item), path.join(bundled, item), {
      recursive: true,
      filter: (source) => path.basename(source) !== '.DS_Store',
    });
  }
  fs.copyFileSync(path.join(macDir, 'AppIcon.icns'), path.join(contents, 'Resources', 'AppIcon.icns'));
  // The window's sounds, and the notice for what it borrows from Shelf.
  fs.cpSync(path.join(macDir, 'Sounds'), path.join(contents, 'Resources', 'Sounds'), { recursive: true });
  fs.copyFileSync(path.join(macDir, 'THIRD-PARTY-NOTICES.md'), path.join(contents, 'Resources', 'Third-party notices.txt'));

  const identity = signingIdentity();
  console.log(identity === '-' ? 'Signing for this Mac only (no Developer ID certificate found)' : `Signing with ${identity}`);
  sign(path.join(contents, 'Helpers', 'node'), identity, path.join(macDir, 'node.entitlements'));
  sign(appDir, identity);
  run('codesign', ['--verify', '--deep', '--strict', appDir]);

  const zipPath = path.join(buildDir, `OTP-Bridge-${version}-mac.zip`);
  zip(zipPath);
  let notarized = false;
  if (identity !== '-' && notarizing) {
    notarize(zipPath);
    zip(zipPath);   // again, now with Apple's ticket stapled to the app
    notarized = true;
  }

  const megabytes = (fs.statSync(zipPath).size / 1024 / 1024).toFixed(0);
  console.log('');
  console.log(`Built ${appDir}`);
  console.log(`  and ${zipPath} (${megabytes} MB)`);
  console.log(`  OTP Bridge ${version}, Node.js ${NODE_VERSION}, macOS ${MINIMUM_MACOS} or newer, Apple silicon and Intel`);
  if (identity === '-') {
    console.log('  Ad-hoc signature: other Macs open it only after "Open Anyway" in Privacy & Security.');
  } else if (!notarized) {
    console.log('  Signed, not notarized: other Macs will warn before opening it. Not for a release.');
  } else {
    const verdict = spawnSync('spctl', ['--assess', '--type', 'execute', '-vv', appDir], { encoding: 'utf8' });
    console.log(`  Signed and notarized. macOS says: ${`${verdict.stderr}${verdict.stdout}`.trim().replace(/\n/g, '; ')}`);
  }
}

main().catch((err) => {
  console.error(err.stderr ? `${err.message}\n${err.stderr}` : err.message);
  process.exitCode = 1;
});
