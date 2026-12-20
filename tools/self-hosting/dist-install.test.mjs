import assert from 'node:assert/strict'
import {createHash, generateKeyPairSync, sign} from 'node:crypto'
import {execFileSync, spawnSync, fork} from 'node:child_process'
import {chmodSync, existsSync, mkdirSync, mkdtempSync, readFileSync, readlinkSync, rmSync, statSync, symlinkSync, unlinkSync, writeFileSync} from 'node:fs'
import {fileURLToPath} from 'node:url'
import {tmpdir} from 'node:os'
import {dirname, join, resolve} from 'node:path'

const cli = resolve(process.argv[2])
const online = process.argv.includes('--https')
const runner = process.argv.includes('--qemu') ? ['qemu-aarch64-static', cli] : [cli]
const transport = online && process.env.HIRSEL_TEST_GROUP
let mirror
let origin = 'catalog'
const options = verb => online && verb !== 'assemble' ? ['--roots', 'roots.pem', ...(transport ? ['--bearer-file', 'token'] : []), ...(transport && verb === 'install' ? ['--ml-dsa-key', 'ml.pub'] : [])] : []
function invoke(verb, ...args) {
    return spawnSync(runner[0], [...runner.slice(1), 'dist', verb, ...options(verb), ...args], {cwd: work, encoding:'utf8'})
}
const work = mkdtempSync(join(tmpdir(), 'hirsel-dist-'))
const host = 'x86_64-unknown-linux-gnu'
const digest = data => createHash('sha256').update(data).digest('hex')
const raw = key => key.publicKey.export({format: 'der', type: 'spki'}).subarray(-32)
const root = generateKeyPairSync('ed25519')
const signer = generateKeyPairSync('ed25519')
const pq = transport && generateKeyPairSync('ml-dsa-65')
if (pq) writeFileSync(join(work,'ml.pub'), pq.publicKey.export({format:'der',type:'spki'}).subarray(-1952))
const anchor = raw(root).toString('hex')
const run = (...args) => {
    const result = invoke(...args)
    assert.equal(result.status, 0, result.stderr)
    return result.stdout.trim()
}
const refuse = (why, ...args) => {
    const result = invoke(...args)
    assert.equal(result.status, 1, result.stderr)
    assert.match(result.stderr, why)
}
function envelope(verb, args, exit, kind) {
    const result = invoke(verb, ...args, '--json')
    assert.equal(result.status, exit, result.stderr)
    const doc = JSON.parse(result.stdout)
    assert.equal(doc.v, 2)
    assert.equal(doc.command, 'dist ' + verb)
    assert.equal(doc.exit, exit)
    assert.equal(doc.outcome.kind, kind)
    assert.equal(doc.outcome.effect, kind === 'Applied' ? 'committed' : 'none')
    if (exit) assert.equal(doc.error.code, 'data_invalid')
    else assert.equal(doc.error, null)
    return doc.result?.message.trim()
}
function signed(path, key, role, doc) {
    const payload = Buffer.from(JSON.stringify(doc))
    const domain = Buffer.from(`hirsel.release.${role}.v2\0`)
    const signature = sign(null, Buffer.concat([domain, payload]), key.privateKey)
    writeFileSync(join(work, path), JSON.stringify({
        key_id: digest(raw(key)), payload: payload.toString('base64'), signature: signature.toString('base64')
    }))
    return digest(payload)
}
function release(version) {
    const tag = 'v1.0.' + version
    const commit = String(version).repeat(40)
    const source = join(work, tag)
    const fixture = join(work, 'candidate')
    execFileSync('clang-21', ['-Wall', '-Wextra', '-Werror', '-DVERSION="1.0.' + (version === 4 ? 1 : version) + '"',
        fileURLToPath(new URL('dist-candidate.c', import.meta.url)), '-o', fixture])
    const compiler = readFileSync(fixture)
    function file(name, contents, mode = 0o600) {
        const path = join(source, name)
        mkdirSync(dirname(path), {recursive: true})
        writeFileSync(path, contents, {mode})
    }
    const roles = {
        assembly: ['bin/ld.lld', 'bin/llvm-ar', 'hirsel', 'hirsel-core-toolchain.json',
            'lib/libLLVM.so.1', 'link.json', `link/kit/${host}/stub`, 'runtime/helper', 'runtime/runtime.a'],
        certificates: ['libexec/hirsel/certs_host'],
        platform: ['core-packages/platform-1.hpkg', 'hirsel', 'libexec/hirsel/pin_reader'],
        fleet: ['core-packages/claim_rule-1.hpkg', 'core-packages/fleet_kernel-1.hpkg',
            'libexec/hirsel/fleet_ask', 'libexec/hirsel/fleet_control', 'libexec/hirsel/fleet_link'],
        ingress: ['core-packages/runner-1.hpkg', 'hirsel'],
        'serving-pack': ['libexec/hirsel/pack_host'],
        storage: ['core-packages/claim_rule-1.hpkg', 'core-packages/runner-1.hpkg',
            'core-packages/store-1.hpkg', 'libexec/hirsel/bucket_tool', 'libexec/hirsel/store_desk',
            'libexec/hirsel/store_retain', 'libexec/hirsel/store_tool']
    }
    for (const name of Object.values(roles).flat()) {
        file(name, name, /^(bin\/|libexec\/|runtime\/helper|hirsel$)/.test(name) ? 0o700 : 0o600)
    }
    file('hirsel', compiler)
    symlinkSync('../hirsel', join(source, 'bin/alias'))
    file('hirsel-build.json', JSON.stringify({commit, hirsel_sha256: digest(compiler), generation_lease: 1}))
    file('hirsel-core-toolchain.json', JSON.stringify({version: 1, links: {[host]: 'link.json'},
        exec_helpers: {[host]: 'runtime/helper'}, runtimes: [{target: host, path: 'runtime/runtime.a'}]}))
    file('hirsel-host.json', JSON.stringify({version: 1, target: host, roles,
        linux_floor: {glibc: '2.28', interpreter: '/lib64/ld-linux-x86-64.so.2',
            shared_libraries: ['libc.so.6','libdl.so.2','libgcc_s.so.1','libm.so.6','libpthread.so.0',
                'librt.so.1','libstdc++.so.6','libz.so.1']}}))
    const name = `hirsel-${tag}-${host}.tar.gz`
    run('assemble', host, tag, commit, name)
    const archive = readFileSync(join(work, name))
    refuse(/already exists/, 'assemble', host, tag, commit, name)
    assert.deepEqual(readFileSync(join(work, name)), archive)
    if (pq) writeFileSync(join(work, name + '.sig'), sign(null, archive, pq.privateKey))
    const sha256 = digest(archive)
    const id = signed(`catalog/tags/${tag}.json`, signer, 'record', {
        schema: 3, tag, commit, class: 'stable', published_at: 1766000000,
        sums_sha256: digest(`${sha256}  ${name}\n`),
        hosts: [{host, name, size: archive.length, sha256, targets: [host], assets: []}]
    })
    const args = [anchor, origin, tag, host]
    assert.equal(run('verify-catalog', ...args), 'verified ' + id)
    assert.equal(envelope('verify-catalog', args, 0, 'Observed'), 'verified ' + id)
    refuse(/invalid release authorization/, 'install', '0'.repeat(64), ...args.slice(1), 'home', name)
    if (version === 1) {
        if (pq) {
            const path = join(work, name + '.sig')
            const sig = readFileSync(path)
            sig[111] ^= 1
            writeFileSync(path, sig)
            refuse(/invalid ML-DSA-65 archive signature/, 'install', ...args, 'home', name)
            assert(!existsSync(join(work, 'home/.install')))
            sig[111] ^= 1
            writeFileSync(path, sig)
            console.log('PASS tampered ML-DSA-65 signature refused before staging')
        }
        const tampered = Buffer.from(archive)
        tampered[tampered.length - 1] ^= 1
        writeFileSync(join(work, 'tampered'), tampered)
        refuse(/archive differs from signed release/, 'install', ...args, 'home', 'tampered')
        envelope('install', [...args, 'home', 'tampered'], 1, 'Refused')
        assert(!existsSync(join(work, 'home/.install')))
        symlinkSync('home', join(work, 'redirect'))
        refuse(/cannot open manager/, 'install', ...args, 'redirect', name)
        assert(!existsSync(join(work, 'home/.install')))
    }
    if (version === 4) {
        refuse(/candidate version mismatch/, 'install', ...args, 'home', name)
        const parent = join(work, 'home/toolchains', tag, host)
        assert(!existsSync(join(parent, sha256)) && !existsSync(join(parent, 'staging-generation')))
        return
    }
    assert.equal(envelope('install', [...args, 'home', name], 0, 'Applied'), 'installed ' + id)
    const dir = join(work, 'home/toolchains', tag, host, sha256)
    const alias = join(dir, 'bin/alias')
    assert.equal(readlinkSync(alias), '../hirsel')
    assert.equal(statSync(alias).mode & 0o777, 0o500)
    assert.equal(execFileSync(alias, [tag], {encoding: 'utf8'}), tag + '\n')
    assert.equal(run('install', ...args, 'home', name), 'installed ' + id)
    return {args: [...args, 'home'], id, dir, alias, sha256}
}
try {
    if (online) {
        execFileSync('openssl', ['req','-x509','-newkey','ed25519','-nodes','-days','1','-subj','/CN=mirror',
            '-addext','subjectAltName=IP:127.0.0.1','-addext','basicConstraints=critical,CA:FALSE',
            '-keyout','server.key','-out','roots.pem'], {cwd:work})
        if (transport) writeFileSync(join(work, 'token'), 'fixture-only\n', {mode:0o600})
        mirror = fork(new URL(transport ? './transport-mirror.test.mjs' : './dist-mirror.test.mjs', import.meta.url), [], {cwd:work})
        const port = await new Promise((resolve, reject) => {
            mirror.once('message', resolve)
            mirror.once('exit', code => reject(new Error('mirror exited ' + code)))
        })
        origin = 'https://127.0.0.1:' + port
    }
    mkdirSync(join(work, 'home'), {mode: 0o700})
    mkdirSync(join(work, 'catalog/tags'), {recursive: true})
    signed('catalog/keys.json', root, 'keys', {schema: 2, sequence: 1,
        keys: [{role: 'record', scope: 'stable', public_key: raw(signer).toString('base64')}]})
    const a = release(1), b = release(2), c = release(3)
    const heads = () => JSON.parse(readFileSync(join(work, 'home/.install/default.json')))
    const current = join(work, 'home/current')
    const selected = generation => {
        assert.equal(readlinkSync(current), generation.dir.slice(join(work, 'home').length + 1))
        assert.equal(execFileSync(join(current, 'hirsel'), ['--version'], {encoding:'utf8'}), 'hirsel ' + generation.args[2].slice(1) + '\n')
    }
    writeFileSync(current, 'occupied')
    refuse(/occupied manager path/, 'activate', ...a.args, '-')
    assert(!existsSync(join(work, 'home/.install/default.json')))
    assert.equal(readFileSync(current, 'utf8'), 'occupied')
    unlinkSync(current)
    assert.equal(run('activate', ...a.args, '-'), 'activated ' + a.id)
    selected(a)
    unlinkSync(current)
    assert.equal(run('activate', ...a.args, '-'), 'already active ' + a.id)
    selected(a)
    release(4)
    assert.deepEqual(heads(), {record: a.id, previous: null})
    refuse(/default changed/, 'activate', ...b.args, c.id)
    assert.equal(run('activate', ...b.args, a.id), 'activated ' + b.id)
    selected(b)
    unlinkSync(a.alias)
    symlinkSync('../runtime/helper', a.alias)
    refuse(/inventory changed/, 'rollback', ...a.args, b.id)
    assert.deepEqual(heads(), {record: b.id, previous: a.id})
    unlinkSync(a.alias)
    symlinkSync('../hirsel', a.alias)
    chmodSync(a.alias, 0o400)
    refuse(/invalid hirsel/, 'rollback', ...a.args, b.id)
    chmodSync(a.alias, 0o700)
    refuse(/changed executable permissions/, 'rollback', ...a.args, b.id)
    assert.deepEqual(heads(), {record:b.id, previous:a.id})
    selected(b)
    chmodSync(a.alias, 0o500)
    assert.equal(envelope('rollback', [...a.args, b.id], 0, 'Applied'), 'activated ' + a.id)
    assert.deepEqual(heads(), {record: a.id, previous: b.id})
    selected(a)
    assert.equal(envelope('gc', a.args, 0, 'Unchanged'), 'retained default')
    assert.equal(run('gc', ...b.args), 'retained previous')
    const lease = 'home/.install/lease-' + c.sha256
    assert(existsSync(join(work, lease)))
    const protectedResult = execFileSync('flock', ['-s', lease, ...runner, 'dist', 'gc', ...options('gc'), ...c.args],
        {cwd:work, encoding:'utf8'})
    assert.equal(protectedResult.trim(), 'retained leased')
    assert(existsSync(c.dir))
    assert.equal(envelope('gc', c.args, 0, 'Applied'), 'collected ' + c.id)
    assert(!existsSync(c.dir) && existsSync(a.dir) && existsSync(b.dir))
    if (online) {
        const requests = readFileSync(join(work, 'requests'), 'utf8')
        for (const path of ['keys.json', 'tags/v1.0.1.json', 'hirsel-v1.0.1-' + host + '.tar.gz', 'tampered']) {
            assert(requests.includes('TLSv1.3 HTTP/1.1 GET ' + path + '\n'))
        }
        if (transport) {
            const trace = readFileSync(join(work, 'transport.log'), 'utf8')
            for (const path of ['keys.json', 'tags/v1.0.1.json', 'hirsel-v1.0.1-' + host + '.tar.gz']) {
                assert(trace.includes(transport + ' origin GET authenticated 302 /' + path + '\n'))
                assert(trace.includes(transport + ' origin GET authenticated 302 /next/' + path + '\n'))
                assert(trace.includes(transport + ' asset GET no-credentials chunked /' + path + '\n'))
            }
            console.log(trace)
        }
        console.log(requests)
    }
    console.log('PASS signed install, candidate probes, no-clobber, mode, atomic current link, v2 envelopes, stale head, rollback and leased GC')
} finally {
    mirror?.disconnect()
    rmSync(work, {recursive: true, force: true})
}
