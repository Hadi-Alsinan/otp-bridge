'use strict';

/*
 * Renders companion/web/icon.svg into the PNG sizes the browser extension
 * needs, and on a Mac also into mac/AppIcon.icns for the Mac app. Run with
 * `npm run icons` after changing the SVG (needs Playwright).
 */
const fs = require('node:fs');
const os = require('node:os');
const path = require('node:path');
const { execFileSync } = require('node:child_process');
const { chromium } = require('playwright');

const root = path.resolve(__dirname, '..');
const svg = fs.readFileSync(path.join(root, 'companion', 'web', 'icon.svg'), 'utf8');
const outDir = path.join(root, 'extension', 'icons');

// A Mac app icon leaves a margin around its rounded square (100 of 1024
// points on each side) and casts a soft shadow, like the icons beside it.
async function renderMacIcon(browser, size, file) {
  const inset = size * 100 / 1024;
  const page = await browser.newPage({ viewport: { width: size, height: size }, deviceScaleFactor: 1 });
  await page.setContent(`<!doctype html><style>html,body{margin:0;background:transparent}
    svg{display:block;position:absolute;left:${inset}px;top:${inset}px;width:${size - 2 * inset}px;height:${size - 2 * inset}px;
    filter:drop-shadow(0 ${size * 10 / 1024}px ${size * 12 / 1024}px rgba(0,0,0,.28))}</style>${svg}`);
  await page.screenshot({ path: file, omitBackground: true });
  await page.close();
}

(async () => {
  fs.mkdirSync(outDir, { recursive: true });
  const browser = await chromium.launch();
  try {
    for (const size of [16, 32, 48, 128]) {
      const page = await browser.newPage({ viewport: { width: size, height: size }, deviceScaleFactor: 1 });
      await page.setContent(`<!doctype html><style>html,body{margin:0;background:transparent}svg{display:block;width:${size}px;height:${size}px}</style>${svg}`);
      await page.screenshot({ path: path.join(outDir, `icon${size}.png`), omitBackground: true });
      await page.close();
    }
    if (process.platform === 'darwin') {
      const iconset = fs.mkdtempSync(path.join(os.tmpdir(), 'otp-bridge-')) + '/AppIcon.iconset';
      fs.mkdirSync(iconset);
      for (const points of [16, 32, 128, 256, 512]) {
        await renderMacIcon(browser, points, path.join(iconset, `icon_${points}x${points}.png`));
        await renderMacIcon(browser, points * 2, path.join(iconset, `icon_${points}x${points}@2x.png`));
      }
      execFileSync('iconutil', ['-c', 'icns', iconset, '-o', path.join(root, 'mac', 'AppIcon.icns')]);
      fs.rmSync(path.dirname(iconset), { recursive: true, force: true });
      console.log(`Mac app icon written to ${path.join(root, 'mac', 'AppIcon.icns')}`);
    }
  } finally {
    await browser.close();
  }
  fs.copyFileSync(path.join(root, 'companion', 'web', 'icon.svg'), path.join(outDir, 'icon.svg'));
  console.log(`Icons written to ${outDir}`);
})();
