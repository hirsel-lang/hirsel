import assert from 'node:assert/strict'
import {createHash, generateKeyPairSync, sign} from 'node:crypto'
import {execFileSync, spawnSync, fork} from 'node:child_process'
import {chmodSync, existsSync, mkdirSync, mkdtempSync, readFileSync, readlinkSync, rmSync, statSync, symlinkSync, unlinkSync, writeFileSync} from 'node:fs'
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
        hosts: [{host, name, size: archive.length, sha256, targets: [host],
            assets: launcher ? [{role:'launcher', name:'hirsel-launcher-' + host, host, sha256:digest(launcher)}] : []}]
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
        assert.equal(statSync(join(work,'prefix/current/hirsel')).mode & 0o777, 0o500)
        const installedLauncher = join(work, 'prefix/bin/hirsel')
        assert.equal(statSync(installedLauncher).mode & 0o777, 0o500)
        assert.equal(digest(readFileSync(installedLauncher)), digest(launcher))
        const refused = spawnSync(installedLauncher, ['--version'], {cwd:work})
        assert.equal(refused.status, 1)
        assert.match(refused.stderr.toString(), /unauthorized retained record/)
        assert.equal(refused.stdout.length,0)
        unlinkSync(installedLauncher)
        writeFileSync(installedLauncher, 'unmanaged', {mode:0o500})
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
