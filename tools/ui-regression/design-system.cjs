const { chromium } = require(process.env.PLAYWRIGHT_CORE_PATH || 'playwright-core');
const assert = require('node:assert/strict');
(async () => {
  const browser = await chromium.launch({ headless: true });
  try {
    for (const theme of ['light', 'dark']) {
      const page = await browser.newPage({ viewport: { width: 360, height: 640 }, colorScheme: theme });
      const errors = [];
      page.on('pageerror', error => errors.push(String(error)));
      await page.goto(`file://${process.env.UI_TEST_DIR || '/tmp/leftcar-task4-ui'}/design-system-viewer.html`);
      const save = page.getByRole('button', { name: 'Save', exact: true });
      await save.waitFor();
      const actual = await save.evaluate(button => {
        const toRgb = hex => `rgb(${parseInt(hex.slice(1,3),16)}, ${parseInt(hex.slice(3,5),16)}, ${parseInt(hex.slice(5,7),16)})`;
        const palette = window.designPalette[matchMedia('(prefers-color-scheme: dark)').matches ? 'dark' : 'light'];
        const style = getComputedStyle(button);
        const label = button.querySelector('span') ?? button;
        return { width: button.getBoundingClientRect().width, height: button.getBoundingClientRect().height,
          background: style.backgroundColor, expectedBackground: toRgb(palette.btnPrimaryBg),
          color: getComputedStyle(label).color, expectedColor: toRgb(palette.btnPrimaryText),
          font: getComputedStyle(label).fontSize };
      });
      assert.ok(actual.width >= 48 && actual.height >= 48, 'viewer target is too small');
      assert.equal(actual.background, actual.expectedBackground, `viewer/${theme} action background must resolve from shared tokens`);
      assert.equal(actual.color, actual.expectedColor, `viewer/${theme} action text must resolve from shared tokens`);
      assert.equal(actual.font, '14px');
      await save.focus();
      assert.equal(await save.evaluate(button => getComputedStyle(button).outlineWidth), '2px', 'native action focus must be visible');
      await save.click();
      assert.equal(await save.isDisabled(), true);
      assert.equal(await save.getAttribute('aria-busy'), 'true');
      await save.evaluate(button => button.click());
      assert.equal(await page.evaluate(() => window.designClicks), 1, 'busy action admitted another write');
      assert.equal(await page.getByRole('tab', { name: 'Tab' }).getAttribute('aria-selected'), 'true');
      assert.deepEqual(errors, []);
      console.log(`PASS viewer ${theme} compiled actions, targets, busy admission and semantics`);
      await page.close();
    }
  } finally { await browser.close(); }
})().catch(error => { console.error(error); process.exitCode = 1; });
