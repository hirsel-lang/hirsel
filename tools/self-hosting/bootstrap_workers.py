"""Publish the Direct worker images and the ordered source units linked into each image."""

import hashlib
from importlib import import_module
import json
from pathlib import Path
import shutil

import bootstrap
from bootstrap_kit import check_abi
from registered_shell import publish_workers


source_shell = import_module('source-shell')
GROUPS = (*source_shell.WORKER_GROUPS, 'graph')
INVENTORY = 'core-packages/images/units.json'


def payload_names():
    return ['hirsel', INVENTORY, *('libexec/hirsel/' + group for group in GROUPS)]


def publish(stage_dir, compiler, digest, kit, runtime, *, producer_runtime=None):
    """Build only with this stage's compiler, never with the ambient reference driver."""
    runner = runtime if producer_runtime is None else producer_runtime
    payload = stage_dir / 'payload'
    pending = stage_dir / 'pending'
    pending.mkdir()
    if payload.exists():
        raise bootstrap.Refused(f'pre-existing worker payload: {payload}')
    producer = pending / 'hirsel'
    shutil.copyfile(compiler, producer)
    if bootstrap.sha256(producer) != digest:
        raise bootstrap.Refused('worker producer differs from stage compiler')
    producer.chmod(0o555)
    workers = pending / 'libexec/hirsel'
    workers.mkdir(parents=True)
    inputs = stage_dir / 'worker-inputs'
    inputs.mkdir()
    try:
        source_shell.worker_units(inputs, bootstrap.ROOT)
    except SystemExit as error:
        raise bootstrap.Refused(str(error)) from error
    inventory, observations = {}, {}

    def layout(program, shell, units, grants, dest, limit):
        group = dest.name.removeprefix('published-')
        if group not in GROUPS or group in observations:
            raise bootstrap.Refused(f'unexpected or duplicate worker: {group}')
        specs = [*grants, *(f'{name}:{len(data)}' for name, data in units)]
        frozen = bootstrap.freeze_layout(shell, specs, b''.join(data for _, data in units), dest)
        record = bootstrap.run_stage(stage_dir, 'worker-' + group, program, digest,
                                     dict(frozen, producer=runner, target=runtime), '2G', 300, release=True)
        if record['bytes'] > limit:
            raise bootstrap.Refused(f'{group} exceeds its {limit}-byte output budget')
        image = Path(record['output'])
        check_abi(image.read_bytes(), runtime['pin']['abi'], group)
        image.rename(workers / group)
        inventory[group] = [dict(unit=name, bytes=len(data), sha256=hashlib.sha256(data).hexdigest())
                            for name, data in units]
        observations[group] = dict(record, output=str(payload / 'libexec/hirsel' / group), input=frozen)

    publish_workers(producer, kit.shell, inputs, root=bootstrap.ROOT, layout=layout)
    if tuple(observations) != GROUPS:
        raise bootstrap.Refused('incomplete worker publication')
    manifest = pending / INVENTORY
    manifest.parent.mkdir(parents=True)
    manifest.write_text(json.dumps(inventory, sort_keys=True) + '\n')
    manifest.chmod(0o444)
    pending.rename(payload)
    return observations
