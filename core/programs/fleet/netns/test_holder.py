"""Exercise the holder hook without starting namespaces or a launcher."""
import hashlib
import json
from pathlib import Path
from subprocess import CompletedProcess
import tempfile
import unittest
from unittest.mock import patch

import holder
import observers
import two_hub


class HolderTest(unittest.TestCase):
    def setUp(self):
        self.enterContext(patch.multiple(observers, hub_argv=None, client_argv=None, OBSERVERS=[]))
        base = Path(self.enterContext(tempfile.TemporaryDirectory()))
        kit = base / 'kit'
        inventory = b''
        for name in ('hirsel', 'libexec/hirsel/store_desk'):
            path = kit / name
            path.parent.mkdir(parents=True, exist_ok=True)
            path.write_bytes(name.encode())
            inventory += f'{hashlib.sha256(path.read_bytes()).hexdigest()}  {name}\n'.encode()
        self.digest = hashlib.sha256(inventory).hexdigest()
        (base / 'kit.sha256').write_bytes(inventory)
        (base / 'receipt.json').write_text(json.dumps(dict(inventory_sha256=self.digest)))
        self.holder_store = dict(kit=kit, state=base, group='group:holder@1', collection='effects')
        self.rows, self.records = [], []
        self.page = dict(rows=self.rows)
        self.decisions = []
        self.heads = iter(())
        self.exit_code = 0

    def log(self, host):
        return self.holder_store['state'] / host

    def exec(self, host, argv, timeout):
        self.assertEqual((host, timeout), ('hub-a', 10))
        prefix = [self.holder_store['kit'] / 'hirsel', 'store']
        state = ['--state', self.holder_store['state']]
        if argv[2] == 'inspect':
            self.assertEqual(argv, [*prefix, 'inspect', 'group:holder@1', *state])
            return CompletedProcess(argv, self.exit_code, f"store {'a' * 32} head {next(self.heads, 5)}\n")
        collection = argv[4]
        self.assertIn(collection, ('decisions', 'effects'))
        self.assertEqual(argv, [*prefix, 'rows', 'group:holder@1', collection, *state, '--json'])
        page = self.page if collection == 'effects' else dict(rows=self.decisions)
        return CompletedProcess(argv, self.exit_code, json.dumps(dict(result=page)))

    def answer(self, attempt, operation='work', grant='a', outcome='accepted'):
        value = dict(attempt=attempt, grant=grant, holder='h', session='s', work='w')
        if operation == 'work':
            self.decisions.insert(0, dict(key=attempt, value=dict(value, outcome=outcome)))
            client = dict(operation='work', attempt=attempt, work='w')
            with self.log('client').open('a') as log:
                print('client-attempt', json.dumps(client), file=log)
                print('client-answer', json.dumps(dict(client, outcome=outcome)), file=log)
        else:
            with self.log('hub-a').open('a') as log:
                print('holder-answer', json.dumps(dict(value, operation=operation, outcome=outcome, reason='closed')),
                      file=log)
        return dict(value, effect='applied')

    def record(self, phase, source, **fields):
        self.records.append(dict(seq=len(self.records), phase=phase, source=source, **fields))

    def observe(self, phase):
        for entry in observers.holder(self, phase):
            self.record(phase, observers.SR, **entry)

    def withdrawal(self):
        self.observe('launch')
        for grant, sibling in [('a', None), ('b', 'a')]:
            self.record('session', observers.RUNTIME, observation='grant', kind='identity', grant=grant,
                        detail=dict(holder='h', sibling_of=sibling))
        self.answer('connect', 'session')
        self.observe('session')
        work = self.answer('first')
        self.observe('work')
        self.assertFalse(any(r['kind'] == 'delivery' for r in self.records))
        self.record('withdraw', observers.RUNTIME, observation='live_withdrawal', kind='identity',
                    grant='a', detail=dict(session='s', confirmed=True, session_open=True))
        self.observe('withdraw')
        self.rows.append(dict(key='1', value=work))
        self.observe('settle')

    def test_committed_work_sibling_and_restart(self):
        self.withdrawal()
        self.rows.append(dict(key='2', value=self.answer('other', grant='b')))
        self.observe('sibling')
        self.answer('before', 'reconnect', outcome='refused')
        self.observe('reconnect_before')
        self.record('restart', 'harness', host='hub-a', observation=None, kind='process', outcome='stopped')
        self.observe('restart')
        self.answer('after', 'reconnect', outcome='refused')
        self.observe('reconnect_after')
        self.record('collect', observers.COMPILER, observation='receipt_identity', kind='identity',
                    detail=dict(kit=self.digest, receipt='other producer'))
        self.observe('collect')
        self.assertEqual([r['attempt'] for r in self.records if r['kind'] == 'delivery'], ['first', 'other'])
        result = two_hub.evaluate(self.records)
        for name in (*holder.EFFECTS, 'reconnect_refused', 'live_withdrawal'):
            self.assertEqual(result[name]['status'], 'PASS', name)
        self.assertEqual(result['receipt_identity']['status'], 'OPEN')
        self.assertEqual(self.records[-1]['detail']['kit'], self.digest)
        self.assertNotIn('receipt', self.records[-1]['detail'])

    def test_missing_producer_and_explicit_open(self):
        two_hub.check_open_receipt()
        del self.holder_store
        self.observe('collect')
        result = two_hub.evaluate(self.records)
        for name in (*holder.EFFECTS, 'reconnect_refused', 'receipt_identity'):
            self.assertEqual(result[name]['status'], 'OPEN')
            self.assertEqual(result[name]['sources'], [observers.SR])

    def test_failure_overrides_open(self):
        self.withdrawal()
        self.rows.append(dict(key='2', value=self.rows[0]['value']))
        for outcome in ('refused', 'no_effect'):
            self.rows.append(dict(key=str(len(self.rows) + 1), value=self.answer(outcome, grant='b', outcome=outcome)))
        self.observe('sibling')
        self.answer('before', 'reconnect')
        self.observe('reconnect_before')
        self.observe('collect')
        for name in ('delayed_delivery_after_withdrawal', 'reconnect_refused', 'pre_withdrawal_once'):
            self.record('collect', observers.RUNTIME, **holder.opened(name, 'unavailable'))
            self.assertEqual(two_hub.evaluate(self.records)[name]['status'], 'FAIL')
        for source in (observers.COMPILER, observers.SR):
            self.record('collect', source, observation='receipt_identity', kind='identity',
                        detail=dict(kit=self.digest, receipt=source))
        self.assertEqual(two_hub.evaluate(self.records)['receipt_identity']['status'], 'FAIL')

    def test_read_failure_and_partial_snapshot(self):
        self.exit_code = 75
        with self.assertRaisesRegex(RuntimeError, 'exit 75'):
            self.observe('session')
        self.exit_code = 0
        self.page['next'] = '2'
        with self.assertRaisesRegex(ValueError, 'incomplete'):
            self.observe('session')

    def test_lost_history_and_wrong_grant(self):
        self.withdrawal()
        row = self.rows.pop()
        with self.assertRaisesRegex(ValueError, 'append-only'):
            self.observe('restart')
        self.rows.extend([row, row])
        with self.assertRaisesRegex(ValueError, 'unique'):
            self.observe('restart')
        self.rows[1] = dict(key='2', value=dict(self.answer('next'), grant='b'))
        self.observe('collect')
        self.assertEqual(two_hub.evaluate(self.records)['effects']['status'], 'FAIL')

    def test_changed_desk_is_refused_before_read(self):
        (self.holder_store['kit'] / 'libexec/hirsel/store_desk').write_bytes(b'changed')
        with self.assertRaisesRegex(ValueError, 'sealed kit'):
            self.observe('launch')

    def test_independent_pins_and_unstable_read(self):
        self.heads = iter([1, 1, 2, 2])
        self.observe('session')
        self.assertEqual([(r['detail']['collection'], r['detail']['revision']) for r in self.records],
                         [('effects', 1), ('decisions', 2)])
        self.heads = iter([2, 3, 3, 3])
        self.observe('work')
        self.assertEqual(self.records[2]['detail']['collection'], 'decisions')
        self.assertEqual(self.records[2]['detail']['revision'], 3)
        self.assertTrue(all(r['kind'] == 'open' for r in self.records[3:]))
        self.observe('collect')
        self.assertEqual(two_hub.evaluate(self.records)['effects']['status'], 'OPEN')

    def test_missing_client_answer_is_open(self):
        self.withdrawal()
        log = self.log('client')
        log.write_text(log.read_text().splitlines()[0] + '\n')
        self.observe('collect')
        result = two_hub.evaluate(self.records)['effects']
        self.assertEqual(result['status'], 'OPEN')
        self.assertIn(observers.RUNTIME, result['sources'])

    def test_unmatched_decision_or_disagreeing_reply_fails(self):
        self.withdrawal()
        log = self.log('client')
        log.write_text(log.read_text().replace('accepted', 'refused'))
        self.observe('collect')
        self.assertEqual(two_hub.evaluate(self.records)['effects']['status'], 'FAIL')
        unmatched = [r for r in self.records if r.get('host') != 'client']
        self.assertEqual(two_hub.evaluate(unmatched)['effects']['status'], 'FAIL')

    def test_decision_key_must_match_attempt(self):
        self.rows.append(dict(key='1', value=self.answer('one')))
        self.decisions[0]['value']['attempt'] = 'another'
        self.observe('collect')
        self.assertEqual(two_hub.evaluate(self.records)['effects']['status'], 'FAIL')


if __name__ == '__main__':
    unittest.main(verbosity=2)
