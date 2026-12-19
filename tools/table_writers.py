#!/usr/bin/env python3
"""Report which registered Place entries can write one protected Store table.

Opt-in; nothing here feeds acceptance, lowering, code identity or any program (R28).

    python3 -I -B tools/table_writers.py --hirsel PATH bench/store-transfer
    python3 -I -B tools/table_writers.py --hirsel PATH --controls bench/store-transfer

The package's `writers.toml` names its Place setup function, any further functions to
extract with it (`roots`), the protected table by its declared Store name, and the claimed
(entry, writing function) pairs. The check reads the checked, linked CoreIR that
`hirsel lean extract --coreir` exports for those functions. `PlaceSetup.place` and
`.schema` must each hold one resolved descriptor. The schema's dataflow from the
`declare_table_with` call naming the table, through `store.finish`, into its `Ok` record
selects the handle field. Entries are the descriptors the place function passes to
`runner@1` calls. Any other extracted package function that receives the handles is
followed as its own entry. From each entry's handle parameter the check follows direct
calls, copies, moves, block arguments and pointers through the package's own functions
to `store@1` calls. A Store call that receives the whole handle, or a Store value made
from it, and has any other `mut` parameter is a write. Coverage is unknown when the
handle reaches anything else: another package, an indirect or closure call, a closure
capture, a scalar operation, a partial read, an unresolved pointer, recursion, or a
Store call that can produce the table type or code.

Exit 0: the writers equal the claims. 1: new or stale writers. 3: coverage unknown.
"""

import argparse
import json
import os
from pathlib import Path
import shutil
import subprocess
import sys
import tempfile
import tomllib

ROOT = Path(__file__).resolve().parents[1]
sys.path[:0] = [str(ROOT), str(ROOT / 'core/tools')]
from tools.lib import hcfg  # noqa: E402

MATCH, DRIFT, UNKNOWN = 0, 1, 3
VALUE_OPS = {
    'Unary': ('operand',), 'Binary': ('left', 'right'), 'Compare': ('left', 'right'),
    'Convert': ('operand',), 'IntArith': ('left', 'right'),
    'MulAdd': ('left', 'right', 'addend'), 'ScalarUnary': ('operand',),
    'UpdateMask': ('mask',), 'Share': ('node',), 'Release': ('node',),
    'TryUnwrap': ('node',), 'CompactWidth': ('word',), 'Simd': ('first', 'second'),
    'SimdTernary': ('left', 'right', 'third'), 'SimdShuffle': ('left', 'right'),
    'SimdExtract': ('operand',), 'Prefetch': ('data', 'offset'), 'Free': ('block',),
}
ADDRESS_OPS = {
    'PromoteFrame': ('carrier',), 'Grow': ('carrier',), 'SeqPush': ('from', 'carrier'),
    'SeqPop': ('carrier',), 'SeqTruncate': ('carrier',),
}
INERT = {
    'Const', 'Address', 'StorageLive', 'StorageDead', 'Alloc', 'RegionOpen', 'RegionClose',
    'Trim', 'LimitEnter', 'LimitExit', 'Step', 'LayoutConst', 'BuiltinUse', 'LoopIteration',
    'StackCheck', 'FunctionRef', 'Drop', 'Case', 'SetCase', 'PutLanes', 'FrameAdmit',
    'FrameActive', 'FrameRefund',
}


class Unsupported(Exception):
    pass


def one(mapping):
    return next(iter(mapping.items()))


def pool(body, name, span):
    return body['pools'][name][span['start']:span['start'] + span['len']]


def place_type(param):
    shape = param.get('Address') or param.get('Borrow') or {}
    return (shape.get('place') or {}).get('Declared'), shape.get('loan')


HELD = {'Inline', 'Arc', 'Box', 'Shared', 'Declared'}
POINTED = {'Ptr', 'BorrowMut'}
CODE = {'Fn', 'OwnFn', 'ScopedFn', 'Descriptor'}


def type_refs(node, pointees):
    """Type ids a type body holds or points at; None for code values or opaque pointees."""
    if isinstance(node, dict):
        for key, value in node.items():
            if isinstance(value, int) and not isinstance(value, bool) and key in HELD:
                yield value
            elif isinstance(value, int) and key in POINTED:
                yield (pointees[value].get('Place') or {}).get('Declared') if 'Place' in pointees[value] else None
            elif key in CODE:
                yield None
            else:
                yield from type_refs(value, pointees)
    elif isinstance(node, list):
        for value in node:
            yield from type_refs(value, pointees)


