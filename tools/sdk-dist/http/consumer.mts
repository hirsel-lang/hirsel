import {httpBindings, bindDirectHttp} from './api/http.js'
import {Args0, type Result0, type HttpArgs0} from './api/codec.js'
import {openPlace} from './api/place.js'
import {local, replace} from './client/local.js'
import {signals} from './client/signals.js'
import {StepEffect, StepInput} from './client/protocol/step.js'

const input: HttpArgs0 = {count: 1n, note: {tag:'None'}, pair:[1n, 'a'], data:[{tag:'None'}, new Uint8Array()]}
httpBindings.echo.request(input)
bindDirectHttp({url:'https://example.test'}).echo({...input, limit: 8})
const {count, ...missing} = input
// @ts-expect-error count is required
httpBindings.echo.request(missing)
// @ts-expect-error binary calls still require limit
Args0.encode(input)
// @ts-expect-error decoded results always have limit
const incomplete: Result0 = {pair:[-5n, {tag:'None'}]}

// The declarations below are only compiled, never run.
const place = await openPlace('/hirsel', {profile: 'dev'})
const anonDev = await openPlace('/hirsel', {profile: 'dev', credential: 'anonymous'})
const state: string = place.state
place.reconnect()
signals(place).close()
void anonDev
void state
// @ts-expect-error openPlace has no state callback
await openPlace('/hirsel', {profile: 'dev', onState: () => {}})
const saved: Uint8Array | undefined = place.pending('arguments')[0]?.arguments
// @ts-expect-error pending hides argument bytes unless asked for them
place.pending()[0]?.arguments
// @ts-expect-error pending takes no other request
place.pending('args')

const {main, corpus} = place.call.modules
corpus.modules.edge.entries.async({type:1n, match:'', self:{tag:'None'}, h_74797065:0, Fn:[]})
// @ts-expect-error a module is not callable
corpus.modules.edge({})
// @ts-expect-error a compute entry declares no slots
void main.entries.echo.entry.slots

const {board} = place.subscribeDecoded.modules.main.entries
const view = local(board(undefined), [replace(main.entries.move_card, 'cards', card => card, row => ({tag:'Ok', value:row + 1n}))])
view.read(scope => scope.point('cards', 1n), undefined)
view.read(scope => scope.range('cards', {tag:'Included', key:1n}, {tag:'Unbounded'}), undefined)
view.read(scope => scope.rows('comments'), undefined)
// @ts-expect-error an opaque slot answers no point read
view.read(scope => scope.point('comments', 1n), undefined)
// @ts-expect-error an opaque slot answers no range read
view.read(scope => scope.range('comments', {tag:'Unbounded'}, {tag:'Unbounded'}), undefined)
// @ts-expect-error a scope names only declared slots
view.read(scope => scope.rows('membership'), undefined)
// @ts-expect-error a point read takes the slot's key type
view.read(scope => scope.point('cards', 'one'), undefined)

// @ts-expect-error a host closure cannot cross the step boundary
StepInput.encode({tag:'Host', value:() => place})
// @ts-expect-error operation IDs keep all 64 bits
StepEffect.encode({operation:1, request:{tag:'Send', value:{tag:'Unsubscribe', value:1}}})
