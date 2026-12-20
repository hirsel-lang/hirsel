import {httpBindings, bindDirectHttp} from './api/http.js'
import {Args0, type Result0, type HttpArgs0} from './api/codec.js'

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
