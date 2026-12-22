import assert from 'node:assert/strict'
import {execFile, execFileSync, spawn} from 'node:child_process'
import {once} from 'node:events'
import {mkdtempSync, readFileSync, rmSync, writeFileSync} from 'node:fs'
import {createServer as tcp, connect} from 'node:net'
import {tmpdir} from 'node:os'
import {join, resolve} from 'node:path'
import {createServer as tls} from 'node:tls'

const cli = resolve(process.argv[2])
const runner = process.argv.includes('--qemu') ? ['qemu-aarch64-static', cli] : [cli]
const dir = mkdtempSync(join(tmpdir(), 'hirsel-protocol-'))
const servers = []
const host = '127.0.0.1'
const group = 'X25519MLKEM768'
async function listen(server) {
    servers.push(server)
    server.listen(0, host)
    await once(server, 'listening')
    return server.address().port
}
function identity(label, san) {
    execFileSync('openssl', ['req','-x509','-newkey','ed25519','-nodes','-days','1','-subj','/CN=mirror',
        '-addext','subjectAltName=IP:' + san, '-addext','basicConstraints=critical,CA:FALSE',
        '-keyout',label+'.key','-out',label+'.pem'], {cwd:dir})
    return {key:readFileSync(join(dir,label+'.key')), cert:readFileSync(join(dir,label+'.pem')),
        minVersion:'TLSv1.3',maxVersion:'TLSv1.3', ecdhCurve:group, ALPNProtocols:['http/1.1']}
}
let passed = 0
async function refused(label, port, pattern, roots = 'server.pem') {
    const args = [...runner.slice(1), 'dist','verify-catalog','--roots',roots,
        '--bearer-file','token','0'.repeat(64),'https://' + host + ':' + port,'v1.0.1','x86_64-unknown-linux-gnu']
    const result = await new Promise(resolve => execFile(runner[0], args, {cwd:dir}, (error, stdout, stderr) =>
        resolve({code:error?.code, stderr, stdout})))
    assert.equal(result.code, 1, JSON.stringify({label, result}))
    assert.match(result.stderr, pattern, label + ' ' + result.stderr)
    assert(!result.stderr.includes('fixture-only'))
    console.log('PASS', label, result.stderr.trim())
    passed++
}

const te = 'HTTP/1.1 200 OK\r\nTransfer-Encoding: ChUnKeD\r\n'
const chunk = wire => te + '\r\n' + wire
const move = (path, status = 302, data = '') =>
    'HTTP/1.1 ' + status + ' Moved\r\nLocation: ' + path + '\r\nContent-Length: ' + data.length + '\r\n\r\n' + data
const invalid = /invalid chunked response/
const large = /chunked response too large/
const framing = /invalid HTTP framing/
const truncated = /truncated HTTP response|the server closed the connection early/
const cases = [
    ['TE plus CL', te + 'Content-Length: 0\r\n\r\n0\r\n\r\n', framing],
    ['duplicate TE', te + 'Transfer-Encoding: chunked\r\n\r\n0\r\n\r\n', framing],
    ['invalid hex', chunk('x\r\n'), invalid],
    ['overflow', chunk('10000000000000000\r\n'), invalid],
    ['size LF', chunk('1\na\r\n0\r\n\r\n'), invalid],
    ['data LF', chunk('1\r\na\n0\r\n\r\n'), invalid],
    ['truncated payload', chunk('a\r\nab'), truncated],
    ['no terminal CRLF', chunk('1\r\na\r\n0\r\n'), truncated],
    ['malformed extension', chunk('1;=a\r\na\r\n0\r\n\r\n'), invalid],
    ['forbidden trailer', chunk('0\r\nContent-Length: 0\r\n\r\n'), invalid],
    ['extra bytes', chunk('0\r\n\r\nx'), /excess HTTP data/],
    ['oversized chunk', chunk('20001\r\n'), large],
    ['oversized total', chunk('2\r\nab\r\n1ffff\r\n'), large],
    ['downgrade', move('http://127.0.0.1:1/n'), /redirect requires HTTPS/],
    ['loop', move('/keys.json'), /redirect loop/],
    ['duplicate location', move('/one\r\nLocation: /two'), /duplicate Location/],
    ['userinfo', move('https://user@127.0.0.1:1/n'), /invalid HTTPS authority/],
    ['redirect body budget', [move('/two', 307, 'x'), chunk('20000\r\n')], large],
    ['six redirects', Array.from({length:6}, (_, i) => move('/' + i)), /too many redirects/],
    ['five redirects and extensions', [...[301,302,303,307,308].map((s,i) => move('/' + i, s)),
        chunk('A;tag="a;b"\r\n0123456789\r\na\r\nABCDEFGHIJ\r\n0;done\r\nX-Test: yes\r\n\r\n')], /invalid release authorization/],
]
let replies = []
let httpRequests = 0
function answer(socket) {
    socket.on('error', () => {})
    let request = ''
    socket.on('data', data => {
        request += data.toString('ascii')
        if (!request.includes('\r\n\r\n')) return
        httpRequests++
        assert.match(request, /^GET /)
        assert.match(request, /\r\nAuthorization: Bearer fixture-only\r\n/i)
        assert(replies.length)
        socket.end(replies.shift())
    })
}

