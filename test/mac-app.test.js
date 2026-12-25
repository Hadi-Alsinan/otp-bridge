'use strict';

// The Mac app (mac/) is written in Swift, but it works with the companion's
// files and the folders the companion uses. These checks keep the two in step
// on every system; the app itself is built and run on Macs by the "Mac app"
// jobs in .github/workflows/ci.yml.

const test = require('node:test');
const assert = require('node:assert/strict');
const fs = require('node:fs');
const os = require('node:os');
const path = require('node:path');
const { execFileSync } = require('node:child_process');
const { parseArgs } = require('../companion/lib/main');
const { LABEL, createAutostart } = require('../companion/lib/autostart');
const { defaultConfigDir } = require('../companion/lib/config');

const mac = path.join(__dirname, '..', 'mac');
const installer = fs.readFileSync(path.join(mac, 'Sources', 'Installer.swift'), 'utf8');

test('the app looks for the same login item and settings folder as the companion', () => {
  const home = '/Users/sam';
  const settings = defaultConfigDir({}, 'darwin', home);
  // On Windows, path.join writes the Mac's paths with backslashes; Swift has forward slashes.
  const underHome = path.relative(home, settings).split(path.sep).join('/');
  assert.ok(installer.includes(`"${underHome}"`), `Installer.swift should use ${underHome} for the settings folder`);
  assert.ok(installer.includes('environment["OTP_BRIDGE_HOME"]'), 'Installer.swift should honour OTP_BRIDGE_HOME as the companion does');
  assert.ok(installer.includes(`"Library/LaunchAgents/${LABEL}.plist"`), `Installer.swift should look for ${LABEL}.plist`);

  const { paths } = createAutostart({ platform: 'darwin', configDir: settings, appRoot: '/elsewhere', home, uid: 501, exec() {} });
  assert.equal(path.relative(settings, paths.installDir), 'app');
  assert.ok(installer.includes('settings.appendingPathComponent("app", isDirectory: true)'),
    'Installer.swift should read the installed version from the folder start at login copies into');
});

test('the app opens the dashboard in the chosen browser with an option the companion has', () => {
  const [, option] = /\["(--[a-z]+)", \$0\.app\.path\]/.exec(installer);
  assert.equal(parseArgs(['open', option, '/Applications/Arc.app']).browser, '/Applications/Arc.app');
});

test('the app offers the browsers the extension works in, the default one first', (t) => {
  if (process.platform !== 'darwin') {
    t.skip('Swift for the Mac is only on a Mac');
    return;
  }
  const dir = fs.mkdtempSync(path.join(os.tmpdir(), 'otp-bridge-browsers-'));
  t.after(() => fs.rmSync(dir, { recursive: true, force: true }));
  // [identifier, name, whether its files say it is built on Chromium]
  const found = [
    ['org.mozilla.firefox', 'Firefox', false],
    ['com.vivaldi.Vivaldi', 'Vivaldi', false],
    ['com.google.Chrome.canary', 'Google Chrome Canary', false],
    ['com.google.Chrome', 'Google Chrome', true],
    ['com.google.Chrome', 'Google Chrome', true],
    ['company.thebrowser.Browser', 'Arc', false],
    ['com.example.newcomer', 'Newcomer', true],
    ['com.apple.Safari', 'Safari', false],
    ['com.google.chrome.for.testing', 'Google Chrome for Testing', true],
  ];
  fs.writeFileSync(path.join(dir, 'main.swift'), `import Foundation
let found: [Browsers.Found] = [${found.map(([id, name, chromium]) => `
  .init(id: "${id}", name: "${name}", app: URL(fileURLWithPath: "/Applications/${name}.app"), chromium: ${chromium})`).join(',')}
]
for standard in ["com.vivaldi.Vivaldi", "com.apple.Safari", "org.mozilla.firefox"] {
  print(Browsers.choices(from: found, defaultID: standard).map { $0.name + ($0.note == nil ? "" : "*") }.joined(separator: ", "))
}
`);
  const program = path.join(dir, 'choices');
  execFileSync('xcrun', ['swiftc', '-swift-version', '5', '-o', program, path.join(dir, 'main.swift'), path.join(mac, 'Sources', 'Browsers.swift')]);
  // A star marks a browser with something to say about it: it is the default one, or it is Firefox.
  assert.deepEqual(execFileSync(program, { encoding: 'utf8' }).trim().split('\n'), [
    'Vivaldi*, Arc, Google Chrome, Google Chrome Canary, Newcomer, Firefox*',
    'Arc, Google Chrome, Google Chrome Canary, Newcomer, Vivaldi, Firefox*',
    'Arc, Google Chrome, Google Chrome Canary, Newcomer, Vivaldi, Firefox*',
  ]);
});

test('the bundled Node.js asks only for what Apple notarizes', () => {
  const entitlements = fs.readFileSync(path.join(mac, 'node.entitlements'), 'utf8');
  assert.match(entitlements, /com\.apple\.security\.cs\.allow-jit/);
  assert.doesNotMatch(entitlements, /get-task-allow/, 'notarization refuses an app that can be debugged');
});

test('the app description gets its version and oldest macOS from the build', () => {
  const plist = fs.readFileSync(path.join(mac, 'Info.plist'), 'utf8');
  assert.equal((plist.match(/__VERSION__/g) || []).length, 2);
  assert.match(plist, /<key>LSMinimumSystemVersion<\/key>\s*<string>__MINIMUM_MACOS__<\/string>/);
  assert.match(plist, /<key>CFBundleExecutable<\/key>\s*<string>OTP Bridge<\/string>/);
});

test('every sound the window plays is in mac/Sounds', () => {
  const player = fs.readFileSync(path.join(mac, 'Sources', 'GuideSound.swift'), 'utf8');
  const sounds = [...player.matchAll(/^\s*case (\w+)\b/gm)].map((m) => m[1]);
  assert.deepEqual(sounds, ['intro', 'tick', 'success']);
  for (const sound of sounds) assert.ok(fs.existsSync(path.join(mac, 'Sounds', `${sound}.wav`)), `${sound}.wav is missing`);
});

test('what the window borrows from Shelf keeps its MIT notice, in the source and in the app', () => {
  const notice = fs.readFileSync(path.join(mac, 'THIRD-PARTY-NOTICES.md'), 'utf8');
  assert.match(notice, /Copyright \(c\) 2026 Turki Faisal/);
  assert.match(notice, /Permission is hereby granted, free of charge/);
  const build = fs.readFileSync(path.join(__dirname, '..', 'scripts', 'make-mac-app.js'), 'utf8');
  assert.match(build, /THIRD-PARTY-NOTICES\.md/, 'the build should copy the notice into the app');
  for (const file of ['GuideEffects.swift', 'GuideSound.swift', 'GuideView.swift', 'AppDelegate.swift']) {
    assert.match(fs.readFileSync(path.join(mac, 'Sources', file), 'utf8'), /Shelf.*MIT/, `${file} should say what it adapts from Shelf`);
  }
});