class Program:
    def __init__(self, snapshot, package):
        self.module = snapshot['module']
        self.sources = snapshot['manifest']['definitions']
        self.package = package
        self.types = self.module['types']
        self.memo = {}
        self.by_name = {row['name']: i for i, row in enumerate(self.types)}

    def definition(self, function):
        return self.module['instances'][self.module['functions'][function]['instance']]['definition']

    def package_of(self, function):
        return self.definition(function)['package']['name']

    def own(self, function):
        return self.package_of(function) == self.package

    def path(self, function):
        d = self.definition(function)
        return '/'.join([f"{d['package']['name']}@{d['package']['version']}", *d['modules'], d['name']])

    def local(self, function):
        d = self.definition(function)
        return '/'.join([*d['modules'], d['name']])

    def body(self, function):
        return self.module['functions'][function]['body']

    def find(self, local):
        hits = [i for i in range(len(self.module['functions']))
                if self.own(i) and self.body(i) is not None and self.local(i) == local]
        if len(hits) != 1:
            raise Unsupported(f'{local}: {len(hits)} linked definitions in {self.package}')
        return hits[0]

    def site(self, function, inst):
        source = self.sources[function]
        rows = source['source']['instructions'] if source else []
        if inst is None or inst >= len(rows) or not rows[inst]:
            return self.local(function)
        return f"{rows[inst]['file'].split('/', 1)[-1]}:{rows[inst]['line']}"

    def signature(self, function):
        return self.module['signatures'][self.module['functions'][function]['signature']]

    @staticmethod
    def params(signature):
        """Block-0 and call-argument order: the destination, then the declared parameters."""
        dest = signature['dest']
        rows = [{'Address': {'place': {'Declared': dest}, 'loan': 'Dest'}}] if dest is not None else []
        return rows + signature['params']

    def name(self, ty):
        return self.types[ty]['name']

    def contains(self, ty, targets, stop=frozenset(), code=False):
        """Whether `ty` holds or points at a type in `targets` (or, with `code`, a code value
        or opaque pointer), without entering `stop`."""
        key = (ty, targets, stop, code)
        if key not in self.memo:
            seen, todo, found = set(), [ty], False
            while todo and not found:
                t = todo.pop()
                if t is None:
                    found = code
                elif t not in seen and t not in stop:
                    seen.add(t)
                    found = t in targets
                    todo += type_refs(self.types[t]['body'], self.module['pointees'])
            self.memo[key] = found
        return self.memo[key]

    def prefixed(self, prefix):
        return frozenset(i for name, i in self.by_name.items() if name.startswith(prefix))

    def case(self, ty, name):
        cases = self.types[ty]['body'].get('Variant') if isinstance(self.types[ty]['body'], dict) else None
        index = [i for i, row in enumerate(cases or ()) if row['name'] == name]
        if len(index) != 1:
            raise Unsupported(f'{self.name(ty)} has no single {name} case')
        return index[0], cases[index[0]]

    def text(self, static):
        data = self.module['statics'][static]
        if isinstance(data, dict) and 'Bytes' in data:
            return bytes(data['Bytes']['bytes']).decode('utf-8', 'replace')
        return None

    def described(self, function):
        """A descriptor names a `$callable` wrapper; the entry is the one own function it calls."""
        if '$callable' not in self.definition(function)['name']:
            return function
        calls = {c['callee']['Direct'] for c in self.body(function)['calls'] if 'Direct' in c['callee']}
        own = {f for f in calls if self.own(f)}
        if len(own) != 1:
            raise Unsupported(f'{self.path(function)} does not call exactly one package function')
        return own.pop()


def step(row):
    if row == 'Deref':
        return None
    kind, value = one(row)
    if kind == 'Field':
        return ('f', value)
    if kind == 'CaseField':
        return ('c', value['case'], value['field'])
    return ('*',)


