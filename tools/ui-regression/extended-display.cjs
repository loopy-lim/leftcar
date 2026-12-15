const { chromium } = require('playwright-core');
const assert = require('node:assert/strict');

(async () => {
  const browser = await chromium.launch({ headless: true });
  let failures = 0;
  const test = async (name, run) => {
    const page = await browser.newPage();
    try {
      page.on('pageerror', error => console.error('PAGE ERROR', error.message));
      page.setDefaultTimeout(3000);
      await page.goto(`file://${process.env.UI_TEST_DIR || '/tmp/leftcar-task4-ui'}/extension-viewer.html`);
      await page.waitForFunction(() => window.extensionModel);
      await run(page);
      console.log(`PASS ${name}`);
    } catch (error) { failures++; console.error(`FAIL ${name}: ${error.message}; UI: ${await page.locator('body').innerText()}`); }
    finally { await page.close(); }
  };
  try {
    await test('Viewer recovers after delayed removal despite a stale catalog', async page => {
      await page.waitForFunction(() => window.extensionModel.extensionRemovalPending);
      await page.evaluate(() => { window.extensionIo.pending = false; });
      await page.waitForFunction(() => !window.extensionModel.extensionRemovalPending, null, { timeout: 5000 });
    });
    await test('switching Host during creation clears busy and ignores the late result', async page => {
      await page.evaluate(() => { window.extensionIo.pending = false; });
      await page.waitForFunction(() => !window.extensionModel.extensionRemovalPending, null, { timeout: 5000 });
      await page.evaluate(() => { void window.extensionModel.handleCreateExtensionDisplay(); });
      await page.waitForFunction(() => window.extensionIo.creates.length === 1);
      await page.evaluate(() => window.selectExtensionHost('192.168.0.43'));
      await page.waitForFunction(() => document.querySelector('output').textContent.includes('192.168.0.43:9123|false|idle|ok'));
      await page.evaluate(() => { window.extensionIo.creates[0].resolve({ sourceId: 'display:late' }); });
      await page.evaluate(() => new Promise(resolve => requestAnimationFrame(resolve)));
      assert.equal(await page.evaluate(() => window.opened.length), 0);
      assert.equal(await page.evaluate(() => window.extensionModel.extensionOperation), null);
    });
  } finally { await browser.close(); }
  if (failures) process.exitCode = 1;
})();
