import {copyFile, mkdir, readFile, readdir, rm, writeFile} from 'node:fs/promises'
import {existsSync} from 'node:fs'
import sharp from 'sharp'

const read = file => readFile(file,'utf8')
const shipFont = 'ShipsWhistle-Bold.woff2'
const useShipFont = existsSync('private/'+shipFont) && !process.env.OPEN_FONTS_ONLY
const asset = file => read('art/assets/'+file)
// Keep the directory inode used by the running preview server.
await mkdir('dist',{recursive:true})
for (const file of await readdir('dist')) await rm('dist/'+file,{recursive:true,force:true})
for (const file of ['harbor-day.webp','harbor-night.webp','assets/mark.svg'])
  await copyFile('art/'+file,'dist/'+file.split('/').at(-1))
const fonts = ['inter','jetbrains-mono',...(useShipFont?[]:['roboto-condensed'])]
for (const font of fonts) {
  const dir = 'node_modules/@fontsource-variable/'+font
  await copyFile(dir+'/files/'+font+'-latin-wght-normal.woff2','dist/'+font+'.woff2')
  await copyFile(dir+'/LICENSE','dist/'+font+'-LICENSE.txt')
}
if (useShipFont) await copyFile('private/'+shipFont,'dist/'+shipFont)
const face = useShipFont ? shipFont : 'roboto-condensed.woff2'
const palette = (await asset('berth.css')).split('.harbor')[0]
  .replace('#fff4df','#fdf2e0').replace('#021122','#010f20')
const osNight = palette.split('[data-shift=night]')[1]
await writeFile('dist/site.css',`${palette}
@media(prefers-color-scheme:dark){:root:not([data-shift])${osNight}}
@font-face{font-family:Sign;src:url("${face}") format("woff2");font-weight:700;font-display:swap}
${await read('src/site.css')}`)
await copyFile('src/site.js','dist/site.js')

const wordmark = (await asset('wordmark.svg')).replace('<svg ','<svg aria-hidden="true" ')
const peers = (await asset('peers.svg')).replace('<svg ','<svg aria-hidden="true" ')
const version = (await read('../Cargo.toml')).match(/^version = "([0-9.]+)"$/m)?.[1]
if (!version) throw Error('Missing Cargo package version')
const {version:recordVersion,events} = JSON.parse(await read('startup.json'))
const escapeHTML = text => text.replaceAll('&','&amp;').replaceAll('<','&lt;').replaceAll('>','&gt;')
const snippets = {
  version, recordVersion,
  duration:(events.at(-1)[0]/1000).toFixed(2),
  transcript:escapeHTML(events.map(([,chunk])=>chunk).join('')),
  session:JSON.stringify(events).replaceAll('<','\\u003c'),
  wordmark, peers,
  manifest:(await read('../examples/five-node/berth.toml')).trim(),
  repo:'https://github.com/ducks/berth',
  sign:useShipFont?'ships':'open',
  arrow:'<svg aria-hidden="true" viewBox="0 0 24 24" class="arrow"><path d="M3 12h18m-7-7 7 7-7 7"/></svg>',
  external:'<svg aria-hidden="true" viewBox="0 0 24 24" class="external"><path d="M4 20 20 4M6 4h14v14"/></svg>',
  copy:'<svg aria-hidden="true" viewBox="0 0 28 28"><rect x="10" y="10" width="16" height="15" rx="1"/><path d="M7 20H3V4h17v4"/></svg>'
}
const pages = [
  {id:'overview', file:'index', path:'/', label:'Overview', title:'Berth — Works on your computer.',
    description:'Start, inspect and stop a private Freenet development network on your Linux machine with the Berth CLI.'},
  {id:'documentation', file:'docs', path:'/docs/', label:'Docs', title:'Documentation — Berth',
    description:'Install Berth, configure berth.toml and use the CLI to manage private Freenet peers.'},
  {id:'roadmap', file:'roadmap', path:'/roadmap/', label:'Roadmap', title:'Roadmap — Berth',
    description:'Follow Berth from local network orchestration to application development and distributed testing.'}
]
const layout = await read('src/layout.html')
snippets.install = render(await read('src/install.html'), snippets)
const manifestSection = (await read('src/manifest.html')).trimEnd()
function render(template, fields) {
  return template.replace(/{{(\w+)}}/g,(_,key)=>{
    if(!Object.hasOwn(fields,key)) throw Error('Unknown template field '+key)
    return fields[key]
  })
}
for (const page of pages) {
  const navigation = pages.map(item=>
    `<a href="${item.path}"${item===page?' aria-current="page"':''}>${item.label}</a>`
  ).join('\n    ')
  const template = (await read('src/'+page.file+'.html')).replace('{{manifestSection}}',manifestSection)
  const content = render(template,snippets)
  await mkdir('dist'+page.path,{recursive:true})
  await writeFile('dist'+page.path+'index.html',render(layout,{...snippets,...page,navigation,content}))
}
// The share card combines the project vectors and the extracted illustration only.
const logo = Buffer.from(wordmark.replace('currentColor','#fff4dc').replace('<svg ','<svg width="410" height="58" '))
await sharp({create:{width:1200,height:630,channels:3,background:'#010f20'}})
  .composite([{input:await sharp('art/harbor-night.webp').resize(944).png().toBuffer(),top:122,left:256},{input:logo,top:106,left:46},
    {input:Buffer.from(peers.replace('<svg ','<svg width="315" height="95" ')),top:265,left:48}])
  .png().toFile('dist/share.png')
console.log('Built site/dist with '+face)
