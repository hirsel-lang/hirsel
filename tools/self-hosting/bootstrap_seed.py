"""Verify the offline predecessor using the checkout's release authority."""

import base64
import hashlib
import os
import re
import shutil
import subprocess
import sys

from cryptography.exceptions import InvalidSignature
from cryptography.hazmat.primitives.asymmetric.ed25519 import Ed25519PublicKey

from bootstrap import ROOT, sha256
from bootstrap_kit import TRIPLE

sys.path.insert(0, str(ROOT / 'tools/toolchain-dist'))
from release_record import TAG, decode, host_members, tag_class

TRUST = ROOT / 'tools/toolchain-dist/release-trust'
DRV6_LINEAGE_COMMIT = '660d9f8f452e81af18a1f5bef8b8b8b9caa559ce'
DOCS = 'share/hirsel/docs/manifest.v1'
SEED_HOST_ROLES = ('assembly', 'platform', 'storage', 'fleet', 'ingress', 'certificates', 'serving-pack')


def digest(data):
    return hashlib.sha256(data).hexdigest()


def require(ok, message):
    if not ok:
        raise ValueError(message)


def git(*args):
    return subprocess.check_output(
        ['/usr/bin/git', '--no-replace-objects', '-C', ROOT, *args], stderr=subprocess.PIPE,
        env={'GIT_CONFIG_NOSYSTEM': '1', 'GIT_CONFIG_GLOBAL': '/dev/null',
             'GIT_OPTIONAL_LOCKS': '0', 'GIT_NO_LAZY_FETCH': '1'})


def decode64(value):
    raw = base64.b64decode(value, validate=True)
    require(base64.b64encode(raw).decode() == value, 'noncanonical base64')
    return raw


def verified(path, domain, keys):
    raw = path.read_bytes()
    require(len(raw) <= 131072, f'oversized {domain} envelope')
    envelope = decode(raw)
    require(set(envelope) == {'key_id', 'payload', 'signature'}, f'invalid {domain} envelope')
    kid = envelope['key_id']
    require(kid in keys, f'unsigned_or_untrusted_seed: unauthorized {domain} key')
    payload = decode64(envelope['payload'])
    try:
        Ed25519PublicKey.from_public_bytes(keys[kid]).verify(
            decode64(envelope['signature']), domain.encode() + b'\0' + payload)
    except InvalidSignature:
        raise ValueError(f'unsigned_or_untrusted_seed: invalid {domain} signature') from None
    return kid, decode(payload), digest(payload)


def release_record(record):
    root, keys = TRUST / 'root.pub', TRUST / 'keys.json'
    for path in (root, keys):
        require(path.read_bytes() == git('show', 'HEAD:' + str(path.relative_to(ROOT))),
                f'changed release authority: {path.name}')
    public = root.read_bytes()
    root_id = digest(public)
    _, auth, _ = verified(keys, 'hirsel.release.keys.v2', {root_id: public})
    require(auth['schema'] == 2 and type(auth['sequence']) is int and auth['sequence'] > 0,
            'invalid key authorization')
    records, scopes = {}, set()
    for grant in auth['keys']:
        key = decode64(grant['public_key'])
        kid = digest(key)
        require(len(key) == 32 and kid != root_id, 'invalid release delegation')
        if grant['role'] == 'record':
            scope = (kid, grant['scope'])
            require(scope not in scopes, 'duplicate release grant')
            scopes.add(scope)
            records[kid] = key
    kid, release, address = verified(record, 'hirsel.release.record.v2', records)
    tag, kind, commit = release['tag'], release['class'], release['commit']
    require(release['schema'] in (2, 3) and re.fullmatch(TAG, tag) and tag_class(tag) == kind
            and re.fullmatch('[a-f0-9]{40}', commit) and release['published_at'] > 0,
            'invalid signed predecessor record')
    require(any((kid, s) in scopes for s in ('*', kind, tag)), 'unauthorized record scope')
    hosts = [h for h in release['hosts'] if h['host'] == TRIPLE]
    require(len(hosts) == 1 and re.fullmatch('[a-f0-9]{64}', hosts[0]['sha256']),
            f'missing or ambiguous signed host: {TRIPLE}')
    return dict(trust_root_sha256=root_id, keys_sequence=auth['sequence'], record_digest=address,
                tag=tag, commit=commit, host=TRIPLE, archive_sha256=hosts[0]['sha256'],
                archive_bytes=hosts[0]['size'], **{'class': kind}), {kid: records[kid]}


