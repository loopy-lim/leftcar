import assert from 'node:assert/strict';
import { mkdir, mkdtemp, rm } from 'node:fs/promises';
import { tmpdir } from 'node:os';
import { join } from 'node:path';
import { fileURLToPath } from 'node:url';
import { chromium } from 'playwright-core';
import { build } from 'vite';

const root = fileURLToPath(new URL('.', import.meta.url));
const capture = process.env.SITE_CAPTURE_DIR;
if (capture) await mkdir(capture, { recursive: true });
const outDir = await mkdtemp(join(tmpdir(), 'leftcar-site-ui-'));
try {
  await build({ root, build: { outDir } });
  const browser = await chromium.launch();
  try {
    for (const width of [320, 390, 768, 1024, 1440]) {
      const page = await browser.newPage({ viewport: { width, height: 850 }, colorScheme: 'dark' });
      page.setDefaultTimeout(3000);
      const errors = [];
      page.on('pageerror', error => errors.push(error.message));
      await page.route('https://leftcar.test/**', route => {
        const { pathname } = new URL(route.request().url());
        return route.fulfill({ path: join(outDir, pathname === '/' ? 'index.html' : pathname) });
      });
      await page.goto('https://leftcar.test/');
      await page.getByRole('heading', { level: 1, name: '컴퓨터 화면을 내 태블릿에.' }).waitFor();
      const screenshot = async (name, target) => {
        if (!capture) return;
        const path = join(capture, `${name}-${width}.png`);
        if (target) await page.locator(target).screenshot({ path });
        else await page.screenshot({ path, fullPage: true });
      };
      const layout = async () => {
        assert.equal(await page.evaluate(() => document.documentElement.scrollWidth), width);
        for (const node of await page.locator('.pane, .dock button, .notes-page, .titlebar, .slide-page').all()) {
          assert.ok(await node.evaluate(n => n.scrollWidth <= n.clientWidth + 1 && n.scrollHeight <= n.clientHeight + 1), `${width}: ${await node.innerText()}`);
        }
      };
      await layout();
      await screenshot('landing');
      await screenshot('hero', '.hero');
      await page.keyboard.press('Tab');
      assert.equal(await page.locator(':focus').getAttribute('href'), '#main');
      await page.keyboard.press('Enter');
      assert.equal(await page.locator(':focus').getAttribute('id'), 'main');
      const release = 'https://github.com/loopy-lim/leftcar/releases/latest';
      for (const link of await page.locator('.cta').all()) {
        assert.equal(await link.getAttribute('href'), release);
        assert.ok((await link.boundingBox()).height >= 44);
      }
      const mark = page.locator('.brand-mark img');
      assert.equal(await mark.getAttribute('src'), await page.locator('link[rel="icon"]').getAttribute('href'));
      assert.ok(await mark.evaluate(img => img.complete && img.naturalWidth > 0));
      const button = name => page.getByRole('button', { name, exact: true });
      const slide = page.locator('.slide-page');
      const notes = page.locator('.notes-page');
      const first = await slide.boundingBox();
      assert.ok((await notes.boundingBox()).x >= first.x + first.width - 1);
      await button('모니터 2').press('Space');
      assert.equal(await notes.count(), 0);
      assert.ok((await slide.boundingBox()).width > first.width);
      await button('입력 허용').click();
      assert.match(await page.getByRole('status').innerText(), /원격 입력 허용/);
      await button('공유 중단').click();
      assert.equal(await slide.count(), 0);
      assert.ok(await button('입력 허용').isDisabled());
      assert.ok(await button('모니터 1').isDisabled());
      await screenshot('stopped', '.live-preview');
      await button('다시 공유').click();
      assert.match(await page.getByRole('status').innerText(), /보기 전용/);
      assert.equal(await notes.count(), 0);
      await button('모니터 1').click();
      assert.ok(await button('입력 허용').isDisabled());
      await button('모니터 2').click();
      assert.ok(await notes.isVisible());
      await button('모니터 1').click();
      await page.emulateMedia({ colorScheme: 'light' });
      await layout();
      await screenshot('light');
      for (const id of ['features', 'start', 'security', 'status']) {
        await page.locator(`nav a[href="#${id}"]`).click();
        assert.equal(new URL(page.url()).hash, `#${id}`);
        assert.ok(await page.locator(`#${id} h2`).isVisible());
      }
      assert.equal(await page.locator('#start li').count(), 3);
      assert.equal(await page.locator('#features h3').count(), 4);
      assert.equal(await page.getByRole('columnheader').count(), 4);
      assert.equal(await page.getByRole('rowheader').count(), 4);
      assert.deepEqual(errors, []);
      await page.close();
      console.log(`PASS landing at ${width}px`);
    }
  } finally {
    await browser.close();
  }
} finally {
  await rm(outDir, { recursive: true, force: true });
}
