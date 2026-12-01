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
      await page.getByRole('heading', { level: 1, name: '컴퓨터 화면을 내 태블릿에.' }).waitFor();
      for (const section of ['hero', 'start', 'status', 'footer']) {
        assert.equal(await page.locator(`#${section}`).count(), 1);
      }
      assert.equal(await page.evaluate(() => document.documentElement.scrollWidth), width);
      if (process.env.SITE_CAPTURE_DIR) {
        await page.evaluate(() => document.fonts.ready);
        await page.screenshot({ path: join(process.env.SITE_CAPTURE_DIR, `landing-${width}.png`), fullPage: true });
        await page.locator('.hero').screenshot({ path: join(process.env.SITE_CAPTURE_DIR, `hero-${width}.png`) });
      }
      await page.keyboard.press('Tab');
      const download = page.getByRole('link', { name: '설치 파일 받기' });
      assert.equal(await download.evaluate(node => node === document.activeElement), true);
      assert.equal(await download.getAttribute('href'), 'https://github.com/loopy-lim/leftcar/releases/latest');
      const target = await download.boundingBox();
      assert.ok(target.width >= 44 && target.height >= 44);
      const mark = page.locator('.hero-meta img');
      assert.equal(await mark.getAttribute('src'), await page.locator('link[rel="icon"]').getAttribute('href'));
      assert.ok(await mark.evaluate(img => img.complete && img.naturalWidth > 0));
      const notes = page.getByRole('checkbox', { name: '두 번째 모니터도 보기' });
      assert.equal(await notes.isChecked(), true);
      const slide = page.getByText('모니터 1 · 발표 자료', { exact: true });
      const memo = page.getByText('모니터 2 · 발표 메모', { exact: true });
      const frame = await page.locator('.tablet-screen').boundingBox();
      const first = await slide.boundingBox();
      const second = await memo.boundingBox();
      assert.ok(second.x >= first.x + first.width - 1 && first.y === second.y);
      for (const node of await page.locator('.slide-page strong, .slide-footer, .notes-page li').all()) {
        const box = await node.boundingBox();
        assert.ok(box.x >= frame.x && box.x + box.width <= frame.x + frame.width + 1 && box.y + box.height <= frame.y + frame.height + 1, `${width}px: ${await node.innerText()} ${JSON.stringify(box)} outside ${JSON.stringify(frame)}`);
      }
      await notes.focus();
      await page.keyboard.press('Space');
      assert.equal(await memo.count(), 0);
      assert.ok((await slide.boundingBox()).width > first.width);
      await notes.check();
      assert.equal(await memo.isVisible(), true);
      await page.getByRole('link', { name: '연결 방법' }).click();
      assert.equal(new URL(page.url()).hash, '#start');
      assert.equal(await page.locator('#start li').count(), 3);
      const summary = page.locator('#status summary');
      const windows = page.getByText('x64 · Host EXE (실기기 검증 별도)');
      assert.equal(await windows.isVisible(), false);
      await summary.focus();
      await page.keyboard.press('Enter');
      assert.equal(await windows.isVisible(), true);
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
