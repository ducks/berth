// Extract only the harbor. Source coordinates are relative to the approved full sheet.
import sharp from 'sharp'
import { readFile, mkdir } from 'node:fs/promises'

const css = await readFile('art/assets/berth.css','utf8')
const masks = [...css.matchAll(/polygon\((.*?)\)/g)]
await mkdir('proofs',{recursive:true})
for(const [i,shift] of ['day','night'].entries()){
  const points = masks[i][1].split(',').map(pair=>pair.split(' ').map((p,k)=>parseFloat(p)*[15.36,10.24][k]))
  // Leave room for the night dock light while excluding the last pixels of the CTA.
  points.splice(6,0,[563,548],[563,512])
  if (i) points.splice(5,1,[478,573],[478,548])
  const polygon = points.map(p=>p.join(',')).join(' ')
  const extra = shift==='night'?'<rect x="570" y="94" width="150" height="107"/>':'<rect x="664" y="150" width="50" height="28"/>'
  const mask = Buffer.from(`<svg xmlns="http://www.w3.org/2000/svg" width="1536" height="1024"><polygon points="${polygon}"/>${extra}</svg>`)
  const original=sharp(`art/references/${shift}.png`)
  const {width,height}=await original.metadata()
  if(width!==1536 || height!==1024) throw Error('Expected original 1536 × 1024 artwork')
  const masked=await original.ensureAlpha().composite([{input:mask,blend:'dest-in'}]).png().toBuffer()
  const {data,info}=await sharp(masked).extract({left:336,top:92,width:1200,height:580}).raw().toBuffer({resolveWithObject:true})
  // Fade only near-paper shades. Keep fine rigging and the dark hull opaque.
  const sky=i?[1,15,32]:[253,242,224]
  for(let n=0;n<data.length;n+=4){
    const delta=Math.max(...sky.map((c,j)=>Math.abs(c-data[n+j])))
    if(delta < 12) data[n+3]*=Math.max(0,(delta-4)/8)
    if(i && n>=579*1200*4) data[n+3]=0
  }
  const path=`art/harbor-${shift}.webp`
  await sharp(data,{raw:info}).webp({lossless:true}).toFile(path)
  await sharp(path).extract({left:0,top:0,width:405,height:540}).flatten({background:'#817d77'}).resize(810,1080).png().toFile(`proofs/edge-${shift}.png`)
}
