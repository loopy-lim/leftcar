const { chromium } = require('playwright-core');
const assert = require('node:assert/strict');
(async () => {
  const browser = await chromium.launch({ headless: true });
  try {
    const page = await browser.newPage();
    const violations = [];
    await page.exposeFunction('recordViolation', directive => violations.push(directive));
    await page.addInitScript(() => document.addEventListener('securitypolicyviolation', event => window.recordViolation(event.effectiveDirective)));
    await page.goto(`file://${process.env.UI_TEST_DIR || '/tmp/leftcar-task4-ui'}/host-csp.html?dashboard`);
    await page.getByRole('button', { name: 'Host Settings', exact: true }).click();
    await page.getByRole('dialog', { name: 'Host Settings', exact: true }).waitFor();
    await page.evaluate(() => {
      const script = document.createElement('script');
      script.textContent = 'window.untrustedScriptRan = true';
      document.body.append(script);
    });
    assert.equal(await page.evaluate(() => window.untrustedScriptRan), undefined, 'untrusted inline script must not execute');
    assert.equal(await page.evaluate(async () => {
      try { await fetch('https://example.invalid/untrusted'); return false; }
      catch { return true; }
    }), true, 'remote connection must be blocked');
    await page.waitForFunction(() => window.untrustedScriptRan === undefined);
    await page.waitForTimeout(30);
    assert(violations.includes('script-src-elem'));
    assert(violations.includes('connect-src'));
    await page.keyboard.press('Escape');
    await page.evaluate(() => window.settle('list_paired_device_state', { revision: 0, devices: [] }));
    await page.evaluate(() => {
      // Pairing waits for a first status answer, so give the dashboard one.
      for (const [command, value] of Object.entries({
        get_status: { sessions: [] }, get_input_permission: true, get_screen_permission: true,
        get_host_platform: 'macos', get_control_port: 7777, get_lan_ip: '192.168.0.42', list_input_requests: [],
      })) while (pendingCount(command)) settle(command, value);
    });
    await page.waitForFunction(() => [...document.querySelectorAll('button')].some(button => button.textContent.trim() === 'Share my screen' && !button.disabled));
    await page.getByRole('button', { name: 'Share my screen', exact: true }).click();
    const pairing = page.getByRole('dialog', { name: 'Generate Pairing Code', exact: true });
    await pairing.waitFor();
    await page.waitForFunction(() => pendingCount('begin_pairing') === 1);
    await page.evaluate(() => window.settle('begin_pairing', { offer_id: 'csp-fixture-offer', qr_payload: 'leftcar://pair?fixture=1', code: '123456', expires_in_secs: 120 }));
    await pairing.getByRole('img').waitFor();
    assert.equal(await pairing.getByRole('img').evaluate(img => img.naturalWidth > 0 && img.src.startsWith('data:image/')), true, 'local pairing QR data image must remain usable');
    assert.equal(await pairing.getByText(/Remaining time.*02:0[1-9]/i).count(), 0);
    await page.evaluate(() => {
      while (pendingCount('get_lan_ip')) settle('get_lan_ip', '192.168.0.42');
      while (pendingCount('get_control_port')) settle('get_control_port', 7777);
    });
    const address = pairing.getByText('Computer Address:', { exact: true });
    await address.click();
    await pairing.getByText('192.168.0.42:7777', { exact: true }).waitFor();
    await pairing.getByRole('button', { name: 'Copy Address', exact: true }).waitFor();
    await page.keyboard.press('Escape');
    await pairing.waitFor({ state: 'detached' });
    await page.waitForFunction(() => pendingCount('cancel_pairing') === 1);
    console.log('PASS Host CSP allows a one-click local QR, cancels it on close and blocks untrusted scripts and connections');
  } finally { await browser.close(); }
})().catch(error => { console.error(error); process.exitCode = 1; });
