"""Read the directory left by holder_outcomes --rebind-dir root=DIR with the same sealed kit."""
import argparse
import json
from pathlib import Path
import subprocess
import tempfile

import observers
from two_hub import evaluate


class LocalStore:
    def __init__(self, kit, directory, logs):
        self.holder_store = dict(kit=kit, state=directory, group='group:holder@1', collection='effects')
        self.logs = logs
        self.records = []

    def log(self, host):
        return self.logs / host

    def exec(self, host, argv, timeout):
        cli, command, verb, group, *rest = argv
        assert host == 'hub-a' and command == 'store' and group == 'group:holder@1'
        assert verb in ('inspect', 'rows')
        state = rest.index('--state')
        directory = rest[state + 1]
        assert directory == self.holder_store['state']
        return subprocess.run([cli, command, verb, directory, *rest[:state], *rest[state + 2:]],
                              timeout=timeout, capture_output=True, text=True)


def check(ctx):
    with ctx.log('client').open('w') as log:
        for attempt, work in [('write', 'blue'), ('stale', 'green'), ('same', 'blue')]:
            print('client-attempt', json.dumps(dict(operation='work', attempt=attempt, work=work)), file=log)
    for entry in observers.holder(ctx, 'collect'):
        ctx.records.append(dict(seq=len(ctx.records), phase='collect', source=observers.SR, **entry))
    outcomes = {r['attempt']: r['outcome'] for r in ctx.records if r['kind'] == 'decision'}
    assert outcomes == {'write': 'accepted', 'stale': 'refused', 'same': 'no_effect'}, outcomes
    pins = {r['detail']['collection']: r['detail']['revision'] for r in ctx.records if 'collection' in r['detail']}
    assert pins.keys() == {'decisions', 'effects'} and min(pins.values()) > 0
    deliveries = [r for r in ctx.records if r['kind'] == 'delivery']
    assert [r['detail']['row'] for r in deliveries] == [
        dict(sequence=1, attempt='write', work='blue', effect='applied')]
    result = evaluate(ctx.records)['effects']
    assert result['status'] == 'OPEN' and observers.RUNTIME in result['sources'], result
    extra = dict(deliveries[0], seq=len(ctx.records))
    extra['detail'] = dict(extra['detail'], row=dict(extra['detail']['row'], sequence=2))
    assert evaluate([*ctx.records, extra])['effects']['status'] == 'FAIL'
    print(json.dumps(dict(outcomes=outcomes, revisions=pins, deliveries=len(deliveries), extra_effect='FAIL')))


if __name__ == '__main__':
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument('kit', type=Path)
    parser.add_argument('directory', type=Path)
    args = parser.parse_args()
    with tempfile.TemporaryDirectory() as logs:
        check(LocalStore(args.kit.resolve(), args.directory.resolve(), Path(logs)))