async function tamper(port, share) {
    let changed = false
    const proxy = await listen(tcp(client => {
        const peer = connect(port, host)
        client.on('error', () => peer.destroy())
        peer.on('error', () => client.destroy())
        client.on('close', () => peer.destroy())
        client.pipe(peer)
        let wire = Buffer.alloc(0)
        peer.on('data', data => {
            wire = Buffer.concat([wire,data])
            while (wire.length >= 5) {
                const end = 5 + wire.readUInt16BE(3)
                if (wire.length < end) break
                const record = wire.subarray(0,end)
                wire = wire.subarray(end)
                if (!changed && record[0] === (share ? 22 : 23)) {
                    const at = share ? record.indexOf(Buffer.from('0033046411ec0460','hex')) : end - 1
                    assert(at > 0)
                    record[share ? at + 8 : at] ^= 1
                    changed = true
                }
                client.write(record)
            }
        })
    }))
    await refused(share ? 'tampered hybrid ciphertext' : 'tampered encrypted record tag',
        proxy, /TLS record authentication failed/)
    assert(changed)
}
async function cookieRetry() {
    const server = spawn('openssl',['s_server','-accept','127.0.0.1:0','-tls1_3','-groups','X25519','-ciphersuites','TLS_AES_128_GCM_SHA256','-stateless','-ign_eof','-cert','server.pem','-key','server.key','-naccept','1','-msg'], {cwd:dir})
    let transcript = ''
    server.stderr.on('data', data => transcript += data)
    let sent = false
    server.stdout.on('data', data => {
        transcript += data
        if (!sent && transcript.includes('GET /keys.json HTTP/1.1')) {
            sent = true
            server.stdin.write('HTTP/1.1 200 OK\r\nContent-Length: 2\r\n\r\n{}')
        }
    })
    const port = await new Promise((resolve,reject) => {
        server.stdout.on('data', () => {
            const match = /ACCEPT .*:(\d+)/.exec(transcript)
            if (match) resolve(Number(match[1]))
        })
        server.once('exit', () => reject(new Error('stateless TLS peer exited before listening')))
    })
    const finished = once(server, 'exit')
    await refused('cookie-only HelloRetryRequest', port, /invalid release authorization/)
    server.stdin.end()
    const [exit] = await finished
    assert.equal(exit, 0)
    assert.equal((transcript.match(/Handshake .*ClientHello/g) || []).length, 2)
    assert(sent)
    console.log(transcript.split('\n').filter(line => /Hello|^GET /.test(line)))
}

async function invalidRetry(group) {
    const random = 'cf21ad74e59a6111be1d8c021e65b891c2a211167abb8c5e079e09e2c8a8339c'
    const extension = group ? '00330002001d' : '002c000400020abc'
    const extensions = '002b00020304' + extension
    const n = extensions.length / 2
    const body = Buffer.from('0303' + random + '0013010000' + n.toString(16).padStart(2,'0') + extensions, 'hex')
    const record = Buffer.concat([Buffer.from([22,3,3,0,body.length+4,2,0,0,body.length]),body])
    let count = 0
    const port = await listen(tcp(socket => {
        let wire = Buffer.alloc(0)
        socket.on('data', data => {
            wire = Buffer.concat([wire,data])
            if (wire.length < 5 || wire.length < 5 + wire.readUInt16BE(3)) return
            assert.equal(wire[5], 1)
            assert(wire.includes(Buffer.from('11ec04c0','hex')))
            assert(wire.includes(Buffer.from('001d0020','hex')))
            if (++count === 2) assert(wire.includes(Buffer.from(extension,'hex')))
            wire = Buffer.alloc(0)
            socket.write(record)
        })
    }))
    await refused(group ? 'retry for offered group' : 'second retry', port, /invalid HelloRetryRequest/)
    assert.equal(count, group ? 1 : 2)
}

try {
    writeFileSync(join(dir, 'token'), 'fixture-only\n')
    const options = identity('server', host)
    const port = await listen(tls(options, answer))
    const wrong = await listen(tls(identity('wrong','127.0.0.2'), answer))
    console.log('TLS 1.3 only', group, 'Node', process.version, 'OpenSSL', process.versions.openssl)
    for (const [label, wire, pattern] of cases) {
        replies = Array.isArray(wire) ? [...wire] : [wire]
        await refused(label, port, pattern)
        assert.equal(replies.length, 0)
    }
    const before = httpRequests
    await refused('untrusted certificate', port, /invalid certificate chain/, 'wrong.pem')
    await refused('hostname mismatch', wrong, /invalid certificate chain/, 'wrong.pem')
    await tamper(port, true)
    await tamper(port, false)
    await invalidRetry(true)
    await invalidRetry(false)
    await cookieRetry()
    assert.equal(httpRequests, before)
    console.log('PASS', passed, 'protocol cases, zero HTTP requests after TLS faults')
} finally {
    for (const server of servers) server.close()
    rmSync(dir, {recursive:true,force:true})
}
