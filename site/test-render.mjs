import assert from 'node:assert/strict';
import { mkdtemp, rm } from 'node:fs/promises';
import { tmpdir } from 'node:os';
import { join } from 'node:path';
import { fileURLToPath } from 'node:url';
import { chromium } from 'playwright-core';
import { build } from 'vite';

const root = fileURLToPath(new URL('.', import.meta.url));
const outDir = await mkdtemp(join(tmpdir(), 'leftcar-site-ui-'));
try {
  await build({ root, build: { outDir } });
  const browser = await chromium.launch();
  try {
    for (const width of [320, 768, 1440]) {
      const page = await browser.newPage({ viewport: { width, height: 720 } });
      const errors = [];
      page.on('pageerror', error => errors.push(error.message));
      await page.route('https://leftcar.test/**', route => {
        const { pathname } = new URL(route.request().url());
        return route.fulfill({ path: join(outDir, pathname === '/' ? 'index.html' : pathname) });
      });
      await page.goto('https://leftcar.test/');
      await page.getByRole('heading', { level: 1, name: '승인한 PC 화면을, 손안의 여러 창으로' }).waitFor();
      for (const section of ['hero', 'features', 'security', 'stack', 'status', 'footer']) {
        assert.equal(await page.locator(`#${section}`).count(), 1);
      }
      assert.equal(await page.evaluate(() => document.documentElement.scrollWidth), width);
      await page.keyboard.press('Tab');
      const download = page.getByRole('link', { name: '최신 릴리스에서 받기' });
      assert.equal(await download.evaluate(node => node === document.activeElement), true);
      assert.equal(await download.getAttribute('href'), 'https://github.com/loopy-lim/leftcar/releases/latest');
      const target = await download.boundingBox();
      assert.ok(target.width >= 44 && target.height >= 44);
      const support = page.getByRole('link', { name: '지원 범위와 검증 상태 보기' });
      assert.match(await support.getAttribute('href'), /\/docs\/completion-and-support\.md$/);
      assert.deepEqual(errors, []);
      await page.close();
      console.log(`PASS landing at ${width}px: layout, keyboard and release link`);
    }
  } finally {
    await browser.close();
  }
} finally {
  await rm(outDir, { recursive: true, force: true });
}
