async function exchange(entry) {
  const response = await fetch('/entries', entry ? {
    method: 'POST', headers: {'Content-Type': 'application/json'}, body: JSON.stringify(entry)
  } : {})
  if (!response.ok) throw Error()
  return response.json()
}
