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
          for (const [command, value] of Object.entries({ get_status: { sessions: [] }, get_input_permission: false, get_screen_permission: false, get_host_platform: 'macos', get_control_port: 7777, get_lan_ip: '192.168.0.42', list_input_requests: [], list_paired_device_state: { revision: 0, devices: [] } })) settle(command, value);
        });
        const screenTitle = page.getByText(t.host.setupScreenStep, { exact: true });
        const inputTitle = page.getByText(t.host.inputPermBannerTitle, { exact: true });
        await inputTitle.waitFor();
        await screenTitle.waitFor();
        for (const [title, actionName] of [[screenTitle, t.host.openScreenCaptureSettings], [inputTitle, t.host.btnGrantPerm]]) {
          const notice = page.getByRole('status').filter({ has: title });
          const frame = await notice.boundingBox();
          const heading = await title.boundingBox();
          const action = await notice.getByRole('button', { name: actionName, exact: true }).boundingBox();
          assert.ok(heading.x - frame.x <= 24, 'permission text is aligned near the start of its banner');
          assert.ok(action.x + action.width <= frame.x + frame.width, 'permission action stays inside its banner');
        }
        await page.setViewportSize({ width: 360, height: 360 });
        const narrowTitle = await screenTitle.boundingBox();
        const narrowAction = await page.getByRole('button', { name: t.host.openScreenCaptureSettings, exact: true }).boundingBox();
        assert.ok(narrowAction.y >= narrowTitle.y + narrowTitle.height, 'required action reflows below its text');
        assert.ok(narrowAction.x >= 0 && narrowAction.x + narrowAction.width <= 360, 'required action stays visible');
        assert.equal(await page.evaluate(() => document.documentElement.scrollWidth > innerWidth), false);
        await page.setViewportSize({ width: 780, height: 540 });
        const settings = page.getByRole('button', { name: t.host.settingsTitle, exact: true });
        await settings.click();
        const dialog = page.getByRole('dialog', { name: t.host.settingsTitle, exact: true });
        await dialog.waitFor();
        const view = { diagnosticsDefault: false, scale: 'fit', udpPorts: [5001, 5016] };
        await page.waitForFunction(() => pendingCount('get_view_settings') === 1);
        await page.evaluate(v => settle('get_view_settings', v), view);
        const first = dialog.getByRole('spinbutton', { name: t.host.viewUdpFirst, exact: true });
        const last = dialog.getByRole('spinbutton', { name: t.host.viewUdpLast, exact: true });
        const save = dialog.getByRole('button', { name: t.host.viewUdpSave, exact: true });
        await first.fill('6000');
        await last.fill('6064');
        await dialog.getByText(t.host.viewUdpInvalid, { exact: true }).waitFor();
        assert.ok(await save.isDisabled());
        await last.fill('6063');
        await save.click();
        await page.waitForFunction(() => pendingCount('set_view_settings') === 1);
        await page.evaluate(v => settle('set_view_settings', { ...v, udpPorts: [6000, 6063] }), view);
        await dialog.getByText(t.host.viewUdpCurrent.replace('{range}', '6000–6063'), { exact: true }).waitFor();
        assert.ok(await save.isDisabled());
        await page.evaluate(() => window.dispatchEvent(new Event('focus')));
        await page.waitForFunction(() => pendingCount('get_view_settings') === 1);
        const viewing = dialog.getByRole('region', { name: t.host.viewSection, exact: true });
        await viewing.getByText(t.host.checkingSettings, { exact: true }).waitFor();
        await page.evaluate(() => settle('get_view_settings', 'settings unavailable', true));
        await dialog.getByRole('alert').filter({ hasText: 'settings unavailable' }).waitFor();
        await page.evaluate(() => window.dispatchEvent(new Event('focus')));
        await page.waitForFunction(() => pendingCount('get_view_settings') === 1);
        await page.evaluate(v => settle('get_view_settings', { ...v, udpPorts: [6500, 6500] }), view);
        await dialog.getByText(t.host.viewUdpCurrent.replace('{range}', '6500'), { exact: true }).waitFor();
        assert.equal(await first.inputValue(), '6500');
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
    const indicator = await browser.newPage({ viewport: { width: 170, height: 30 } });
    try {
      await indicator.clock.install();
      await indicator.goto(`file://${process.env.UI_TEST_DIR || '/tmp/leftcar-task4-ui'}/index.html?dashboard&lang=en#/indicator`);
      await indicator.waitForFunction(() => pendingCount('get_streaming_badge') === 1);
      await indicator.evaluate(() => settle('get_streaming_badge', false));
      await indicator.waitForFunction(() => pendingCount('plugin:window|hide') === 1);
      await indicator.evaluate(() => settle('plugin:window|hide', null));
      assert.equal(await indicator.evaluate(() => pendingCount('plugin:window|show')), 0);
      await indicator.clock.fastForward(2000);
      await indicator.waitForFunction(() => pendingCount('get_streaming_badge') === 1);
      await indicator.evaluate(() => settle('get_streaming_badge', true));
      await indicator.waitForFunction(() => pendingCount('get_status') === 1);
      await indicator.evaluate(() => settle('get_status', { sessions: [{ state: 'running' }] }));
      await indicator.getByText('1 device(s) connected', { exact: true }).waitFor();
      await indicator.waitForFunction(() => pendingCount('plugin:window|show') === 1);
      await indicator.evaluate(() => settle('plugin:window|show', null));
      await indicator.clock.fastForward(2000);
      await indicator.waitForFunction(() => pendingCount('get_streaming_badge') === 1);
      await indicator.evaluate(() => settle('get_streaming_badge', false));
      await indicator.waitForFunction(() => pendingCount('plugin:window|hide') === 1);
      await indicator.getByText('1 device(s) connected', { exact: true }).waitFor({ state: 'detached' });
      console.log('PASS actual indicator owns visibility and hides on preference change during a stream');
    } catch (error) { failures++; console.error(`FAIL Host indicator: ${error.stack}`); }
    finally { await indicator.close(); }
    const page = await browser.newPage({ viewport: { width: 461, height: 490 }, reducedMotion: 'reduce' });
    try {
      const t = getTranslation('en');
      await page.goto(`file://${process.env.UI_TEST_DIR || '/tmp/leftcar-task4-ui'}/index.html?dashboard&lang=en`);
      await page.waitForFunction(() => pendingCount('get_status') === 1 && pendingCount('list_paired_device_state') === 1);
      const createCode = page.getByRole('button', { name: t.host.btnCreatePairing });
      const headerStatus = page.getByRole('banner').getByRole('status');
      await headerStatus.getByText(t.host.statusChecking, { exact: true }).waitFor();
      for (const name of [t.host.desktopShare, t.host.desktopConnect]) {
        await page.getByRole('button', { name, exact: true }).waitFor();
      }
      assert.equal(await createCode.count(), 0);
      await page.evaluate(() => {
        for (const [command, value] of Object.entries({
          get_status: { sessions: [] }, get_input_permission: true, get_screen_permission: true,
          get_host_platform: 'linux', get_control_port: 7777, get_lan_ip: '192.168.0.42', list_input_requests: [],
          list_paired_device_state: { revision: 1, devices: [{ device_id: 'test', connected: true }] },
        })) settle(command, value);
      });
      const connectedStatus = headerStatus.getByText(t.host.statusViewerConnected, { exact: true });
      await connectedStatus.waitFor();
      assert.equal(await connectedStatus.count(), 1);
      assert.equal(await createCode.count(), 0);
      const manage = page.getByRole('button', { name: t.host.btnManageDevices, exact: true });
      await manage.click();
      const manageDialog = page.getByRole('dialog', { name: t.host.btnManageDevices, exact: true });
      await manageDialog.getByRole('button', { name: t.host.btnCreatePairing, exact: true }).waitFor();
      assert.equal(await page.evaluate(() => pendingCount('begin_pairing')), 0);
      await page.keyboard.press('Escape');
      await manageDialog.waitFor({ state: 'detached' });
      await page.keyboard.press('Control+p');
      await manageDialog.waitFor();
      assert.equal(await page.evaluate(() => pendingCount('begin_pairing')), 0);
      await page.keyboard.press('Escape');
      await manageDialog.waitFor({ state: 'detached' });
      await page.evaluate(() => { while (pendingCount('list_paired_device_state')) settle('list_paired_device_state', { revision: 1, devices: [{ device_id: 'test', connected: true }] }); });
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
      await headerStatus.getByText(t.host.statusIdle, { exact: true }).waitFor();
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
