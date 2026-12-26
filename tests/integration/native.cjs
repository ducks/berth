const [driver,key,first,second] = process.argv.slice(2);
let phase='launch';
async function run(){
  const {firefox}=require(driver);
  const browser=await firefox.launch();
  try {
    const page=await browser.newPage();
    phase='load';
    await page.goto('http://127.0.0.1:'+process.env.BERTH_API_PORT+'/v1/contract/web/'+key+'/');
    const app=page.frameLocator('iframe#app');
    phase='preview entry';
    await app.getByText(first,{exact:true}).waitFor();
    await app.locator('[name=name]').fill('Native');
    await app.locator('[name=message]').fill(second);
    phase='write';
    await app.locator('form button').click();
    await app.getByText(second,{exact:true}).waitFor();
    await page.reload();
    phase='reload';
    await app.getByText(second,{exact:true}).waitFor();
  } finally {await browser.close()}
}
run().catch(()=>{console.error('Native guestbook failed at',phase);process.exitCode=1});
