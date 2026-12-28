const { chromium } = require('playwright-core');
const assert = require('node:assert/strict');
const { getTranslation } = require('../../packages/ui-tokens/src');
const { app } = require('../../apps/host-desktop/src-tauri/tauri.conf.json');
const uiTestDir = process.env.UI_TEST_DIR || '/tmp/leftcar-task4-ui';

async function settleMacStatus(page, overrides = {}) {
  await page.waitForFunction(() => pendingCount('get_status') > 0);
  await page.evaluate(overrides => {
    for (const [command, value] of Object.entries({
      get_status: { sessions: [] }, get_input_permission: false, get_screen_permission: false,
      get_host_platform: 'macos', get_control_port: 7777, get_lan_ip: '192.168.0.42',
      list_input_requests: [], list_paired_device_state: { revision: 0, devices: [] }, ...overrides,
    })) while (pendingCount(command)) settle(command, value);
  }, overrides);
}

async function assertActionIconMatchesLabel(button) {
  const [icon, label] = await button.evaluate(element => [
    getComputedStyle(element.querySelector('svg')).color,
    getComputedStyle(element.lastElementChild).color,
  ]);
  assert.equal(icon, label, 'the icon uses the same foreground as the action label');
}

(async () => {
  const browser = await chromium.launch({ headless: true });
  let failures = 0;
  try {
    for (const language of ['en', 'ko']) for (const colorScheme of ['light', 'dark']) {
      const page = await browser.newPage({ viewport: { width: 780, height: 540 }, colorScheme });
      const errors = []; page.on('pageerror', error => errors.push(String(error))); page.setDefaultTimeout(4000);
      try {
        const t = getTranslation(language);
        await page.goto(`file://${uiTestDir}/index.html?dashboard&lang=${language}`);
        const screenTitle = page.getByText(t.host.setupScreenStep, { exact: true });
        const inputTitle = page.getByText(t.host.inputPermBannerTitle, { exact: true });
        const createPairing = page.getByRole('button', { name: t.host.btnCreatePairing, exact: true }).first();
        const recheckOnFocus = colorScheme === 'light';
        const share = page.getByRole('button', { name: t.host.desktopShare, exact: true });
        // Pairing is offered as soon as the device list is known, before the host
        // status has answered, but it cannot run yet.
        await page.waitForFunction(() => pendingCount('list_paired_device_state') > 0);
        await page.evaluate(() => settle('list_paired_device_state', 'status unavailable', true));
        await share.waitFor();
        assert.equal(await share.isDisabled(), true);
        await settleMacStatus(page);
        assert.equal(await createPairing.count(), 0);
        // First run: neither macOS permission is asked for while no viewer is paired.
        assert.equal(await screenTitle.count(), 0);
        assert.equal(await inputTitle.count(), 0);
        assert.equal(await page.evaluate(() => pendingCount('begin_pairing')), 0);
        await page.getByRole('heading', { level: 2, name: t.host.desktopModeTitle, exact: true }).waitFor();
        if (language === 'en' && recheckOnFocus) {
          await page.screenshot({ path: `${uiTestDir}/host-first-run-wide.png` });
          await page.setViewportSize({ width: 360, height: 490 });
          await page.screenshot({ path: `${uiTestDir}/host-first-run-narrow.png` });
          await page.setViewportSize({ width: 780, height: 540 });
        }
        await share.press('Enter');
        const createDialog = page.getByRole('dialog', { name: t.host.pairingModalTitle, exact: true });
        await createDialog.waitFor();
        await page.waitForFunction(() => pendingCount('begin_pairing') === 1);
        assert.equal(await screenTitle.count(), 0);
        assert.deepEqual(await page.evaluate(() => [pendingCount('open_system_settings'), pendingCount('request_input_permission')]), [0, 0]);
        await page.keyboard.press('Escape');
        await createDialog.waitFor({ state: 'detached' });
        await page.getByRole('button', { name: t.host.btnManageDevices, exact: true }).click();
        const devicesDialog = page.getByRole('dialog', { name: t.host.btnManageDevices, exact: true });
        await devicesDialog.getByRole('button', { name: t.host.btnCreatePairing, exact: true }).waitFor();
        assert.equal(await screenTitle.count(), 0);
        assert.equal(await inputTitle.count(), 0);
        await page.keyboard.press('Escape');
        await devicesDialog.waitFor({ state: 'detached' });
        // A paired viewer can open a screen, so the missing screen permission is
        // named once, beside the way to fix it — and nothing asks for input.
        const paired = { revision: 1, devices: [{ device_id: 'test', connected: true }] };
        await settleMacStatus(page, { list_paired_device_state: paired });
        await screenTitle.waitFor();
        assert.equal(await page.getByText(t.host.setupScreenStep, { exact: true }).count(), 1);
        assert.equal(await inputTitle.count(), 0);
        assert.equal(await share.count(), 0);
        assert.equal(await page.getByRole('heading', { name: t.host.idleConnectedTitle }).count(), 0);
        await page.getByRole('button', { name: t.host.btnManageDevices, exact: true }).click();
        await devicesDialog.getByRole('button', { name: t.host.btnCreatePairing, exact: true }).waitFor();
        await page.keyboard.press('Escape');
        await devicesDialog.waitFor({ state: 'detached' });
        const screenAction = page.getByRole('button', { name: t.host.openScreenCaptureSettings, exact: true });
        if (language === 'ko' && !recheckOnFocus) await page.screenshot({ path: `${uiTestDir}/host-screen-permission-wide.png` });
        await page.setViewportSize({ width: 360, height: 490 });
        const narrowTitle = await screenTitle.boundingBox();
        const narrowAction = await screenAction.boundingBox();
        await assertActionIconMatchesLabel(screenAction);
        assert.ok(narrowAction.y >= narrowTitle.y + narrowTitle.height);
        assert.ok(narrowAction.x >= 0 && narrowAction.x + narrowAction.width <= 360);
        assert.equal(await page.evaluate(() => document.querySelector('header').scrollWidth > innerWidth), false);
        await screenAction.click();
        assert.deepEqual(await page.evaluate(() => pendingArgs('open_system_settings')), { pane: 'screencapture' });
        assert.equal(await page.evaluate(() => pendingCount('request_input_permission')), 0);
        await page.evaluate(() => settle('open_system_settings', 'System Settings did not open', true));
        await page.getByRole('alert').filter({ hasText: 'System Settings did not open' }).waitFor();
        await screenAction.click();
        await page.evaluate(() => {
          settle('open_system_settings', null);
          window.dispatchEvent(new Event('focus'));
        });
        await settleMacStatus(page, { get_screen_permission: true, list_paired_device_state: paired });
        await screenTitle.waitFor({ state: 'detached' });
        const stream = { session: 7, sourceName: 'Display 1', sourceIndex: 0, viewerAddr: '192.168.0.42', state: 'running', fps: 60, kbps: 3000, inputRateHz: 0, inputEnabled: false };
        await page.keyboard.press('Control+r');
        const streamingStatus = { get_status: { sessions: [stream] }, get_screen_permission: true, list_input_requests: [{ session: 7 }], list_paired_device_state: paired };
        await settleMacStatus(page, streamingStatus);
        await page.getByText(t.host.remoteInputRequestedBadge, { exact: true }).waitFor();
        await inputTitle.waitFor();
        const allowInput = page.getByRole('button', { name: t.host.remoteInputOff, exact: true });
        assert.equal(await allowInput.count(), 0);
        assert.equal(await screenTitle.count(), 0);
        assert.deepEqual(await page.evaluate(() => [pendingCount('request_input_permission'), pendingCount('set_session_input')]), [0, 0]);
        const inputAction = page.getByRole('button', { name: t.host.setUpAccessibility, exact: true });
        const stopShare = page.getByRole('button', { name: `${stream.sourceName}: ${t.host.stopShare}`, exact: true });
        assert.equal(await stopShare.isEnabled(), true);
        const inputBounds = await inputAction.boundingBox();
        await assertActionIconMatchesLabel(inputAction);
        assert.ok(inputBounds.x >= 0 && inputBounds.x + inputBounds.width <= 360);
        if (language === 'ko' && !recheckOnFocus) {
          await page.screenshot({ path: `${uiTestDir}/host-input-permission.png` });
          await page.setViewportSize({ width: 780, height: 540 });
          await page.screenshot({ path: `${uiTestDir}/host-input-permission-wide.png` });
          await page.setViewportSize({ width: 360, height: 490 });
        }
        await inputAction.focus();
        await page.keyboard.press('Enter');
        await page.waitForFunction(() => pendingCount('get_input_permission') > 0);
        if (recheckOnFocus) {
          await page.evaluate(() => {
            window.dispatchEvent(new Event('focus'));
            const newest = pendingCount('get_input_permission') - 1;
            settle('get_input_permission', true, false, newest);
          });
          await inputTitle.waitFor({ state: 'detached' });
          const requests = await page.evaluate(async () => {
            while (pendingCount('get_input_permission')) settle('get_input_permission', false);
            await new Promise(resolve => requestAnimationFrame(resolve));
            return pendingCount('request_input_permission');
          });
          assert.equal(requests, 0, 'a late denial cannot prompt after a newer grant');
        } else {
          await page.evaluate(() => { while (pendingCount('get_input_permission')) settle('get_input_permission', false); });
          await page.waitForFunction(() => pendingCount('request_input_permission') === 1);
          await page.evaluate(() => settle('request_input_permission', false));
          await page.waitForFunction(() => pendingCount('open_system_settings') === 1);
          assert.deepEqual(await page.evaluate(() => pendingArgs('open_system_settings')), { pane: 'accessibility' });
          await page.getByText(t.host.inputPermissionRestartHint, { exact: true }).waitFor();
          await page.evaluate(() => {
            settle('open_system_settings', null);
            window.dispatchEvent(new Event('focus'));
            while (pendingCount('get_input_permission')) settle('get_input_permission', true);
          });
          assert.ok(await page.evaluate(() => pendingCount('get_status')) > 0);
        }
        await inputTitle.waitFor({ state: 'detached' });
        assert.equal(await page.evaluate(() => pendingCount('set_session_input')), 0);
        await page.getByText(t.host.remoteInputApprovalHint, { exact: true }).waitFor();
        await assertActionIconMatchesLabel(allowInput);
        await allowInput.click();
        await page.waitForFunction(() => pendingCount('set_session_input') === 1);
        assert.deepEqual(await page.evaluate(() => pendingArgs('set_session_input')), { session: 7, enabled: true });
        await page.evaluate(() => settle('set_session_input', null));
        await settleMacStatus(page, { ...streamingStatus, get_status: { sessions: [{ ...stream, inputEnabled: true }] }, get_input_permission: true, list_input_requests: [] });
        await page.getByRole('button', { name: t.host.remoteInputAllowed, exact: true }).waitFor();
        assert.equal(await page.getByText(t.host.remoteInputRequestedBadge, { exact: true }).count(), 0);
        assert.equal(await stopShare.isEnabled(), true);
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
        assert.deepEqual(errors, []); console.log(`PASS actual Host ${language}/${colorScheme} first-run pairing, paired screen permission, input permission, settings retry, targets and keyboard`);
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