class Body:
    """Flow-insensitive may-analysis of one function body in one calling context.

    Locations are (root, path). Roots: ('p', i) block-0 parameter i's pointee, ('s', n)
    slot n, ('v', n) an untracked pointer value, ('d', loc) the target of an untracked
    stored pointer. Tags mark where a tracked value sits exactly."""

    def __init__(self, analysis, function, context):
        self.a = analysis
        self.function = function
        self.body = analysis.program.body(function)
        self.tags, self.vtags, self.pts, self.pmem, self.static, self.text = {}, {}, {}, {}, {}, {}
        self.changed = True
        for index, value in enumerate(pool(self.body, 'values', self.body['blocks'][0]['params'])):
            self.add(self.pts, value, {(('p', index), ())})
        params = pool(self.body, 'values', self.body['blocks'][0]['params'])
        for (index, sub), tags in context:
            if sub is None:
                self.add(self.vtags, params[index], {((), tag) for tag in tags})
            else:
                for tag in tags:
                    self.tag((('p', index), sub), tag)

    def add(self, table, key, items):
        have = table.setdefault(key, set())
        if not items <= have:
            have |= items
            self.changed = True

    def tag(self, loc, tag):
        if loc[0][0] in ('v', 'd') and tag[0] in ('protected', 'derived'):
            self.a.refuse(self, None, 'stores a tracked value through an unresolved pointer')
        self.add(self.tags.setdefault(loc[0], {}), loc[1], {tag})

    def under(self, loc):
        root, path = loc
        return [(p[len(path):], t) for p, tags in self.tags.get(root, {}).items()
                if p[:len(path)] == path for t in tags]

    def inside(self, loc):
        root, path = loc
        return [t for p, tags in self.tags.get(root, {}).items()
                if len(p) < len(path) and path[:len(p)] == p for t in tags]

    def pointed(self, loc):
        root, path = loc
        return [(p[len(path):], targets) for (r, p), targets in self.pmem.items()
                if r == root and p[:len(path)] == path]

    def locs(self, address):
        info = self.body['addresses'][address]
        kind, value = one(info['base'])
        if kind == 'Slot':
            found = {(('s', value), ())}
        elif kind == 'Value':
            found = set(self.pts.get(value, ())) or {(('v', value), ())}
        else:
            found = self.locs(value)
        for row in pool(self.body, 'steps', info['steps']):
            s = step(row)
            if s is None:
                found = {t for loc in found for t in self.pmem.get(loc, set()) | {(('d', loc), ())}}
            else:
                found = {(root, path + (s,)) for root, path in found}
        return found

    def reach(self, locs):
        seen, out, todo = set(), [], list(locs)
        while todo:
            loc = todo.pop()
            if loc not in seen:
                seen.add(loc)
                out += [t for _, t in self.under(loc)] + self.inside(loc)
                todo += [t for _, targets in self.pointed(loc) for t in targets]
        return out

    def held(self, value):
        return [t for _, t in self.vtags.get(value, ())] + self.reach(self.pts.get(value, ()))

    def arg_locs(self, arg):
        kind, value = one(arg)
        return self.locs(value) if kind == 'Address' else set(self.pts.get(value, ()))

    def partial(self, index, tags):
        """A sub-value of a tracked value: refused for the handle itself, else stays tracked."""
        if any(not self.a.divisible(t) for t in tags):
            self.a.refuse(self, index, 'reads part of the protected handle')
        return {((), t) for t in tags}

    def copy(self, index, to, src, whole):
        for s in self.locs(src):
            moved = set(self.under(s)) | self.partial(index, self.inside(s))
            if moved and not whole:
                self.a.refuse(self, index, 'copies part of a value holding a tracked handle')
            for t in self.locs(to):
                for sub, tag in moved:
                    self.tag((t[0], t[1] + sub), tag)
                for sub, targets in self.pointed(s):
                    self.add(self.pmem, (t[0], t[1] + sub), set(targets))
                if s in self.text:
                    self.add(self.text, t, set(self.text[s]))

    def run(self):
        while self.changed:
            self.changed = False
            for index, inst in enumerate(self.body['insts']):
                self.inst(index, inst)
            for edge in self.body['edges']:
                params = pool(self.body, 'values', self.body['blocks'][edge['target']]['params'])
                for arg, param in zip(pool(self.body, 'values', edge['args']), params):
                    for table in (self.vtags, self.pts, self.static):
                        if arg in table:
                            self.add(table, param, set(table[arg]))
            for term in self.body['terminators']:
                if isinstance(term, dict) and 'Return' in term:
                    if any(self.held(v) for v in pool(self.body, 'values', term['Return'])):
                        self.a.refuse(self, None, 'returns a tracked value as a scalar')
        return self

    def inst(self, index, inst):
        kind, op = (inst, {}) if isinstance(inst, str) else one(inst)
        if kind in INERT:
            return
        if kind == 'Pointer':
            self.add(self.pts, op['result'], self.locs(op['address']))
        elif kind == 'ReadStatic':
            self.add(self.static, op['result'], {op['data']})
        elif kind == 'DescriptorRef':
            if self.a.mode in ('setup', 'place'):
                self.add(self.vtags, op['result'], {((), ('descriptor', op['function']))})
        elif kind == 'Read':
            for loc in self.locs(op['address']):
                found = set(self.under(loc)) | self.partial(index, self.inside(loc))
                if found:
                    self.add(self.vtags, op['result'], found)
                self.add(self.pts, op['result'], self.pmem.get(loc, set()) | {(('d', loc), ())})
        elif kind == 'Store':
            for loc in self.locs(op['address']):
                for sub, tag in self.vtags.get(op['value'], ()):
                    self.tag((loc[0], loc[1] + sub), tag)
                if op['value'] in self.pts:
                    self.add(self.pmem, loc, set(self.pts[op['value']]))
        elif kind in ('Copy', 'Move'):
            self.copy(index, op['to'], op['from'], op['len'] == 'Whole')
        elif kind == 'Exchange':
            self.copy(index, op['a'], op['b'], True)
            self.copy(index, op['b'], op['a'], True)
        elif kind == 'Carrier':
            self.carrier(index, op)
        elif kind == 'Closure':
            if self.held(op['env']):
                self.a.refuse(self, index, 'a closure captures a tracked value')
        elif kind == 'Call':
            self.a.call(self, index, self.body['calls'][op['call']])
        elif kind in VALUE_OPS:
            if any(self.vtags.get(op.get(f)) for f in VALUE_OPS[kind]):
                self.a.refuse(self, index, f'{kind} on a tracked value')
        elif kind in ADDRESS_OPS:
            if any(self.reach(self.locs(op[f])) for f in ADDRESS_OPS[kind]):
                self.a.refuse(self, index, f'{kind} on a value holding a tracked value')
        else:
            self.a.refuse(self, index, f'unmodelled CoreIR instruction {kind}')

    def carrier(self, index, op):
        kind, shape = (op['kind'], {}) if isinstance(op['kind'], str) else one(op['kind'])
        statics = set()
        if kind == 'Block':
            statics = self.static.get(shape['block'], set())
        elif kind == 'Static':
            statics = {shape['data']}
        elif 'from' in shape and self.reach(self.locs(shape['from'])):
            self.a.refuse(self, index, 'slices a value holding a tracked value')
        for loc in self.locs(op['to']):
            self.add(self.text, loc, set(statics))

    def context(self, args):
        ctx = {}
        for index, arg in enumerate(args):
            kind, value = one(arg)
            if kind == 'Value':
                for sub, tag in self.vtags.get(value, ()):
                    if sub or not self.a.divisible(tag):
                        raise Unsupported('a tracked value passed as a scalar argument')
                    ctx.setdefault((index, None), set()).add(tag)
            for loc in self.arg_locs(arg):
                for sub, tag in self.under(loc):
                    ctx.setdefault((index, sub), set()).add(tag)
                for tag in self.inside(loc):
                    if not self.a.divisible(tag):
                        raise Unsupported('part of the protected handle passed to a call')
                    ctx.setdefault((index, ()), set()).add(tag)
                for _, targets in self.pointed(loc):
                    if self.reach(targets):
                        raise Unsupported('a tracked value reachable through a stored pointer')
        return tuple(sorted((key, frozenset(tags)) for key, tags in ctx.items()))

    def outward(self, args, callee):
        for index, arg in enumerate(args):
            root = ('p', index)
            if one(arg)[0] == 'Value':
                continue
            for sub, tag in callee.under((root, ())):
                for loc in self.arg_locs(arg):
                    self.tag((loc[0], loc[1] + sub), tag)
            if any(r == root and callee.reach(targets) for (r, _), targets in callee.pmem.items()):
                raise Unsupported('a callee stores a pointer to a tracked value in its argument')


