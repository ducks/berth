// No injected client, authorization or state. Use only the public UI and
// Raven's logged public shard id. Never print browser text, secrets or URLs.
const [modulePath, key, marker, action, heading] = process.argv.slice(2);
let phase = 'launch Firefox';
async function run() {
  const {firefox} = require(modulePath);
  const browser = await firefox.launch({timeout: 15000});
  try {
    const start = Date.now();
    const page = await browser.newPage();
    let shard, connected = false;
    page.on('console', msg => {
      if (msg.text().startsWith('[user-shard] derived')) {
        shard = msg.text().match(/\b[1-9A-HJ-NP-Za-km-z]{43,44}\b/)?.[0];
      }
    });
    page.on('websocket', ws => {
      if (new URL(ws.url()).pathname === '/v1/contract/command') connected = true;
    });
    let blocked = false;
    if (action === 'offline') {
      // Reject the SDK handshake in this fresh negative-control context only.
      await page.routeWebSocket(/\/v1\/contract\/command/, async ws => {
        blocked = true;
        await ws.close();
      });
    }
    phase = 'load native shell';
    const url = 'http://127.0.0.1:' + process.env.BERTH_API_PORT + '/v1/contract/web/' + key + '/';
    if (!(await page.goto(url)).ok()) throw Error();
    const app = page.frameLocator('iframe#app');
    if (action === 'offline') {
      phase = 'blocked SDK';
      await app.locator('body').waitFor({state:'attached'});
      const deadline = Date.now() + 15000;
      while (!blocked && Date.now() < deadline) await new Promise(r=>setTimeout(r,100));
      if (!blocked || await app.getByText(marker,{exact:true}).count()) throw Error();
      console.error('Command connection rejected. Shell alone did not load the post.');
      return;
    }
    phase = 'onboarding';
    const sidebar = app.locator('aside.sidebar');
    const join = app.locator('.onboarding-input').first();
    await Promise.any([sidebar.waitFor(), join.waitFor()]);
    if (await join.isVisible()) {
      await join.fill('Lab Alice');
      await app.locator('.onboarding-btn', {hasText: 'Join'}).click();
    }
    await sidebar.waitFor();
    phase = 'confirm shell, socket and heading';
    await app.locator('.masthead__title', {hasText: heading}).waitFor();
    await sidebar.getByText('Connected', {exact: true}).first().waitFor();
    if (!connected || !page.frames().some(f => f.parentFrame() && f.url().startsWith(url))) throw Error();
    console.error('Interactive Firefox frame in', Date.now() - start, 'ms');
    if (action !== 'read') {
      phase = 'compose';
      await app.locator('.quickpost').click();
      await app.locator('.compose-modal__textarea').fill(marker);
      await app.locator('.compose-modal__share-check').check();
      await app.locator('.compose-modal__post').click();
      await app.locator('.compose-modal-overlay').waitFor({state:'hidden'});
    }
    async function verify(label) {
      phase = label;
      await app.locator('.feed-tab', {hasText:'Discover'}).click();
      await app.locator('.feed__posts').getByText(marker,{exact:true}).first().waitFor();
      if (!shard) throw Error();
    }
    await verify('Discover ' + action);
    console.log(shard);
    if (action === 'write') {
      await page.reload();
      await verify('Discover after reload');
    }
  } finally {
    await browser.close();
  }
}
run().catch(() => {console.error('Raven failed at',phase); process.exitCode=1});
