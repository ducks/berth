import { chromium, firefox } from 'playwright'
import { AxeBuilder } from '@axe-core/playwright'
import assert from 'node:assert/strict'
import { createServer } from 'node:http'
import { once } from 'node:events'
import { existsSync } from 'node:fs'
import { readFile, mkdir, writeFile } from 'node:fs/promises'
import sharp from 'sharp'

const mime={html:'text/html',css:'text/css',js:'text/javascript',svg:'image/svg+xml',woff2:'font/woff2',webp:'image/webp',png:'image/png'}
const server=createServer(async(req,res)=>{
  const path=req.url.slice(1)+(req.url.endsWith('/')?'index.html':'')
  try{
    if(!/^(?:(?:docs|roadmap)\/)?[\w.-]+$/.test(path)) throw Error()
    const data=await readFile('dist/'+path)
    res.writeHead(200,{'Content-Type':mime[path.split('.').pop()]})
    res.end(data)
  }catch{res.writeHead(404).end()}
})
server.listen(0,'127.0.0.1')
await once(server,'listening')
const url='http://127.0.0.1:'+server.address().port+'/'
await mkdir('proofs',{recursive:true})
const widths=[[1536,1024],[1440,900],[1280,800],[1024,768],[900,820],[768,1024],[390,844],[320,740]]
const issues=[]
const results=[]
const selectors=['header .brand','.eyebrow','h1>span:first-child','.period','.primary','.harbor','.terminal','.diagram svg','#docs h2']
const targets=[[32,15],[32,147],[24,202],[532,369],[32,499],[336,92],[24,673],[896,737],[26,940]]
function compare(boxes){
  boxes.forEach(({x,y},i)=>{
    const [left,top]=targets[i]
    assert(Math.abs(x-left)<=8 && Math.abs(y-top)<=8,selectors[i]+' moved to '+x+','+y)
  })
  assert(Math.abs(boxes[2].width-670)<9,'headline width')
}
async function proofs(shift,shot){
  const original='art/references/'+shift+'.png'
  if(!existsSync(original))return
  const overlay=await sharp(shot).ensureAlpha(.5).png().toBuffer()
  await sharp(original).composite([{input:overlay}]).png().toFile('proofs/'+shift+'-overlay.png')
  await sharp(original).extend({right:1536,background:'white'}).composite([{input:shot,left:1536,top:0}]).png().toFile('proofs/'+shift+'-pair.png')
}
async function ready(page){
  await page.evaluate(async()=>{
    await document.fonts.ready
    await Promise.all([...document.images].map(i=>i.decode()))
    await new Promise(requestAnimationFrame)
  })
}
function monitor(page){
  page.on('pageerror',err=>issues.push(err.message))
  page.on('console',msg=>{if(msg.type()==='error')issues.push(msg.text())})
  page.on('response',res=>{if(res.status()>=400)issues.push(res.url())})
  page.on('request',req=>{if(!req.url().startsWith(url))issues.push(req.url())})
}
async function audit(page){
  const result=await new AxeBuilder({page}).analyze()
  assert.deepEqual(result.violations.map(v=>[v.id,v.nodes.map(n=>n.target)]),[])
}
async function capture(browser,engine,shift){
  const scheme=shift==='night'?'dark':'light'
  const ctx=await browser.newContext({colorScheme:scheme,reducedMotion:'reduce',deviceScaleFactor:1})
  try{
    const page=await ctx.newPage()
    monitor(page)
    const requests=[]
    page.on('request',r=>{if(r.url().endsWith('.webp'))requests.push(r.url())})
    await page.goto(url)
    await ready(page)
    assert.deepEqual(requests,[url+'harbor-'+shift+'.webp'])
    const fonts=await page.evaluate(()=>[...document.fonts].filter(f=>f.status==='loaded').map(f=>f.family))
    for(const f of ['Inter','Jet','Sign']) assert(fonts.includes(f),f+' not loaded')
    assert.equal(await page.locator('h1').count(),1)
    assert.equal(await page.locator('h1').textContent(),'Works on your computer.')
    assert.equal(await page.locator('#toml').textContent(),(await readFile('../examples/five-node/berth.toml','utf8')).trim())
    for(const [width,height] of widths){
      await page.setViewportSize({width,height})
      await ready(page)
      const stem='proofs/'+engine+'-'+shift+'-'+width
      const boxes=await page.evaluate(list=>list.map(s=>document.querySelector(s).getBoundingClientRect().toJSON()),selectors)
      const overflow=await page.evaluate(()=>document.documentElement.scrollWidth-innerWidth)
      assert.equal(overflow,0,stem+' overflow '+overflow)
      assert(boxes[4].bottom<=boxes[6].y)
      assert(boxes[6].y>=boxes[5].bottom-1)
      if(width===1536){
        compare(boxes)
        assert.throws(()=>compare(boxes.map((r,i)=>i===6?{...r,y:r.y+20}:r)),/moved/)
        results.push({engine,shift,fonts,geometry:Object.fromEntries(selectors.map((s,i)=>[s,boxes[i]]))})
      }
      const shot=await page.screenshot({path:stem+'.png'})
      if(engine==='chromium'&&width===1536)await proofs(shift,shot)
      if([390,1536].includes(width)){
        await page.screenshot({path:stem+'-full.png',fullPage:true})
        if(engine==='chromium')await audit(page)
      }
    }
    // Simulate 200% page zoom at 1536px with its equivalent layout viewport.
    await page.setViewportSize({width:768,height:512})
    await page.addStyleTag({content:'html{font-size:200%}'})
    assert(await page.evaluate(()=>document.documentElement.scrollWidth<=innerWidth),'large type overflow')
    console.log(engine,shift,fonts,'verified',widths.length,'viewports')
  }finally{await ctx.close()}
}
async function interactions(browser){
  const page=await browser.newPage({viewport:{width:390,height:844},colorScheme:'light'})
  monitor(page)
  page.setDefaultTimeout(4000)
  await page.goto(url)
  await ready(page)
  const toggle=page.locator('#shift')
  const mode = shift=>page.waitForFunction(s=>document.documentElement.dataset.shift===s && document.querySelector('.harbor img').src.endsWith(s+'.webp'),shift)
  await page.emulateMedia({colorScheme:'dark'})
  await mode('night')
  await toggle.press('Enter')
  await mode('day')
  await page.reload()
  await mode('day')
  await page.locator('#system').click()
  await mode('night')
  await page.locator('#menu').press('Enter')
  assert(await page.locator('#nav a:first-child').evaluate(a=>a===document.activeElement))
  await page.keyboard.press('Escape')
  assert(await page.locator('#menu').evaluate(a=>a===document.activeElement))
  assert(await page.locator('#nav').isHidden())
  const docsLinks = new Set()
  for (const [path,title] of [['/docs/','Using Berth.'],['/roadmap/','Roadmap.'],['/','Works on your computer.']]) {
    await page.locator('#menu').click()
    await page.locator(`#nav a[href="${path}"]`).click()
    await page.waitForURL(url+path.slice(1))
    await page.reload()
    assert.equal(await page.locator('h1').textContent(),title)
    assert.equal(await page.locator('#nav [aria-current]').getAttribute('href'),path)
    assert.equal(await page.locator('link[rel=canonical]').getAttribute('href'),'https://berth.getmoist.dev'+path)
    if(path==='/docs/') {
      for(const id of await page.locator('[id]').evaluateAll(nodes=>nodes.map(node=>node.id))) docsLinks.add('/docs/#'+id)
    }
    for(const anchor of await page.locator('a').all()){
      const href=await anchor.getAttribute('href')
      if(href.startsWith('#')) assert.equal(await page.locator(href).count(),1,href)
      else assert(/^https:\/\/(github.com|crates.io)\//.test(href)||['/','/docs/','/roadmap/'].includes(href)||docsLinks.has(href),href)
    }
    if(path==='/') break
    await toggle.click()
    assert.equal(await page.locator('html').getAttribute('data-shift'),path==='/docs/'?'day':'night')
    for(const width of [320,390,768,1536]){
      await page.setViewportSize({width,height:844})
      await page.evaluate(()=>document.fonts.ready)
      assert(await page.evaluate(()=>document.documentElement.scrollWidth<=innerWidth),path+' overflow '+width)
      if(width===1536||width===390){
        await page.screenshot({path:'proofs/'+browser.browserType().name()+'-'+path.split('/')[1]+'-'+width+'.png',fullPage:true})
      }
    }
    await page.setViewportSize({width:390,height:844})
  }
  await page.locator('#system').click()
  const release = (await readFile('../Cargo.toml','utf8')).match(/^version = "([0-9.]+)"$/m)[1]
  assert.equal(await page.locator('header .version').textContent(),'v'+release)
  assert.equal(await page.locator('#nix-install').textContent(),'nix profile install github:ducks/berth')
  assert.equal(await page.locator('#cargo-install').textContent(),'cargo install freenet-berth --locked')
  const play = page.locator('.playback')
  const output = page.locator('#recording code')
  const {events} = JSON.parse(await readFile('startup.json','utf8'))
  const transcript = events.map(([,chunk])=>chunk).join('')
  assert.equal(transcript.match(/^node-\d +alive/gm).length,5)
  assert(!transcript.includes('/tmp/'))
  await play.click()
  await page.waitForFunction(()=>document.querySelector('#recording code').textContent.includes('ber'))
  await play.click()
  const paused = await output.textContent()
  await page.waitForTimeout(180)
  assert.equal(await output.textContent(), paused)
  await play.click()
  await page.locator('[data-state=ended]').waitFor({timeout:events.at(-1)[0]+2500})
  assert.equal(await output.textContent(), transcript)
  await play.click()
  assert.equal(await play.textContent(),'Pause')
  await page.locator('#close-recording').click()
  assert(await page.locator('.readout').isVisible())
  await page.emulateMedia({reducedMotion:'reduce'})
  await page.getByRole('button',{name:'View startup'}).waitFor()
  await play.click()
  assert.equal(await output.textContent(), transcript)
  await page.locator('#close-recording').click()
  await page.evaluate(()=>Object.defineProperty(navigator,'clipboard',{configurable:true,value:{writeText:async text=>window.copied=text}}))
  for(const button of await page.locator('[data-copy]').all()){
    const id=await button.getAttribute('data-copy')
    await button.click()
    assert.equal(await page.evaluate(()=>window.copied),id==='up'?'berth up':await page.locator('#'+id).textContent())
    assert.equal(await button.evaluate(el=>el.previousElementSibling.textContent),'Copied')
  }
  await page.evaluate(()=>navigator.clipboard.writeText=async()=>{throw Error('denied')})
  await page.locator('[data-copy=up]').click()
  assert.equal(await page.evaluate(()=>getSelection().toString()),'berth up')
  assert.match(await page.locator('.terminal [role=status]').textContent(),/Ctrl/)
  for(const [i,pair] of ['02 and 03','01 and 05','01 and 04','03 and 05','02 and 04'].entries()){
    await page.locator('.chart button').nth(i).press('Enter')
    assert((await page.locator('#neighbors').textContent()).includes(pair))
    assert.equal(await page.locator('.chart .active').count(),2)
  }
  await page.addInitScript(()=>Object.defineProperty(window,'localStorage',{get(){throw Error('blocked')}}))
  await page.reload()
  await mode('night')
  await toggle.click()
  await mode('day')
  await page.close()
  for(const colorScheme of ['light','dark']){
    const staticPage=await browser.newPage({javaScriptEnabled:false,colorScheme,viewport:{width:320,height:740}})
    monitor(staticPage)
    await staticPage.goto(url)
    assert(await staticPage.locator('#nav').isVisible())
    assert(await staticPage.locator('.harbor img').evaluate((img,theme)=>img.naturalWidth===1200 && img.currentSrc.endsWith(theme+'.webp'),colorScheme==='dark'?'night':'day'))
    assert.equal(await staticPage.locator('.chart button:visible').count(),5)
    await staticPage.close()
  }
}
try{
  for(const engine of [chromium,firefox]){
    const browser=await engine.launch({executablePath:process.env[engine.name().toUpperCase()+'_PATH']})
    try{
      console.log(engine.name(),browser.version())
      for(const shift of ['day','night'])await capture(browser,engine.name(),shift)
      await interactions(browser)
    }finally{await browser.close()}
  }
  assert.deepEqual(issues,[])
  await writeFile('proofs/measurements.json',JSON.stringify(results,null,2))
  console.log('Interaction, accessibility and resource checks passed')
}finally{server.close()}