class Analysis:
    """One phase: `setup`, `schema`, `place` or `entry`."""

    def __init__(self, program, mode, root, **facts):
        self.program, self.mode, self.root = program, mode, root
        self.facts = facts
        self.unsupported, self.writers, self.registered = [], {}, {}
        self.done, self.active = {}, set()

    def divisible(self, tag):
        return tag[0] != 'protected'

    def refuse(self, body, inst, reason):
        self.unsupported.append((self.program.local(self.root), self.program.site(body.function, inst), reason))

    def analyze(self, function, context=()):
        key = (function, context)
        if key in self.done:
            return self.done[key]
        if key in self.active:
            if context:
                raise Unsupported(f'recursion through {self.program.local(function)} carries a tracked value')
            return None
        self.active.add(key)
        try:
            body = Body(self, function, context).run()
        finally:
            self.active.discard(key)
        self.done[key] = body
        return body

    def call(self, body, index, call):
        p = self.program
        args = pool(body.body, 'args', call['args'])
        try:
            context = body.context(args)
        except Unsupported as error:
            self.refuse(body, index, str(error))
            return
        callee = call['callee']
        results = pool(body.body, 'values', call['results'])
        if callee == {'Runtime': 'StaticString'} and results:
            body.add(body.static, results[0], set(body.static.get(one(args[0])[1], ())))
        if 'Direct' not in callee:
            kind, value = one(callee)
            held = (body.held(value) if kind in ('Indirect', 'PackExport') else
                    body.reach(body.locs(value)) if kind == 'Closure' else [])
            if context or held:
                self.refuse(body, index, f'a {kind} call receives or is a tracked value')
            return
        target = callee['Direct']
        if p.own(target) and p.body(target) is not None:
            if len(args) != len(p.params(p.signature(target))):
                self.refuse(body, index, 'call arguments do not match the callee parameters')
                return
            try:
                inner = self.analyze(target, context)
                if inner is not None:
                    body.outward(args, inner)
            except Unsupported as error:
                self.refuse(body, index, str(error))
            return
        params = p.params(p.module['signatures'][call['signature']])
        context = tuple(row for row in context if place_type(params[row[0][0]])[1] != 'Dest')
        getattr(self, f'foreign_{self.mode}')(body, index, target, args, params, context)

    def outputs(self, params, exclude=()):
        return [(i, place_type(row)[0]) for i, row in enumerate(params)
                if place_type(row)[1] in ('Dest', 'Mut') and place_type(row)[0] is not None
                and i not in exclude]

    def foreign_setup(self, body, index, target, args, params, context):
        incoming = {t for _, ts in context for t in ts} | {('result', self.program.path(target))}
        for i, _ in self.outputs(params):
            for loc in body.arg_locs(args[i]):
                for tag in incoming:
                    body.tag(loc, tag)

    def foreign_place(self, body, index, target, args, params, context):
        p = self.program
        descriptors = {t[1] for _, ts in context for t in ts if t[0] == 'descriptor'}
        if descriptors and p.package_of(target) == 'runner':
            for function in descriptors:
                self.registered.setdefault(function, p.site(body.function, index))
        elif descriptors:
            self.refuse(body, index, f'{p.path(target)} receives a function descriptor')

    def foreign_schema(self, body, index, target, args, params, context):
        p = self.program
        name, table = p.path(target), self.facts['table']
        tags = {t for _, ts in context for t in ts}
        declare = any(place_type(row)[1] == 'Mut' and place_type(row)[0] is not None
                      and p.name(place_type(row)[0]) == 'store@1/store/Declare' for row in params)
        if not declare:
            if tags:
                self.refuse(body, index, f'{name} receives the declared table')
            return
        ok = (('c', p.case(place_type(params[0])[0], 'Ok')[0], 0),)
        if name.split('[')[0] == 'store@1/store/finish':
            if ('declared', table) in tags:
                for loc in body.arg_locs(args[0]):
                    body.tag((loc[0], loc[1] + ok), ('table', table))
            return
        if tags:
            self.refuse(body, index, f'{name} receives the declared table')
            return
        texts = {p.text(s) for arg in args[1:] for loc in body.arg_locs(arg) for s in body.text.get(loc, ())}
        if table in texts:
            for loc in body.arg_locs(args[0]):
                body.tag((loc[0], loc[1] + ok), ('declared', table))
        elif not texts and any(p.name(place_type(row)[0]) == 'core@1/core/String'
                               for row in params[1:] if place_type(row)[0] is not None):
            self.refuse(body, index, f'{name} declares a table whose name is not a constant')

    def foreign_entry(self, body, index, target, args, params, context):
        p = self.program
        name, table = p.path(target), self.facts['table_type']
        tracked = {i for (i, _), _ in context}
        if any(p.contains(ty, frozenset({table})) for _, ty in self.outputs(params, tracked)):
            self.refuse(body, index, f'{name} can produce a value of the protected table type')
            return
        if not context:
            return
        if p.package_of(target) != 'store' or any(sub != () for (_, sub), _ in context):
            self.refuse(body, index, f'{name} receives the protected handle')
            return
        if any(row for i, row in enumerate(params) if place_type(row)[1] == 'Mut' and i not in tracked):
            writer = p.local(body.function).split('$', 1)[0]
            self.writers.setdefault(writer, set()).add((name.split('/', 1)[1], p.site(body.function, index)))
        for i, ty in self.outputs(params, tracked):
            if place_type(params[i])[1] != 'Dest':
                continue
            if p.contains(ty, self.facts['stored'], self.facts['errors']):
                for loc in body.arg_locs(args[i]):
                    body.tag(loc, ('derived', name))
            elif p.contains(ty, frozenset(), code=True):
                self.refuse(body, index, f'{name} returns code after receiving the protected handle')


