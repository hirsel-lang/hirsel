import assert from 'node:assert/strict'
import {spawnSync} from 'node:child_process'
import {httpBindings, bindDirectHttp, bindHttp, makeHttpBinding} from './api/http.js'
import {subscribeHttp} from './client/http-subscribe.js'
import {httpVerdict, sendHttp} from './client/delivery.js'
import {Args0, Result0} from './api/codec.js'
import {stub} from './api/entries.js'
import {entryKey} from './client/credit.js'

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
assert.deepEqual(await sub.done,{tag:'Forbidden'})
assert.equal(attempts,1)
const caller = {issuer:3,subject:Uint8Array.of(3)}
for (const match of [true,false]) {
    const attempt = await sendHttp({url, fetch: async (_url,{headers}) => {
        assert.equal(headers.get('Hirsel-Expected-Caller'), 'AwED')
        const key = match ? headers.get('Idempotency-Key') : '"other"'
        return new Response('', {status:403,headers:{'Hirsel-Refused':'not_allowed;key='+key}})
    }}, undefined, request, {t:1n,n:2n}, 3n, caller, new AbortController().signal)
    assert.deepEqual(httpVerdict(attempt,attempt.refusal),match ? {tag:'Refused',refusal:{tag:'NotAllowed'}} : {tag:'Forbidden'})
    assert.deepEqual(httpVerdict({...attempt,committed:true,applicationError:true},attempt.refusal),{tag:'Committed'})
}
// A generated route never leaves the selected Place, and a refused one sends no credential.
const token = 'Bearer synthetic', signal = new AbortController().signal, sent = []
const confined = {url:'https://example.test/place/selected/hirsel', credential:token, async fetch(url, init) {
    sent.push([url.href, init.headers.get('Authorization')])
    return denied()
}}
const subscriber = {
    httpSubscribeCredential: async () => ({authorization:token,signal}),
    httpSubscribe(...args) {return subscribeHttp(this,...args)}
}
const bookmark = {sent:() => [],advance() {}}
const bound = (mode, path, more) => makeHttpBinding({op:'op',mode,path,method:'POST',fields:[],
    args:[[0],[]],result:[[0],[]],query:false,projections:[],okStatus:200,errorStatus:422,...more})
const transports = {
    direct: path => bound('read',path).call(undefined,confined,bookmark),
    durable: path => sendHttp(confined,new TextEncoder().encode(token),{path},{t:1n,n:2n},0n,caller,signal),
    subscription: path => bound('subscribe',path).call(subscriber,confined,bookmark).done
}
for (const [name, call] of Object.entries(transports)) {
    for (const path of ['/items','items','/items?q=%2F']) {
        await call(path)
        assert.deepEqual(sent.splice(0),[['https://example.test/place/selected/'+path.replace(/^\//,''),token]],name+' '+path)
    }
    for (const path of ['../sibling/items','/../../items','/%2e%2E/sibling/items','/items/../other','/items%2fother',
        '//evil.example/x','https://other.example/x','https://[']) {
        await assert.rejects(() => call(path),{code:'InvalidHttpPath'},name+' '+path)
        assert.deepEqual(sent,[],name+' '+path)
    }
}
// The marker, not the status, separates a returned application error from a fault.
const failure = {result:[[17,[6],[19,0]],[{kind:0,body:[{name:'fault',type:[13]},{name:'kind',type:[5]}]}]],okStatus:202}
for (const errorStatus of [500,503]) {
    const reply = (status, body, headers) => bound('keyed','/fail',{...failure,errorStatus})
        .call(undefined,{url,fetch:async () => new Response(body,{status,headers})},bookmark)
    const body = '{"fault":"raised","kind":7}'
    const returned = await reply(errorStatus,body,{'Hirsel-Result':'error'})
    assert.deepEqual([returned.value,returned.error],[{tag:'Error',value:{fault:'raised',kind:7}},undefined])
    const failed = await reply(errorStatus,body)
    assert.deepEqual([failed.value,failed.error],[undefined,{tag:'Fault',code:'raised'}])
    assert.deepEqual((await reply(202,'"9"')).value,{tag:'Ok',value:9n})
}
const form = {fields:[['count','form'],['names','form'],['note','form']],args:[[19,0],[{kind:0,body:[
    {name:'count',type:[6]},{name:'names',type:[14,[13]]},{name:'note',type:[16,[13]]}]}]]}
assert.deepEqual(bound('read','/form',form).request({count:9007199254740993n,names:['a+b',' ','','&=%é'],note:{tag:'None'}}),
    {path:'/form',body:'count=9007199254740993&names=a%2Bb&names=+&names=&names=%26%3D%25%C3%A9',contentType:'application/x-www-form-urlencoded'})
// corpus.edge keeps its keyword, escaped and nested names, and the generated
// key reaches its handler through the Place's runner dispatch.
const edge = stub.find(entry => entry.key === 'corpus.edge/async')
assert.deepEqual(edge.module, ['corpus', 'edge'])
const answer = (want, args) => {
    const hex = bytes => Buffer.from(bytes).toString('hex')
    const run = spawnSync('./place', {input: `${hex(entryKey(want))} ${hex(args)}`})
    assert.equal(run.status, 0, String(run.stderr))
    return String(run.stdout).trim()
}
for (const self of [{tag:'None'}, {tag:'Some',value:{tag:'Ab'}}, {tag:'Some',value:{tag:'ab',value:3}},
    {tag:'Some',value:{tag:'Self_',value:'s'}}]) {
    const fields = {type:41n, match:'m', self, h_74797065:5, Fn:[1,65535]}
    const reply = answer(edge.want, edge.args.encode(fields))
    assert.match(reply, /^returned [0-9a-f]*$/)
    assert.deepEqual(edge.result.decode(Buffer.from(reply.slice(9), 'hex')), {...fields, type:42n, match:'m!'})
}
const empty = edge.args.encode({type:0n, match:'', self:{tag:'None'}, h_74797065:0, Fn:[]})
// A caller generated before a signature change carries other fingerprints.
assert.equal(answer({...edge.want, args_fp:edge.want.args_fp ^ 1n}, empty), 'refused NoEntry')
assert.equal(answer(edge.want, empty.subarray(0, 4)), 'refused Malformed')
console.log('PASS HTTP tuple, defaults, codec, 403 marker scope, direct, SSE and edge names')
