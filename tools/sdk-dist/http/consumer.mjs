import assert from 'node:assert/strict'
import {httpBindings, bindDirectHttp, bindHttp} from './api/http.js'
import {subscribeHttp} from './client/http-subscribe.js'
import {httpVerdict, sendHttp} from './client/delivery.js'
import {Args0, Result0} from './api/codec.js'

const input = {count: 7n, note:{tag:'None'}, pair:[9007199254740993n,'a'], data:[{tag:'None'},Uint8Array.of(1,2)]}
const expected = {limit:7, pair:[-5n,{tag:'Some',value:7n}]}
const request = httpBindings.echo.request(input)
assert.deepEqual(JSON.parse(request.body), {count:'7',note:null,pair:['9007199254740993','a'],data:[null,'AQI=']})
assert.throws(() => httpBindings.echo.request({...input,pair:[1n]}), /tuple/)
const url = 'https://example.test'
const api = bindDirectHttp({url, fetch: async (_url, init) => {
    assert.equal(init.body,request.body)
    return Response.json({limit:7,pair:['-5','7']})
}})
assert.deepEqual((await api.echo(input)).value,expected)
assert.deepEqual(Result0.decode(Result0.encode(expected)),expected)
assert.deepEqual(Args0.decode(Args0.encode({...input,limit:7})), {...input,limit:7})
const denied = async () => new Response('', {status:403})
assert.deepEqual((await bindDirectHttp({url,fetch:denied}).echo(input)).error,{tag:'Forbidden'})
let attempts = 0
const client = {
    httpSubscribeCredential: async () => ({signal:new AbortController().signal,refused(){assert.fail('refreshed credential')}}),
    httpSubscribe(...args) {return subscribeHttp(this,...args)}
}
const sub = bindHttp(client,{url,fetch(...args){attempts++;return denied(...args)}}).watch()
assert.deepEqual(await sub.done,{tag:'ConnectDenied'})
assert.equal(attempts,1)
for (const match of [true,false]) {
    const attempt = await sendHttp({url, fetch: async (_url,{headers}) => {
        const key = match ? headers.get('Idempotency-Key') : '"other"'
        return new Response('', {status:403,headers:{'Hirsel-Refused':'not_allowed;key='+key}})
    }}, undefined, request, {t:1n,n:2n}, 3n, {issuer:2,subject:Uint8Array.of(3)}, new AbortController().signal)
    assert.deepEqual(httpVerdict(attempt,attempt.refusal),match ? {tag:'Refused',refusal:{tag:'NotAllowed'}} : {tag:'Forbidden'})
    assert.deepEqual(httpVerdict({...attempt,committed:true,applicationError:true},attempt.refusal),{tag:'Committed'})
}
console.log('PASS HTTP tuple, defaults, codec, 403 marker scope, direct and SSE')