def roots_of(p, setup):
    dest = place_type(p.params(p.signature(setup))[0])[0]
    if dest is None or not p.name(dest).startswith('runner@1/runner/PlaceSetup['):
        raise Unsupported(f'{p.local(setup)} does not return a runner.PlaceSetup')
    phase = Analysis(p, 'setup', setup)
    body = phase.analyze(setup)
    if phase.unsupported:
        raise Unsupported('; '.join(f'{site}: {why}' for _, site, why in phase.unsupported))
    fields = {row['name']: i for i, row in enumerate(p.types[dest]['body']['Record'])}
    found = {}
    for name in ('place', 'schema'):
        at = (('p', 0), (('f', fields[name]),))
        tags = body.under(at) + [((), t) for t in body.inside(at)]
        if len(tags) != 1 or tags[0][0] != () or tags[0][1][0] != 'descriptor':
            raise Unsupported(f'PlaceSetup.{name} is not one resolved descriptor in {p.local(setup)}')
        found[name] = p.described(tags[0][1][1])
    others = {t[1] for _, t in body.under((('p', 0), ())) if t[0] == 'descriptor'}
    return found, others


def handle_field(p, schema, table):
    phase = Analysis(p, 'schema', schema, table=table)
    body = phase.analyze(schema)
    if phase.unsupported:
        raise Unsupported('; '.join(f'{site}: {why}' for _, site, why in phase.unsupported))
    ok, case = p.case(place_type(p.params(p.signature(schema))[0])[0], 'Ok')
    placed = [sub for sub, tag in body.under((('p', 0), ())) if tag == ('table', table)]
    if not any(t == ('declared', table) for _, t in body.under((('s', 0), ()))) and not placed:
        raise Unsupported(f'{p.local(schema)} declares no table named {table!r}')
    if len(placed) != 1 or len(placed[0]) != 2 or placed[0][0] != ('c', ok, 0) or placed[0][1][0] != 'f':
        raise Unsupported(f'the {table!r} handle does not land in exactly one field of '
                          f'{p.local(schema)}\'s Ok record ({len(placed)} placements)')
    handles = case['fields'][0]['ty']['Inline']
    field = placed[0][1][1]
    row = p.types[handles]['body']['Record'][field]
    return handles, field, row['name'], row['ty']['Inline']


