const { chromium } = require('playwright-core');
const assert = require('node:assert/strict');
const { getTranslation } = require('../../packages/ui-tokens/src');
const { app } = require('../../apps/host-desktop/src-tauri/tauri.conf.json');
(async () => {
  const browser = await chromium.launch({ headless: true });
  let failures = 0;
  try {
    for (const language of ['en', 'ko']) for (const colorScheme of ['light', 'dark']) {
      const page = await browser.newPage({ viewport: { width: 780, height: 540 }, colorScheme });
      const errors = []; page.on('pageerror', error => errors.push(String(error))); page.setDefaultTimeout(4000);
      try {
        const t = getTranslation(language);
        await page.goto(`file://${process.env.UI_TEST_DIR || '/tmp/leftcar-task4-ui'}/index.html?dashboard&lang=${language}`);
        await page.waitForFunction(() => pendingCount('get_status') === 1);
        assert.equal(await page.getByText(t.host.inputPermBannerTitle, { exact: true }).count(), 0);
        assert.equal(await page.getByText(t.host.setupScreenStep, { exact: true }).count(), 0);
        await page.evaluate(() => {
          for (const [command, value] of Object.entries({ get_status: { sessions: [] }, get_input_permission: false, get_screen_permission: false, get_host_platform: 'macos', get_control_port: 7777, get_lan_ip: '192.168.0.42', list_input_requests: [] })) settle(command, value);
        });
        await page.getByText(t.host.inputPermBannerTitle, { exact: true }).waitFor();
        await page.getByText(t.host.setupScreenStep, { exact: true }).waitFor();
        assert.equal(await page.evaluate(() => document.documentElement.scrollWidth > innerWidth), false);
        const settings = page.getByRole('button', { name: t.host.settingsTitle, exact: true });
        await settings.click();
        const dialog = page.getByRole('dialog', { name: t.host.settingsTitle, exact: true });
        await dialog.waitFor();
        const switchNode = dialog.getByRole('switch', { name: t.host.privacyCurtainLabel, exact: true });
        assert.equal(await switchNode.isDisabled(), true);
        await page.evaluate(() => settle('get_privacy_settings', 'status unavailable', true));
        await dialog.getByRole('alert').filter({ hasText: 'status unavailable' }).waitFor();
        await dialog.getByRole('button', { name: t.common.retry, exact: true }).click();
        await page.evaluate(() => settle('get_privacy_settings', false));
        await page.waitForFunction(label => [...document.querySelectorAll('button[role="switch"]')].some(button => button.getAttribute('aria-label') === label && !button.disabled), t.host.privacyCurtainLabel);
        assert.equal(await switchNode.isDisabled(), false);
        for (const button of await dialog.locator('button,input,select').all()) {
          const rect = await button.boundingBox(); if (!rect) continue;
          assert.ok(rect.width >= 44 && rect.height >= 44, `small control ${await button.getAttribute('aria-label')}: ${rect.width}x${rect.height}`);
        }
        const rect = await dialog.boundingBox(); assert.ok(rect.x >= 0 && rect.y >= 0 && rect.width <= 780 && rect.height <= 540);
        await page.keyboard.press('Escape'); await dialog.waitFor({ state: 'detached' });
        assert.equal(await settings.evaluate(element => element === document.activeElement), true);
        if (language === 'en' && colorScheme === 'light') await page.screenshot({ path: `${process.env.UI_TEST_DIR || '/tmp/leftcar-task4-ui'}/host-dashboard.png` });
        assert.deepEqual(errors, []); console.log(`PASS actual Host ${language}/${colorScheme} permission states, settings retry, targets and keyboard`);
      } catch (error) { failures++; console.error(`FAIL Host ${language}/${colorScheme}: ${error.stack}`); }
      finally { await page.close(); }
    }
    const page = await browser.newPage({ viewport: { width: 461, height: 490 }, reducedMotion: 'reduce' });
    try {
      const t = getTranslation('en');
      await page.goto(`file://${process.env.UI_TEST_DIR || '/tmp/leftcar-task4-ui'}/index.html?dashboard&lang=en`);
      await page.waitForFunction(() => pendingCount('get_status') === 1 && pendingCount('list_paired_device_state') === 1);
      const createCode = page.getByRole('button', { name: t.host.btnCreatePairing });
      await page.getByRole('heading', { name: t.host.checkingHost }).waitFor();
      assert.equal(await createCode.count(), 0);
      await page.evaluate(() => {
        for (const [command, value] of Object.entries({
          get_status: { sessions: [] }, get_input_permission: true, get_screen_permission: true,
          get_host_platform: 'linux', get_control_port: 7777, get_lan_ip: '192.168.0.42', list_input_requests: [],
          list_paired_device_state: { revision: 1, devices: [{ device_id: 'test', connected: true }] },
        })) settle(command, value);
      });
      await page.getByRole('heading', { name: t.host.idleConnectedTitle }).waitFor();
      const connectedStatus = page.getByRole('status').filter({ hasText: t.host.statusViewerConnected });
      assert.equal(await connectedStatus.count(), 1);
      assert.equal(await createCode.count(), 0);
      assert.equal(await page.getByRole('button', { name: t.host.btnManageDevices }).count(), 1);
      await page.keyboard.press('Control+r');
      await page.waitForFunction(() => pendingCount('list_paired_device_state') >= 1);
      await page.evaluate(() => new Promise(resolve => {
        while (pendingCount('list_paired_device_state')) settle('list_paired_device_state', 'status unavailable', true);
        requestAnimationFrame(() => requestAnimationFrame(resolve));
      }));
      assert.equal(await connectedStatus.count(), 1);
      assert.equal(await createCode.count(), 0);
      await page.keyboard.press('Control+r');
      await page.waitForFunction(() => pendingCount('list_paired_device_state') >= 1);
      await page.evaluate(() => {
        while (pendingCount('list_paired_device_state')) {
          settle('list_paired_device_state', { revision: 1, devices: [{ device_id: 'test', connected: false }] });
        }
      });
      await page.getByRole('heading', { name: t.host.idlePairedTitle }).waitFor();
      assert.equal(await connectedStatus.count(), 0);
      assert.equal(await createCode.count(), 0);
      assert.ok(app.windows[0].minWidth <= 360 && app.windows[0].minHeight <= 360);
      await page.setViewportSize({ width: 360, height: 360 });
      assert.equal(await page.evaluate(() => document.querySelector('header').scrollWidth > innerWidth), false);
      console.log('PASS actual Host preserves the connected state through a failed poll, updates on disconnect and fits 360px');
    } catch (error) { failures++; console.error(`FAIL Host connected viewer: ${error.stack}`); }
    finally { await page.close(); }
  } finally { await browser.close(); }
  if (failures) process.exitCode = 1;
})().catch(error => { console.error(error); process.exitCode = 1; });
