const { chromium } = require('playwright-core');
const assert = require('node:assert/strict');
const { getTranslation } = require('../../packages/ui-tokens/src');
(async () => {
  const browser = await chromium.launch({ headless: true });
  let failures = 0;
  const test = async (name, setup, run) => {
    const page = await browser.newPage({ viewport: { width: 320, height: 640 }, locale: 'en-US', ...setup });
    const errors = [];
    page.on('pageerror', error => errors.push(String(error)));
    try { page.setDefaultTimeout(4000); await run(page); assert.deepEqual(errors, []); console.log(`PASS ${name}`); }
    catch (error) { failures++; console.error(`FAIL ${name}: ${error.stack}`); }
    finally { await page.close(); }
  };
  const open = (page, file) => page.goto(`file://${process.env.UI_TEST_DIR || '/tmp/leftcar-task4-ui'}/${file}`);
  const bounds = async page => {
    assert.equal(await page.evaluate(() => document.documentElement.scrollWidth > innerWidth), false, 'screen overflows horizontally');
    for (const node of await page.locator('button:not([aria-hidden="true"]),input').all()) {
      if (!await node.isVisible()) continue;
      const rect = await node.boundingBox();
      assert.ok(rect.width >= 44 && rect.height >= 44, `target ${await node.getAttribute('aria-label')} is ${rect.width}x${rect.height}`);
    }
  };
  try {
    for (const theme of ['light', 'dark']) for (const language of ['en', 'ko']) await test(`actual Catalog ${theme}/${language} compact layout and one settings entry`, { colorScheme: theme }, async page => {
      await page.addInitScript(language => { window.__viewerStoredValues = { 'leftcar.language': language }; }, language);
      await open(page, 'viewer-screens.html');
      const settings = page.getByRole('button', { name: language === 'en' ? 'Settings' : '설정', exact: true });
      await settings.waitFor();
      assert.equal(await settings.count(), 1);
      assert.equal(await page.getByRole('button', { name: /^(Open|열기):/ }).count(), 1);
      await bounds(page);
      if (theme === "dark" && language === "ko") await page.screenshot({ path: `${process.env.UI_TEST_DIR || "/tmp/leftcar-task4-ui"}/viewer-catalog.png` });
      const openDisplay = page.getByRole('button', { name: /^(Open|열기):/ });
      const copy = getTranslation(language).viewer;
      const tools = page.getByRole('toolbar', { name: copy.catalogTools });
      const files = tools.getByRole('button', { name: copy.sectionFileTransfer, exact: true });
      assert.equal(await openDisplay.locator('svg').count(), 1);
      await page.setViewportSize({width:768,height:900});
      const openLabel = await openDisplay.getAttribute('aria-label');
      await page.waitForFunction(label => [...document.querySelectorAll('button[aria-label]')]
        .some(button => button.getAttribute('aria-label') === label && button.getBoundingClientRect().width < 170), openLabel);
      await page.setViewportSize({width:1024,height:600});
      await page.getByRole('tablist').locator('svg').first().waitFor();
      await bounds(page);
      const dock = await tools.boundingBox();
      const first = await files.boundingBox();
      const last = await tools.getByRole('button', {name: copy.extendDisplayTool}).boundingBox();
      const topRight = await settings.boundingBox();
      assert.equal(dock.x, 24);
      assert.equal(topRight.y, dock.x);
      assert.equal(page.viewportSize().width - topRight.x - topRight.width, dock.x);
      assert.equal(page.viewportSize().height - dock.y - dock.height, dock.x);
      assert.ok(dock.width < page.viewportSize().width / 2, 'tablet shortcuts stay grouped on the left');
      assert.ok(Math.abs(first.y - last.y) <= 1 && first.height >= 48 && last.height >= 48);
      const workspaces = page.getByRole('tab', {name: copy.workspacesTab});
      await workspaces.click();
      assert.equal(await workspaces.getAttribute('aria-selected'), 'true');
      await page.getByText(copy.workspacesUnavailable, {exact:true}).waitFor();
      assert.equal(await openDisplay.count(), 0);
      await page.getByRole('tab', {name: copy.screensTab}).click();
      await openDisplay.waitFor();
      await page.getByRole('button', {name: `${copy.connectionInfo}: USB`}).click();
      await page.getByRole('dialog').getByText('192.168.0.42:7777', {exact:true}).waitFor();
      await page.getByRole('button', {name: `${copy.connectionInfo}: ${getTranslation(language).common.close}`}).click();
      await settings.click();
      const sheet = page.getByRole('dialog'); await sheet.waitFor();
      const t = getTranslation(language);
      const quality = sheet.getByRole('button', { name: `${t.viewer.qualitySettings}: ${t.viewer.qualityAutoLabel}`, exact: true });
      const auto = sheet.getByRole('button', { name: t.viewer.qualityAutoLabel, exact: true, pressed: true });
      assert.equal(await quality.getAttribute('aria-expanded'), 'false');
      assert.equal(await auto.count(), 0);
      await quality.click();
      assert.equal(await auto.count(), 1);
      assert.equal(await sheet.getByRole('button', { name: language === 'en' ? 'English' : '한국어', exact: true, pressed: true }).count(), 1);
      const otherLanguage = language === 'en' ? '한국어' : 'English';
      const changeLanguage = sheet.getByRole('button', { name: otherLanguage, exact: true, pressed: false });
      await changeLanguage.waitFor();
      const audio = sheet.getByRole('switch', { name: t.viewer.audioToggleLabel, exact: true });
      await audio.waitFor();
      const hintId = await audio.getAttribute('aria-describedby');
      assert.ok(hintId, 'switch describes what the setting changes');
      assert.equal(await page.evaluate(id => document.getElementById(id)?.textContent, hintId), t.viewer.audioToggleHint);
      await bounds(page);
      await changeLanguage.press('Enter');
      await sheet.getByRole('button', { name: otherLanguage, exact: true, pressed: true }).waitFor();
      await sheet.getByRole('button', { name: getTranslation(language === 'en' ? 'ko' : 'en').viewer.qualityAutoLabel, exact: true }).waitFor();
    });
    await test('catalog shortcuts stay reachable while a long display list scrolls', {}, async page => {
      await page.addInitScript(() => {
        window.__viewerCatalogDisplays = Array.from({length: 24}, (_, index) => ({
          sourceId: `macos:display:${index}`, index, name: `Monitor ${index + 1}`, width: 1920, height: 1080,
        }));
      });
      await open(page, 'viewer-screens.html');
      const tools = page.getByRole('toolbar', {name:'Tools'});
      await tools.waitFor();
      const before = await tools.boundingBox();
      const last = page.getByRole('button', {name:'Open: Monitor 24', exact:true});
      assert.ok((await last.boundingBox()).y > page.viewportSize().height);
      await last.scrollIntoViewIfNeeded();
      const visible = await last.boundingBox();
      assert.ok(visible.y >= 0 && visible.y + visible.height <= before.y, 'the last open action clears the toolbar');
      assert.deepEqual(await tools.boundingBox(), before);
      await tools.getByRole('button', {name: getTranslation('en').viewer.extendDisplayTool}).click();
      await page.getByRole('dialog').getByText(getTranslation('en').host.extDisplaySection, {exact:true}).waitFor();
    });
    await test('actual Settings sheet shows a native failure and retries the same audio intent', {}, async page => {
      await open(page, 'viewer-screens.html');
      await page.getByRole('button', { name: /^Open:/ }).click();
      await page.waitForFunction(() => viewerIo.preparations.length === 1);
      await page.evaluate(() => viewerIo.preparations[0].resolve());
      await page.waitForFunction(() => viewerIo.opened.length === 1);
      await page.evaluate(() => viewerIo.opened[0].resolve('fixture-native'));
      await page.getByRole('button', { name: 'Settings', exact: true }).click();
      const sheet = page.getByRole('dialog');
      await sheet.getByRole('switch', { name: 'System Audio', exact: true }).click();
      await page.waitForFunction(() => viewerIo.audioRequests.length === 1);
      await page.evaluate(() => viewerIo.audioRequests[0].reject(new Error('Device audio update failed')));
      const error = sheet.getByRole('alert').filter({ hasText: 'Device audio update failed' });
      await error.waitFor();
      await error.getByRole('button', { name: 'Retry', exact: true }).click();
      await page.waitForFunction(() => viewerIo.audioRequests.length === 2);
      assert.deepEqual(await page.evaluate(() => viewerIo.audioRequests.map(request => request.enabled)), [false, false]);
      await page.evaluate(() => viewerIo.audioRequests[1].resolve());
      await error.waitFor({ state: 'detached' });
      assert.equal(await sheet.getByRole('switch', { name: 'System Audio', exact: true }).getAttribute('aria-checked'), 'false');
    });
    await test('actual PIN fits compact width, focuses and paste error is actionable', {}, async page => {
      await page.addInitScript(() => { window.__viewerSearchParams = { endpoint: '192.168.0.42:7777' }; window.__viewerStoredValues = { 'leftcar.language': 'en' }; window.__viewerClipboard = 'only 12'; });
      await open(page, 'camera.html');
      const input = page.getByRole('textbox', { name: 'Enter 6-Digit Pairing Code', exact: true });
      await input.waitFor(); await input.click();
      assert.equal(await input.evaluate(node => node === document.activeElement), true);
      assert.deepEqual(await input.evaluate(node => { const s = getComputedStyle(node); return [s.opacity, s.outlineWidth, s.outlineStyle]; }), ['0', '0px', 'none']);
      await input.fill('ab12-34');
      assert.equal(await input.inputValue(), '1234');
      assert.equal(await input.getAttribute('inputmode'), 'numeric');
      assert.equal(await input.getAttribute('autocomplete'), 'one-time-code');
      assert.equal(await input.evaluate(node => node.closest('button') === null), true);
      const descriptionId = await input.getAttribute('aria-describedby');
      assert.equal(await page.evaluate(id => document.getElementById(id)?.textContent, descriptionId), getTranslation('en').viewer.pinDesc);
      await bounds(page);
      await page.screenshot({ path: `${process.env.UI_TEST_DIR || '/tmp/leftcar-task4-ui'}/viewer-pairing-pin.png` });
      await page.getByRole('button', { name: 'Paste connection code', exact: true }).click();
      await page.getByRole('alert').waitFor();
      assert.equal(await input.inputValue(), '1234');
      await page.evaluate(() => window.cameraIo.blur());
      await page.getByRole('textbox').waitFor({ state: 'detached' });
      await page.evaluate(() => window.cameraIo.focus());
      await input.waitFor(); assert.equal(await input.inputValue(), '1234');
    });
    await test('actual PIN typing supersedes a pending clipboard read', {}, async page => {
      await page.addInitScript(() => { window.__viewerSearchParams = { endpoint: '192.168.0.42:7777' }; window.__viewerStoredValues = { 'leftcar.language': 'en' }; });
      await open(page, 'camera.html');
      const input = page.getByRole('textbox', { name: getTranslation('en').viewer.pinTitle, exact: true });
      await input.waitFor();
      await page.evaluate(() => { pinClipboardIo.deferClipboard = true; });
      await page.getByRole('button', { name: getTranslation('en').viewer.pinPaste, exact: true }).click();
      await page.waitForFunction(() => pinClipboardIo.clipboardReads.length === 1);
      await input.fill('42');
      await page.evaluate(async () => {
        pinClipboardIo.clipboardReads[0]('123-456');
        await new Promise(resolve => requestAnimationFrame(() => requestAnimationFrame(resolve)));
      });
      assert.equal(await input.inputValue(), '42');
      assert.equal(await input.isEnabled(), true);
    });
    await test('actual QR camera releases on blur and mode change', {}, async page => {
      await open(page, 'camera.html'); await page.waitForFunction(() => window.cameraIo?.setPermission);
      await page.evaluate(() => window.cameraIo.setPermission({ granted: true, canAskAgain: true }));
      await page.getByTestId('live-camera').waitFor();
      await page.evaluate(() => window.cameraIo.blur()); await page.getByTestId('live-camera').waitFor({ state: 'detached' });
      await page.evaluate(() => window.cameraIo.focus()); await page.getByTestId('live-camera').waitFor();
      await page.getByRole('tab', { name: getTranslation('en').viewer.tabPin }).click(); await page.getByTestId('live-camera').waitFor({ state: 'detached' });
      await page.evaluate(() => window.mountCamera(false)); await page.waitForFunction(()=>window.cameraIo.listeners.size===0); assert.equal(await page.evaluate(() => window.cameraIo.listeners.size), 0);
    });
    await test('actual pending file picker cannot send to another Host', {}, async page => {
      await open(page, 'viewer-screens.html');
      await page.getByRole('button', { name: 'File Transfer', exact: true }).click();
      const sheet = page.getByRole('dialog');
      await sheet.getByRole('button', { name: getTranslation('en').viewer.fileSend, exact: true }).click();
      await page.waitForFunction(() => fileIo.picks.length === 1);
      await page.evaluate(async () => { await session.connectHost('192.168.0.43'); fileIo.picks[0].resolve({ name: 'test.txt', size: 1, readBase64: async () => 'YQ==' }); });
      await sheet.getByRole('alert').waitFor();
      assert.equal(await page.evaluate(() => viewerIo.controlCalls.filter(call => call.command === 'sendFileBegin').length), 0);
      assert.equal(await sheet.getByRole('button', { name: getTranslation('en').viewer.fileSend, exact: true }).isDisabled(), false);
    });
    await test('actual Host shows a discovered recent endpoint once and keeps alternate methods aligned', { viewport: { width: 1024, height: 600 } }, async page => {
      const t = getTranslation('en');
      await page.addInitScript(() => {
        window.__viewerNsdEnabled = true;
        window.__viewerStoredValues = {
          'leftcar.language': 'en',
          'leftcar.recent_hosts': JSON.stringify([{ host: '192.168.0.42', port: 7777, name: 'Desk', lastConnected: Date.now() }]),
        };
      });
      await open(page, 'host.html');
      const desk = page.getByRole('button', { name: `${t.common.connect}: Desk, 192.168.0.42:7777`, exact: true });
      const qr = page.getByRole('button', { name: t.viewer.btnQrConnect, exact: true });
      await desk.waitFor();
      const before = await qr.boundingBox();
      await page.evaluate(() => {
        for (const found of viewerIo.nativeListeners.get('leftcar:host-found')) {
          found({ host: '192.168.0.42', port: 7777, name: 'Desk' });
          found({ host: '192.168.0.43', port: 7777, name: 'Other desk' });
          found({ host: '192.0.2.1', port: 7777, name: 'Rejected address' });
          found({ host: '192.168.0.44', port: 7777, name: 'Lost before validation' });
          for (const lost of viewerIo.nativeListeners.get('leftcar:host-lost')) lost('Lost before validation');
        }
      });
      await page.getByText(new RegExp(t.viewer.discoveredNow)).waitFor();
      assert.equal(await page.getByText(/Rejected address|Lost before validation/).count(), 0);
      assert.equal(await desk.count(), 1);
      assert.equal(await page.getByRole('button', { name: /Other desk/ }).count(), 1);
      const after = await qr.boundingBox();
      assert.deepEqual(after, before);
      await page.setViewportSize({ width: 360, height: 640 });
      await bounds(page);
    });
    await test('actual Host distinguishes saved computers with the same name', {}, async page => {
      const t = getTranslation('en');
      const hosts = ['192.168.0.42', '192.168.0.43'];
      await page.addInitScript(hosts => {
        window.__viewerStoredValues = {
          'leftcar.language': 'en',
          'leftcar.recent_hosts': JSON.stringify(hosts.map(host => ({ host, port: 7777, name: 'Desk', lastConnected: Date.now() }))),
        };
      }, hosts);
      await open(page, 'host.html');
      for (const host of hosts) {
        await page.getByText(`${host}:7777`, { exact: true }).waitFor();
        await page.getByRole('button', { name: `${t.viewer.deleteHost}: Desk, ${host}:7777`, exact: true }).waitFor();
      }
    });
    await test('actual Catalog keeps the identity of the connected computer', {}, async page => {
      await page.addInitScript(() => {
        window.__viewerStoredValues = {
          'leftcar.language': 'en',
          'leftcar.recent_hosts': JSON.stringify([{ host: 'workstation.local', aliases: ['192.168.0.42'], port: 7777, name: 'Studio Mac', lastConnected: Date.now() }]),
        };
      });
      await open(page, 'viewer-screens.html');
      await page.getByText(getTranslation('en').viewer.connectedBadge, { exact: true }).waitFor();
      await page.getByText('Studio Mac', { exact: true }).waitFor();
    });
    await test('actual Catalog prefers the connected address over a conflicting saved alias', {}, async page => {
      await page.addInitScript(() => {
        window.__viewerStoredValues = {
          'leftcar.language': 'en',
          'leftcar.recent_hosts': JSON.stringify([
            { host: '192.168.0.43', aliases: ['192.168.0.42'], port: 7777, name: 'Office PC', lastConnected: 2 },
            { host: '192.168.0.42', port: 7777, name: 'Studio Mac', lastConnected: 1 },
          ]),
        };
      });
      await open(page, 'viewer-screens.html');
      await page.getByText('Studio Mac', { exact: true }).waitFor();
      assert.equal(await page.getByText('Office PC', { exact: true }).count(), 0);
    });
    await test('actual resolution presets expose pixel dimensions and update the active selection', {}, async page => {
      const t = getTranslation('en');
      await page.addInitScript(() => { window.__viewerStoredValues = { 'leftcar.language': 'en' }; });
      await open(page, 'viewer-screens.html');
      await page.getByRole('button', { name: /^Open:/ }).click();
      await page.waitForFunction(() => viewerIo.preparations.length === 1);
      await page.evaluate(() => viewerIo.preparations[0].resolve());
      await page.waitForFunction(() => viewerIo.opened.length === 1);
      await page.evaluate(() => viewerIo.opened[0].resolve('fixture-native'));
      await page.getByRole('button', { name: t.viewer.changeResolution, exact: true }).click();
      const dialog = page.getByRole('dialog');
      const preset = dialog.getByRole('button', { name: '4K', exact: true });
      await preset.waitFor();
      const cdp = await page.context().newCDPSession(page);
      const { nodes } = await cdp.send('Accessibility.getFullAXTree');
      const node = nodes.find(node => node.role?.value === 'button' && node.name?.value === '4K');
      assert.equal(node?.description?.value, '3840 × 2160');
      await preset.press('Enter');
      assert.equal(await preset.getAttribute('aria-pressed'), 'true');
      assert.equal(await dialog.getByRole('textbox', { name: t.viewer.customWidthA11y }).inputValue(), '3840');
      assert.equal(await dialog.getByRole('textbox', { name: t.viewer.customHeightA11y }).inputValue(), '2160');
    });
    await test('actual Catalog opens two displays and stops one without removing the other', {}, async page => {
      await page.addInitScript(() => {
        window.__viewerStoredValues = { 'leftcar.language': 'en' };
        window.__viewerCatalogDisplays = ['Primary display', 'Second display'].map((name, index) => ({
          sourceId: `macos:display:${index}`, index, name, width: 1920, height: 1080,
        }));
      });
      await open(page, 'viewer-screens.html');
      const firstOpen = page.getByRole('button', {name:'Open: Primary display'});
      const secondOpen = page.getByRole('button', {name:'Open: Second display'});
      await secondOpen.waitFor();
      const row = await firstOpen.locator('..').boundingBox();
      const button = await firstOpen.boundingBox();
      assert.equal(row.x, 16);
      assert.equal(page.viewportSize().width - row.x - row.width, row.x);
      assert.equal(button.y - row.y, 6);
      assert.equal(row.y + row.height - button.y - button.height, 6);
      assert.ok((await secondOpen.boundingBox()).y > button.y);
      await page.setViewportSize({width:960,height:640});
      await page.waitForFunction(() => {
        const [a,b] = [...document.querySelectorAll('button[aria-label^="Open: "]')].map(el => el.getBoundingClientRect());
        return a && b && b.x > a.right && Math.abs(b.y - a.y) < 1;
      });
      const leftCard = await firstOpen.locator('..').boundingBox();
      const rightCard = await secondOpen.locator('..').boundingBox();
      assert.equal(leftCard.x, 24);
      assert.equal(leftCard.width, rightCard.width);
      assert.equal(rightCard.x - leftCard.x - leftCard.width, 8);
      assert.equal(page.viewportSize().width - rightCard.x - rightCard.width, leftCard.x);
      for (const [index, name] of ['Primary display', 'Second display'].entries()) {
        if (index > 0) {
          const switcher = page.getByRole('button', { name: getTranslation('en').viewer.switchSourceLabel, exact: true });
          assert.equal(await switcher.getAttribute('aria-expanded'), 'false');
          await switcher.click();
          await page.getByRole('button', { name, exact: true }).waitFor();
          await switcher.click();
          assert.equal(await page.getByRole('button', { name, exact: true }).count(), 0);
          const viewAgain = page.getByRole('button', { name: 'View again: Primary display', exact: true });
          const openAnother = page.getByRole('button', { name: `${getTranslation('en').viewer.openNewWindow}: ${name}`, exact: true });
          assert.ok((await openAnother.boundingBox()).x > (await viewAgain.boundingBox()).x);
          await bounds(page);
          await page.screenshot({ path: `${process.env.UI_TEST_DIR || '/tmp/leftcar-task4-ui'}/viewer-split.png` });
          await page.setViewportSize({ width: 360, height: 640 });
          await bounds(page);
          assert.ok((await openAnother.boundingBox()).y > (await viewAgain.boundingBox()).y);
          await page.setViewportSize({ width: 960, height: 640 });
        }
        const verb = index === 0 ? getTranslation('en').common.open : getTranslation('en').viewer.openNewWindow;
        await page.getByRole('button', { name: `${verb}: ${name}`, exact: true }).click();
        await page.waitForFunction(i => viewerIo.preparations.length === i + 1, index);
        await page.evaluate(i => viewerIo.preparations[i].resolve(), index);
        await page.waitForFunction(i => viewerIo.opened.length === i + 1, index);
        await page.evaluate(i => viewerIo.opened[i].resolve(`stream-${i}`), index);
      }
      const closeScreen = getTranslation('en').viewer.closeScreen;
      const closePrimary = page.getByRole('button', { name: `${closeScreen}: Primary display`, exact: true });
      const closeSecondary = page.getByRole('button', { name: `${closeScreen}: Second display`, exact: true });
      await closeSecondary.waitFor();
      const preview = source => page.getByRole('button', {name: `${getTranslation('en').viewer.previewScreen}: ${source}`, exact:true});
      const previewSecond = preview('Second display');
      assert.equal(await page.evaluate(() => viewerIo.previews.length), 0);
      await previewSecond.click();
      await page.waitForFunction(() => viewerIo.previews.length === 1);
      assert.deepEqual(await page.evaluate(() => viewerIo.previews.map(({id,generation}) => [id,generation])), await page.evaluate(() => [[`src-${viewerIo.opened[1].port}`, '2']]));
      await page.evaluate(() => viewerIo.previews[0].resolve(null));
      await page.getByText(getTranslation('en').viewer.previewUnavailable, {exact:true}).waitFor();
      await previewSecond.click();
      await page.evaluate(() => viewerIo.previews[1].resolve(document.createElement('canvas').toDataURL()));
      await page.getByRole('img', {name:'Second display · Preview screen'}).waitFor();
      await page.getByRole('button', {name:'Preview screen: Second display · Close', exact:true}).click();
      assert.equal(await page.getByRole('img', {name:'Second display · Preview screen'}).count(), 0);
      assert.equal(await page.evaluate(() => viewerIo.focusedStreams.length), 0);
      await page.getByRole('button', { name: 'View again: Second display', exact: true }).click();
      await page.waitForFunction(() => viewerIo.focusedStreams.length === 1);
      assert.deepEqual(await page.evaluate(() => viewerIo.focusedStreams[0]),
        await page.evaluate(() => ({ id: `src-${viewerIo.opened[1].port}`, generation: '2' })));
      assert.equal(await page.evaluate(() => viewerIo.opened.length), 2);
      await preview('Primary display').click();
      await page.waitForFunction(() => viewerIo.previews.length === 3);
      await closePrimary.click();
      await page.waitForFunction(() => viewerIo.closes.length === 1);
      await page.evaluate(() => viewerIo.closes[0].resolve());
      const verb = getTranslation('en').viewer.openNewWindow;
      await page.getByRole('button', { name: `${verb}: Primary display`, exact: true }).waitFor();
      assert.equal(await closePrimary.count(), 0);
      assert.equal(await closeSecondary.count(), 1);
      await page.evaluate(async () => { viewerIo.previews[2].resolve(document.createElement('canvas').toDataURL()); await new Promise(requestAnimationFrame); });
      assert.equal(await page.getByRole('img', {name:/ · Preview screen$/}).count(), 0);
      assert.equal(await page.getByRole('button', { name: `${verb}: Second display`, exact: true }).count(), 0);
    });
    await test('actual Catalog drops the connected label and open action when control closes', {}, async page => {
      const t = getTranslation('en');
      await page.addInitScript(() => { window.__viewerStoredValues = { 'leftcar.language': 'en' }; });
      await open(page, 'viewer-screens.html');
      const openScreen = page.getByRole('button', { name: /^Open:/ });
      await openScreen.waitFor();
      await page.getByText('192.168.0.42:7777', { exact: true }).waitFor();
      await page.evaluate(() => session.controlClient().close());
      await page.getByText(t.viewer.connectionLostError, { exact: true }).waitFor();
      assert.equal(await page.getByText(t.viewer.connectedBadge, { exact: true }).count(), 0);
      assert.equal(await openScreen.isDisabled(), true);
      assert.equal(await page.getByRole('toolbar', {name:t.viewer.catalogTools}).count(), 0);
      await page.getByRole('alert').getByRole('button', {name:t.viewer.btnChangeHost, exact:true}).waitFor();
      await bounds(page);
      await page.screenshot({ path: `${process.env.UI_TEST_DIR || '/tmp/leftcar-task4-ui'}/viewer-recovery.png` });
      await page.getByRole('button', { name: t.common.retry, exact: true }).click();
      await page.getByText(t.viewer.connectedBadge, { exact: true }).waitFor();
      assert.equal(await openScreen.isEnabled(), true);
      assert.equal(await page.getByText(t.viewer.connectionLostError, { exact: true }).count(), 0);
    });
    await test('actual Host discovery failure provides retry and cleans up', {}, async page => {
      await page.addInitScript(() => { window.__viewerNsdEnabled = true; window.__viewerStoredValues = { 'leftcar.language': 'en' }; });
      await open(page, 'host.html');
      await page.waitForFunction(() => viewerIo.discoveryStarts === 1);
      await page.evaluate(() => viewerIo.nativeListeners.get('leftcar:discovery-failed').forEach(listener => listener()));
      await page.getByText(getTranslation('en').viewer.discoveryFailed,{exact:true}).waitFor();
      await page.getByRole('button', { name: 'Retry', exact: true }).click();
      await page.waitForFunction(() => viewerIo.discoveryStarts === 2);
      await page.evaluate(() => window.mountHost(false));
      await page.waitForFunction(()=>[...viewerIo.nativeListeners.values()].every(listeners=>listeners.size===0));
      assert.equal(await page.evaluate(() => [...viewerIo.nativeListeners.values()].reduce((total, listeners) => total + listeners.size, 0)), 0);
      assert.ok(await page.evaluate(() => viewerIo.discoveryStops) >= 1);
    });
  } finally { await browser.close(); }
  if (failures) process.exitCode = 1;
})().catch(error => { console.error(error); process.exitCode = 1; });