def analyze(snapshot, package, claims):
    p = Program(snapshot, package)
    setup = p.find(claims['setup'])
    roots, others = roots_of(p, setup)
    handles, field, field_name, table_type = handle_field(p, roots['schema'], claims['table'])
    holds = lambda ty: p.contains(ty, frozenset({handles}))  # noqa: E731
    stored, errors = p.prefixed('store@1/'), p.prefixed('store@1/store/Error')
    receives = lambda f: [i for i, row in enumerate(p.params(p.signature(f)))  # noqa: E731
                          if place_type(row)[1] != 'Dest' and place_type(row)[0] is not None
                          and holds(place_type(row)[0])]
    place = Analysis(p, 'place', roots['place'])
    place.analyze(roots['place'])
    unsupported = list(place.unsupported)
    unsupported += [(p.local(setup), p.local(setup), f'descriptor {p.local(f)} in the PlaceSetup '
                     f'receives the handles and is not registered by {p.local(roots["place"])}')
                    for f in others if f not in place.registered and p.described(f) not in roots.values()
                    and receives(f)]
    writers, covered, entries, receivers = {}, set(), sorted(place.registered, key=p.local), []

    def follow(root, name):
        params = p.params(p.signature(root))
        if any(place_type(params[i])[0] != handles for i in receives(root)):
            unsupported.append((name, p.local(root), 'receives the handles inside another value'))
            return
        context = tuple(((i, (('f', field),)), frozenset({('protected', claims['table'])}))
                        for i in receives(root))
        phase = Analysis(p, 'entry', root, table_type=table_type, stored=stored, errors=errors)
        try:
            phase.analyze(root, context)
        except Unsupported as error:
            phase.unsupported.append((name, p.local(root), str(error)))
        covered.update(function for function, _ in phase.done)
        unsupported.extend((name, site, why) for _, site, why in phase.unsupported)
        for writer, ops in phase.writers.items():
            writers[(name, writer)] = sorted(ops)

    for entry in entries:
        follow(entry, p.local(p.described(entry)))
    for function in range(len(p.module['functions'])):
        if function not in covered and p.own(function) and p.body(function) is not None and receives(function):
            receivers.append(p.local(function).split('[', 1)[0])
            follow(function, p.local(function))
    return {
        'package': package, 'table': claims['table'],
        'handle': f'{p.local(roots["schema"])} -> {p.name(handles).split("/")[-1]}.{field_name}',
        'place': p.local(roots['place']), 'entries': [p.local(p.described(e)) for e in entries],
        'receivers': receivers, 'writers': writers, 'unsupported': sorted(set(unsupported)),
    }


