"""Signed S3 requests, loopback MinIO relay and fixture I/O for store-chaos bucket."""
import argparse
import contextlib
import http.client
from http.server import BaseHTTPRequestHandler
import json
import os
from pathlib import Path
import select
import socket
import socketserver
import ssl
import struct
import subprocess
import sys
import tempfile
import threading
from urllib.parse import urlsplit
import uuid

from recover import require


def matches_http(handler, rule):
    if not rule:
        return True
    if rule == 'put':
        return handler.command == 'PUT'
    if rule == 'cas':
        return handler.command == 'PUT' and bool(handler.headers.get('If-Match'))
    if rule == 'get':
        return handler.command == 'GET'
    if rule == 'complete':
        return handler.command == 'POST' and 'uploadId=' in handler.path
    return True


class HTTP(BaseHTTPRequestHandler):
    protocol_version = 'HTTP/1.1'

    def log_message(self, *args):
        pass  # Request targets and headers can carry SigV4 credentials.

    def reply(self, status, headers, data):
        self.close_connection = True
        self.send_response_only(status)
        for name, value in headers:
            self.send_header(name, value)
        self.send_header('Connection', 'close')
        self.end_headers()
        self.wfile.write(data)

    def handle_one(self):
        relay = self.server
        fault = relay.fault if matches_http(self, relay.match) else ''
        if fault and relay.oneshot and relay.observed.is_set():
            fault = ''
        if fault in ('slowdown', 'multipart-error', 'conflict', 'no-upload'):
            if relay.claim_slot():
                status, code = {'slowdown': (503, 'SlowDown'), 'multipart-error': (200, 'InternalError'),
                                'conflict': (409, 'ConditionalRequestConflict'),
                                'no-upload': (404, 'NoSuchUpload')}[fault]
                body = f'<Error><Code>{code}</Code></Error>'.encode()
                self.reply(status, [('Content-Length', len(body)), ('Content-Type', 'application/xml')], body)
                relay.hit(status=status, code=code, forwarded=False)
                return
            fault = ''
        origin = http.client.HTTPSConnection('127.0.0.1', relay.origin, context=relay.ca, timeout=6)
        try:
            origin.putrequest(self.command, self.path, skip_host=True, skip_accept_encoding=True)
            for name, value in self.headers.raw_items():
                origin.putheader(name, value)
            if self.headers.get('Expect', '').lower() == '100-continue':
                self.wfile.write(b'HTTP/1.1 100 Continue\r\n\r\n')
            body = self.rfile.read(int(self.headers.get('Content-Length', 0)))
            origin.endheaders(body)
            response = origin.getresponse()
            payload = response.read()
            headers = [(k, v) for k, v in response.getheaders() if k.lower() not in
                       ('transfer-encoding', 'content-length', 'connection')]
            headers.append(('Content-Length', len(payload)))
            if fault == 'drop-cas' and relay.claim_slot():
                relay.hit(status=response.status, cas=bool(self.headers.get('If-Match')), dropped=True)
                self.close_connection = True
                return
            if fault in ('truncate', 'slow-get') and len(payload) >= 2 and relay.claim_slot():
                size = max(1, len(payload) // 2)
                self.reply(response.status, headers, payload[:size])
                self.wfile.flush()
                if fault == 'slow-get':
                    relay.stop.wait(2)
                relay.hit(status=response.status, sent=size, origin_bytes=len(payload))
                return
            self.reply(response.status, headers, payload)
            if (not relay.match or matches_http(self, relay.match)) and (
                not relay.oneshot or (fault == 'claim' and response.status == 412 and self.headers.get('If-Match'))
            ):
                relay.hit(status=response.status, range=self.headers.get('Range'),
                          if_match=bool(self.headers.get('If-Match')))
        finally:
            origin.close()

    do_GET = do_PUT = do_POST = do_DELETE = do_HEAD = handle_one


def read_exact(sock, size):
    data = bytearray()
    while len(data) < size:
        part = sock.recv(size - len(data))
        if not part:
            raise EOFError
        data.extend(part)
    return data


class TCP(socketserver.BaseRequestHandler):
    def handle(self):
        relay = self.server
        downstream = self.request
        downstream.settimeout(4)
        with socket.create_connection(('127.0.0.1', relay.origin), timeout=4) as upstream:
            saw_request = False
            while not relay.stop.is_set():
                readable, _, _ = select.select([downstream, upstream], [], [], 0.2)
                for source in readable:
                    header = read_exact(source, 5)
                    record = read_exact(source, int.from_bytes(header[3:], 'big'))
                    client = source is downstream
                    peer = upstream if client else downstream
                    active = '' if (relay.oneshot and relay.observed.is_set()) else relay.fault
                    if client and header[0] == 22 and active == 'handshake-stall' and relay.claim_slot():
                        relay.hit(client_hello=record[0] == 1)
                        relay.stop.wait(2)
                        return
                    # Trigger on the first server application record after client application
                    # traffic (works for both TLS 1.2 GET responses and TLS 1.3 post-Finished traffic).
                    if not client and saw_request and header[0] == 23 and active and relay.claim_slot():
                        if active == 'corrupt':
                            record[-1] ^= 1
                            peer.sendall(header + record)
                        else:
                            peer.sendall(header + record[:len(record) // 2])
                            if active == 'rst':
                                peer.setsockopt(socket.SOL_SOCKET, socket.SO_LINGER, struct.pack('ii', 1, 0))
                            elif active == 'half-close':
                                peer.shutdown(socket.SHUT_WR)
                                relay.hit(record_bytes=len(record), shutdown='SHUT_WR')
                                relay.stop.wait(2)
                                return
                        relay.hit(record_bytes=len(record), action=active)
                        return
                    peer.sendall(header + record)
                    saw_request |= client and header[0] == 23


class Relay(socketserver.ThreadingTCPServer):
    daemon_threads = True
    allow_reuse_address = True

    def __init__(self, origin, cert, key, mode, fault, oneshot=False, match=None, ca=None):
        self.origin, self.fault = origin, fault
        self.oneshot, self.match = oneshot, match
        self.stop = threading.Event()
        self.observed = threading.Event()
        self.outcome = None
        self._lock = threading.Lock()
        self._tripped = False
        self.ca = ssl.create_default_context(cafile=ca or cert)
        super().__init__(('127.0.0.1', 0), HTTP if mode == 'http' else TCP)
        if mode == 'http':
            tls = ssl.SSLContext(ssl.PROTOCOL_TLS_SERVER)
            tls.load_cert_chain(cert, key)
            self.socket = tls.wrap_socket(self.socket, server_side=True)

    def claim_slot(self):
        if not self.oneshot:
            return True
        with self._lock:
            if self._tripped:
                return False
            self._tripped = True
            return True

    def handle_error(self, request, address):
        # Never print request frames. A missing witness fails the caller's check.
        pass

    def hit(self, **fields):
        self.outcome = fields
        self.observed.set()


@contextlib.contextmanager
def running(origin, cert, key, mode, fault, oneshot=False, match=None, ca=None):
    with Relay(origin, cert, key, mode, fault, oneshot=oneshot, match=match, ca=ca) as relay:
        thread = threading.Thread(target=relay.serve_forever, kwargs={'poll_interval': 0.05})
        thread.start()
        try:
            yield relay
        finally:
            relay.stop.set()
            relay.shutdown()
            thread.join()


DATA = b'0123456789abcdef' * 4096


def cleanup(s3, name, prefix):
    """Abort every upload and delete every object under the run prefix, then prove none remain."""
    for page in s3.get_paginator('list_multipart_uploads').paginate(Bucket=name, Prefix=prefix):
        for upload in page.get('Uploads', ()):
            key = upload['Key']
            if not key.startswith(prefix):
                raise RuntimeError('S3 returned a multipart key outside the run prefix')
            s3.abort_multipart_upload(Bucket=name, Key=key, UploadId=upload['UploadId'])
    for page in s3.get_paginator('list_objects_v2').paginate(Bucket=name, Prefix=prefix):
        for entry in page.get('Contents', ()):
            key = entry['Key']
            if not key.startswith(prefix):
                raise RuntimeError('S3 returned an object key outside the run prefix')
            s3.delete_object(Bucket=name, Key=key)
    if s3.list_objects_v2(Bucket=name, Prefix=prefix, MaxKeys=1).get('KeyCount'):
        raise RuntimeError('live smoke cleanup left objects')
    if s3.list_multipart_uploads(Bucket=name, Prefix=prefix, MaxUploads=1).get('Uploads'):
        raise RuntimeError('live smoke cleanup left multipart uploads')


def client(endpoint, ca, region, read_timeout=12):
    import boto3
    from botocore.config import Config
    cfg = Config(signature_version='s3v4', s3={'addressing_style': 'path'},
                 connect_timeout=8, read_timeout=read_timeout, retries={'total_max_attempts': 1})
    return boto3.client('s3', endpoint_url=endpoint, verify=ca, region_name=region, config=cfg)


def put(s3, obj, body, condition, value):
    def before_sign(request, **_):
        request.headers[condition] = value
    event = 'before-sign.s3.PutObject'
    s3.meta.events.register(event, before_sign)
    try:
        return s3.put_object(**obj, Body=body)['ETag']
    finally:
        s3.meta.events.unregister(event, before_sign)


def read(s3, obj, **kwargs):
    with s3.get_object(**obj, **kwargs)['Body'] as stream:
        return stream.read()


def upload(s3, obj):
    ident = s3.create_multipart_upload(**obj)['UploadId']
    tag = s3.upload_part(**obj, UploadId=ident, PartNumber=1, Body=DATA)['ETag']
    return dict(**obj, UploadId=ident, MultipartUpload={'Parts': [{'PartNumber': 1, 'ETag': tag}]})


def transport(relay, ca, signed):
    parsed = urlsplit(signed)
    ctx = ssl.create_default_context(cafile=ca)
    ctx.maximum_version = ssl.TLSVersion.TLSv1_2
    conn = http.client.HTTPSConnection('127.0.0.1', relay.server_address[1], timeout=0.8, context=ctx)
    try:
        conn.request('GET', parsed.path + '?' + parsed.query, headers={'Host': parsed.netloc})
        response = conn.getresponse()
        require(response.status == 200, 'TCP control origin refused signed GET')
        payload = response.read()
    except (OSError, http.client.HTTPException) as exc:
        return type(exc).__name__
    finally:
        conn.close()
    require(payload == DATA, 'incorrect TCP payload')
    return 'complete'


def emit(row, status, law='N2', **fields):
    print(json.dumps(dict(law=law, row=row, status=status, **fields)), flush=True)


def bucket_env(cert, settings):
    settings.write(b"host_v1.Network(udp: Some(UdpSettings(backend: Some(Epoll))))")
    settings.flush()
    env = dict(os.environ, HIRSEL_NETWORK_SETTINGS=settings.name)
    if cert:
        env['SSL_CERT_FILE'] = str(cert)
        env.pop('SSL_CERT_DIR', None)
    return env


class BucketHost:
    def __init__(self, args, origin, bucket, prefix):
        self.args, self.origin, self.bucket, self.prefix = args, origin, bucket, prefix
        self.ca = args.ca or args.cert
        self.obj = dict(Bucket=bucket, Key=prefix + 'head')
        self.writers = {}
        self.stack = contextlib.ExitStack()

    def signed(self, op, via, tag):
        from botocore.exceptions import BotoCoreError, ClientError, ConnectionClosedError
        s3 = self.proxy if via else self.origin
        try:
            return dict(status=0, output=self.exchange(s3, op, tag))
        except ClientError as exc:
            return dict(status=exc.response['ResponseMetadata']['HTTPStatusCode'],
                        output=exc.response.get('Error', {}).get('Code') or '')
        except ConnectionClosedError:
            return dict(status=-1, output='')
        except BotoCoreError:
            if op != 'claimed':
                raise
            return dict(status=-1, output='')

    def exchange(self, s3, op, tag):
        from botocore.exceptions import BotoCoreError
        obj = self.obj
        if op in ('before', 'replace', 'lost'):
            obj = dict(obj, Key=obj['Key'] + '-lost-reply')
        if op in ('before', 'genesis', 'duplicate'):
            return put(s3, obj, op.encode(), 'If-None-Match', '*')
        if op in ('update', 'replace', 'stale', 'claimed', 'loser'):
            return put(s3, obj, DATA if op in ('update', 'replace') else op.encode(), 'If-Match', tag)
        if op == 'reset':
            return s3.put_object(**obj, Body=DATA)['ETag']
        if op == 'partial':
            with contextlib.closing(s3.get_object(**obj)['Body']) as stream:
                self.partial = stream.read(len(DATA) // 2)
                try:
                    stream.read()
                except (BotoCoreError, OSError, http.client.HTTPException):
                    return str(len(self.partial))
                return 'complete'
        if op == 'resume':
            data = self.partial + read(s3, obj, Range=f'bytes={len(self.partial)}-', IfMatch=tag)
        elif op in ('get', 'lost'):
            data = read(s3, obj)
        else:
            part = dict(obj, Key=obj['Key'] + ('-mpu' if s3 is self.origin else '-fault'))
            if op == 'complete':
                req = upload(self.origin, part)
                try:
                    s3.complete_multipart_upload(**req)
                finally:
                    if s3 is not self.origin:
                        self.origin.abort_multipart_upload(**part, UploadId=req['UploadId'])
                return ''
            if op == 'abort':
                self.pending = upload(s3, part)['UploadId']
                s3.abort_multipart_upload(**part, UploadId=self.pending)
                return ''
            if op == 'parts':
                s3.list_parts(**part, UploadId=self.pending)
                return ''
            require(op == 'multipart', 'unknown signed operation')
            data = read(s3, part)
        return 'data' if data == DATA else 'claimed' if data == b'claimed' else 'mismatch'

    def path(self, name):
        return self.prefix + ('n6/' if name == 'n6' else f'b-{name}/')

    def fixture(self, mode, name, via, extra):
        a = self.args
        port = self.relay.server_address[1] if via else a.port
        endpoint = 'https://fly.storage.tigris.dev' if a.tigris else f'https://localhost:{port}'
        cmd = [os.environ.get('HIRSEL', 'hirsel'), 'launcher', 'run', a.bucket_fixture.resolve(), '--',
               mode, endpoint, 'auto' if a.tigris else 'us-east-1', self.bucket, self.path(name),
               os.environ['AWS_ACCESS_KEY_ID']]
        with tempfile.NamedTemporaryFile(suffix='.hdata') as settings:
            env = bucket_env(self.ca, settings)
            if mode == 'serve':
                proc = subprocess.Popen(cmd, env=env, stdin=subprocess.PIPE, stdout=subprocess.PIPE,
                                        stderr=subprocess.DEVNULL, text=True)
                self.writers[extra] = proc
                return proc.stdout.readline()
            result = subprocess.run(cmd + ([extra] if extra else []), env=env,
                                    capture_output=True, text=True, timeout=30)
        if mode == 'lincheck' and result.returncode:
            for line in result.stderr.splitlines():
                if 'provider lincheck:' in line:
                    print(line[line.index('provider lincheck:'):], file=sys.stderr)
        return dict(status=result.returncode, output=result.stdout)

    def close(self, writer):
        with self.writers.pop(writer) as proc:
            with contextlib.suppress(OSError):
                proc.stdin.close()
            try:
                proc.wait(timeout=10)
            except subprocess.TimeoutExpired:
                name = subprocess.run(['ps', '-o', 'comm=', '-p', str(proc.pid)], capture_output=True, text=True)
                if name.returncode == 0 and Path(name.stdout.strip()).name in ('hirsel', self.args.bucket_fixture.name):
                    proc.kill()

    def handle(self, action, *args):
        a = self.args
        if action == 'fixture':
            return self.fixture(*args)
        if action == 'open':
            name, writer, via = args
            return self.fixture('serve', name, via, writer)
        if action == 'send':
            writer, op = args
            proc = self.writers[writer]
            try:
                proc.stdin.write(chr(op))
                proc.stdin.flush()
            except BrokenPipeError:
                return ''
            return proc.stdout.readline()
        if action == 'close':
            return self.close(*args)
        if action == 'head':
            return self.origin.head_object(Bucket=self.bucket, Key=self.path(*args) + 'head')['ETag']
        if action == 'signed':
            return self.signed(*args)
        if action == 'relay':
            require(not a.tigris, 'loopback only')
            mode, fault, once, rule = args
            self.relay = self.stack.enter_context(running(a.port, a.cert, a.key, mode, fault, once, rule, self.ca))
            if mode == 'http':
                self.proxy = client(f'https://127.0.0.1:{self.relay.server_address[1]}', self.ca, 'us-east-1',
                                    read_timeout=1 if fault == 'slow-get' else 12)
                self.stack.callback(self.proxy.close)
        elif action == 'arm':
            self.relay.fault, = args
        elif action == 'transport':
            return transport(self.relay, self.ca, self.origin.generate_presigned_url('get_object', Params=self.obj))
        elif action == 'observe':
            return self.relay.outcome if self.relay.observed.wait(2) else None
        elif action == 'finish':
            self.relay.stop.set()
            expected = self.relay.fault or self.relay.RequestHandlerClass == HTTP
            hit = self.relay.outcome if expected and self.relay.observed.wait(3) else None
            self.stack.close()
            return hit
        else:
            raise ValueError('unknown bucket request')

    def run(self, tool):
        a = self.args
        cmd = [tool, 'bucket', 'tigris' if a.tigris else 'minio', a.case or 'all',
               'fixture' if a.bucket_fixture else 'controls']
        with tempfile.TemporaryDirectory(prefix='bucket-chaos-') as tmp, self.stack, subprocess.Popen(
                cmd, cwd=tmp, stdin=subprocess.PIPE, stdout=subprocess.PIPE, text=True) as proc:
            done = False
            try:
                for line in proc.stdout:
                    action, *args = json.loads(line)
                    if action == 'done':
                        done = True
                        break
                    if action == 'row':
                        status, fields = args
                        row = fields.pop('row')
                        if row in ('conditional-put', 'bucket-tigris-clean', 'signed-control'):
                            scope = {'conditional-put': 'n6', 'bucket-tigris-clean': 'tigris'}.get(row)
                            fields.update(origin=self.bucket, prefix=self.path(scope) if scope else self.prefix)
                        emit(row, status, **fields)
                        continue
                    reply = self.handle(action, *args)
                    print(json.dumps(reply, allow_nan=False), file=proc.stdin, flush=True)
            finally:
                proc.stdin.close()
                for writer in list(self.writers):
                    self.close(writer)
            require(proc.wait() == 0 and done, 'bucket qualification failed')


def command():
    p = argparse.ArgumentParser(description=__doc__)
    p.add_argument('--tigris', action='store_true')
    p.add_argument('--port', type=int)
    p.add_argument('--ca')
    p.add_argument('--cert')
    p.add_argument('--key')
    p.add_argument('--bucket-fixture', type=Path)
    p.add_argument('--case', choices=['put_lost_reply', 'lincheck'])
    args = p.parse_args()
    if args.case == 'lincheck' and not args.bucket_fixture:
        p.error('--case lincheck requires --bucket-fixture')
    if not args.tigris and not (args.port and args.cert and args.key):
        p.error('loopback MinIO requires --port, --cert and --key')
    return args


def main(args, law):
    if args.tigris:
        require(not any((args.port, args.ca, args.cert, args.key, args.case == 'put_lost_reply')),
                'Tigris accepts clean controls only')
        bucket = 'divine-glitter-523'
        origin = client('https://fly.storage.tigris.dev', True, 'auto')
    else:
        bucket = 'store-chaos'
        origin = client(f'https://127.0.0.1:{args.port}', args.ca or args.cert, 'us-east-1')
        origin.create_bucket(Bucket=bucket)
    lane = 'fleet-n6' if args.case == 'lincheck' else 'store-pitr-phase6'
    prefix = f'{lane}/{uuid.uuid4().hex}/'

    tool = (args.bucket_fixture.resolve().with_name('store-chaos') if args.bucket_fixture else
            Path(os.environ.get('HIRSEL_CHAOS_TOOL', Path(__file__).resolve().parents[2] / 'target/store-chaos')).resolve())
    try:
        BucketHost(args, origin, bucket, prefix).run(tool)
    finally:
        cleanup(origin, bucket, prefix)
        emit('cleanup', 'pass', law=law, origin=bucket, prefix=prefix, objects=0, uploads=0)


if __name__ == '__main__':
    args = command()
    law = 'N6' if args.case == 'lincheck' else 'N2'
    try:
        main(args, law)
    except Exception as exc:
        import traceback
        print(' -> '.join(f.name for f in traceback.extract_tb(exc.__traceback__) if f.filename == __file__), file=sys.stderr)
        emit('qualification', 'fail', law=law, error=type(exc).__name__,
             reason=str(exc) if isinstance(exc, ValueError) else 'see failing operation')
        sys.exit(1)
