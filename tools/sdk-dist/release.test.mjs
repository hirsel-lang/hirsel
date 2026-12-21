import assert from 'node:assert/strict'
import {spawnSync} from 'node:child_process'
import {createHash, generateKeyPairSync, sign, verify} from 'node:crypto'
import {chmodSync, mkdtempSync, rmSync, symlinkSync, writeFileSync} from 'node:fs'
import {tmpdir} from 'node:os'
import {join, resolve} from 'node:path'

const cli = resolve(process.argv[2])
const work = mkdtempSync(join(tmpdir(), 'hirsel-release-'))
const digest = data => createHash('sha256').update(data).digest('hex')
const raw = pair => pair.publicKey.export({format:'der', type:'spki'}).subarray(-32)
const file = (name, data) => {
    writeFileSync(join(work, name), data, {mode:0o600})
    return name
}
const json = (name, value) => file(name, JSON.stringify(value))
const run = (error, ...args) => {
    const result = spawnSync(cli, args, {cwd:work, encoding:'utf8'})
    if (error) {
        assert.equal(result.status, 1, result.stderr)
        assert.match(result.stderr, error)
        assert.equal(result.stdout, '')
    } else {
        assert.equal(result.status, 0, result.stderr)
        if (result.stdout) return JSON.parse(result.stdout)
    }
}
const root = generateKeyPairSync('ed25519')
const signer = generateKeyPairSync('ed25519')
const rogue = generateKeyPairSync('ed25519')
const key = (name, pair) => file(name, pair.privateKey.export({type:'pkcs8', format:'der'}))
const signed = (pair, domain, body) => {
    const payload = Buffer.from(JSON.stringify(body))
    const signature = sign(null, Buffer.concat([Buffer.from(domain), payload]), pair.privateKey)
    return {key_id:digest(raw(pair)), payload:payload.toString('base64'), signature:signature.toString('base64')}
}
const check = (pair, domain, body, envelope) => {
    const payload = Buffer.from(envelope.payload, 'base64')
    assert.deepEqual(JSON.parse(payload), body)
    assert.equal(envelope.key_id, digest(raw(pair)))
    assert(verify(null, Buffer.concat([Buffer.from(domain), payload]), pair.publicKey, Buffer.from(envelope.signature, 'base64')))
}
try {
    const rootKey = key('root.der', root)
    const privateKey = key('signer.der', signer)
    const grant = {role:'record', scope:'stable', public_key:raw(signer).toString('base64')}
    const grants = {schema:2, sequence:1, keys:[grant]}
    run(/invalid key scope/, 'authorize', rootKey, json('invalid', {...grants, keys:[{...grant,scope:'invalid'}]}))
    const auth = run(null, 'authorize', rootKey, json('grants', grants))
    check(root, 'hirsel.release.keys.v2\0', grants, auth)
    const trust = [file('root.pub', raw(root)), json('keys.json', auth)]
    const tag = 'v1.2.3', compiler = digest('hirsel'), commit = 'a'.repeat(40)
    const blob = path => ({path,sha256:digest(path),compressed_bytes:128,uncompressed_bytes:512})
    const section = {id:'guides', title:'Guides', blob:blob('sections/guides.zst')}
    const docs = {schema:1, tag, commit, compiler_sha256:compiler, index:blob('index.zst'),
        sections:[section], max_entry_bytes:4096, max_total_bytes:8192}
    const seal = (error, doc) => run(error, 'sign-docs', ...trust, privateKey, json('payload', doc))
    chmodSync(join(work, privateKey), 0o644)
    seal(/owner-only/, docs)
    chmodSync(join(work, privateKey), 0o600)
    const manifest = seal(null, docs)
    const domain = 'hirsel.docs.manifest.v1\0'
    check(signer, domain, docs, manifest)
    const inspect = (error, envelope, version=tag, sha=compiler) =>
        run(error, 'verify-docs', ...trust, version, sha, json('manifest', envelope))
    assert.deepEqual(inspect(null, manifest), docs)
    inspect(/differs from compiler/, manifest, 'v1.2.4')
    inspect(/differs from compiler/, manifest, tag, digest('other'))
    inspect(/unauthorized/, {...manifest,signature:Buffer.alloc(64).toString('base64')})
    inspect(/unauthorized/, signed(rogue, domain, docs))
    inspect(/unauthorized/, signed(signer, 'hirsel.release.record.v2\0', docs))
    seal(/unauthorized/, {...docs,tag:'v1.2.3-pre'})
    seal(/invalid docs path/, {...docs,sections:[{...section,blob:blob('../escape.zst')}]})
    seal(/duplicate docs section/, {...docs,sections:[section,section]})
    seal(/invalid docs identity/, {...docs,max_total_bytes:67108865})
    seal(/exceeds total/, {...docs,max_entry_bytes:512,max_total_bytes:1023})

    run(null, 'check-core', tag, tag, 'v1.2.2')
    run(/repeated tagged core/, 'check-core', tag, 'v1.2.3-pre')
    assert.equal(run(null, 'compare-tags', 'v1.1.0-rc.10', 'v1.1.0-rc.2'), 1)
    assert.equal(run(null, 'compare-tags', 'v1.1.0-99999999999999999999', 'v1.1.0-100000000000000000000'), -1)
    assert.equal(run(null, 'compare-tags', 'v1.1.0-99999999999999999999', 'v1.1.0-1a'), -1)
    assert.equal(run(null, 'compare-tags', 'v1.2.3+2', 'v1.2.3+10'), 1)
    const host = 'x86_64-unknown-linux-gnu', data = Buffer.alloc(65537, 3)
    const entry = {host, name:'hirsel-' + tag + '-' + host + '.tar.gz', size:data.length,
        sha256:digest(data), targets:[host], assets:[]}
    const record = {schema:3, tag, commit, class:'stable', published_at:100, sums_sha256:digest('sums'), hosts:[entry]}
    const wire = run(null, 'sign-record', ...trust, privateKey, tag, json('release', record))
    check(signer, 'hirsel.release.record.v2\0', record, wire)
    const selection = [...trust, tag, digest(JSON.stringify(record)), json('record', wire)]
    assert.deepEqual(run(null, 'verify-record', ...selection), record)
    const inspected = spawnSync(cli, ['inspect-record', ...trust, tag, 'record'], {cwd:work, encoding:'utf8'})
    assert.equal(inspected.status, 0, inspected.stderr)
    assert.equal(inspected.stdout, `{"record":${JSON.stringify(record)},"record_sha256":"${digest(JSON.stringify(record))}"}`)
    run(/unauthorized/, 'sign-record', ...trust, key('rogue.der', rogue), tag, 'release')
    run(/invalid release record/, 'inspect-record', ...trust, tag, json('forged', {...wire,signature:Buffer.alloc(64).toString('base64')}))
    run(/invalid release record/, 'inspect-record', ...trust, tag, json('foreign', signed(rogue, 'hirsel.release.record.v2\0', record)))
    run(/expected regular file/, 'verify-docs', ...trust, tag, compiler, 'absent')
    symlinkSync('record', join(work, 'linked'))
    run(/expected regular file/, 'verify-record', ...trust, tag, digest(JSON.stringify(record)), 'linked')
    assert.deepEqual(run(null, 'verify-record', join(work, trust[0]), join(work, trust[1]), tag,
        digest(JSON.stringify(record)), join(work, 'record')), record)
    assert.deepEqual(run(null, 'verify-archive', ...selection, host, file('archive', data)), entry)
    data[data.length-1] ^= 1
    run(/archive differs/, 'verify-archive', ...selection, host, file('archive', data))
    run(/size differs/, 'verify-archive', ...selection, host, file('archive', data.subarray(1)))
    run(/invalid release record/, 'verify-record', ...trust, tag, digest('other'), 'record')
    console.log('PASS release authorization, docs scope, signing, tag order, archive pin and tamper refusal')
} finally {
    rmSync(work, {recursive:true, force:true})
}
