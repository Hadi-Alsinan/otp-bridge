'use strict';

// The Windows app (windows/) is written in Rust, but it works with the
// companion's files and the folders the companion uses. These checks keep the
// two in step on every system; the app itself is built and run on Windows by
// the "Windows app" job in .github/workflows/ci.yml.

const test = require('node:test');
const assert = require('node:assert/strict');
const fs = require('node:fs');
const os = require('node:os');
const path = require('node:path');
const zlib = require('node:zlib');
const { parseArgs } = require('../companion/lib/main');
const { createAutostart } = require('../companion/lib/autostart');
const { defaultConfigDir } = require('../companion/lib/config');
const { pack } = require('../scripts/make-windows-app');

const windows = path.join(__dirname, '..', 'windows');
const source = (file) => fs.readFileSync(path.join(windows, 'src', ...file.split('/')), 'utf8');
// Joined into one line, so a call split over several lines reads as one.
const installer = source('installer.rs').replace(/\s*\n\s*/g, '');

test('the app uses the same settings folder and login item as the companion', () => {
  const env = { APPDATA: 'C:\\Users\\Sam\\AppData\\Roaming' };
  const settings = defaultConfigDir(env, 'win32', 'C:\\Users\\Sam');
  assert.equal(path.win32.relative(env.APPDATA, settings), 'otp-bridge');
  assert.ok(installer.includes('appdata.join("otp-bridge")'), 'installer.rs should keep its settings in %APPDATA%\\otp-bridge');
  assert.ok(installer.includes('env("OTP_BRIDGE_HOME")'), 'installer.rs should honour OTP_BRIDGE_HOME as the companion does');

  const { paths } = createAutostart({ platform: 'win32', env, configDir: settings, appRoot: 'C:\\elsewhere', home: 'C:\\Users\\Sam', exec() {} });
  const startup = path.win32.relative(env.APPDATA, path.win32.dirname(paths.hiddenLauncher));
  const parts = startup.split('\\').map((part) => `.join("${part}")`).join('');
  assert.ok(installer.includes(`appdata${parts}`), `installer.rs should find the Startup folder at %APPDATA%\\${startup}`);
  assert.ok(installer.includes(`"${path.win32.basename(paths.hiddenLauncher)}"`), 'installer.rs should run the launcher autostart on writes');
  assert.ok(installer.includes(`"${path.win32.basename(paths.visibleLauncher)}"`), 'installer.rs should know the visible launcher too');
  assert.equal(path.win32.relative(settings, paths.installDir), 'app');
  assert.ok(installer.includes('self.settings.join("app")'), 'installer.rs should read the installed version from the folder start at login copies into');
});

test('the app opens the dashboard in the chosen browser with an option the companion has', () => {
  const [, option] = /args\.extend\(\["(--[a-z]+)"\.as_ref\(\)/.exec(installer);
  assert.equal(parseArgs(['open', option, 'C:\\chrome.exe']).browser, 'C:\\chrome.exe');
});

test('the app has the version in package.json', () => {
  const { version } = JSON.parse(fs.readFileSync(path.join(__dirname, '..', 'package.json'), 'utf8'));
  const cargo = fs.readFileSync(path.join(windows, 'Cargo.toml'), 'utf8');
  assert.match(cargo, new RegExp(`^version = "${version.replace(/\./g, '\\.')}"$`, 'm'));
});

test('the app never asks to run as administrator', () => {
  const manifest = fs.readFileSync(path.join(windows, 'app.manifest'), 'utf8');
  assert.match(manifest, /<requestedExecutionLevel level="asInvoker"/);
  assert.match(fs.readFileSync(path.join(windows, 'build.rs'), 'utf8'), /set_manifest_file\("app\.manifest"\)/);
});

test('every sound the window plays is in mac/Sounds', () => {
  const sounds = [...source('sound.rs').matchAll(/include_bytes!\("\.\.\/\.\.\/mac\/Sounds\/(\w+)\.wav"\)/g)].map((m) => m[1]);
  assert.deepEqual(sounds, ['intro', 'tick', 'success']);
  for (const sound of sounds) assert.ok(fs.existsSync(path.join(windows, '..', 'mac', 'Sounds', `${sound}.wav`)));
});

test('what the window borrows from Shelf keeps its MIT notice, in the source and in the app', () => {
  const notice = fs.readFileSync(path.join(windows, 'THIRD-PARTY-NOTICES.md'), 'utf8');
  assert.match(notice, /Copyright \(c\) 2026 Turki Faisal/);
  assert.match(notice, /Permission is hereby granted, free of charge/);
  const build = fs.readFileSync(path.join(__dirname, '..', 'scripts', 'make-windows-app.js'), 'utf8');
  assert.match(build, /THIRD-PARTY-NOTICES\.md/, 'the build should put the notice into the app');
  for (const file of ['guide/paint.rs', 'guide/view.rs', 'sound.rs']) {
    assert.match(source(file), /Shelf/, `${file} should say what it adapts from Shelf`);
  }
});

test('the build packs files the way the app unpacks them', () => {
  const folder = fs.mkdtempSync(path.join(os.tmpdir(), 'otp-bridge-pack-'));
  try {
    fs.mkdirSync(path.join(folder, 'otp-bridge', 'companion'), { recursive: true });
    fs.writeFileSync(path.join(folder, 'node.exe'), Buffer.from([0x4d, 0x5a, 0, 1]));
    fs.writeFileSync(path.join(folder, 'otp-bridge', 'companion', 'cli.js'), "'use strict';\n");
    fs.writeFileSync(path.join(folder, 'Node.js licence.txt'), 'é');

    // The format, as windows/src/payload.rs reads it.
    const data = zlib.gunzipSync(pack(folder));
    assert.equal(data.subarray(0, 5).toString('latin1'), 'OTPB\x01');
    const files = {};
    let at = 5;
    for (;;) {
      const length = data.readUInt32LE(at);
      at += 4;
      if (length === 0) break;
      const name = data.subarray(at, at + length).toString('utf8');
      at += length;
      const size = Number(data.readBigUInt64LE(at));
      at += 8;
      files[name] = data.subarray(at, at + size);
      at += size;
    }
    assert.equal(at, data.length, 'nothing after the end');
    assert.deepEqual(Object.keys(files), ['Node.js licence.txt', 'node.exe', 'otp-bridge/companion/cli.js']);
    assert.deepEqual([...files['node.exe']], [0x4d, 0x5a, 0, 1]);
    assert.equal(files['otp-bridge/companion/cli.js'].toString(), "'use strict';\n");
    assert.equal(files['Node.js licence.txt'].toString(), 'é');
    assert.match(source('payload.rs'), /MAGIC: &\[u8; 5\] = b"OTPB\\x01"/);
  } finally {
    fs.rmSync(folder, { recursive: true, force: true });
  }
});
