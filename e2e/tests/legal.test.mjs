// Scenario 8: the core's legal pages in Chromium with **JavaScript off** — the privacy
// notice, the terms and the notice form — carry no script and pass the accessibility audit
// in every language, and a notice can be sent without an account.

import { after, before, describe, test } from 'node:test';
import assert from 'node:assert/strict';
import { audit, launchBrowser, newContext, shot, startConstellation, text } from '../lib/harness.mjs';

let world;
let browser;

before(async () => {
  world = await startConstellation({});
  browser = await launchBrowser();
});

after(async () => {
  await browser?.close();
  await world?.stop();
});

describe('the core\'s legal pages', () => {
  test('8a. privacy notice, terms and notice form in seven languages', async () => {
    const { context, problems } = await newContext(browser, { javaScriptEnabled: false, viewport: { width: 390, height: 844 } });
    const page = await context.newPage();
    for (const lang of ['fr', 'en', 'de', 'es', 'it', 'nl', 'pt']) {
      for (const path of [`/confidentialite?lang=${lang}&p=septante`, `/conditions?lang=${lang}`, `/signaler?lang=${lang}`]) {
        await page.goto(`${world.server}${path}`);
        assert.equal(await page.getAttribute('html', 'lang'), lang);
        assert.ok(!/<script/i.test(await page.content()), `${path}: no script`);
        assert.deepEqual(await audit(page), [], `${path}: accessibility`);
        const overflow = await page.evaluate(() => document.documentElement.scrollWidth - window.innerWidth).catch(() => 0);
        assert.ok(overflow <= 0, `${path}: no sideways scrolling`);
        if (lang === 'fr') await shot(page, `8-${path.split('?')[0].slice(1)}`);
      }
    }
    assert.deepEqual(problems, [], 'console errors or requests to other hosts');
    await context.close();
  });

  test('8b. a notice is sent and acknowledged with a reference', async () => {
    const { context } = await newContext(browser, { javaScriptEnabled: false, viewport: { width: 390, height: 844 } });
    const page = await context.newPage();
    await page.goto(`${world.server}/`);
    await page.click('#report');
    await page.fill('#notice-location', 'Le Horla');
    await page.fill('#notice-explanation', 'Ce texte est le mien.');
    await page.fill('#notice-email', 'autrice@exemple.fr');
    await page.check('#notice-good-faith');
    await page.click('#notice-send');
    assert.match(await text(page, '#notice-received'), /n_[0-9a-f]{16}/);
    await context.close();
  });
});
