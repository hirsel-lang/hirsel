import assert from 'node:assert/strict'
import {createHash, generateKeyPairSync, sign} from 'node:crypto'
import {execFileSync, spawn, spawnSync, fork} from 'node:child_process'
import {chmodSync, copyFileSync, existsSync, mkdirSync, mkdtempSync, readFileSync, readlinkSync, renameSync, rmSync, statSync, symlinkSync, unlinkSync, writeFileSync} from 'node:fs'
import {fileURLToPath} from 'node:url'
import {tmpdir} from 'node:os'
import {dirname, join, resolve} from 'node:path'

const cli = resolve(process.argv[2])
const online = process.argv.includes('--https')
const programs = process.argv.includes('--programs') ? resolve(process.argv[process.argv.indexOf('--programs') + 1]) : null
const launcher = programs && readFileSync(join(programs, 'hirsel-launcher'))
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
function release(version, rolling) {
    const commit = String(version).repeat(40)
    const stamp = rolling?.at.toISOString().replace(/\D/g, '').slice(0, 14)
    const tag = rolling ? `v1.0.4-${rolling.channel}.${stamp}.g${commit.slice(0, 7)}` : 'v1.0.' + version
    const image = rolling?.launcher ?? launcher
    const source = join(work, tag)
    const fixture = join(work, 'candidate')
    execFileSync('cc', ['-Wall', '-Wextra', '-Werror', '-DVERSION="' + (version === 4 ? '1.0.1' : tag.slice(1)) + '"',
        fileURLToPath(new URL('dist-candidate.c', import.meta.url)), '-o', fixture])
    const compiler = readFileSync(fixture)
    function file(name, contents, mode = 0o600) {
        const path = join(source, name)
        mkdirSync(dirname(path), {recursive: true})
        writeFileSync(path, contents, {mode})
    }
    const roles = {
        assembly: ['hirsel', 'hirsel-core-toolchain.json', 'runtime/helper', 'runtime/runtime.a'],
        certificates: ['libexec/hirsel/certs_host'],
        platform: ['core-packages/platform-1.hpkg', 'hirsel', 'libexec/hirsel/pin_reader'],
        fleet: ['core-packages/claim_rule-1.hpkg', 'core-packages/fleet_kernel-1.hpkg',
            'libexec/hirsel/fleet_ask', 'libexec/hirsel/fleet_control', 'libexec/hirsel/fleet_link'],
        ingress: ['core-packages/runner-1.hpkg', 'hirsel'],
        storage: ['core-packages/claim_rule-1.hpkg', 'core-packages/runner-1.hpkg',
            'core-packages/store-1.hpkg', 'libexec/hirsel/bucket_tool', 'libexec/hirsel/store_desk',
            'libexec/hirsel/store_retain', 'libexec/hirsel/store_tool']
    }
    for (const name of Object.values(roles).flat()) {
        file(name, name, /^(bin\/|libexec\/|runtime\/helper|hirsel$)/.test(name) ? 0o700 : 0o600)
    }
    file('hirsel', compiler)
    mkdirSync(join(source, 'bin'))
    symlinkSync('../hirsel', join(source, 'bin/alias'))
    file('hirsel-build.json', JSON.stringify({commit, hirsel_sha256: digest(compiler), generation_lease: 1}))
    file('hirsel-core-toolchain.json', JSON.stringify({version: 1, links: {},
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
        schema: rolling ? 2 : 3, tag, commit, class: rolling?.channel ?? 'stable',
        published_at: rolling ? rolling.at.getTime() / 1000 : 1766000000,
        sums_sha256: digest(`${sha256}  ${name}\n`),
        hosts: [{host, name, size: archive.length, sha256, targets: [host],
            assets: image ? [{role:'launcher', name:'hirsel-launcher-' + host, host, sha256:digest(image)}] : []}]
    })
    copyFileSync(join(work, `catalog/tags/${tag}.json`), join(work, `catalog/records/${id}.json`))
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
    assert.equal(statSync(alias).mode & 0o777, 0o755)
    assert.equal(statSync(join(work, 'home/.install')).mode & 0o777, 0o755)
    assert.equal(statSync(join(work, 'home/.install/owner.json')).mode & 0o777, 0o644)
    assert.equal(execFileSync(alias, [tag], {encoding: 'utf8'}), tag + '\n')
    assert.equal(run('install', ...args, 'home', name), 'installed ' + id)
    return {args: [...args, 'home'], id, dir, alias, sha256}
}
function selection({a, b, c, worker, qualify}) {
    const at = path => join(work, path)
    const ambient = {...process.env}
    for (const name of ['HIRSEL_TOOLCHAIN', 'HIRSEL_OFFLINE', 'HIRSEL_DOWNLOAD_BASE']) delete ambient[name]
    const run = (argv, env = {}) => {
        const r = spawnSync(worker, [...qualify, '--prefix', 'prefix', ...argv],
            {cwd: work, encoding: 'utf8', env: {...ambient, ...env}})
        return {status: r.status, out: r.stdout, err: r.stderr}
    }
    const ok = (argv, env) => {
        const r = run(argv, env)
        assert.equal(r.status, 0, argv.join(' ') + ': ' + r.err + r.out)
        return r.out
    }
    const refuse = (status, why, argv, env) => {
        const r = run(argv, env)
        assert.equal(r.status, status, argv.join(' ') + ': ' + r.err + r.out)
        assert.match(r.err, why)
        assert.equal(r.out, '')
    }
    const runs = (version, argv, env) => assert.equal(ok([...argv, '--version'], env), `hirsel ${version}\n`)
    let sequence = 0
    const publish = (release) => {
        const now = Math.floor(Date.now() / 1000)
        sequence += 1
        const point = selector => {
            signed('pointer.json', signer, 'pointer', {schema: 2, sequence, valid_from: now - 60, expires: now + 3600,
                selector, tag: release.args[2], record_sha256: release.id})
            return JSON.parse(readFileSync(at('pointer.json'), 'utf8'))
        }
        writeFileSync(at('catalog/channels.json'), JSON.stringify({stable: point('stable'), latest: point('latest'), pre: null}))
    }
    const generation = release => at(`prefix/toolchains/${release.args[2]}/${host}/${release.sha256}`)
    const head = () => JSON.parse(readFileSync(at('prefix/.install/default.json'), 'utf8')).record
    mkdirSync(at('.git'))
    mkdirSync(at('app/member'), {recursive: true})
    const manifest = at('app/hirsel.hdata')
    const unpinned = 'pkg_v1.Package(\n    name: "local/app",\n    version: "1.0.0",\n    min_hirsel: "0.6.0",\n' +
        '    charge: ChargeV1,\n    sources: [],\n    dependencies: [],\n)\n'
    const pin = (request, release, record) => unpinned.replace(/\)\n$/,
        `    toolchain: Some(ToolchainPin(request: "${request}", release: "${release}", record_sha256: "${record}")),\n)\n`)
    writeFileSync(manifest, unpinned)

    refuse(1, /\+9\.9\.9: release missing/, ['+9.9.9', '--version'])
    refuse(2, /invalid toolchain selector `nope`/, ['+nope', '--version'])
    refuse(2, /HIRSEL_TOOLCHAIN.*nope/, ['--version'], {HIRSEL_TOOLCHAIN: 'nope'})
    refuse(1, /not available offline; run hirsel toolchain install 1\.0\.3/, ['+1.0.3', '--version'], {HIRSEL_OFFLINE: '1'})
    runs('1.0.2', [], {HIRSEL_TOOLCHAIN: 'record:' + b.id})
    runs('1.0.1', ['+1.0.1'], {HIRSEL_TOOLCHAIN: '1.0.2'})
    ok(['-C', 'app', 'env', '--json'], {HOME: at('app'), TMPDIR: at('app')})

    publish(b)
    ok(['-C', 'app', 'toolchain', 'pin', 'stable'])
    assert.match(readFileSync(manifest, 'utf8'), new RegExp(`request: "stable"[^]*release: "1\\.0\\.2"[^]*${b.id}`))
    runs('1.0.2', ['-C', 'app'])
    runs('1.0.2', ['-C', 'app/member'])
    runs('1.0.1', ['-C', 'app'], {HIRSEL_TOOLCHAIN: '1.0.1'})
    runs('1.0.1', [])
    publish(c)
    runs('1.0.2', ['-C', 'app'])

    mkdirSync(at('mirror'))
    writeFileSync(at(`mirror/hirsel-v1.0.3-${host}.tar.gz`), 'corrupt')
    refuse(1, /archive differs from signed release/, ['toolchain', 'install', '1.0.3'], {HIRSEL_DOWNLOAD_BASE: 'file://' + at('mirror')})
    refuse(2, /HIRSEL_DOWNLOAD_BASE must be/, ['toolchain', 'install', '1.0.3'], {HIRSEL_DOWNLOAD_BASE: 'http://mirror'})
    assert(!existsSync(generation(c)))
    assert.match(ok(['-C', 'app', 'toolchain', 'pin', '--update']), /1\.0\.2 → 1\.0\.3/)
    assert.match(ok(['-C', 'app', 'toolchain', 'pin', '--update']), /already pins Hirsel 1\.0\.3/)
    const seen = JSON.parse(ok(['-C', 'app', 'toolchain', 'show', '--json'])).result
    assert.deepEqual([seen.source, seen.source_path, seen.request, seen.tag, seen.record_sha256, seen.status, seen.root],
        ['project', manifest, 'stable', 'v1.0.3', c.id, 'missing', null])
    runs('1.0.3', ['-C', 'app'])
    assert.equal(head(), a.id)

    const pinned = readFileSync(manifest, 'utf8')
    refuse(2, /UnsupportedInlineToolchain: v0\.4\.2-pre .*v0\.4\.3-pre/, ['-C', 'app', 'toolchain', 'pin', '0.4.2-pre'])
    refuse(2, /published selector/, ['-C', 'app', 'toolchain', 'pin', 'record:' + a.id])
    assert.equal(readFileSync(manifest, 'utf8'), pinned)
    for (const [status, why, text] of [
        [2, /app\/hirsel\.hdata: release `1\.0\.2` does not resolve `1\.0\.1`/, pin('1.0.1', '1.0.2', b.id)],
        [2, /app\/hirsel\.hdata: UnsupportedInlineToolchain/, pin('0.4.2-pre', '0.4.2-pre', b.id)],
        [1, /app\/hirsel\.hdata: /, pin('1.0.2', '1.0.2', a.id)],
        [2, /app\/hirsel\.hdata: record_sha256/, pin('1.0.2', '1.0.2', 'short')],
    ]) {
        writeFileSync(manifest, text)
        refuse(status, why, ['-C', 'app', '--version'])
    }
    writeFileSync(manifest, pinned)

    const product = at('v1.0.2')
    refuse(2, /absolute path/, ['-C', 'app', 'toolchain', 'override', 'set', 'v1.0.2'])
    refuse(1, /was built from 2{40}, expected 1{40}/,
        ['-C', 'app', 'toolchain', 'override', 'set', product, '--expect-commit', '1'.repeat(40)])
    refuse(1, /is the Hirsel launcher/, ['-C', 'app', 'toolchain', 'override', 'set', at('prefix/bin/hirsel')])
    runs('1.0.3', ['-C', 'app'])
    ok(['-C', 'app', 'toolchain', 'override', 'set', product, '--expect-commit', '2'.repeat(40)])
    runs('1.0.2', ['-C', 'app/member'])
    writeFileSync(at('app/member/hirsel.hdata'), pin('1.0.1', '1.0.1', a.id).replace('local/app', 'local/member'))
    runs('1.0.1', ['-C', 'app/member'])
    unlinkSync(at('app/member/hirsel.hdata'))
    renameSync(join(product, 'hirsel'), join(product, 'moved'))
    refuse(1, /v1\.0\.2\/hirsel does not exist/, ['-C', 'app', '--version'])
    renameSync(join(product, 'moved'), join(product, 'hirsel'))
    renameSync(at('app'), at('old'))
    mkdirSync(at('app'))
    runs('1.0.1', ['-C', 'app'])
    rmSync(at('app'), {recursive: true})
    renameSync(at('old'), at('app'))
    ok(['-C', 'app', 'toolchain', 'override', 'unset'])
    runs('1.0.3', ['-C', 'app'])
    runs('1.0.2', ['+' + product])

    const helper = join(generation(c), 'runtime/helper')
    chmodSync(helper, 0o700)
    refuse(1, /changed|permissions|inventory/, ['+1.0.3', '--version'])
    chmodSync(helper, 0o755)
    runs('1.0.3', ['+1.0.3'])

    const plan = (status, argv) => {
        const r = run(['-C', 'app', 'upgrade', '--json', ...argv])
        assert.equal(r.status, status, r.err + r.out)
        const doc = JSON.parse(r.out)
        assert.equal(doc.exit, status)
        return [doc.contract, doc.outcome.kind, doc.outcome.effect, doc.result?.status, doc.result?.current, doc.result?.selected]
    }
    assert.deepEqual(plan(1, ['--check']), ['read', 'Observed', 'none', 'available', '1.0.1', '1.0.3'])
    assert.deepEqual(plan(0, ['--dry-run']), ['plan', 'Planned', 'none', 'planned', '1.0.1', '1.0.3'])
    assert.equal(head(), a.id)
    assert.deepEqual(plan(0, []), ['submit', 'Installed', 'committed', 'upgraded', '1.0.1', '1.0.3'])
    assert.equal(head(), c.id)
    assert.deepEqual(plan(0, ['--check']), ['read', 'Observed', 'none', 'current', '1.0.3', '1.0.3'])
    publish(b)
    assert.deepEqual(plan(0, []), ['submit', 'Unchanged', 'none', 'ahead', '1.0.3', '1.0.2'])
    rmSync(generation(c), {recursive: true, force: true})
    refuse(1, /default generation v1\.0\.3 is missing; run hirsel upgrade/, ['--version'])
    assert.deepEqual(plan(0, []), ['submit', 'Installed', 'committed', 'recovered', '1.0.3', '1.0.3'])
    runs('1.0.3', [])
    assert.deepEqual(plan(0, ['--version', '1.0.1']), ['submit', 'Installed', 'committed', 'downgraded', '1.0.3', '1.0.1'])
    assert.equal(head(), a.id)
    assert.match(ok(['toolchain', 'self-update']), /up to date/)

    ok(['+1.0.2', 'toolchain', 'keep'])
    assert.match(ok(['toolchain', 'gc']), /v1\.0\.2 retained/)
    ok(['+1.0.2', 'toolchain', 'unkeep'])
    const held = (mode, file, argv) => spawnSync('flock', [...mode, at('prefix/.install/' + file), worker, ...qualify, '--prefix', 'prefix', ...argv],
        {cwd: work, encoding: 'utf8', env: ambient})
    const leased = held(['-s'], 'lease-' + b.sha256, ['toolchain', 'gc'])
    assert.equal(leased.status, 0, leased.stderr)
    assert.match(leased.stdout, /v1\.0\.2 retained \(leased\)/)
    assert(existsSync(generation(b)))
    const locked = held(['-x'], 'lock', ['+1.0.2', 'toolchain', 'keep'])
    assert.equal(locked.status, 75, locked.stderr)
    assert.match(locked.stderr, /busy/)
    assert.match(ok(['toolchain', 'gc', '--dry-run']), /v1\.0\.2 eligible/)
    assert(existsSync(generation(b)))
    assert.match(ok(['toolchain', 'gc']), /v1\.0\.2 collected/)
    assert(!existsSync(generation(b)) && existsSync(generation(a)) && existsSync(generation(c)))
    refuse(2, /\+SPEC does not apply/, ['+1.0.2', 'toolchain', 'list'])

    const image = at('prefix/bin/hirsel')
    const managed = readFileSync(image)
    unlinkSync(image)
    writeFileSync(image, 'unmanaged', {mode: 0o755})
    refuse(1, /not a signed Hirsel release/, ['toolchain', 'self-update'])
    assert.equal(readFileSync(image, 'utf8'), 'unmanaged')
    unlinkSync(image)
    writeFileSync(image, managed, {mode: 0o755})

    publish(b)
    const writer = spawn(process.execPath, ['-e', `const fs = require('fs'), [file, text] = process.argv.slice(1)
        for (let n = 1; ; n += 1) { fs.writeFileSync(file + '.next', text.replace('1.0.0', '1.0.' + n)); fs.renameSync(file + '.next', file) }`,
        manifest, unpinned], {stdio: 'ignore'})
    try {
        const start = Date.now()
        while (readFileSync(manifest, 'utf8') === pinned) assert(Date.now() - start < 30000)
        refuse(75, /changed during resolution/, ['-C', 'app', 'toolchain', 'pin', 'stable'])
    } finally {
        writer.kill()
    }
    assert.doesNotMatch(readFileSync(manifest, 'utf8'), /ToolchainPin/)
}
function rollingLauncher({worker, qualify}) {
    const at = path => join(work, path)
    const env = {...process.env}
    for (const name of ['HIRSEL_TOOLCHAIN', 'HIRSEL_OFFLINE', 'HIRSEL_DOWNLOAD_BASE']) delete env[name]
    const ok = (...argv) => {
        const r = spawnSync(worker, [...qualify, ...argv], {cwd: work, encoding: 'utf8', env})
        assert.equal(r.status, 0, argv.join(' ') + ': ' + r.stderr + r.stdout)
        return r.stdout
    }
    const asset = at('assets/hirsel-launcher-' + host)
    const build = (version, channel, time) => {
        const image = Buffer.concat([launcher, Buffer.from(channel)])
        const built = release(version, {channel, at: new Date(time), launcher: image})
        const file = `hirsel-${built.args[2]}-${host}.tar.gz`
        copyFileSync(at(file), at('assets/' + file))
        return {image, name: built.args[2].slice(1), id: built.id}
    }
    // SemVer puts this nightly above the canary, although it was built a day earlier.
    const nightly = build(5, 'nightly', '2026-01-01T00:00:00Z')
    const canary = build(6, 'canary', '2026-01-02T00:00:00Z')
    const now = Math.floor(Date.now() / 1000)
    mkdirSync(at('catalog/rolling'))
    signed('catalog/rolling/canary.json', signer, 'pointer', {schema: 2, sequence: 1, valid_from: now - 60, expires: now + 3600,
        selector: 'canary', tag: 'v' + canary.name, record_sha256: canary.id})
    const manage = (...argv) => ok('--prefix', 'rolling', ...argv)
    const update = image => {
        writeFileSync(asset, image)
        return manage('toolchain', 'self-update')
    }
    const installed = image => assert.equal(digest(readFileSync(at('rolling/bin/hirsel'))), digest(image))

    ok('--as-worker', 'install', '--prefix', 'rolling', '--version', 'v1.0.1')
    assert.match(manage('upgrade', '--channel', 'canary'), /Run hirsel toolchain self-update/)
    installed(launcher)
    assert.equal(update(canary.image), `Launcher 1.0.1 → ${canary.name}\n`)
    installed(canary.image)
    assert.equal(update(canary.image), `Launcher ${canary.name} is up to date.\n`)

    manage('toolchain', 'default', nightly.name)
    assert.equal(update(nightly.image), `Launcher ${canary.name} → ${nightly.name} (older, from the default toolchain)\n`)
    installed(nightly.image)
    manage('toolchain', 'default', canary.name)
    assert.equal(update(canary.image), `Launcher ${nightly.name} → ${canary.name}\n`)

    manage('toolchain', 'default', '1.0.1')
    assert.match(update(launcher), /^Keeping launcher 1\.0\.4-canary\S+ \(selected 1\.0\.2\)\.\n$/)
    installed(canary.image)
}
function setup({a, b, c, worker, qualify}) {
    const at = path => join(work, path)
    const env = {...process.env, HOME: at('tools'), PATH: at('none')}
    for (const name of ['HIRSEL_TOOLCHAIN', 'HIRSEL_OFFLINE', 'HIRSEL_DOWNLOAD_BASE']) delete env[name]
    const run = (home, argv, extra = {}, input = '') => spawnSync(worker, [...qualify, '--prefix', home, ...argv],
        {cwd: work, encoding: 'utf8', env: {...env, ...extra}, input})
    const job = (status, argv, extra, input, home = 'job') => {
        const r = run(home, [...argv, '--json'], extra, input)
        assert.equal(r.status, status, argv.join(' ') + ': ' + r.stderr + r.stdout)
        const doc = JSON.parse(r.stdout)
        assert.equal(doc.exit, status)
        return doc
    }
    const refused = (status, field, argv, extra, input) => {
        const doc = job(status, argv, extra, input)
        assert.equal(doc.error.field, field, JSON.stringify(doc))
        return doc.error
    }
    const resolve = ['toolchain', 'setup', 'resolve']
    const install = release => ['toolchain', 'setup', 'install', '--record', release.id]
    const root = release => at(`job/toolchains/${release.args[2]}/${host}/${release.sha256}`)
    const archive = release => `hirsel-${release.args[2]}-${host}.tar.gz`
    mkdirSync(at('repo/inner'), {recursive: true})
    mkdirSync(at('tools'))
    const pin = release => `pkg_v1.Package(\n    name: "local/repo",\n    version: "1.0.0",\n    min_hirsel: "0.6.0",\n    charge: ChargeV1,\n    sources: [],\n    dependencies: [],\n    toolchain: Some(ToolchainPin(request: "stable", release: "${release.args[2].slice(1)}", record_sha256: "${release.id}")),\n)\n`
    writeFileSync(at('repo/hirsel.hdata'), pin(a))

    refused(2, 'toolchain', ['-C', 'repo/inner', ...resolve, '--checkout-root', at('repo/inner')])
    refused(2, 'checkout-root', ['-C', 'repo', ...resolve, '--checkout-root', at('repo/inner')])
    refused(2, 'targets', ['-C', 'repo', ...resolve, '--targets', host + ',wasm32-none'])
    assert(!existsSync(at('job')))
    const pinned = job(0, ['-C', 'repo/inner', ...resolve, '--checkout-root', at('repo')], {HIRSEL_TOOLCHAIN: '1.0.3'}).result
    assert.deepEqual([pinned.source, pinned.tag, pinned.record_sha256, pinned.pin.path, pinned.installed, pinned.root],
        ['project', 'v1.0.1', a.id, at('repo/hirsel.hdata'), false, root(a)])
    const chosen = job(0, ['-C', 'repo', ...resolve, '--version', 'latest']).result
    assert.deepEqual([chosen.source, chosen.request, chosen.record_sha256, chosen.pin.record_sha256], ['argument', 'latest', b.id, a.id])
    assert(!existsSync(at('job/toolchains')))

    refused(1, undefined, install(c))
    refused(2, 'targets', [...install(b), '--targets', 'wasm32-none'])
    refused(1, 'checksum', [...install(b), '--checksum', a.sha256])
    refused(1, 'archive', [...install(b), '--archive', 'tampered'])
    assert(!existsSync(at('job/.install/archives')))
    const attested = [...install(b), '--verify', 'signature+attestation']
    refused(2, 'verify', attested)
    writeFileSync(at('gh.c'), `#include <stdio.h>
#include <stdlib.h>
#include <string.h>
#include <unistd.h>
int main(int argc, char **argv) {
    char line[4096], path[4096];
    if (chdir(getenv("HOME")) != 0) return 3;
    FILE *out = fopen("call", "w");
    for (int i = 1; i < argc; i++) fprintf(out, "%s\\n", argv[i]);
    fprintf(out, "token=%s\\n", getenv("SECRET") ? "leaked" : "absent");
    snprintf(path, sizeof path, "%s", argv[5]);
    FILE *in = fopen(path, "r");
    if (!in || !fgets(line, sizeof line, in)) return 4;
    fprintf(out, "%s", line);
    fclose(out);
    return strstr(line, "accepted") ? 0 : 1;
}
`)
    execFileSync('cc', ['-Wall', '-Wextra', '-Werror', at('gh.c'), '-o', at('tools/gh')])
    const hosted = {PATH: at('none') + ':' + at('tools'), SECRET: 'fixture'}
    refused(2, 'verify', attested, {...hosted, HIRSEL_OFFLINE: '1'})
    assert.match(refused(1, 'verify', attested, hosted).message, /GitHub lists none/)
    const page = at(`assets/${archive(b)}.attestation.json`)
    writeFileSync(page, JSON.stringify({attestations: [{bundle: {verdict: 'other'}}]}))
    refused(1, 'verify', attested, hosted)
    refused(2, 'verify', attested, hosted, 'two words')
    assert(!existsSync(root(b)))
    writeFileSync(page, JSON.stringify({attestations: [{bundle: {verdict: 'accepted'}, bundle_url: null}]}))
    const done = job(0, [...attested, '--checksum', b.sha256, '--export-archive', 'exported'], hosted, 'fixture-token\n')
    assert.deepEqual([done.outcome.kind, done.outcome.effect, done.result.installed, done.result.root], ['Installed', 'committed', true, root(b)])
    const call = readFileSync(at('tools/call'), 'utf8').split('\n')
    assert.match(call[4], /\/bundle-[0-9a-f]{64}\.jsonl$/)
    assert(!existsSync(call[4]))
    assert.deepEqual([...call.slice(0, 4), ...call.slice(5)], ['attestation', 'verify', at('job/.install/archives/' + b.sha256), '--bundle',
        '--hostname', 'github.com', '--repo', 'hirsel-lang/hirsel',
        '--signer-workflow', 'hirsel-lang/hirsel/.github/workflows/release-publish.yml', '--source-ref', 'refs/tags/v1.0.2',
        '--source-digest', '2'.repeat(40), 'token=absent', '{"verdict":"accepted"}', ''])
    assert.equal(digest(readFileSync(at('exported'))), b.sha256)
    refused(2, 'export-archive', [...install(b), '--export-archive', 'exported'])
    assert.equal(digest(readFileSync(at('exported'))), b.sha256)
    const again = job(0, install(b))
    assert.deepEqual([again.outcome.kind, again.outcome.effect, again.result.reused], ['Unchanged', 'none', 'installed'])
    refused(1, 'archive', [...install(b), '--archive', 'tampered'])
    assert.match(run('job', ['toolchain', 'gc']).stdout, /v1\.0\.2 retained/)
    assert(existsSync(root(b)))

    const offline = {HIRSEL_OFFLINE: '1'}
    assert.equal(job(1, [...resolve, '--version', '1.0.3'], offline, '', 'seed').error.code, 'release_missing')
    const seeded = job(0, [...resolve, '--version', '1.0.3', '--catalog', 'catalog'], offline, '', 'seed').result
    assert.equal(seeded.record_sha256, c.id)
    assert.equal(job(1, install(c), offline, '', 'seed').error.code, 'release_missing')
    assert.equal(job(0, [...install(c), '--archive', archive(c)], offline, '', 'seed').result.reused, 'archive')
    const started = run('seed', ['--version'], {...offline, HIRSEL_TOOLCHAIN: 'record:' + c.id})
    assert.equal(started.stdout, 'hirsel 1.0.3\n', started.stderr)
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
    mkdirSync(join(work, 'catalog/records'))
    signed('catalog/keys.json', root, 'keys', {schema: 2, sequence: 1,
        keys: [['record', 'stable'], ['record', 'canary'], ['record', 'nightly'],
            ['pointer', 'channel-and-series'], ['pointer', 'canary']].map(([role, scope]) =>
            ({role, scope, public_key: raw(signer).toString('base64')}))})
    const a = release(1), b = release(2), c = release(3)
    if (programs) {
        const bin = programs
        const installer = join(bin,'hirsel-install')
        assert.match(execFileSync(installer, ['--help'], {encoding:'utf8'}), /prune.*uninstall/)
        assert.equal(spawnSync(installer, ['uninstall', '--prefix', 'denied'], {cwd:work}).status, 1)
        assert(!existsSync(join(work,'denied')))
        writeFileSync(join(work, 'root.pub'), raw(root))
        mkdirSync(join(work, 'assets'))
        for (const release of [a, b, c]) {
            const file = 'hirsel-' + release.args[2] + '-' + host + '.tar.gz'
            writeFileSync(join(work, 'assets', file), readFileSync(join(work, file)))
        }
        const qualify = ['qualify', 'root.pub', 'catalog/keys.json', 'catalog', 'assets', '--']
        const worker = join(bin, 'fault-worker')
        const call = (argv, input) => spawnSync(worker, [
            ...(input ? ['--hirsel-fault-controller'] : []), ...qualify, ...argv,
        ], {cwd:work, input})
        const install = (tag, home) => ['--as-worker','install','--prefix',home,'--version',tag]
        const helper = join(work, 'assets', 'hirsel-launcher-' + host)
        writeFileSync(helper, 'wrong launcher')
        const tampered = call(install('v1.0.1','denied'))
        assert.equal(tampered.status, 1)
        assert.match(tampered.stderr.toString(), /launcher differs from signed release/)
        assert(!existsSync(join(work,'denied')))
        writeFileSync(helper, launcher)
        const plan = Buffer.from('48464c31010000000000000006040100','hex')
        const wrong = Buffer.from(plan)
        wrong[12] = 11
        const denied = call(install('v1.0.1','denied'), wrong)
        assert.equal(denied.status, 1)
        assert.match(denied.stderr.toString(), /invalid distribution fault plan/)
        assert(!existsSync(join(work,'denied')))
        const failed = call(install('v1.0.1','prefix'), plan)
        assert.equal(failed.status, 1, failed.stderr.toString())
        assert.deepEqual(failed.stdout, Buffer.concat([Buffer.from([0,1,3]),plan]))
        assert.match(failed.stderr.toString(), /no space/)
        assert(!existsSync(join(work,'prefix/current')))
        assert(!existsSync(join(work,'prefix/toolchains/v1.0.1',host,a.sha256)))
        const ok = argv => {
            const r = call(argv)
            assert.equal(r.status, 0, r.stderr.toString())
            return r.stdout.toString()
        }
        const available = call([...install('v1.0.1','planned'), '--check'])
        assert.equal(available.status, 1)
        assert.match(available.stdout.toString(), /available to install/)
        assert.match(ok([...install('v1.0.1','planned'), '--dry-run']), /Would install/)
        assert(!existsSync(join(work,'planned')))
        ok(install('v1.0.1','prefix'))
        assert.match(ok([...install('v1.0.1','prefix'), '--check']), /up to date/)
        const launch = (...args) => ok(['--prefix','prefix',...args])
        assert.equal(launch('--version'), 'hirsel 1.0.1\n')
        assert.equal(statSync(join(work,'prefix/current/hirsel')).mode & 0o777, 0o755)
        assert.equal(statSync(join(work,'prefix/current/install-receipt.json')).mode & 0o777, 0o644)
        assert.equal(statSync(join(work,'prefix/.install')).mode & 0o777, 0o755)
        assert.equal(statSync(join(work,'prefix/.install/owner.json')).mode & 0o777, 0o644)
        assert.equal(statSync(join(work,'prefix/.install/default.json')).mode & 0o777, 0o644)
        const installedLauncher = join(work, 'prefix/bin/hirsel')
        assert.equal(statSync(installedLauncher).mode & 0o777, 0o755)
        assert.equal(digest(readFileSync(installedLauncher)), digest(launcher))
        const refused = spawnSync(installedLauncher, ['--version'], {cwd:work})
        assert.equal(refused.status, 1)
        assert.match(refused.stderr.toString(), /unauthorized retained record/)
        assert.equal(refused.stdout.length,0)
        unlinkSync(installedLauncher)
        writeFileSync(installedLauncher, 'unmanaged', {mode:0o755})
        const occupied = call(install('v1.0.2','prefix'))
        assert.equal(occupied.status, 1)
        assert.match(occupied.stderr.toString(), /unmanaged launcher/)
        assert.equal(readFileSync(installedLauncher, 'utf8'), 'unmanaged')
        assert.equal(launch('--version'), 'hirsel 1.0.1\n')
        unlinkSync(installedLauncher)
        ok(install('v1.0.2','prefix'))
        assert.equal(launch('--version'), 'hirsel 1.0.2\n')
        assert.equal(launch('+1.0.1','--version'), 'hirsel 1.0.1\n')
        launch('toolchain','rollback')
        assert.equal(launch('--version'), 'hirsel 1.0.1\n')
        selection({a, b, c, worker, qualify})
        setup({a, b, c, worker, qualify})
        rollingLauncher({worker, qualify})
        writeFileSync(helper, launcher)
        const remove = ['--as-worker','uninstall','--quiesced','--prefix','prefix']
        const leasePath = join(work, 'prefix/.install/lease-' + a.sha256)
        const busy = spawnSync('flock', ['-s', leasePath, worker, ...qualify, ...remove], {cwd:work})
        assert.equal(busy.status, 1)
        assert.match(busy.stderr.toString(), /generation busy/)
        assert.equal(launch('--version'), 'hirsel 1.0.1\n')
        writeFileSync(join(work,'prefix/my-file'), 'owned by user')
        ok(remove)
        assert(!existsSync(join(work, 'prefix/current')))
        assert(!existsSync(join(work, 'prefix/.install')))
        assert(!existsSync(installedLauncher))
        assert(!existsSync(join(work, 'prefix/bin')))
        assert(!existsSync(join(work, 'prefix/toolchains')))
        assert.equal(readFileSync(join(work,'prefix/my-file'),'utf8'), 'owned by user')
        unlinkSync(join(work, 'prefix/my-file'))
        ok(install('v1.0.1','prefix'))
        assert.equal(launch('--version'), 'hirsel 1.0.1\n')
        console.log('PASS launcher selection, pins, overrides, upgrade, retention, automation setup and refusals')
        console.log('PASS signed launcher install, fault recovery, trust isolation, rollback, leased uninstall and reinstall')
    }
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
    chmodSync(a.alias, 0o755)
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
