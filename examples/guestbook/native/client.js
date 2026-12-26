import {FreenetWsApi, ContractKey, GetRequest, UpdateRequest, UpdateData,
  UpdateDataType, DeltaUpdate} from '@freenetorg/freenet-stdlib'

const key = ContractKey.fromInstanceId(STATE_KEY)
let api
const ready = new Promise((resolve, reject) => {
  const noop = () => {}
  api = new FreenetWsApi(new URL('ws://' + location.host + '/v1/contract/command'), {
    onOpen: resolve, onErr: reject, onContractNotFound: reject,
    onContractGet: noop, onContractPut: noop, onContractUpdate: noop,
    onContractUpdateNotification: noop, onDelegateResponse: noop
  }, '')
})

async function exchange(entry) {
  await ready
  if (entry) {
    const delta = new TextEncoder().encode(JSON.stringify([entry]))
    const current = await api.get(new GetRequest(key, true))
    await api.update(new UpdateRequest(current.key, new UpdateData(
      UpdateDataType.DeltaUpdate, new DeltaUpdate(Array.from(delta)))))
  }
  const response = await api.get(new GetRequest(key, false))
  const entries = JSON.parse(new TextDecoder().decode(Uint8Array.from(response.state)))
  if (entry && !entries.some(row => row.id === entry.id)) throw Error()
  return entries
}
