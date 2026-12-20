import {createServer} from 'node:https'
import {readFileSync, appendFileSync} from 'node:fs'

const server = createServer({
    key: readFileSync('server.key'),
    cert: readFileSync('roots.pem'),
    minVersion: 'TLSv1.3',
    maxVersion: 'TLSv1.3',
    ALPNProtocols: ['http/1.1']
}, (request, response) => {
    const path = request.url.slice(1)
    if (request.method !== 'GET' || request.socket.getProtocol() !== 'TLSv1.3' ||
        request.httpVersion !== '1.1' || request.socket.alpnProtocol !== 'http/1.1' ||
        !/^(?:keys\.json|tags\/v1\.0\.\d+\.json|hirsel-v1\.0\.\d+-x86_64-unknown-linux-gnu\.tar\.gz|tampered)$/.test(path)) {
        response.writeHead(400).end()
        return
    }
    const file = path.endsWith('.json') ? 'catalog/' + path : path
    const data = readFileSync(file)
    appendFileSync('requests', 'TLSv1.3 HTTP/1.1 GET ' + path + '\n')
    response.writeHead(200, {'Content-Length': data.length})
    response.end(data)
})
server.listen(0, '127.0.0.1', () => process.send(server.address().port))
process.on('disconnect', () => server.close())
