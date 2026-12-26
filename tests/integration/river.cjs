// Both peers on the same private loopback. Never log invite codes or page output.
const [driver,key] = process.argv.slice(2);
let phase = 'launch';
const nonce = process.argv[5] || require('node:crypto').randomUUID();
async function run() {
  const {firefox} = require(driver);
  const browser = await firefox.launch();
  try {
    async function peer(port) {
      const page = await browser.newPage({viewport:{width:1400,height:900}});
      page.setDefaultTimeout(25000);
      await page.goto('http://127.0.0.1:'+port+'/v1/contract/web/'+key+'/');
      const app = page.frameLocator('iframe#app');
      await app.getByText('Connected',{exact:true}).first().waitFor();
      return {page,app,id:n=>app.getByTestId(n)};
    }
    phase='Alice initialization';
    const alice=await peer(process.env.BERTH_API_PORT);
    phase='create private room';
    await alice.id('create-room-button').click();
    await alice.id('create-room-nickname-input').fill('Alice');
    await alice.id('create-room-name-input').fill('Lab '+nonce.slice(0,8));
    await alice.id('create-room-private-checkbox').check();
    await alice.id('create-room-submit-button').click();
    await alice.id('message-input').waitFor();
    console.log('Alice private room created');
    phase='invite generation';
    await alice.id('invite-member-button').click();
    const code=await alice.id('invite-code-input').inputValue();
    await alice.id('invite-member-close-button').click();
    phase='Bob initialization';
    const bob=await peer(process.argv[4]);
    phase='join';
    await bob.id('join-with-code-button').click();
    await bob.id('join-with-code-input').fill(code);
    await bob.id('join-with-code-submit-button').click();
    phase='accept';
    await bob.id('receive-invitation-nickname-input').fill('Bob');
    await bob.id('receive-invitation-accept-button').click();
    phase='membership';
    await bob.id('message-input').waitFor();
    console.log('Bob joined on a separate peer');
    async function send(from,to,msg) {
      await from.id('message-input').fill(msg);
      await from.id('send-message-button').click();
      await to.app.getByText(msg,{exact:true}).first().waitFor({timeout:60000});
    }
    phase='Alice to Bob';
    await send(alice,bob,nonce);
    phase='Bob to Alice';
    await send(bob,alice,'reply '+nonce);
    phase='distinct identities';
    const self = user => user.id('member-list').locator('li:has([data-testid="member-list-self"])').getAttribute('data-testid');
    const a = await self(alice), b = await self(bob);
    if (!a || !b || a === b) throw Error();
    console.log('Distinct member ids and bidirectional delivery passed');
    phase='fresh context recovery';
    await alice.page.close();
    await bob.page.close();
    const again=await peer(process.env.BERTH_API_PORT);
    await again.app.getByText('reply '+nonce,{exact:true}).first().waitFor();
    if (await self(again) !== a) throw Error();
    console.log('Fresh context recovered Alice and reply');
  } finally {await browser.close()}
}
run().catch(()=>{console.error('River failed at',phase);process.exitCode=1});
