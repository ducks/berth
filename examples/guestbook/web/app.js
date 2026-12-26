const form = document.querySelector('form')
const submit = form.querySelector('button')
const refresh = document.querySelector('#refresh')
const statusLine = document.querySelector('[role=status]')
const list = document.querySelector('ol')
let pending

function render(entries) {
  list.replaceChildren()
  if (!entries.length) {
    const prompt = document.createElement('em')
    prompt.textContent = 'The register is open. Be the first to sign.'
    list.appendChild(document.createElement('li')).append(prompt)
  }
  for (const {name, message} of entries.reverse()) {
    const row = document.createElement('li')
    const author = document.createElement('strong')
    author.textContent = name
    const text = document.createElement('span')
    text.textContent = message
    row.append(author, text)
    list.append(row)
  }
}

async function load(entry) {
  submit.disabled = refresh.disabled = true
  statusLine.textContent = entry ? 'Filing your note…' : 'Opening the register…'
  try {
    const response = await fetch('/entries', entry ? {
      method: 'POST', headers: {'Content-Type': 'application/json'}, body: JSON.stringify(entry)
    } : {})
    if (!response.ok) throw Error()
    const entries = await response.json()
    render(entries)
    if (entry) {
      form.reset()
      pending = undefined
    }
    statusLine.textContent = entry ? 'Signed. Your note is in the register.' : ''
    refresh.textContent = 'Refresh'
  } catch {
    statusLine.textContent = entry
      ? 'Note unconfirmed. Refresh and retry. A full register keeps the 64 highest IDs.'
      : 'Register disconnected. Check your lab and retry.'
    refresh.textContent = 'Retry'
  } finally {
    submit.disabled = refresh.disabled = false
  }
}

form.addEventListener('submit', event => {
  event.preventDefault()
  const name = form.elements.name.value.trim()
  const message = form.elements.message.value.trim()
  const size = text => new TextEncoder().encode(text).length
  if (!name || !message || size(name) > 48 || size(message) > 280 || /\p{Cc}/u.test(name + message)) {
    statusLine.textContent = 'Enter a name (up to 48 bytes) and a message (up to 280 bytes) without control characters.'
    return
  }
  if (pending?.name !== name || pending?.message !== message) {
    pending = {id: crypto.randomUUID().replaceAll('-', ''), name, message}
  }
  load(pending)
})
refresh.addEventListener('click', () => load())
load()