def compare(report, claims):
    claimed = {(w['entry'], w['function']) for w in claims.get('writer', ())}
    found = set(report.get('writers', ()))
    report['new'] = sorted(found - claimed)
    report['stale'] = sorted(claimed - found)
    report['claimed'], report['found'] = len(claimed), len(found)
    if report['unsupported']:
        return UNKNOWN
    return DRIFT if report['new'] or report['stale'] else MATCH


def render(report, status):
    lines = [f"table {report['table']} in {report['package']} ({report.get('handle', 'handle unresolved')})"]
    if 'entries' in report:
        lines.append(f"place {report['place']} registers {' '.join(report['entries'])}")
        lines.append(f"other handle receivers: {' '.join(report['receivers']) or 'none'}")
    for (entry, writer), ops in sorted(report.get('writers', {}).items()):
        sites = ', '.join(f'{op} at {site}' for op, site in ops)
        lines.append(f'writer {entry} -> {writer}: {sites}')
    for entry, site, why in report.get('unsupported', ()):
        lines.append(f'unknown {entry}: {site}: {why}')
    for label in ('new', 'stale'):
        rows = report.get(label, ())
        lines.append(f"{label}: {', '.join(f'{e} -> {w}' for e, w in rows) or 'none'}")
    verdict = {MATCH: 'writers match the claims', DRIFT: 'writers differ from the claims',
               UNKNOWN: 'coverage unknown'}[status]
    lines.append(f"claimed {report.get('claimed', '?')}, found {report.get('found', '?')}: {verdict}")
    return '\n'.join(lines)


def inputs(directory):
    import store_tests
    manifest = hcfg.package(directory)
    packages, seen = [], set()
    for dep in manifest['dependencies'].values():
        if (ROOT / 'core/programs' / dep['package']).is_dir():
            for row in store_tests.inputs(ROOT, package=dep['package'])['packages']:
                if row['package']['name'] not in seen:
                    seen.add(row['package']['name'])
                    packages.append(row)
        elif dep['package'] not in ('std', 'core'):
            raise Unsupported(f"{dep['package']}: only toolchain dependencies are resolved")
    if not packages:
        packages = store_tests.inputs(ROOT, package='store')['packages']
    major = manifest['version'].split('.')[0]
    packages.append({
        'package': {'name': manifest['name'], 'version': major},
        'comptime': manifest['comptime'],
        'dependencies': [{'name': 'core', 'version': '1'}] + [
            {'name': d['package'], 'version': str(d['major'])} for d in manifest['dependencies'].values()],
        'sources': [{'file': str(directory / f), 'modules': m.split('.'), 'signatures': False}
                    for f, m in manifest['sources'].items()],
        'toolchain': False,
    })
    return manifest['name'], major, {'core': {'name': 'core', 'version': '1'}, 'packages': packages}


def extract(hirsel, directory, roots, store, work):
    package, major, rows = inputs(directory)
    module = {root.rsplit('/', 1)[0] for root in roots}
    if len(module) != 1:
        raise Unsupported('extraction roots must share one module')
    module = module.pop()
    (work / 'inputs.json').write_text(json.dumps(rows))
    result = subprocess.run(
        [hirsel, 'lean', 'extract', f'{package}@{major}/{module}', '--coreir', '--inputs',
         work / 'inputs.json', '--store', store, '-o', work / 'coreir.json', '--',
         *[root.rsplit('/', 1)[1] for root in roots]],
        cwd=work, stdout=subprocess.PIPE, stderr=subprocess.STDOUT, text=True)
    if result.returncode:
        raise Unsupported(f'hirsel lean extract failed ({result.returncode}): {result.stdout.strip()}')
    snapshot = json.loads((work / 'coreir.json').read_text())
    (work / 'coreir.json').unlink()
    return package, snapshot


def check(hirsel, directory, claims, store):
    with tempfile.TemporaryDirectory(prefix='table-writers-') as scratch:
        try:
            roots = [claims['setup'], *claims.get('roots', ())]
            package, snapshot = extract(hirsel, directory, roots, store, Path(scratch))
            report = analyze(snapshot, package, claims)
        except Unsupported as error:
            report = {'package': directory.name, 'table': claims['table'], 'unsupported': [('', '', str(error))]}
    return compare(report, claims), report


