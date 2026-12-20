import assert from 'node:assert/strict'
import {createServer, request} from 'node:https'
import {appendFileSync, existsSync, readFileSync} from 'node:fs'
import {once} from 'node:events'

const group = process.env.HIRSEL_TEST_GROUP
assert(['X25519MLKEM768', 'X25519'].includes(group))
const registry = !process.send
const options = {
    key: readFileSync('server.key'), cert: readFileSync('roots.pem'),
    minVersion: 'TLSv1.3', maxVersion: 'TLSv1.3', ecdhCurve: group,
    ALPNProtocols: ['http/1.1']
}
const listen = async handler => {
    const server = createServer(options, (req, res) => {
        assert.equal(req.socket.getProtocol(), 'TLSv1.3')
        assert.equal(req.socket.alpnProtocol, 'http/1.1')
        assert.equal(req.httpVersion, '1.1')
        assert.equal(req.headers.host, '127.0.0.1:' + server.address().port)
        handler(req, res)
    })
    server.listen(0, '127.0.0.1')
    await once(server, 'listening')
    return server
}
const log = text => appendFileSync('transport.log', group + ' ' + text + '\n')
const redirect = (res, location) => res.writeHead(302, {Location:location, 'Content-Length':0}).end()
const chunks = (res, status, data) => {
    res.writeHead(status, {'Transfer-Encoding':'chunked', Trailer:'X-Complete'})
    for (let i = 0; i < data.length; i += 127) res.write(data.subarray(i, i + 127))
    res.addTrailers({'X-Complete':'yes'})
    res.end()
}
function forward(req, res) {
    const backend = readFileSync('backend', 'utf8').trim()
    const upstream = request(backend + req.url, {
        method:req.method, ca:readFileSync('ca.pem'), agent:false,
        minVersion:'TLSv1.3', ALPNProtocols:['http/1.1'],
        headers:{'Content-Length':req.headers['content-length']}
    }, reply => {
        const parts = []
        reply.on('data', data => parts.push(data))
        reply.on('end', () => chunks(res, reply.statusCode, Buffer.concat(parts)))
    })
    req.pipe(upstream)
}
const asset = await listen((req, res) => {
    assert.equal(req.method, 'GET')
    for (const key of ['authorization','proxy-authorization','cookie']) assert.equal(req.headers[key], undefined)
    log('asset GET no-credentials chunked ' + req.url)
    if (registry) return forward(req, res)
    const path = req.url.slice(1)
    assert(/^(?:keys\.json|tags\/v1\.0\.\d+\.json|hirsel-v1\.0\.\d+-x86_64-unknown-linux-gnu\.tar\.gz(?:\.sig)?|tampered)$/.test(path))
    appendFileSync('requests', 'TLSv1.3 HTTP/1.1 GET ' + path + '\n')
    chunks(res, 200, readFileSync(path.endsWith('.json') ? 'catalog/' + path : path))
})
const origin = await listen((req, res) => {
    assert.equal(req.headers.authorization, registry ? undefined : 'Bearer fixture-only')
    const cdn = 'https://127.0.0.1:' + asset.address().port
    if (registry && req.method === 'POST') {
        if (existsSync('redirect-post')) {
            log('POST redirect refused by client')
            return redirect(res, cdn + req.url)
        }
        return forward(req, res)
    }
    assert.equal(req.method, 'GET')
    log('origin GET ' + (registry ? 'anonymous' : 'authenticated') + ' 302 ' + req.url)
    if (req.url.startsWith('/next/')) return redirect(res, cdn + req.url.slice(5))
    redirect(res, '/next' + req.url)
})
function close() {
    origin.close()
    asset.close()
}
if (registry) {
    console.log(origin.address().port)
    process.stdin.once('data', close)
    process.stdin.unref()
} else {
    process.send(origin.address().port)
    process.on('disconnect', close)
}
