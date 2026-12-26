// Real state contract and local preview. All browser contexts and labs are disposable.
import assert from 'node:assert/strict'
import {execFileSync, spawnSync, spawn} from 'node:child_process'
import {randomUUID} from 'node:crypto'
import {once} from 'node:events'
import * as fs from 'node:fs'
import {createRequire} from 'node:module'
import {tmpdir} from 'node:os'
import {resolve, join, basename} from 'node:path'
import {setTimeout as delay} from 'node:timers/promises'
import {get} from 'node:http'

const require = createRequire(new URL('../../site/package.json', import.meta.url))
const {chromium, firefox} = require(process.env.BERTH_PLAYWRIGHT || 'playwright')
const cli = resolve(process.env.BERTH_BIN || 'target/release/berth')
const root = fs.mkdtempSync(join(tmpdir(), 'placeville-'))
const a = join(root,'lab one'), b = join(root,'lab two')
const env = {...process.env, XDG_STATE_HOME:join(root,'trust'), CARGO_TARGET_DIR:join(root,'target')}
const proofs = resolve('target/guestbook')
const nonce = 'You are here. ' + randomUUID()
const log = (...v) => console.log(...v)
const elapsed = start => Math.round(performance.now()-start)
const read = path => fs.readFileSync(path,'utf8')
const write = fs.writeFileSync
function run(cwd,...args) {
  try {
    return execFileSync(cli,args,{cwd,env,timeout:150000,encoding:'utf8',stdio:['ignore','pipe','pipe']}).trim()
  } catch(e) {
    throw Error(args[0]+' failed '+(e.stderr || e.message).slice(-1100))
  }
}
const json = (cwd,...args) => JSON.parse(run(cwd,'--json',...args))
const app = cwd => json(cwd,'apps').applications[0]
const url = cwd => run(cwd,'open','--print-url')
const errors = []
let watcher, browser
async function until(condition, what, timeout=30000) {
  const start=performance.now()
  while(!await condition()){
    assert(elapsed(start)<timeout,'timeout waiting for '+what)
    await delay(120)
  }
}
async function pageAt(cwd,engine,phase) {
  browser = await engine.launch({timeout:20000})
  const page = await browser.newPage({viewport:{width:1180,height:820}})
  page.on('pageerror',e=>errors.push(e.message))
  page.on('console',m=>{if(m.type()==='error')errors.push(m.text())})
  page.setDefaultTimeout(12000)
  const start=performance.now()
  const origin=url(cwd)
  await page.goto(origin)
  await page.waitForSelector('li')
  log(phase,engine.name(),browser.version(),'open to usable ms',elapsed(start))
  assert.equal(await page.evaluate(()=>document.cookie+localStorage.length),'0')
  return page
}
function independent(cwd,key) {
  const result=spawnSync(cli,['exec','--node','node-3','--','fdev','network','execute','get',key,'-o','observed','--timeout','6'],{cwd,env,encoding:'utf8',timeout:12000})
  assert.equal(result.status,0)
  const text=result.stderr
  assert(text.includes('Contract '+key+':'))
  return JSON.parse(read(join(cwd,'observed')))
}
function hostRequest(origin,host) {
  log("Checking host response",host==="localhost"?"after shutdown":"while active")
  return new Promise((resolve,reject)=>{
    const r=get({host:'127.0.0.1',port:new URL(origin).port,headers:{Host:host},agent:false},res=>{
      res.resume()
      resolve(res.statusCode)
    })
    r.setTimeout(1500,()=>r.destroy())
    r.on('error',e=>e.code==='ECONNREFUSED'?resolve(0):reject(e))
  })
}
function provision(dir,phase){
  run(dir,'trust')
  let start=performance.now()
  const s=json(dir,'up','--network-only')
  assert.equal(s.status,'running')
  assert.equal(s.nodes.length,5)
  log(phase,'network ms',elapsed(start))
  assert.equal(app(dir).built,null)
  // Lose the acknowledgement *after* the real PUT. Recovery must read back.
  const path=env.PATH
  if(dir===b){
    const python=execFileSync('python3',['-c','import sys;print(sys.executable)'],{encoding:'utf8'}).trim()
    write(join(root,'fdev'),`#!${python}
import os, pathlib, shutil, subprocess, sys
parent = pathlib.Path(__file__).parent
real = shutil.which('fdev', path=os.environ['PATH'].split(':',1)[1])
if sys.argv[1:4] == ['network','execute','put']:
    subprocess.run([real, *sys.argv[1:]], check=True)
    (parent/'lost').touch()
    sys.exit(42)
os.execv(real, [real, *sys.argv[1:]])
`,{mode:0o700})
    env.PATH=root+':'+path
  }
  const result=json(dir,'up')
  env.PATH=path
  if(dir===b)assert(fs.existsSync(join(root,'lost')))
  assert.equal(result.supervisor_pid,s.supervisor_pid)
  for(const event of result.events)log(phase,event.operation,'ms',event.duration_ms)
  return result
}
function watch(){
  const events=[]
  const copy=join(root,'watch-berth')
  fs.copyFileSync(cli,copy)
  watcher=spawn(copy,['watch','--json'],{cwd:a,env,stdio:['ignore','pipe','pipe']})
  let lines=''
  watcher.stdout.on('data',chunk=>{
    lines+=chunk
    while(lines.includes('\n')){
      const pos=lines.indexOf('\n')
      events.push(JSON.parse(lines.slice(0,pos)))
      lines=lines.slice(pos+1)
    }
  })
  watcher.stderr.on('data',()=>{})
  return async (operation='deploy',result='ok')=>{
    await until(()=>events.some(e=>e.operation===operation&&e.result===result),operation+' '+result)
    events.length=0
  }
}
async function interrupt(){
  if(watcher?.exitCode===null && !watcher.signalCode){
    const exit=once(watcher,'exit')
    watcher.kill('SIGINT')
    await exit
  }
  watcher=null
}
function cleanup(){
  watcher?.kill('SIGTERM')
  for(const dir of [a,b]){
    if(!fs.existsSync(join(dir,'berth.toml')))continue
    try{run(dir,'down','--volumes')}
    catch(e){console.error(e.message);process.exitCode=1;return}
  }
  fs.rmSync(root,{recursive:true})
}
process.once('exit',cleanup)
for(const sig of ['SIGINT','SIGTERM'])process.once(sig,()=>process.exit(1))
try {
  fs.mkdirSync(proofs,{recursive:true})
  fs.cpSync('examples/guestbook',a,{recursive:true,filter:p=>!['target','.berth'].includes(basename(p))})
  run(root,'new',b,'--name','placeville','--template','guestbook')
  const first=provision(a,'cold')
  const {key}=app(a)
  const page=await pageAt(a,chromium,'cold')
  const origin=page.url()
  assert.equal(origin,url(a))
  assert.equal(await hostRequest(origin,'wrong.localhost'),403)
  assert.equal((await page.request.post(origin+'entries',{headers:{Origin:'http://other.localhost'},data:{}})).status(),403)
  assert.equal((await page.request.get(origin+'v1/contract/command')).status(),404)
  await page.waitForSelector('em')
  await page.screenshot({path:join(proofs,'before.png'),fullPage:true})
  await page.getByLabel('Display name').fill('Visitor <A>')
  await page.getByLabel('Message').fill(nonce)
  const start=performance.now()
  await page.locator('form button').click()
  await page.getByText('Signed.',{exact:false}).waitFor()
  await until(()=>independent(a,key).some(e=>e.message===nonce && e.name==='Visitor <A>'),'node-3 read')
  log('node-2 browser write to independent node-3 read ms',elapsed(start),key,nonce)
  await page.screenshot({path:join(proofs,'after.png'),fullPage:true})
  await page.reload()
  await page.getByText(nonce).waitFor()
  assert.equal(json(a,'up').supervisor_pid,first.supervisor_pid)
  run(a,'deploy')
  assert.equal(independent(a,key).length,1)
  await browser.close()

  provision(b,'warm')
  const record=join(b,'.berth/nodes/node-1/apps/guestbook.json')
  const saved=read(record)
  write(record,JSON.stringify({...JSON.parse(saved),gateway:'stale'}))
  assert.throws(()=>run(b,'deploy'),/stale deployment/)
  const journal=record.replace('.json','.pending')
  write(record,saved)
  fs.renameSync(record,journal)
  assert.equal(app(b).pending,true)
  run(b,'deploy')
  assert.equal(app(b).pending,false)
  const other=await pageAt(b,chromium,'warm')
  const second=other.url()
  assert.notEqual(new URL(origin).hostname,new URL(second).hostname)
  assert.equal(app(b).key,key)
  await other.waitForSelector('em')
  assert.deepEqual(independent(b,key),[])
  assert.equal(await hostRequest(second,new URL(origin).host),403)
  await browser.close()

  const fresh=await pageAt(a,firefox,'fresh session')
  await fresh.getByText(nonce).waitFor()
  log("Watch edits"); const next=watch()
  await next()
  // Cargo can replace the CLI while watch is still running.
  fs.unlinkSync(join(root,'watch-berth'))
  const html=join(a,'web/index.html'), js=join(a,'web/app.js'), good=read(js)
  const changed=read(html).replace('You are here.','Town register')
  write(html+'~',changed)
  fs.renameSync(html+'~',html)
  await next()
  async function verify(title){
    await fresh.reload()
    await fresh.getByRole('heading',{name:title}).waitFor()
    await fresh.getByText(nonce).waitFor()
  }
  await verify('Town register')
  write(js,'function (')
  await next('build','failed')
  await verify('Town register')
  fs.unlinkSync(js)
  await next('build','failed')
  write(js,good)
  write(html,changed.replace('Town register','Welcome back'))
  await next()
  await verify('Welcome back')
  await interrupt()
  await browser.close()
  assert.equal(app(a).key,key)
  log("Persistence"); const params=join(a,'parameters.bin'),original=read(params)
  write(params,'migration')
  assert.throws(()=>run(a,'deploy'),/inputs changed/)
  run(a,'build')
  assert.throws(()=>run(a,'deploy'),/identity changed/)
  write(params,original)
  run(a,'up')
  // Kill only a pinned test-owned child with confirmed cwd and parent.
  execFileSync('python3',['-c',`
import os, signal, sys
from pathlib import Path
pid=int(sys.argv[1])
children=Path(f'/proc/{pid}/task/{pid}/children')
node=Path.cwd()/'.berth/nodes/node-2'
victim,=[v for v in children.read_text().split() if Path(f'/proc/{v}/cwd').resolve()==node]
fd=os.pidfd_open(int(victim))
assert victim in children.read_text().split() and Path(f'/proc/{victim}/cwd').resolve()==node
signal.pidfd_send_signal(fd, signal.SIGKILL)
`, String(first.supervisor_pid)],{cwd:a,timeout:5000})
  await until(()=>json(a,'ps').status==='degraded','degraded graph')
  assert.throws(()=>run(a,'deploy'))
  run(a,'restart','--node','node-2')
  assert.equal(independent(a,key)[0].message,nonce)
  run(a,'stop')
  assert.equal(await hostRequest(origin,'localhost'),0)
  const adapter=join(a,'preview.py')
  write(adapter,`from pathlib import Path
if Path("delay").exists():
    Path("opening").touch()
    import time
    time.sleep(2)
`+read(adapter))
  run(a,'start')
  write(join(a,'delay'),'')
  const opening=spawn(cli,['open','--print-url'],{cwd:a,env,stdio:'ignore'})
  const finished=once(opening,'exit')
  await until(()=>fs.existsSync(join(a,'opening')),'preview during open')
  opening.kill('SIGINT')
  const [code]=await finished
  assert.notEqual(code,0)
  assert.equal(app(a).listener,false)
  fs.unlinkSync(join(a,'delay'))
  assert.notEqual(url(a),origin)
  assert.equal(independent(a,key)[0].message,nonce)
  run(a,'down')
  run(a,'up')
  assert.equal(app(a).key,key)
  assert.equal(independent(a,key)[0].message,nonce)
  const last=url(a)
  log("Shutdown during build"); const pending=watch()
  await pending()
  const script=join(a,'build.py')
  const build=read(script)
  write(script,'import time,pathlib\npathlib.Path("slow").touch()\ntime.sleep(1)\n'+build)
  await until(()=>fs.existsSync(join(a,'slow')),'edit during compilation')
  write(html,changed.replace('Town register','Final edit'))
  await pending()
  const deployed=app(a).deployed
  assert(read(join(a,'.berth/builds',deployed,'index.html')).includes('Final edit'))
  write(script,'import pathlib,time\npathlib.Path("started").touch()\ntime.sleep(90)')
  await until(()=>fs.existsSync(join(a,'started')),'active build')
  run(a,'down','--volumes')
  await until(()=>watcher.exitCode!==null,'watch shutdown',6000)
  assert.equal(json(a,'ps').status,'absent')
  assert.equal(await hostRequest(last,'localhost'),0)
  assert.equal(await hostRequest(second,new URL(second).host),200)
  assert.equal(json(b,'ps').status,'running')
  assert.deepEqual(errors,[])
  run(b,'down','--volumes')
  assert.equal(await hostRequest(second,'localhost'),0)
  log('PASS · Placeville local preview, watch recovery, persistence, independent projects and shutdown')
}finally{
  await interrupt()
  await browser?.close()
}
