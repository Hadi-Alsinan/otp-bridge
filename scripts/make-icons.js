'use strict';

/*
 * Renders companion/web/icon.svg into the PNG sizes the browser extension
 * needs, into windows/AppIcon.ico and windows/AppIcon.png for the Windows
 * app, and on a Mac also into mac/AppIcon.icns for the Mac app. Run with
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

async function renderPng(browser, size) {
  const page = await browser.newPage({ viewport: { width: size, height: size }, deviceScaleFactor: 1 });
  await page.setContent(`<!doctype html><style>html,body{margin:0;background:transparent}svg{display:block;width:${size}px;height:${size}px}</style>${svg}`);
  const png = await page.screenshot({ omitBackground: true });
  await page.close();
  return png;
}

// A Windows icon file holds the icon at each size Windows asks for, here as PNG images.
function icoFile(pngs) {
  const header = Buffer.alloc(6 + 16 * pngs.length);
  header.writeUInt16LE(0, 0);
  header.writeUInt16LE(1, 2);              // an icon, not a cursor
  header.writeUInt16LE(pngs.length, 4);
  let offset = header.length;
  pngs.forEach(({ size, png }, i) => {
    const entry = 6 + 16 * i;
    header.writeUInt8(size >= 256 ? 0 : size, entry);        // 0 means 256
    header.writeUInt8(size >= 256 ? 0 : size, entry + 1);
    header.writeUInt16LE(1, entry + 4);    // colour planes
    header.writeUInt16LE(32, entry + 6);   // bits per pixel
    header.writeUInt32LE(png.length, entry + 8);
    header.writeUInt32LE(offset, entry + 12);
    offset += png.length;
  });
  return Buffer.concat([header, ...pngs.map(({ png }) => png)]);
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
    const windowsDir = path.join(root, 'windows');
    const pngs = [];
    for (const size of [16, 20, 24, 32, 40, 48, 64, 256]) pngs.push({ size, png: await renderPng(browser, size) });
    fs.writeFileSync(path.join(windowsDir, 'AppIcon.ico'), icoFile(pngs));
    fs.writeFileSync(path.join(windowsDir, 'AppIcon.png'), pngs[pngs.length - 1].png);
    console.log(`Windows app icon written to ${path.join(windowsDir, 'AppIcon.ico')}`);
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
