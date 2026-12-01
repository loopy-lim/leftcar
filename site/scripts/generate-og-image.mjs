import { readFile } from 'node:fs/promises';
import { fileURLToPath } from 'node:url';
import { chromium } from 'playwright-core';

const mark = await readFile(new URL('../public/favicon.svg', import.meta.url));
const browser = await chromium.launch();
try {
  const page = await browser.newPage({ viewport: { width: 1200, height: 630 } });
  await page.setContent(`<html lang="ko"><meta charset="utf-8"><style>
    * { box-sizing: border-box } body { margin: 0; background: #0b0e14; color: #e6ebf4; font: 600 36px/1.25 'Noto Sans CJK KR', sans-serif; padding: 72px 88px }
    header { display: flex; align-items: center; gap: 20px } h1 { margin: 60px 0 24px; font-size: 84px; letter-spacing: -.045em } p { margin: 0; font-size: 32px; color: #a6cfc0 }
  </style><header><img width="72" height="72" alt="" src="data:image/svg+xml;base64,${mark.toString('base64')}">Leftcar</header><h1>컴퓨터 화면을<br>Android에서 여세요.</h1><p>Mac · Windows → Android</p></html>`);
  await page.screenshot({ path: fileURLToPath(new URL('../public/og-image.png', import.meta.url)) });
} finally {
  await browser.close();
}
