#!/usr/bin/env python3
"""Run curl's HTTP test cases against std.http_client over local fixture servers.

Every curl test whose keywords list HTTP is reported exactly once as passed, failed,
inapplicable, unsupported or blocked. README.md describes the rules and the comparisons.
"""
import argparse
import binascii
import json
import os
import re
import shutil
import socket
import subprocess
import sys
import threading
import time

sys.path.insert(0, os.path.dirname(os.path.abspath(__file__)))
import curl_cases as cc  # noqa: E402

HERE = os.path.dirname(os.path.abspath(__file__))
ROOT = os.path.dirname(os.path.dirname(HERE))
DRIVER_ENTRY = 'local/curl_http_driver@1/driver/main'
CURL_REPO = 'https://github.com/curl/curl.git'
STREAM = b'a string to stream 01234567890\n'
FRAMING = {'content-length', 'transfer-encoding', 'connection', 'content-encoding', 'location'}
MUTATIONS = ('body', 'status', 'header')
TRAILER_MUTATIONS = ('body', 'status', 'header', 'trailer')


def curl_tests(path):
    """tests/data of curl at the pinned commit, fetched by a sparse clone when missing."""
    if not os.path.isdir(os.path.join(path, 'tests', 'data')):
        partial = path + '.partial'
        shutil.rmtree(partial, ignore_errors=True)
        for cmd in (['git', 'clone', '--quiet', '--filter=blob:none', '--no-checkout', CURL_REPO,
                     partial],
                    ['git', '-C', partial, 'sparse-checkout', 'set', '--no-cone', '/tests/data/'],
                    ['git', '-C', partial, 'checkout', '--quiet', '--detach', cc.PINNED]):
            subprocess.run(cmd, check=True)
        os.rename(partial, path)
    head = subprocess.run(['git', '-C', path, 'rev-parse', 'HEAD'], capture_output=True,
                          text=True, check=True).stdout.strip()
    if head != cc.PINNED:
        sys.exit(f'{path} is at {head}, not curl {cc.PINNED}')
    return os.path.join(path, 'tests')


def build_driver(hirsel, out):
    target = os.path.join(out, 'driver')
    subprocess.run([hirsel, 'build', os.path.join(HERE, 'driver'), '--entry', DRIVER_ENTRY,
                    '--set', 'build.root_limit=268435456', '--grant', 'Stdin', '--grant',
                    'Stdout', '--grant', 'Clock', '--grant', 'Tasks', '--grant',
                    'Net=Connect 127.0.0.0/8 0-65535', '-o', target], cwd=ROOT, check=True)
    return target


def servercmds(lines):
    cmd = {'auth_required': False, 'idle': False, 'stream': False, 'connmon': False,
           'swsclose': False, 'noexpect': False, 'skip': 0, 'delay': 0, 'writedelay': 0}
    part = cc.section_part(lines, 'reply', 'servercmd')
    for line in (part.lines if part else []):
        line = line.strip()
        words = {'auth_required': 'auth_required', 'idle': 'idle', 'stream': 'stream',
                 'connection-monitor': 'connmon', 'swsclose': 'swsclose',
                 'no-expect': 'noexpect'}
        for word, key in words.items():
            if line.startswith(word):
                cmd[key] = True
        m = re.match(r'(skip|delay|writedelay): *(\d+)', line)
        if m:
            cmd[m.group(1)] = int(m.group(2))
    return cmd


def reply_bytes(lines, name):
    """A <reply> part as tests/server/getpart.c hands it to the HTTP server."""
    part = cc.section_part(lines, 'reply', name)
    if part is None:
        return b''
    data = part.text.encode('latin-1')
    if part.attrs.get('base64') == 'yes':
        data = binascii.a2b_base64(data)
    if part.attrs.get('nonewline') == 'yes' and data:
        data = data[:-1]
    return data


def mutate(data, kind):
    """Alter a response deliberately: one body byte, status code, header value or trailer value."""
    end = re.search(rb'\r?\n\r?\n', data)
    if end is None:
        return data
    head, body = data[:end.end()], data[end.end():]
    if kind == 'body' and body:
        if b'transfer-encoding: chunked' in head.lower():
            m = re.match(rb'([0-9a-fA-F]+[^\r\n]*\r?\n)(.)', body, re.S)
            if m and int(re.match(rb'[0-9a-fA-F]+', m.group(1)).group(0), 16) > 0:
                pos = len(m.group(1))
                return head + body[:pos] + bytes([body[pos] ^ 1]) + body[pos + 1:]
        return head + body[:-1] + bytes([body[-1] ^ 1])
    if kind == 'status':
        return re.sub(rb'^(HTTP/\S+ )(\d{3})', lambda m: m.group(1) + str(
            int(m.group(2)) + 1).encode(), head, count=1) + body
    if kind == 'header':
        lines = head.split(b'\n')
        for i, line in enumerate(lines[1:], 1):
            name = line.split(b':', 1)[0].strip().lower().decode('latin-1')
            if b':' in line and name not in FRAMING:
                lines[i] = line.rstrip(b'\r') + b'-altered' + line[len(line.rstrip(b'\r')):]
                return b'\n'.join(lines) + body
    if kind == 'trailer' and body:
        zero = re.search(rb'(?:^|\r?\n)0(?:;[^\r\n]*)?\r?\n', body)
        if zero is not None:
            prefix, tail = body[:zero.end()], body[zero.end():]
            lines = tail.split(b'\n')
            for i, line in enumerate(lines):
                if b':' in line:
                    lines[i] = line.rstrip(b'\r') + b'-altered' + line[len(line.rstrip(b'\r')):]
                    return head + prefix + b'\n'.join(lines)
    return data