CONTROLS = (
    ('flat-count substitution', (
        ('        result.unwrap(store.put(mut tx, h.accounts, s.start + i, s.balance))\n',
         '        let _ = result.unwrap(store.fetch(tx, h.accounts, s.start + i))\n'),
        ('    Ok(result.unwrap(store.fetch(tx, h.accounts, id)))\n}\n',
         '    credit(mut tx, h, id)\n    Ok(result.unwrap(store.fetch(tx, h.accounts, id)))\n}\n\n'
         'fn credit(mut tx: store.Tx, h: Handles, id: u32) {\n'
         '    result.unwrap(store.put(mut tx, h.accounts, id, 0u64))\n}\n'),
    ), DRIFT, [('main/get_account', 'main/credit')], [('main/seed', 'main/seed')]),
    ('handle through a helper alias', (
        ('    result.unwrap(store.put(mut tx, h.accounts, t.from_id, from - t.amount))\n'
         '    result.unwrap(store.put(mut tx, h.accounts, t.to_id, to + t.amount))\n',
         '    move_funds(mut tx, h.accounts, t.from_id, t.to_id, from - t.amount, to + t.amount)\n'),
        ('fn get_account(\n',
         'fn move_funds(\n    mut tx: store.Tx,\n    ledger: store.Table[u32, u64],\n    from_id: u32,\n'
         '    to_id: u32,\n    debit: u64,\n    credit: u64,\n) {\n'
         '    result.unwrap(store.put(mut tx, ledger, from_id, debit))\n'
         '    result.unwrap(store.put(mut tx, ledger, to_id, credit))\n}\n\nfn get_account(\n'),
    ), DRIFT, [('main/transfer', 'main/move_funds')], [('main/transfer', 'main/transfer')]),
    ('handle captured by a closure', (
        ('    result.unwrap(store.put(mut tx, h.accounts, t.from_id, from - t.amount))\n'
         '    result.unwrap(store.put(mut tx, h.accounts, t.to_id, to + t.amount))\n',
         '    let write = scoped fn(mut inner: store.Tx, id: u32, value: u64) {\n'
         '        result.unwrap(store.put(mut inner, h.accounts, id, value))\n    }\n'
         '    write(mut tx, t.from_id, from - t.amount)\n    write(mut tx, t.to_id, to + t.amount)\n'),
    ), UNKNOWN, None, None),
)


def controls(hirsel, directory, claims, store):
    failures = 0
    for label, edits, status, new, stale in CONTROLS:
        with tempfile.TemporaryDirectory(prefix='table-writers-control-') as scratch:
            copy = Path(scratch) / directory.name
            shutil.copytree(directory, copy, ignore=shutil.ignore_patterns('build', '__pycache__'))
            source = copy / 'main.hirsel'
            text = source.read_text()
            for old, replacement in edits:
                if text.count(old) != 1:
                    raise SystemExit(f'{label}: the edit no longer applies to {directory}/main.hirsel')
                text = text.replace(old, replacement)
            source.write_text(text)
            got, report = check(hirsel, copy, claims, store)
        expected = got == status and (new is None or (report['new'] == new and report['stale'] == stale
                                                      and report['claimed'] == report['found']))
        if status == UNKNOWN:
            expected = expected and any(entry == 'main/transfer' for entry, _, _ in report['unsupported'])
        failures += not expected
        print(f"{'ok' if expected else 'FAILED'} control: {label}\n{render(report, got)}\n")
    return failures


def main(argv=None):
    parser = argparse.ArgumentParser(description=__doc__.split('\n', 1)[0])
    parser.add_argument('--hirsel', required=True, help='built hirsel CLI')
    parser.add_argument('--store', default=os.environ.get('HIRSEL_CACHE_DIR') or Path.home() / '.cache/hirsel/store')
    parser.add_argument('--claims', help='classification file (default: PACKAGE/writers.toml)')
    parser.add_argument('--controls', action='store_true', help='also run the negative controls')
    parser.add_argument('--json', action='store_true')
    parser.add_argument('package')
    args = parser.parse_args(argv)
    directory = Path(args.package).resolve()
    claims = tomllib.loads(Path(args.claims or directory / 'writers.toml').read_text())
    status, report = check(Path(args.hirsel).resolve(), directory, claims, args.store)
    if args.json:
        report['writers'] = [{'entry': e, 'function': w, 'operations': ops}
                             for (e, w), ops in sorted(report.get('writers', {}).items())]
        print(json.dumps(report, indent=2))
    else:
        print(render(report, status))
    if args.controls:
        print()
        if controls(Path(args.hirsel).resolve(), directory, claims, args.store):
            return 2
    return status


if __name__ == '__main__':
    sys.exit(main())