def signed_seed(record, kit):
    seed, key = release_record(record)
    _, docs, _ = verified(kit / DOCS, 'hirsel.docs.manifest.v1', key)
    require(docs['schema'] == 1 and (docs['tag'], docs['commit']) == (seed['tag'], seed['commit']),
            'docs manifest disagrees with signed record')
    binary = kit / 'hirsel'
    require(not binary.is_symlink() and binary.is_file() and os.access(binary, os.X_OK)
            and sha256(binary) == docs['compiler_sha256'],
            'unsigned_or_untrusted_seed: executable differs from signed compiler')
    seed['seed_binary_sha256'] = docs['compiler_sha256']
    return seed


def check_lineage(commit):
    try:
        git('merge-base', '--is-ancestor', DRV6_LINEAGE_COMMIT, commit)
    except subprocess.CalledProcessError as error:
        code = 'stale_predecessor' if error.returncode == 1 else 'lineage_unverifiable'
        raise ValueError(f'{code}: {commit} must contain {DRV6_LINEAGE_COMMIT}') from None


def verify_seed_kit(seed, installed, archive, private):
    """Expose only the contents of the signed archive, never additional installed files."""
    require(archive.stat().st_size == seed['archive_bytes'] and sha256(archive) == seed['archive_sha256'],
            'unsigned_archive: expected ' + seed['archive_sha256'])
    private.mkdir(mode=0o700)
    files, links, seen = {}, {}, set()
    for bundle, member in host_members(archive):
        name = member.name.removeprefix('./')
        require(name not in seen, f'duplicate archive member: {name}')
        seen.add(name)
        src, dest = installed / name, private / name
        if member.isdir():
            require(src.is_dir() and not src.is_symlink(), f'partial_seed: {name}')
            dest.mkdir(exist_ok=True, parents=True)
            continue
        dest.parent.mkdir(parents=True, exist_ok=True)
        if member.issym():
            require(src.is_symlink() and os.readlink(src) == member.linkname, f'changed seed link: {name}')
            links[dest] = member.linkname
            continue
        require(src.is_file() and not src.is_symlink(), f'partial_seed: {name}')
        with bundle.extractfile(member) as content, dest.open('xb') as out:
            shutil.copyfileobj(content, out, 1 << 20)
        dest.chmod(0o555 if member.mode & 0o111 else 0o444)
        files[name] = sha256(dest)
        require(files[name] == sha256(src), f'digest_mismatch: {name}')
    for path, target in links.items():
        path.symlink_to(target)
    for path in links:
        require(path.resolve(strict=True).is_relative_to(private), f'escaping seed link: {path}')
    require(sha256(archive) == seed['archive_sha256'], 'changed seed archive')
    require(files.get('hirsel') == seed['seed_binary_sha256'] and DOCS in files
            and 'hirsel-core-toolchain.json' in files and 'hirsel-host.json' in files,
            'partial_seed: missing or changed seed identity')
    for prefix in ('core-packages/', f'link/kit/{TRIPLE}/', f'runtime/{TRIPLE}/'):
        require(any(f.startswith(prefix) for f in files), f'partial_seed: missing {prefix}')
    host = decode((private / 'hirsel-host.json').read_bytes())
    require(host['target'] == TRIPLE, 'wrong_target: seed host')
    roles = host['roles']
    for role in SEED_HOST_ROLES:
        paths = roles.get(role)
        require(isinstance(paths, list) and paths and all(p in files for p in paths),
                f'missing_runtime_kit: {role}')
    require(f'link/{TRIPLE}.json' in roles['assembly']
            and any(p.startswith(f'runtime/{TRIPLE}/') for p in roles['assembly']),
            'missing_runtime_kit: assembly bindings')
    return dict(archive_entries=len(seen), host_json_sha256=files['hirsel-host.json'],
                runtime_pins={k: v for k, v in files.items() if k.startswith(f'runtime/{TRIPLE}/')},
                core_packages_tree_sha256=digest(''.join(f'{k}\0{files[k]}\n' for k in sorted(files)
                                                          if k.startswith('core-packages/')).encode()))