class Fixture:
    """tests/server/sws.c's HTTP behaviour for one test, on an ephemeral port."""

    def __init__(self, number, load, mutation=None):
        self.number = number
        self.load = load
        self.mutation = mutation
        self.listener = socket.socket(socket.AF_INET, socket.SOCK_STREAM)
        self.listener.bind((cc.HOST, 0))
        self.listener.listen(64)
        self.listener.settimeout(0.1)
        self.port = self.listener.getsockname()[1]
        self.log = bytearray()
        self.lock = threading.Lock()
        self.stopping = threading.Event()
        self.threads = []
        self.requests = 0
        self.bounce, self.prev = False, (-1, -1)
        self.cmd = None
        self.acceptor = threading.Thread(target=self.accept, daemon=True)

    def start(self, lines):
        self.cmd = servercmds(lines)
        self.acceptor.start()

    def accept(self):
        while not self.stopping.is_set():
            try:
                conn, _ = self.listener.accept()
            except (socket.timeout, OSError):
                continue
            thread = threading.Thread(target=self.serve, args=(conn,), daemon=True)
            with self.lock:
                self.threads.append(thread)
            thread.start()

    def finish(self, grace):
        """Wait for open connections to end, then stop serving."""
        deadline = time.monotonic() + grace
        while True:
            with self.lock:
                alive = [t for t in self.threads if t.is_alive()]
            if not alive or time.monotonic() > deadline:
                break
            alive[0].join(max(0.0, deadline - time.monotonic()))
        self.stopping.set()
        self.acceptor.join(1)
        self.listener.close()

    def recv(self, conn):
        while not self.stopping.is_set():
            try:
                return conn.recv(65536)
            except socket.timeout:
                continue
        return b''

    def send(self, conn, data):
        view = memoryview(data)
        while view and not self.stopping.is_set():
            try:
                sent = conn.send(view[:20])
            except socket.timeout:
                continue
            view = view[sent:]
            if self.cmd['writedelay']:
                time.sleep(self.cmd['writedelay'] / 1000)

    def serve(self, conn):
        conn.settimeout(0.1)
        if self.cmd['delay']:
            time.sleep(self.cmd['delay'] / 1000)
        buf = b''
        try:
            while True:
                got = self.read_request(conn, buf)
                if got is None:
                    break
                request, buf = got
                if not self.respond(conn, request):
                    break
        except OSError:
            pass
        finally:
            if self.cmd['connmon']:
                with self.lock:
                    self.log += b'[DISCONNECT]\n'
            conn.close()

    def read_request(self, conn, buf):
        while b'\r\n\r\n' not in buf:
            data = self.recv(conn)
            if not data:
                return None
            buf += data
        end = buf.index(b'\r\n\r\n') + 4
        head = buf[:end].decode('latin-1')
        request = {'test': self.number, 'part': 0, 'version': 11}
        m = re.match(r'(\S+)\s+(.*?)\s*HTTP/(\d)\.(\d)', head)
        if m:
            request['version'] = int(m.group(3)) * 10 + int(m.group(4))
            target = m.group(2)
            slash = target.rfind('/')
            digits = re.match(r'\d+', target[slash + 1:]) if slash >= 0 else None
            if digits and int(digits.group()) > 0:
                n = int(digits.group())
                request['test'], request['part'] = (n // 10000, n % 10000) if n > 10000 else (n, 0)
        length, chunked, skipall = 0, False, False
        for line in head.split('\r\n')[1:]:
            low = line.lower()
            if low.startswith('content-length:') and length == 0:
                length = max(0, int(line[15:].strip() or 0) - self.cmd['skip'])
            elif low.startswith('transfer-encoding: chunked'):
                chunked = True
            elif self.cmd['noexpect'] and low.startswith('expect: 100-continue'):
                length, skipall = 0, True
        auth = 'Authorization:' in head
        if self.cmd['auth_required'] and not auth:
            length, chunked = 0, False
        if chunked and not skipall:
            while True:
                zero = buf.find(b'\r\n0\r\n', end - 2)
                close = buf.find(b'\r\n\r\n', zero + 3) if zero >= 0 else -1
                if close >= 0:
                    stop = close + 4
                    break
                data = self.recv(conn)
                if not data:
                    return None
                buf += data
        else:
            while len(buf) < end + length:
                data = self.recv(conn)
                if not data:
                    return None
                buf += data
            stop = end + length
        if 'Authorization: Digest' in head:
            request['part'] += 1000
        elif request['part'] >= 1000 and 'Authorization: Basic' in head:
            request['part'] += 1
        with self.lock:
            self.log += buf[:stop]
            self.requests += 1
        return request, buf[stop:]

    def respond(self, conn, request):
        if self.cmd['idle']:
            while self.recv(conn):
                pass
            return False
        test, part = request['test'], request['part']
        if self.bounce:
            if test == self.prev[0]:
                part = self.prev[1] + 1
            else:
                self.bounce, self.prev = False, (-1, -1)
        lines = self.load(test)
        data = reply_bytes(lines, 'data%d' % part if part else 'data') if lines else b''
        persistent = not (b'swsclose' in data or not data or self.cmd['swsclose'])
        self.bounce = b'swsbounce' in data
        if self.mutation:
            data = mutate(data, self.mutation)
        self.send(conn, data)
        post = cc.section_part(lines, 'reply', 'postcmd') if lines else None
        for line in (post.lines if post else []):
            m = re.match(r'\s*wait (\d+)', line)
            if m:
                time.sleep(int(m.group(1)))
        self.prev = (test, part)
        if self.cmd['stream']:
            while not self.stopping.is_set():
                try:
                    conn.send(STREAM)
                except socket.timeout:
                    continue
            return False
        if not persistent:
            time.sleep(0.05)
        return persistent


def run_driver(driver, plan, timeout):
    hx = lambda b: binascii.hexlify(b).decode()
    trailers = ','.join(hx(t) for t in plan.trailers) if plan.trailers else '-'
    fields = [str(plan.deadline_ms), str(plan.redirects), '1' if plan.decode else '0',
              str(plan.body_max), '1' if plan.fail == 'fail' else '0', trailers,
              hx(plan.method.encode('latin-1')),
              hx(plan.url.encode('latin-1')), hx(plan.body)]
    for name, value in plan.headers:
        fields += [hx(name.encode('latin-1')), hx(value)]
    try:
        proc = subprocess.run([driver], input=(' '.join(fields) + '\n').encode(),
                              capture_output=True, timeout=timeout)
    except subprocess.TimeoutExpired:
        return None, 'the driver did not finish within %ds' % timeout
    result = {'head': None, 'fields': [], 'body': b'', 'trailers': [], 'error': None, 'done': False}
    for line in proc.stdout.decode('latin-1').splitlines():
        word = line.split(' ')
        if word[0] == 'head':
            result['head'] = (int(word[1]), int(word[2]), binascii.unhexlify(word[3]))
        elif word[0] == 'field':
            result['fields'].append((binascii.unhexlify(word[1]), binascii.unhexlify(word[2])))
        elif word[0] == 'body':
            result['body'] += binascii.unhexlify(word[1])
        elif word[0] == 'trailer':
            result['trailers'].append((binascii.unhexlify(word[1]), binascii.unhexlify(word[2])))
        elif word[0] == 'end':
            result['done'] = True
        elif word[0] == 'error':
            result['error'], result['done'] = word[1], True
    if proc.returncode != 0 or not result['done']:
        return None, 'the driver exited %d: %s' % (
            proc.returncode, proc.stderr.decode('latin-1').strip()[-300:])
    return result, None


def head_bytes(result):
    version, status, reason = result['head']
    out = b'HTTP/1.%d %d %s\r\n' % (version, status, reason)
    for name, value in result['fields']:
        out += name + b': ' + value + b'\r\n'
    return out + b'\r\n'


def trailer_bytes(result):
    return b''.join(name + b': ' + value + b'\r\n' for name, value in result['trailers'])


def split_head(data):
    """(head, rest) at the first empty line, or (None, data) when there is none."""
    pos = 0
    while pos < len(data):
        nl = data.find(b'\n', pos)
        if nl < 0:
            return None, data
        if data[pos:nl + 1] in (b'\n', b'\r\n'):
            return data[:pos], data[nl + 1:]
        pos = nl + 1
    return None, data


def parse_head(head):
    lines = re.split(rb'\r?\n', head.rstrip(b'\r\n'))
    m = re.match(rb'HTTP/(\d(?:\.\d)?) +(\d{3})(?: (.*))?$', lines[0])
    if not m:
        return None
    fields = []
    for line in lines[1:]:
        name, colon, value = line.partition(b':')
        fields.append((name, value.strip(b' \t')) if colon else (b'', line))
    return (m.group(1), int(m.group(2)), (m.group(3) or b'').strip(b' \t'), fields)


def drop_intermediate(data, following):
    """Remove the 1xx heads and the followed redirect heads curl writes before the last one."""
    while True:
        head, rest = split_head(data)
        parsed = parse_head(head) if head is not None else None
        if parsed is None:
            return data
        code, fields = parsed[1], parsed[3]
        followed = (following and 300 <= code < 400 and code != 304
                    and any(n.lower() == b'location' for n, _ in fields))
        if not ((100 <= code < 200 and code != 101) or followed):
            return data
        data = rest


def alternatives(text):
    m = re.search(rb'%alternatives\[([^,]*),([^\]]*)\]', text)
    if not m:
        return [text]
    return [c for alt in (m.group(1), m.group(2))
            for c in alternatives(text[:m.start()] + alt + text[m.end():])]


def same_output(actual, expected, with_head, following, partial):
    """Whether the outputs match; a partial actual output need only be a prefix."""
    same = (lambda a, e: e.startswith(a)) if partial else (lambda a, e: a == e)
    for candidate in alternatives(expected):
        if not with_head:
            if same(actual, candidate):
                return True
            continue
        candidate = drop_intermediate(candidate, following)
        a_head, a_body = split_head(actual)
        e_head, e_body = split_head(candidate)
        if a_head is None or e_head is None:
            if same(actual, candidate):
                return True
        elif parse_head(a_head) == parse_head(e_head) and same(a_body, e_body):
            return True
    return False


def output_difference(actual, expected, with_head, following):
    """Where the actual output departs from the expected one, as the comparison sees it."""
    expected = alternatives(expected)[0]
    if with_head:
        expected = drop_intermediate(expected, following)
        a_head, a_body = split_head(actual)
        e_head, e_body = split_head(expected)
        if a_head is not None and e_head is not None:
            got, want = parse_head(a_head), parse_head(e_head)
            if got != want:
                return f'head: got {got!r:.300}, expected {want!r:.300}'
            return 'body: ' + first_difference(text(a_body), text(e_body))
    return first_difference(text(actual), text(expected))


def perl_op(op):
    """A Python function for one of curl's per-line Perl ops, or Refused when untranslatable."""
    op = op.strip()
    if not op or op.startswith('#'):
        return lambda s: s
    m = re.fullmatch(r"s(.)(.*?)(?<!\\)\1(.*?)(?<!\\)\1([gi]*);?(?: or \$_ = '';?)?", op)
    if m:
        pat, rep, flags = m.group(2), m.group(3), m.group(4)
        empty_on_miss = op.rstrip(';').endswith("or $_ = ''")
        if re.search(r'\$(?!\d)|\$\{|\\[EULQ]|\(\?\{', rep) or '(?{' in pat:
            raise cc.Refused('blocked', f'the Perl op {op!r} is not translated')
        rep = re.sub(r'\$(\d)', r'\\g<\1>', rep.replace('\\/', '/'))
        rx = compile_perl(pat, re.I if 'i' in flags else 0)
        count = 0 if 'g' in flags else 1

        def sub(s):
            out, n = rx.subn(rep, s, count=count)
            return '' if empty_on_miss and n == 0 else out
        return sub
    m = re.fullmatch(r"\$_ = '' if\s*\(?\s*/(.*)/([i]?)\s*\)?;?", op)
    if m:
        rx = compile_perl(m.group(1), re.I if m.group(2) else 0)
        return lambda s: '' if rx.search(s) else s
    m = re.fullmatch(r"\$_ = '' if\s*\(\((.*)\)\);?", op)
    if m:
        terms = re.split(r'\)\s+and\s+\(', m.group(1))
        rxs = []
        for term in terms:
            t = re.fullmatch(r'\$_ !~ /(.*)/', term.strip())
            if not t:
                raise cc.Refused('blocked', f'the Perl op {op!r} is not translated')
            rxs.append(compile_perl(t.group(1), 0))
        return lambda s: '' if all(not rx.search(s) for rx in rxs) else s
    raise cc.Refused('blocked', f'the Perl op {op!r} is not translated')


def compile_perl(pattern, flags):
    try:
        return re.compile(pattern.replace('\\/', '/'), flags)
    except re.error:
        raise cc.Refused('blocked', f'the Perl pattern {pattern!r} is not translated')


def apply_ops(ops, lines, drop_empty):
    for op in ops:
        lines = [op(line) for line in lines]
        if drop_empty:
            lines = [line for line in lines if line]
    return lines


def normalize_protocol(text):
    """Requests with each header block ordered by field name; same-name order is kept.

    Accept-Encoding members without weights are sorted because their order carries no
    preference (RFC 9110 section 12.5.3). A request line that follows a body with no line
    break starts a new line, so the next head is ordered too."""
    out, block, state = [], [], 'body'
    request_line = re.compile(r'^[A-Z]+ \S+ HTTP/\d')
    glued_request = re.compile(r'(?<=[^\s])[A-Z]+ (/|https?://)\S* HTTP/1\.[01]\r?\n$')

    def flush():
        keyed = []
        for line in block:
            name, colon, value = line.partition(':')
            value = value.strip(' \t\r\n')
            if name.lower() == 'accept-encoding' and ';' not in value:
                value = ', '.join(sorted(v.strip() for v in value.split(',')))
            keyed.append((name.lower(), name.lower() + ':' + ' ' + value
                          if colon else line.rstrip('\r\n')))
        out.extend(line + '\n' for _, line in sorted(keyed, key=lambda k: k[0]))
        block.clear()
    for line in text.splitlines(True):
        if state == 'head':
            if line in ('\r\n', '\n'):
                flush()
                out.append(line)
                state = 'body'
            else:
                block.append(line)
        elif request_line.match(line):
            out.append(line)
            state = 'head'
        elif glued := glued_request.search(line):
            out.extend([line[:glued.start()], line[glued.start():]])
            state = 'head'
        else:
            out.append(line)
    flush()
    return ''.join(out)


def first_difference(actual, expected):
    a, e = actual.splitlines(True), expected.splitlines(True)
    for i in range(max(len(a), len(e))):
        x = a[i] if i < len(a) else '<end>'
        y = e[i] if i < len(e) else '<end>'
        if x != y:
            clip = lambda v: repr(v) if len(v) <= 160 else repr(v[:160]) + '...'
            return f'line {i + 1}: got {clip(x)}, expected {clip(y)}'
    return 'the contents differ'


def presentation(part):
    """curl's own stderr or trace log, which runtests.pl writes and the tool formats."""
    return re.fullmatch(r'(stderr|trace).*', os.path.basename(part.attrs.get('name', '')))


def text(data):
    return data.decode('latin-1')


class Runner:
    def __init__(self, tests_dir, driver, work, nolisten):
        self.tests_dir = tests_dir
        self.driver = driver
        self.work = work
        self.nolisten = nolisten

    def raw(self, number):
        path = os.path.join(self.tests_dir, 'data', 'test%d' % number)
        if not os.path.exists(path):
            return None
        with open(path, encoding='latin-1') as f:
            return f.read()

    def preprocess(self, number, raw, port, workdir):
        prepro = cc.Prepro(number, {'HTTP': port, 'NOLISTEN': self.nolisten}, workdir,
                           self.tests_dir)
        return prepro.run(raw), prepro.unknown

    def classify(self, number):
        lines, unknown = self.preprocess(number, self.raw(number), self.nolisten, '/nonexistent')
        test = cc.Test(number, ''.join(lines))
        verdict = cc.classify(test, cc.parts_of(lines, number))
        if verdict is None and unknown:
            return ('blocked', 'uses %s, which the harness does not expand'
                    % ', '.join('%' + u for u in sorted(unknown)))
        return verdict

    def run(self, number, mutation=None):
        """('passed' | 'failed' | 'blocked', detail, facts) for a runnable case."""
        workdir = os.path.join(self.work, str(number))
        shutil.rmtree(workdir, ignore_errors=True)
        os.makedirs(os.path.join(workdir, 'log'))
        cache = {}

        def load(n):
            if n not in cache:
                raw = self.raw(n)
                cache[n] = self.preprocess(n, raw, fixture.port, workdir)[0] if raw else None
            return cache[n]
        fixture = Fixture(number, load, mutation)
        try:
            lines = load(number)
            fixture.start(lines)
            parts = cc.parts_of(lines, number)
            stdin = self.write_inputs(parts, lines, workdir)
            plan = cc.plan(parts, workdir, stdin)
            checks = self.expectations(parts, plan, number, workdir)
            result, problem = run_driver(self.driver, plan, plan.deadline_ms // 1000 + 20)
        except cc.Refused as refused:
            fixture.finish(0)
            shutil.rmtree(workdir, ignore_errors=True)
            return refused.status, refused.reason, {}
        fixture.finish(3)
        if problem:
            return 'failed', [problem], {}
        failures = self.compare(parts, plan, checks, result, fixture, workdir)
        data = parts['data']
        facts = {'requests': fixture.requests, 'result': result,
                 'with_head': checks['data_head'] and data is not None
                 and not data.attrs.get('nocheck') and not any(parts['datacheck']),
                 'heads': len(re.findall(r'(?m)^HTTP/\S+ \d{3}', data.text if data else ''))}
        if failures:
            with open(os.path.join(workdir, 'server.input'), 'wb') as f:
                f.write(bytes(fixture.log))
            return 'failed', [f.replace(str(fixture.port), '%HTTPPORT') for f in failures], facts
        shutil.rmtree(workdir, ignore_errors=True)
        return 'passed', None, facts

    def write_inputs(self, parts, lines, workdir):
        """runner.pm's client files and standard input, written into the case directory."""
        root = os.path.realpath(workdir)
        for part in parts['client_files']:
            if part is None:
                continue
            name = part.attrs.get('name')
            if not name:
                raise cc.Refused('blocked', 'a client file has no name')
            path = os.path.realpath(os.path.join(workdir, name))
            if not path.startswith(root + os.sep):
                raise cc.Refused('blocked', f'writes {name} outside the case directory')
            content = part.lines
            if part.attrs.get('nonewline'):
                content = cc.chomp(content)
            if part.attrs.get('crlf'):
                content = cc.subnewlines(content, 'yes')
            os.makedirs(os.path.dirname(path), exist_ok=True)
            with open(path, 'wb') as f:
                f.write(''.join(content).encode('latin-1'))
        stdin = parts['stdin']
        if stdin is None:
            return None
        content = cc.chomp(stdin.lines) if stdin.attrs.get('nonewline') else stdin.lines
        if stdin.attrs.get('crlf'):
            content = cc.subnewlines(content, 'yes')
        return ''.join(content).encode('latin-1')

    def expectations(self, parts, plan, number, workdir):
        """What runtests.pl would compare, with every Perl op translated up front."""
        produced = {}
        curlout = os.path.normpath(os.path.join(workdir, 'log', 'curl%d.out' % number))
        if plan.output != '-':
            produced[os.path.normpath(os.path.join(workdir, plan.output))] = 'output'
        if plan.dump_header not in (None, '-'):
            produced[os.path.normpath(os.path.join(workdir, plan.dump_header))] = 'dump'
        produced[os.path.normpath(os.path.join(workdir, 'log', 'stdout%d' % number))] = 'stdout'
        ops = lambda part: [perl_op(line) for line in (part.lines if part else [])]
        checks = {'curlout': curlout, 'produced': produced, 'stdout': next(
                      k for k, v in produced.items() if v == 'stdout'),
                  'strip': [compile_perl(line.rstrip('\n'), 0)
                            for line in (parts['strip'].lines if parts['strip'] else [])],
                  'strippart': ops(parts['strippart']),
                  'stripfile': {k: ops(v) for k, v in parts['stripfile'].items()},
                  'data_head': plan.include and produced.get(curlout) == 'output'}
        for suffix, part in parts['verify_files'].items():
            if part is None or presentation(part):
                continue
            name = os.path.normpath(os.path.join(workdir, part.attrs.get('name', '')))
            if name not in produced:
                raise cc.Refused('blocked', 'verifies %s, which the mapped transfer does not '
                                 'write' % part.attrs.get('name'))
        return checks

    def compare(self, parts, plan, checks, result, fixture, workdir):
        failures = []
        following = plan.redirects != 'return'
        files, stdout = {}, b''
        if result['head'] is not None:
            failing = plan.fail == 'fail' and result['head'][1] >= 400
            trailers = b'' if failing else trailer_bytes(result)
            if plan.trailers and result['trailers']:
                body_lower = result['body'].lower()
                for tname, _ in result['trailers']:
                    if (tname.lower() + b':') in body_lower:
                        failures.append(f'trailer {tname.decode("latin-1")} leaked into body')
            response = (head_bytes(result) if plan.include else b'') + (
                b'' if failing else result['body']) + trailers
            dump = head_bytes(result) + trailers
            if plan.output == '-':
                stdout += response
            else:
                files[os.path.normpath(os.path.join(workdir, plan.output))] = response
            if plan.dump_header == '-':
                stdout = dump + stdout
            elif plan.dump_header:
                files[os.path.normpath(os.path.join(workdir, plan.dump_header))] = dump
        files[checks['stdout']] = stdout
        code = parts['errorcode']
        codes = [int(c) for c in re.split(r' *, *', code.text.strip())] if code and \
            code.text.strip() else [0]
        partial = False
        if result['error']:
            kind = re.sub(r'^(Http|Uncertain)\.', '', result['error']).split('.')[0]
            if not any(c not in (0, 22) and kind in cc.SAFE_ERRORS[c] for c in codes):
                failures.append(f'exit: std.http_client failed with {result["error"]}, curl '
                                f'expects exit {code.text.strip() if code else "0"}')
            else:
                # Both clients failed the same way. How much curl printed first depends on
                # its write granularity (it streams a head line by line and a body up to
                # the failing byte), so the output std.http_client delivered must be a
                # prefix of curl's.
                partial = True
        else:
            status = result['head'][1]
            want = 22 if plan.fail and status >= 400 else 0
            if want not in codes:
                failures.append(f'exit: std.http_client returned status {status}, curl expects '
                                f'exit {code.text.strip() if code else "0"}')
        protocol = parts['protocol']
        if protocol is not None and protocol.lines:
            expected = cc.chomp(protocol.lines) if protocol.attrs.get('nonewline') \
                else list(protocol.lines)
            actual = text(bytes(fixture.log)).splitlines(True)
            for rx in checks['strip']:
                actual = [line for line in actual if not rx.search(line)]
                expected = [line for line in expected if not rx.search(line)]
            actual = apply_ops(checks['strippart'], actual, False)
            expected = cc.subnewlines(expected, protocol.attrs.get('crlf'))
            got, want = normalize_protocol(''.join(actual)), ''.join(expected)
            if not any(got == normalize_protocol(alt) for alt in
                       (text(a) for a in alternatives(want.encode('latin-1')))):
                failures.append('protocol: ' + first_difference(got, normalize_protocol(want)))
        data = parts['data']
        if any(parts['datacheck']):
            reply = []
            for part in parts['datacheck']:
                if part is None:
                    continue
                lines = part.lines
                if part.attrs.get('mode') == 'text':
                    lines = cc.normalize_text(lines)
                if part.attrs.get('nonewline'):
                    lines = cc.chomp(lines)
                reply += cc.subnewlines(lines, part.attrs.get('crlf'))
        else:
            reply = list(data.lines) if data else []
            if data and data.attrs.get('nonewline'):
                reply = cc.chomp(reply)
            if data and data.attrs.get('mode') == 'text':
                reply = cc.normalize_text(reply)
            if data:
                reply = cc.subnewlines(reply, data.attrs.get('crlf'))
        attrs = data.attrs if data else {}
        if not attrs.get('nocheck') and (reply or attrs.get('sendzero')):
            got = files.get(checks['curlout'], b'')
            if attrs.get('mode') == 'text':
                got = ''.join(cc.normalize_text(text(got).splitlines(True))).encode('latin-1')
            want = ''.join(reply).encode('latin-1')
            if not same_output(got, want, checks['data_head'], following, partial):
                failures.append('data: ' + output_difference(got, want, checks['data_head'],
                                                             following))
        stdout_part = parts['stdout']
        if stdout_part is not None and stdout_part.lines:
            want_lines = list(stdout_part.lines)
            want_lines[0] = re.sub(r'^%EMPTY[\r\n]*', '', want_lines[0])
            got_lines = apply_ops(checks['stripfile'][''], text(stdout).splitlines(True), True)
            if stdout_part.attrs.get('mode') == 'text':
                want_lines = cc.normalize_text(want_lines)
                got_lines = cc.normalize_text(got_lines)
            if stdout_part.attrs.get('nonewline'):
                want_lines = cc.chomp(want_lines)
            want_lines = cc.subnewlines(want_lines, stdout_part.attrs.get('crlf'))
            got, want = ''.join(got_lines).encode('latin-1'), ''.join(want_lines).encode('latin-1')
            with_head = plan.dump_header == '-' or (plan.include and plan.output == '-')
            if not same_output(got, want, with_head, following, partial):
                failures.append('stdout: ' + output_difference(got, want, with_head, following))
        for suffix, part in parts['verify_files'].items():
            if part is None or presentation(part):
                continue
            name = os.path.normpath(os.path.join(workdir, part.attrs['name']))
            if name not in files and not partial:
                failures.append(f'file {part.attrs["name"]}: curl writes it, the transfer did not')
                continue
            want_lines = list(part.lines)
            got_lines = text(files.get(name, b'')).splitlines(True)
            if part.attrs.get('mode') == 'text':
                want_lines = cc.normalize_text(want_lines)
                got_lines = cc.normalize_text(got_lines)
            want_lines = cc.subnewlines(want_lines, part.attrs.get('crlf'))
            got_lines = apply_ops(checks['stripfile'][suffix], got_lines, True)
            if part.attrs.get('nonewline'):
                want_lines = cc.chomp(want_lines)
            got, want = ''.join(got_lines).encode('latin-1'), ''.join(want_lines).encode('latin-1')
            kind = checks['produced'][name]
            with_head = kind == 'dump' or plan.include if kind != 'stdout' else (
                plan.dump_header == '-' or (plan.include and plan.output == '-'))
            if not same_output(got, want, with_head, following, partial):
                failures.append(f'file {part.attrs["name"]}: '
                                + output_difference(got, want, with_head, following))
        return failures + notexists_failures(parts, files, workdir)


def notexists_failures(parts, files, workdir):
    failures = []
    notexists = parts['notexists']
    for name in (notexists.lines if notexists else []):
        path = os.path.normpath(os.path.join(workdir, name.strip()))
        if name.strip() and (path in files or os.path.exists(path)):
            failures.append(f'notexists: {name.strip()} exists')
    return failures


def control_candidate(facts):
    """A passed case whose reply data, compared as curl writes it, is one response with a
    head, Content-Length framing and a body."""
    result = facts.get('result')
    if not result or facts.get('requests') != 1 or not facts.get('with_head') \
            or facts.get('heads') != 1:
        return False
    if result['error'] or result['head'][1] != 200 or not result['body']:
        return False
    names = {n.lower().decode('latin-1') for n, _ in result['fields']}
    return ('content-length' in names and not names & {'transfer-encoding', 'content-encoding'}
            and bool(names - FRAMING))


def trailer_control_candidate(facts):
    """A passed chunked case with captured trailers and a body."""
    result = facts.get('result')
    if not result or facts.get('requests') != 1 or facts.get('heads') != 1:
        return False
    if result['error'] or result['head'][1] != 200 or not result['body'] or not result['trailers']:
        return False
    names = {n.lower().decode('latin-1') for n, _ in result['fields']}
    return 'transfer-encoding' in names and bool(names - FRAMING)


def main():
    cache = os.environ.get('HIRSEL_CACHE_DIR') or os.path.expanduser('~/.cache/hirsel')
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument('--hirsel', required=True, help='hirsel command that builds the driver')
    parser.add_argument('--curl-tests', default=os.path.join(cache, 'curl-tests-' + cc.PINNED[:7]),
                        help='a curl checkout at the pinned commit, fetched when missing')
    parser.add_argument('--out', default=os.path.join(ROOT, 'target', 'curl-http-interop'))
    parser.add_argument('--only', type=int, nargs='*', help='run only these test IDs')
    args = parser.parse_args()
    tests_dir = curl_tests(os.path.abspath(args.curl_tests))
    out = os.path.abspath(args.out)
    os.makedirs(out, exist_ok=True)
    driver = build_driver(args.hirsel, out)
    holder = socket.socket(socket.AF_INET, socket.SOCK_STREAM)
    holder.bind((cc.HOST, 0))
    runner = Runner(tests_dir, driver, os.path.join(out, 'work'), holder.getsockname()[1])
    shutil.rmtree(runner.work, ignore_errors=True)
    ids = [n for n, _ in cc.inventory(os.path.join(tests_dir, 'data'))]
    if args.only:
        ids = [n for n in ids if n in set(args.only)]
    cases, facts = [], {}
    for number in ids:
        try:
            verdict = runner.classify(number)
        except cc.Refused as refused:
            verdict = (refused.status, refused.reason)
        if verdict is None:
            status, detail, facts[number] = runner.run(number)
        else:
            status, detail = verdict
        entry = {'id': number, 'status': status}
        entry['failures' if status == 'failed' else 'reason'] = detail
        if detail is None:
            del entry['reason']
        cases.append(entry)
        print(f'test{number}: {status}' + (f' ({detail})' if status not in ('passed', 'failed')
                                           else ''), flush=True)
    controls = []
    if not args.only:
        candidates = [c['id'] for c in cases if c['status'] == 'passed'
                      and control_candidate(facts.get(c['id'], {}))]
        for number in candidates:
            for mutation in MUTATIONS:
                status, detail, _ = runner.run(number, mutation)
                controls.append({'id': number, 'mutation': mutation, 'status': status,
                                 'detected': status == 'failed', 'failures': detail})
        trailer_candidates = [c['id'] for c in cases if c['status'] == 'passed'
                              and trailer_control_candidate(facts.get(c['id'], {}))]
        for number in trailer_candidates:
            for mutation in TRAILER_MUTATIONS:
                status, detail, _ = runner.run(number, mutation)
                controls.append({'id': number, 'mutation': mutation, 'status': status,
                                 'detected': status == 'failed', 'failures': detail})
    summary = summarize(cases, controls, len(ids), not args.only)
    with open(os.path.join(out, 'cases.json'), 'w') as f:
        json.dump(cases, f, indent=1, sort_keys=True)
        f.write('\n')
    with open(os.path.join(out, 'summary.json'), 'w') as f:
        json.dump(summary, f, indent=1, sort_keys=True)
        f.write('\n')
    print(json.dumps({k: summary[k] for k in ('total', 'supported', 'passed', 'failed',
                                              'inapplicable', 'unsupported', 'blocked',
                                              'supported_coverage')}, sort_keys=True))
    if controls:
        print('negative controls: %d of %d mutated responses on %d passed cases failed' % (
            sum(c['detected'] for c in controls), len(controls),
            len({c['id'] for c in controls})))
    problems = summary['problems']
    for problem in problems:
        print('error: ' + problem, file=sys.stderr)
    return 1 if problems else 0


def summarize(cases, controls, total, control_expected):
    statuses = ('passed', 'failed', 'inapplicable', 'unsupported', 'blocked')
    counts = {s: sum(1 for c in cases if c['status'] == s) for s in statuses}
    problems = []
    if len({c['id'] for c in cases}) != len(cases) or sum(counts.values()) != total:
        problems.append('the statuses do not account for every inventoried ID exactly once')
    if control_expected and not controls:
        problems.append('no passed case qualifies for the negative control')
    problems += ['negative control %s on test%d was not detected' % (c['mutation'], c['id'])
                 for c in controls if not c['detected']]
    supported = counts['passed'] + counts['failed']
    reasons = {}
    for case in cases:
        if case['status'] in ('inapplicable', 'unsupported', 'blocked'):
            key = case['reason']
            bucket = reasons.setdefault(case['status'], {})
            bucket[key] = bucket.get(key, 0) + 1
    return dict(counts, total=total, supported=supported, curl_commit=cc.PINNED,
                supported_coverage='%d/%d' % (counts['passed'], supported),
                reasons=reasons, negative_control=controls, problems=problems)


if __name__ == '__main__':
    sys.exit(main())
