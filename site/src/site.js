const shift = document.querySelector('#shift')
const system = document.querySelector('#system')
const notice = document.querySelector('#notice')
let revision = 0

function refreshControls() {
  const night = root.dataset.shift === 'night'
  shift.setAttribute('aria-label', night ? 'Switch to day shift' : 'Switch to night shift')
  system.setAttribute('aria-pressed',String(!choice))
  document.querySelectorAll('meta[name=theme-color]').forEach(meta => {
    meta.content = night ? '#010f20' : '#fdf2e0'
  })
}
async function selectTheme(preference) {
  const token = ++revision
  const next = preference || systemShift()
  const harbor = document.querySelector(".harbor img")
  if (harbor) {
    const image = new Image(1200,580)
    image.alt = ''
    image.src = 'harbor-'+next+'.webp'
    try {
      await image.decode()
    } catch {
      notice.textContent = 'Harbor image unavailable.'
    }
    if (token !== revision) return
    harbor.replaceWith(image)
  }
  choice = preference
  root.dataset.shift = next
  try {
    if (choice) localStorage.setItem('berth.theme', choice)
    else localStorage.removeItem('berth.theme')
  } catch { /* Private browsing still supports a choice for this page. */ }
  refreshControls()
}
shift.hidden = system.hidden = false
refreshControls()
shift.addEventListener('click',()=>selectTheme(root.dataset.shift==='day'?'night':'day'))
system.addEventListener('click',()=>selectTheme(null))
os.addEventListener('change',()=>{ if (!choice) selectTheme(null) })

const menu = document.querySelector('#menu')
const nav = document.querySelector('#nav')
const compact = matchMedia('(max-width:44rem)')
function expand(open) {
  nav.hidden = compact.matches && !open
  menu.setAttribute('aria-expanded',String(open))
}
menu.hidden = false
expand(false)
compact.addEventListener('change',()=>expand(false))
menu.addEventListener('click',()=>{
  expand(nav.hidden)
  if(!nav.hidden) nav.querySelector('a').focus()
  else menu.focus()
})
document.addEventListener('keydown',event=>{
  if(event.key==='Escape' && compact.matches && !nav.hidden){
    expand(false)
    menu.focus()
  }
})
nav.addEventListener('click',()=>expand(false))

for (const button of document.querySelectorAll('[data-copy]')) {
  const code = document.getElementById(button.dataset.copy)
  const feedback = button.previousElementSibling
  button.hidden = false
  let timer
  button.addEventListener('click', async ()=>{
    clearTimeout(timer)
    try {
      await navigator.clipboard.writeText(code.textContent)
      feedback.textContent='Copied'
    } catch {
      const range=document.createRange()
      range.selectNodeContents(code)
      const selection=window.getSelection()
      selection.removeAllRanges()
      selection.addRange(range)
      feedback.textContent='Use Ctrl+C or ⌘C'
    }
    timer=setTimeout(()=>{feedback.textContent=''},4000)
  })
}

const nodes = [...document.querySelectorAll('.chart button')]
function highlight(index) {
  const adjacent=[]
  nodes.forEach((node,i)=>node.setAttribute('aria-pressed',String(i===index)))
  for(const edge of document.querySelectorAll('[data-pair]')){
    const pair = [...edge.dataset.pair].map(n=>Number(n)-1)
    const active = pair.includes(index)
    edge.classList.toggle('active',active)
    if(active) adjacent.push(nodes[pair.find(n=>n!==index)].textContent)
  }
  document.querySelector('#neighbors').textContent=
    'Node '+nodes[index].textContent+' connects to '+adjacent.join(' and ')+'.'
}
nodes.forEach((node,i)=>{
  node.disabled=false
  node.setAttribute('aria-label','Show connections for node '+node.textContent)
  node.addEventListener('click',()=>highlight(i))
})
if (nodes.length) highlight(0)
