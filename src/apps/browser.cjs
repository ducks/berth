// Runs only via berth exec. Never echo browser exceptions, URLs or page text.
async function run() {
  const [modulePath, id, mode] = process.argv.slice(2);
  const {firefox} = require(modulePath);
  const browser = await firefox.launch({headless: mode === 'headless', timeout: 20000});
  try {
    const page = await browser.newPage();
    const url = 'http://127.0.0.1:' + process.env.BERTH_API_PORT + '/v1/contract/web/' + id + '/';
    const response = await page.goto(url, {timeout: 20000});
    if (!response?.ok()) throw Error();
    const frame = page.frameLocator('iframe#app');
    await frame.locator('body').waitFor({state: 'attached', timeout: 15000});
    if (!page.frames().some(f => f.parentFrame() && f.url().startsWith(url))) throw Error();
    if (mode === 'display') {
      console.error('Lab frame loaded. Close the disposable Firefox window to finish.');
      if (!page.isClosed()) await page.waitForEvent('close', {timeout: 0});
    }
  } finally {
    await browser.close();
  }
}
run().catch(() => { process.exitCode = 1; });
