"""Read curl's HTTP test cases, classify each one and map runnable ones onto a fetch plan.

The parsing and preprocessing follow curl's tests/getpart.pm, runner.pm and testutil.pm at
the pinned commit. classify() takes the first matching rule, so every inventoried ID gets
exactly one status.
"""
import base64
import dataclasses
import datetime
import os
import re
import shlex
import time
import urllib.parse

PINNED = '2f5c65743b4af7f8cc0bd0305740237bd054774c'
HOST = '127.0.0.1'
VERSION = '8.18.0-DEV'
# Features of the emulated curl build that `%if` lines test. Decoding covers gzip, deflate and
# zstd, so the build claims libz and zstd but not brotli.
IF_FEATURES = {'large-time', 'zstd', 'libz', 'http', 'proxy', 'cookies'}
# A curl -L follows at most this many redirects unless --max-redirs says otherwise.
CURL_MAX_REDIRS = 50
DEFAULT_DEADLINE_MS = 10000
DEFAULT_BODY_MAX = (1 << 64) - 1  # curl sets no body limit without --max-filesize
# curl exit codes with the std.http_client failure kinds that report the same condition.
# curl exits 1 for a status line it cannot parse as HTTP/1.x, 8 for invalid framing
# fields, 18 or 52 when the connection ends inside or before a head, 56 for a response
# head over its size limit and 61 for an unknown transfer coding as well as content coding.
SAFE_ERRORS = {
    0: None,
    1: {'Scheme', 'MalformedHead'},
    3: {'Url'},
    6: {'Resolve', 'NoAddress'},
    7: {'Connect'},
    8: {'MalformedHead', 'BodyFraming'},
    18: {'PrematureEof', 'BodyFraming', 'MalformedHead'},
    22: {'fail'},
    28: {'Deadline'},
    47: {'TooManyRedirects'},
    52: {'PrematureEof', 'Receive', 'MalformedHead'},
    55: {'Write'},
    56: {'Receive', 'PrematureEof', 'BodyFraming', 'TooLarge'},
    61: {'Coding', 'BodyFraming'},
    63: {'TooLarge'},
}


@dataclasses.dataclass
class Part:
    attrs: dict
    lines: list

    @property
    def text(self):
        return ''.join(self.lines)


@dataclasses.dataclass
class Plan:
    url: str
    method: str = 'GET'
    headers: list = dataclasses.field(default_factory=list)
    body: bytes = b''
    redirects: object = 'return'
    decode: bool = False
    deadline_ms: int = DEFAULT_DEADLINE_MS
    body_max: int = DEFAULT_BODY_MAX
    include: bool = True
    output: str = '-'
    dump_header: object = None
    fail: object = None
    trailers: list = dataclasses.field(default_factory=list)


class Refused(Exception):
    def __init__(self, status, reason):
        super().__init__(reason)
        self.status = status
        self.reason = reason


def inventory(data_dir):
    """(id, path) for every test file whose keywords list HTTP, in ID order."""
    found = []
    for name in os.listdir(data_dir):
        if not re.fullmatch(r'test\d+', name):
            continue
        path = os.path.join(data_dir, name)
        with open(path, encoding='latin-1') as f:
            raw = f.read()
        keywords = section_part(raw.splitlines(True), 'info', 'keywords')
        if keywords and 'HTTP' in [k.strip() for k in keywords.lines]:
            found.append((int(name[4:]), path))
    return sorted(found)


def section_part(lines, section, part):
    """The lines of <section><part>, read the way tests/getpart.pm reads them."""
    this, inside, attrs = [], 0, None
    open_part = re.compile(r'^ *<%s[ >]' % re.escape(part))
    close_part = re.compile(r'^ *</%s[ >]' % re.escape(part))
    for line in lines:
        if not inside and re.match(r'^ *<%s' % re.escape(section), line):
            inside = 1
        elif inside >= 1 and open_part.match(line):
            if inside > 1:
                this.append(line)
            elif attrs is None:
                attrs = dict(re.findall(r'([\w-]+)="([^"]*)"', line))
            inside += 1
        elif inside >= 2 and close_part.match(line):
            if inside > 2:
                this.append(line)
            inside -= 1
        elif inside >= 1 and re.match(r'^ *</%s' % re.escape(section), line):
            break
        elif inside >= 2:
            this.append(line)
    if attrs is None:
        return None
    return Part(attrs, this)


class Newlines:
    """testutil.pm's subnewlines, which remembers whether it updated the previous line."""

    def __init__(self):
        self.prevupdate = False

    def __call__(self, force, s):
        if force:
            return re.sub(r'\r*\n', '\r\n', s, count=1)
        if (re.match(r'^HTTP/(1.1|1.0|2|3) ([1-5]|9)[^\r]*\Z', s)
                or re.match(r'^(GET|HEAD|POST|PUT|DELETE|CONNECT) \S+ HTTP/\d+(\.\d+)?', s)
                or (re.match(r'^[a-z0-9_-]+: [^\r]*\Z', s, re.I)
                    and not re.match(r'^curl: \(\d+\) ', s))):
            self.prevupdate = True
            return re.sub(r'\r*\n', '\r\n', s, count=1)
        if s == '\n' and self.prevupdate:
            s = '\r\n'
        self.prevupdate = False
        return s


class Prepro:
    """runner.pm's prepro: %if blocks, variables, functions and CRLF in <data> parts."""

    def __init__(self, number, ports, workdir, srcdir):
        self.number = number
        self.ports = ports
        self.workdir = workdir
        self.srcdir = srcdir
        self.newlines = Newlines()
        self.unknown = set()

    def variables(self, s):
        for proto in ('DICT', 'DNS', 'FTP', 'FTP6', 'FTPS', 'GOPHER', 'GOPHER6', 'GOPHERS',
                      'HTTP', 'HTTP6', 'HTTPS', 'HTTPS-MTLS', 'HTTPSPROXY', 'HTTP2', 'HTTP2TLS',
                      'HTTP3', 'IMAP', 'IMAP6', 'IMAPS', 'MQTT', 'MQTTS', 'NOLISTEN', 'POP3',
                      'POP36', 'POP3S', 'RTSP', 'RTSP6', 'SMTP', 'SMTP6', 'SMTPS', 'SOCKS', 'SSH',
                      'TELNET', 'TFTP', 'TFTP6'):
            port = self.ports.get(proto, self.ports['NOLISTEN'])
            s = s.replace('%' + proto + 'PORT', str(port))
        s = s.replace('%PROXYPORT', str(self.ports['NOLISTEN']))
        for name, value in (('CLIENT6IP-NB', '::1'), ('CLIENT6IP', '[::1]'), ('CLIENTIP', HOST),
                            ('HOST6IP', '[::1]'), ('HOSTIP', HOST), ('LOGDIR', 'log'),
                            ('PWD', self.workdir), ('VERSION', VERSION), ('VERNUM', '081200'),
                            ('DATE', datetime.date.today().isoformat()),
                            ('TESTNUMBER', str(self.number)), ('FILE_PWD', self.workdir),
                            ('SRCDIR', self.srcdir), ('CERTDIR', '.'), ('USER', 'curl'),
                            ('DEV_NULL', '/dev/null')):
            s = s.replace('%' + name, value)
        for name in ('PERL', 'CURL', 'RESOLVE', 'LIBTESTS', 'HTTPUNIXPATH', 'SOCKSUNIXPATH',
                     'SSHSRVMD5', 'SSHSRVSHA256', 'SSHKEYALGO', 'FTPTIME2', 'H2CVER',
                     'SCP_PWD', 'SFTP_PWD'):
            if '%' + name in s:
                self.unknown.add(name)
        return s

    @staticmethod
    def chars(s):
        for name, value in (('%SP', ' '), ('%TAB', '\t'), ('%CR', '\r'), ('%LT', '<'),
                            ('%GT', '>'), ('%AMP', '&')):
            s = s.replace(name, value)
        return s

    def funcs(self, s):
        unhex = lambda d: re.sub(r'%([0-9A-Fa-f]{2})', lambda m: chr(int(m.group(1), 16)), d)
        s = re.sub(r'%b64\[(.*?)\]b64%',
                   lambda m: base64.b64encode(unhex(m.group(1)).encode('latin-1')).decode(), s)
        s = re.sub(r'%hex\[(.*?)\]hex%', lambda m: unhex(m.group(1)), s)
        s = re.sub(r'%repeat\[(\d+) x (.*?)\]%',
                   lambda m: unhex(m.group(2)) * int(unhex(m.group(1))), s)

        def days(m):
            d = int(m.group(1)) * 86400 + int(time.time()) + 30
            d = d // 60 * 60
            return '%%alternatives[%d,%d]' % (d, d + 60)
        s = re.sub(r'%days\[(.*?)\]', days, s)
        if '%include' in s:
            self.unknown.add('include')
        return s

    def run(self, raw):
        out, show, pshow, altshow, crlf = [], True, [], [], ''
        for s in raw.splitlines(True):
            m = re.match(r'^ *%if ([A-Za-z0-9!_-]*)', s)
            if m:
                cond, rev = m.group(1), False
                if cond.startswith('!'):
                    cond, rev = cond[1:], True
                rev ^= cond in IF_FEATURES
                pshow.append(show)
                altshow.append((not rev) if show else False)
                show = show and rev
                continue
            if re.match(r'^ *%else', s):
                show = altshow[-1]
                continue
            if re.match(r'^ *%endif', s):
                show = pshow.pop()
                altshow.pop()
                continue
            if not show:
                continue
            m = re.match(r'^ *<(data|connect)(.*)>', s)
            if m:
                crlf = ('yes' if 'crlf="yes"' in m.group(2)
                        else 'headers' if 'crlf="headers"' in m.group(2) else crlf)
            elif re.match(r'^ *</(data|connect)', s):
                crlf = ''
            s = self.funcs(self.chars(self.variables(s)))
            if '%includetext' in s:
                self.unknown.add('includetext')
            if crlf == 'yes':
                s = self.newlines(True, s)
            elif crlf == 'headers':
                s = self.newlines(False, s)
            out.append(s)
        return out


def chomp(lines):
    """Perl's chomp on the last line."""
    if lines and lines[-1].endswith('\n'):
        return lines[:-1] + [lines[-1][:-1]]
    return list(lines)


def normalize_text(lines):
    return [line.replace('\r\n', '\n').replace('\n', '\r\n') for line in lines]


def subnewlines(lines, mode):
    """testutil.pm's subnewlines over a part: crlf="yes" forces CRLF, "headers" guesses."""
    if not mode:
        return list(lines)
    newlines = Newlines()
    return [newlines(mode == 'yes', line) for line in lines]


class Test:
    def __init__(self, number, raw):
        self.number = number
        self.raw = raw
        lines = raw.splitlines(True)
        self.keywords = [k.strip() for k in (section_part(lines, 'info', 'keywords') or
                                             Part({}, [])).lines if k.strip()]
        feats = section_part(lines, 'client', 'features')
        self.features = [f.strip() for f in (feats.lines if feats else []) if f.strip()]
        server = section_part(lines, 'client', 'server')
        self.servers = ' '.join(server.text.split()).split() if server else []


def tokens(command):
    try:
        return shlex.split(command.replace('\n', ' '))
    except ValueError:
        raise Refused('blocked', 'the command line does not split as a POSIX shell would')


NOOP = ('noop',)
SHORT = {
    '#': 'progress-bar', '0': 'http1.0', '1': 'tlsv1', '4': 'ipv4', '6': 'ipv6', ':': 'next',
    'a': 'append', 'A': 'user-agent', 'b': 'cookie', 'B': 'use-ascii', 'c': 'cookie-jar',
    'C': 'continue-at', 'd': 'data', 'D': 'dump-header', 'e': 'referer', 'E': 'cert',
    'f': 'fail', 'F': 'form', 'g': 'globoff', 'G': 'get', 'h': 'help', 'H': 'header',
    'i': 'include', 'I': 'head', 'j': 'junk-session-cookies', 'J': 'remote-header-name',
    'k': 'insecure', 'K': 'config', 'l': 'list-only', 'L': 'location', 'm': 'max-time',
    'M': 'manual', 'n': 'netrc', 'N': 'no-buffer', 'o': 'output', 'O': 'remote-name',
    'p': 'proxytunnel', 'P': 'ftp-port', 'q': 'disable', 'Q': 'quote', 'r': 'range',
    'R': 'remote-time', 's': 'silent', 'S': 'show-error', 't': 'telnet-option',
    'T': 'upload-file', 'u': 'user', 'U': 'proxy-user', 'v': 'verbose', 'V': 'version',
    'w': 'write-out', 'x': 'proxy', 'X': 'request', 'y': 'speed-time', 'Y': 'speed-limit',
    'z': 'time-cond', 'Z': 'parallel',
}
MAPPED = set('''user-agent data data-ascii data-binary data-raw data-urlencode json dump-header
fail fail-with-body get header include show-headers head location follow max-redirs max-time
output range referer request upload-file url url-query compressed max-filesize'''.split())
NOOPS = set('''silent show-error no-progress-meter progress-bar styled-output verbose trace
trace-ascii trace-time trace-ids trace-config stderr globoff ipv4 http1.1 insecure cacert capath
tlsv1 tlsv1.0 tlsv1.1 tlsv1.2 tlsv1.3 tls-max proxy-tlsv1 no-buffer tcp-nodelay tcp-fastopen
keepalive keepalive-time keepalive-cnt fail-early buffer sessionid alpn cert cert-type key
key-type pass ciphers tls13-ciphers curves happy-eyeballs-timeout-ms ssl-no-revoke'''.split())
CLI = {
    'write-out': 'writes --write-out text to the output', 'libcurl': 'generates libcurl source',
    'config': 'reads options from a curl config file', 'variable': 'expands CLI variables',
    'remote-name': 'names output files from the URL', 'remote-name-all': 'names output files',
    'remote-header-name': 'names output files from Content-Disposition',
    'output-dir': 'writes into an output directory', 'create-dirs': 'creates output directories',
    'remote-time': 'sets local file times', 'xattr': 'writes extended file attributes',
    'no-clobber': 'keeps existing output files', 'clobber': 'overwrites output files',
    'skip-existing': 'skips existing output files', 'remove-on-error': 'removes output files',
    'etag-save': 'saves ETags to a local file', 'etag-compare': 'reads ETags from a local file',
    'out-null': 'discards the output', 'help': 'prints help', 'manual': 'prints the manual',
    'version': 'prints the version', 'disable': 'ignores the default config file',
    'no-remote-name': 'names output files',
}
UNSUPPORTED = {
    'credential-based HTTP authentication': '''user basic digest ntlm ntlm-wb negotiate anyauth
        no-basic oauth2-bearer aws-sigv4 httpsig httpsig-key httpsig-keyid httpsig-algo
        httpsig-headers expand-httpsig-key netrc netrc-file netrc-optional location-trusted
        disallow-username-in-url delegation sasl-ir sasl-authzid login-options service-name''',
    'cookie engine': 'cookie cookie-jar junk-session-cookies',
    'multipart form bodies': 'form form-string form-escape',
    'forwarding through an HTTP or SOCKS proxy': '''proxy proxy-user noproxy preproxy proxy1.0
        proxy-header proxy-digest proxy-basic proxy-anyauth proxy-ntlm proxy-negotiate socks4
        socks4a socks5 socks5-hostname socks5-basic socks5-gssapi socks5-gssapi-service
        haproxy-protocol haproxy-clientip suppress-connect-headers proxy-insecure proxy-cacert
        proxy-service-name''',
    'HTTP/1.0, HTTP/0.9, HTTP/2 and HTTP/3 versions': '''http1.0 http0.9 http2
        http2-prior-knowledge http3 http3-only''',
    'Transfer-Encoding compression (TE)': 'tr-encoding',
    'raw transfer and content coding passthrough': 'raw',
    'ignoring Content-Length': 'ignore-content-length',
    'dot segments sent as-is': 'path-as-is',
    'custom request targets': 'request-target',
    'time-conditional requests': 'time-cond',
    'HSTS': 'hsts',
    'Alt-Svc': 'alt-svc',
    'transfer retries': 'retry retry-delay retry-max-time retry-all-errors retry-connrefused',
    'Expect: 100-continue timeouts': 'expect100-timeout',
    'transfer rate limits': 'limit-rate speed-limit speed-time',
    'keeping POST across 301, 302 and 303 redirects': 'post301 post302 post303',
    'protocol allowlists': 'proto proto-redir proto-default',
    'local interface and port binding': 'interface local-port',
    'connect-to and resolve address overrides': 'connect-to resolve',
    'DNS-over-HTTPS': 'doh-url doh-insecure doh-cert-status',
    'Unix domain socket transport': 'unix-socket abstract-unix-socket',
    'TLS Encrypted Client Hello': 'ech',
    'non-HTTP protocols': '''append use-ascii crlf list-only ftp-port quote telnet-option
        mail-rcpt mail-from mail-auth''',
}
UNSUPPORTED_OPTION = {o: why for why, names in UNSUPPORTED.items() for o in names.split()}
BLOCKED_OPTION = {
    'ipv6': 'needs an IPv6 fixture server',
    'next': 'runs several transfers in one command',
    'parallel': 'runs several transfers in one command',
    'parallel-max': 'runs several transfers in one command',
    'parallel-immediate': 'runs several transfers in one command',
    'rate': 'runs several transfers in one command',
    'continue-at': 'needs resume of a partial local file, which the driver does not map',
    'connect-timeout': 'needs a connect-only timeout, which the driver does not map',
    'proxytunnel': 'needs a CONNECT proxy fixture, which the harness does not run',
}
TAKES_VALUE = set('''user-agent cookie cookie-jar continue-at data data-ascii data-binary data-raw
data-urlencode json dump-header referer cert form form-string header config max-time output
range upload-file user proxy-user write-out proxy request speed-time speed-limit time-cond url
url-query max-redirs max-filesize connect-to resolve output-dir variable libcurl trace
trace-ascii stderr interface local-port proxy-header retry retry-delay retry-max-time
expect100-timeout limit-rate proto proto-redir proto-default oauth2-bearer aws-sigv4 httpsig
httpsig-key httpsig-keyid httpsig-algo httpsig-headers netrc-file doh-url unix-socket
abstract-unix-socket preproxy noproxy socks4 socks4a socks5 socks5-hostname
socks5-gssapi-service haproxy-clientip etag-save etag-compare hsts alt-svc cacert capath
tls-max quote ftp-port mail-rcpt mail-from mail-auth request-target parallel-max rate
connect-timeout ciphers tls13-ciphers curves login-options keepalive-time keepalive-cnt
happy-eyeballs-timeout-ms key key-type pass cert-type expand-httpsig-key service-name
proxy-service-name sasl-authzid delegation telnet-option ech proxy-cacert trace-config
form-escape alpn'''.split())


def parse_command(words):
    """[(option, value)] and the positional URLs of a curl command line."""
    options, urls, i = [], [], 0
    while i < len(words):
        word = words[i]
        i += 1
        if word.startswith('--') and len(word) > 2:
            name, value = word[2:], None
            if '=' in name and name.split('=', 1)[0] in TAKES_VALUE:
                name, value = name.split('=', 1)
            if name.startswith('expand-') and name != 'expand-httpsig-key':
                name = 'variable'
            if name in TAKES_VALUE and value is None:
                if i >= len(words):
                    raise Refused('blocked', f'option --{name} has no value')
                value = words[i]
                i += 1
            options.append((name, value))
        elif word.startswith('-') and len(word) > 1:
            letters = word[1:]
            for k, letter in enumerate(letters):
                name = SHORT.get(letter)
                if name is None:
                    raise Refused('blocked', f'unmapped curl option -{letter}')
                if name in TAKES_VALUE:
                    value = letters[k + 1:]
                    if not value:
                        if i >= len(words):
                            raise Refused('blocked', f'option -{letter} has no value')
                        value = words[i]
                        i += 1
                    options.append((name, value))
                    break
                options.append((name, None))
        else:
            urls.append(word)
    urls += [value for name, value in options if name == 'url']
    return options, urls


def option_class(name):
    base = name[3:] if name.startswith('no-') and name not in CLI else name
    if name in MAPPED or name == 'no-include' or name in NOOPS or base in NOOPS:
        return NOOP
    if name in CLI:
        return ('inapplicable', f'--{name}: {CLI[name]} (CLI presentation)')
    if base in UNSUPPORTED_OPTION:
        return ('unsupported', f'--{base}: {UNSUPPORTED_OPTION[base]}')
    if base in BLOCKED_OPTION:
        return ('blocked', f'--{base}: {BLOCKED_OPTION[base]}')
    if name == 'no-http0.9':
        return NOOP
    return ('blocked', f'unmapped curl option --{name}')


FEATURE_RULES = {
    'inapplicable': {
        'TrackMemory': 'needs curl memory tracking', '--libcurl': 'generates libcurl source',
        'headers-api': "curl's header API",
        'verbose-strings': 'compares curl verbose messages', 'manual': "prints curl's manual",
        'xattr': 'writes extended file attributes', 'getrlimit': 'changes process limits',
        'wakeup': "libcurl's wakeup API", 'form-api': "libcurl's form API", 'win32': 'Windows-only behaviour',
        'blank-env': 'tests an empty CLI environment', 'codeset-utf8': 'CLI codeset handling',
        'Unicode': 'Windows Unicode CLI handling',
    },
    'unsupported': {
        'crypto': 'credential-based HTTP authentication',
        'digest': 'credential-based HTTP authentication',
        'md5': 'credential-based HTTP authentication',
        'sha256': 'credential-based HTTP authentication',
        'sha512-256': 'credential-based HTTP authentication',
        'aws': 'credential-based HTTP authentication',
        'httpsig': 'credential-based HTTP authentication',
        'NTLM': 'credential-based HTTP authentication',
        'GSS-API': 'credential-based HTTP authentication',
        'SSPI': 'credential-based HTTP authentication',
        'Kerberos': 'credential-based HTTP authentication',
        'SPNEGO': 'credential-based HTTP authentication',
        'netrc': 'credential-based HTTP authentication',
        'cookies': 'cookie engine', 'PSL': 'cookie engine', 'Mime': 'multipart form bodies',
        'HSTS': 'HSTS', 'alt-svc': 'Alt-Svc', 'http/2': 'HTTP/2', 'h2c': 'HTTP/2',
        'nghttpx': 'HTTP/2', 'http/3': 'HTTP/3', 'nghttpx-h3': 'HTTP/3',
        'brotli': 'brotli content coding', 'IDN': 'internationalized domain names',
        'UnixSockets': 'Unix domain socket transport', 'DoH': 'DNS-over-HTTPS',
        'ECH': 'TLS Encrypted Client Hello', 'HTTPSRR': 'HTTPS DNS records',
        'HTTPS-proxy': 'forwarding through an HTTP or SOCKS proxy',
        'ftp': 'non-HTTP protocols', 'file': 'non-HTTP protocols', 'gopher': 'non-HTTP protocols',
        'dict': 'non-HTTP protocols', 'imap': 'non-HTTP protocols', 'ldap': 'non-HTTP protocols',
        'mqtt': 'non-HTTP protocols', 'pop3': 'non-HTTP protocols', 'rtsp': 'non-HTTP protocols',
        'scp': 'non-HTTP protocols', 'sftp': 'non-HTTP protocols', 'smtp': 'non-HTTP protocols',
    },
    'blocked': {
        'Debug': "needs the hooks of curl's debug build, which the harness does not mirror",
        'override-dns': "needs the DNS override of curl's debug build",
        'IPv6': 'needs an IPv6 fixture server',
        'SSL': "needs a TLS fixture server with curl's test certificates",
        'https': "needs a TLS fixture server with curl's test certificates",
    },
}
FEATURES_OK = {'http', 'proxy', 'libz', 'zstd', 'large-time', 'Largefile', 'large_file',
               'local-http', 'threaded-resolver', 'c-ares', 'AsynchDNS'}
SERVER_RULES = [
    ('blocked', {'http-ipv6'}, 'needs an IPv6 fixture server'),
    ('unsupported', {'http/2'}, 'HTTP/2'),
    ('unsupported', {'http/3'}, 'HTTP/3'),
    ('unsupported', {'socks4', 'socks5', 'socks5unix'}, 'forwarding through a SOCKS proxy'),
    ('unsupported', {'ftp', 'file', 'tftp', 'imap', 'pop3', 'smtp', 'dns', 'gopher', 'dict'},
     'non-HTTP protocols'),
    ('unsupported', {'http-unix'}, 'Unix domain socket transport'),
    ('blocked', {'https', 'https-proxy'}, "needs a TLS fixture server with curl's test certificates"),
    ('unsupported', {'http-proxy'}, 'forwarding through an HTTP or SOCKS proxy'),
]
ENV_RULES = {
    'unsupported': {'http_proxy': 'forwarding through an HTTP or SOCKS proxy',
                    'https_proxy': 'forwarding through an HTTP or SOCKS proxy',
                    'all_proxy': 'forwarding through an HTTP or SOCKS proxy',
                    'NO_PROXY': 'forwarding through an HTTP or SOCKS proxy',
                    'no_proxy': 'forwarding through an HTTP or SOCKS proxy',
                    'NETRC': 'credential-based HTTP authentication'},
    'inapplicable': {'COLUMNS': 'terminal presentation', 'CURL_ISATTY': 'terminal presentation',
                     'VTE_VERSION': 'terminal presentation'},
}
ENV_HARMLESS = {'TZ', 'LC_ALL', 'LC_TIME', 'MSYS2_ARG_CONV_EXCL', 'FUNVALUE', 'VALUE2', 'BLANK'}


def classify(test, parts):
    """('inapplicable' | 'unsupported' | 'blocked', reason) or None when the case runs."""
    keywords = set(test.keywords)
    command = parts['command']
    if parts['tool'] is not None or keywords & {'libtest', 'unittest', 'tunittest'}:
        return ('inapplicable', "runs a program against libcurl's C API, not the curl tool")
    if command is None:
        return ('inapplicable', 'runs no client command')
    if command.attrs.get('type') in ('perl', 'shell'):
        return ('inapplicable', f'runs a {command.attrs["type"]} script')
    options, urls = parse_command(tokens(command.text))
    classes = [option_class(name) for name, _ in options]
    for kind in ('inapplicable',):
        for c in classes:
            if c[0] == kind:
                return c
    globoff = any(name == 'globoff' for name, _ in options)
    if not globoff and any(re.search(r'[{\[]', u.split('://', 1)[-1].split('/', 1)[-1])
                           for u in urls):
        return ('inapplicable', 'expands a URL glob (CLI presentation)')
    if any(name == 'upload-file' and re.search(r'[{\[]', value) for name, value in options):
        return ('inapplicable', 'expands an upload file glob (CLI presentation)')
    if any(name == 'url' and value.startswith('@') for name, value in options):
        return ('inapplicable', 'reads URLs from a file (CLI input)')
    for name in test.features:
        if name in FEATURE_RULES['inapplicable']:
            return ('inapplicable', f'feature {name}: {FEATURE_RULES["inapplicable"][name]}')
    env = parts['setenv']
    names = [line.split('=', 1)[0].strip() for line in (env.lines if env else []) if '=' in line]
    for name in names:
        if name in ENV_RULES['inapplicable']:
            return ('inapplicable', f'environment {name}: {ENV_RULES["inapplicable"][name]}')
    for kind, servers, why in SERVER_RULES:
        if kind == 'unsupported' and servers & set(test.servers):
            return ('unsupported', f'server {"/".join(sorted(servers & set(test.servers)))}: {why}')
    for c in classes:
        if c[0] == 'unsupported':
            return c
    for name in test.features:
        if name in FEATURE_RULES['unsupported']:
            return ('unsupported', f'feature {name}: {FEATURE_RULES["unsupported"][name]}')
    for name in names:
        if name in ENV_RULES['unsupported']:
            return ('unsupported', f'environment {name}: {ENV_RULES["unsupported"][name]}')
    for url in urls:
        scheme = url.split('://', 1)[0].lower() if '://' in url else 'http'
        if scheme != 'http':
            return ('unsupported' if scheme != 'https' else 'blocked',
                    f'URL scheme {scheme}: ' + ('non-HTTP protocols' if scheme != 'https'
                                                else "needs a TLS fixture server with curl's test certificates"))
        authority = url.split('://', 1)[-1].split('/', 1)[0]
        if '@' in authority:
            return ('unsupported', 'URL userinfo: credential-based HTTP authentication')
    for kind, servers, why in SERVER_RULES:
        if kind == 'blocked' and servers & set(test.servers):
            return ('blocked', f'server {"/".join(sorted(servers & set(test.servers)))}: {why}')
    for c in classes:
        if c[0] == 'blocked':
            return c
    for name in test.features:
        if name in FEATURE_RULES['blocked']:
            return ('blocked', f'feature {name}: {FEATURE_RULES["blocked"][name]}')
        if (name not in FEATURES_OK and not name.startswith('!')
                and name not in FEATURE_RULES['unsupported']):
            return ('blocked', f'unmapped curl feature {name}')
    for name in names:
        if name.startswith('CURL_'):
            return ('blocked', f'environment {name}: a hook of curl\'s debug build')
        if name not in ENV_HARMLESS:
            return ('blocked', f'unmapped environment variable {name}')
    if test.servers and set(test.servers) != {'http'}:
        return ('blocked', f'unmapped server set {" ".join(test.servers)}')
    if len(urls) != 1:
        return ('blocked', 'runs several transfers in one command' if urls
                else 'names no URL')
    for part, why in (('precheck', 'needs a precheck program'),
                      ('postcheck', 'needs a postcheck program'),
                      ('upload', 'verifies an upload log the HTTP fixture does not keep'),
                      ('proxy', 'verifies a proxy log')):
        if parts[part] is not None:
            return ('blocked', why)
    for line in (parts['servercmd'].lines if parts['servercmd'] else []):
        word = line.strip().split(':')[0].split(' ')[0]
        if word == 'upgrade':
            return ('unsupported', 'servercmd upgrade: HTTP/2')
        if word and word not in SERVERCMDS:
            return ('blocked', f'servercmd {word} is not emulated')
    code = parts['errorcode']
    expected_codes = [int(value) for value in (code.text.replace(',', ' ').split() if code else [])]
    for value in expected_codes:
        if value not in SAFE_ERRORS:
            return ('blocked', f'curl exit code {value} has no std.http_client mapping')
    if not expected_codes or 0 in expected_codes:
        url = urls[0]
        if '://' in url:
            host = urllib.parse.urlsplit(url).hostname or ''
            if host and host != HOST and not re.fullmatch(r'\d+(?:\.\d+){3}', host) and ':' not in host:
                return ('blocked', 'needs a Hirsel launcher with a Net=Resolve grant (NET-11)')
    return None


SERVERCMDS = {'Testnum', 'auth_required', 'idle', 'stream', 'connection-monitor', 'swsclose',
              'skip', 'no-expect', 'delay', 'writedelay'}


def read_input(workdir, name, stdin):
    if name == '-':
        if stdin is None:
            raise Refused('blocked', 'reads standard input the test does not provide')
        return stdin
    path = os.path.join(workdir, name)
    try:
        with open(path, 'rb') as f:
            return f.read()
    except OSError:
        raise Refused('blocked', f'reads {name}, which the test does not provide')


def urlencode(data):
    return urllib.parse.quote_from_bytes(data, safe='-._~').encode()


def encoded_form(value, workdir, stdin):
    """--data-urlencode: [name]=content or [name]@file, escaped as curl_easy_escape does with
    each %20 then written as '+'."""
    eq = value.find('=')
    sep = eq if eq != -1 else value.find('@')
    name, content = (value[:sep], value[sep + 1:]) if sep != -1 else ('', value)
    if sep != -1 and value[sep] == '@':
        raw = read_input(workdir, content, stdin)
    else:
        raw = content.encode('latin-1')
    encoded = urlencode(raw).replace(b'%20', b'+')
    return (name.encode('latin-1') + b'=' if name else b'') + encoded


def declared_trailers(parts):
    """Trailer field names declared in <reply><data>'s response head, in order."""
    data = parts.get('data')
    if data is None:
        return []
    seen, names = set(), []
    for line in data.lines:
        stripped = line.rstrip('\r\n')
        if not stripped:
            break
        if ':' not in stripped:
            continue
        name, value = stripped.split(':', 1)
        if name.strip().lower() != 'trailer':
            continue
        for member in value.split(','):
            token = member.strip().lower()
            if token and token not in seen:
                seen.add(token)
                names.append(token.encode('latin-1'))
    return names


def plan(parts, workdir, stdin):
    """Map a runnable case's curl command onto one std.http_client fetch."""
    options, urls = parse_command(tokens(parts['command'].text))
    command_opts = parts['command'].attrs.get('option', '')
    raw_url = urls[0]
    url = raw_url if ('://' in raw_url or re.match(r'^https?:', raw_url, re.I)) else 'http://' + raw_url
    p = Plan(url=url)
    data, json_data, url_query, custom, outputs = [], [], [], [], []
    method, upload, head, get, referer, ua, rng = None, None, False, False, None, None, None
    if 'no-output' not in command_opts and (parts['stdout'] is None or
                                           'force-output' in command_opts):
        outputs.append(os.path.join('log', 'curl%d.out' % parts['number']))
    p.include = 'no-include' not in command_opts
    for name, value in options:
        if name in ('data', 'data-ascii'):
            if value.startswith('@'):
                raw = re.sub(rb'[\r\n\0]', b'', read_input(workdir, value[1:], stdin))
            else:
                raw = value.encode('latin-1')
            data.append(raw)
        elif name == 'data-binary':
            data.append(read_input(workdir, value[1:], stdin) if value.startswith('@')
                        else value.encode('latin-1'))
        elif name == 'data-raw':
            data.append(value.encode('latin-1'))
        elif name == 'data-urlencode':
            data.append(encoded_form(value, workdir, stdin))
        elif name == 'json':
            json_data.append(read_input(workdir, value[1:], stdin) if value.startswith('@')
                             else value.encode('latin-1'))
        elif name == 'url-query':
            url_query.append(value[1:].encode('latin-1') if value.startswith('+')
                             else encoded_form(value, workdir, stdin))
        elif name == 'header':
            if value.startswith('@'):
                lines = read_input(workdir, value[1:], stdin).decode('latin-1').splitlines()
                custom.extend(line for line in lines if line.strip())
            else:
                custom.append(value)
        elif name == 'user-agent':
            ua = value
        elif name == 'referer':
            if value.endswith(';auto'):
                raise Refused('unsupported', '--referer ;auto: automatic Referer on redirects')
            referer = value
        elif name == 'range':
            rng = value
        elif name == 'request':
            method = value
        elif name == 'head':
            head = True
        elif name == 'get':
            get = True
        elif name == 'upload-file':
            if value in ('-', '.'):
                raise Refused('blocked', f'-T {value}: streamed upload from standard input is '
                              'not mapped')
            upload = value
        elif name in ('location', 'follow'):
            if p.redirects == 'return':
                p.redirects = CURL_MAX_REDIRS
        elif name == 'max-redirs':
            p.redirects = int(value) if 0 <= int(value) <= 255 else 255
        elif name == 'max-time':
            p.deadline_ms = max(1, int(float(value) * 1000))
        elif name == 'max-filesize':
            p.body_max = int(value)
        elif name == 'compressed':
            p.decode = True
        elif name in ('fail', 'fail-with-body'):
            p.fail = name
        elif name == 'output':
            outputs.append(value)
        elif name in ('include', 'show-headers'):
            p.include = True
        elif name == 'no-include':
            p.include = False
        elif name == 'dump-header':
            p.dump_header = value
    if p.redirects != 'return' and not any(n in ('location', 'follow') for n, _ in options):
        p.redirects = 'return'
    p.output = outputs[0] if outputs else '-'
    body = b'&'.join(data) if data else None
    if json_data:
        body = (body or b'') + b''.join(json_data)
    if url_query:
        joined = b'&'.join(url_query).decode('latin-1')
        p.url += ('&' if '?' in p.url else '?') + joined
    p.method = 'GET'
    if upload is not None:
        p.method = 'PUT'
        p.body = read_input(workdir, upload, stdin)
        split = urllib.parse.urlsplit(p.url)
        if not split.query and (split.path == '' or split.path.endswith('/')):
            base = upload.replace('\\', '/').rsplit('/', 1)[-1]
            path = (split.path or '/') + urllib.parse.quote(base, safe='-._~')
            p.url = urllib.parse.urlunsplit(split._replace(path=path))
    elif body is not None and get:
        p.url += ('&' if '?' in p.url else '?') + body.decode('latin-1')
    elif body is not None:
        p.method = 'POST'
        p.body = body
    if head:
        p.method = 'HEAD'
    if method is not None:
        p.method = method
    defaults = [('User-Agent', f'curl/{VERSION}' if ua is None else ua)]
    if rng is not None:
        defaults.append(('Range', 'bytes=' + (rng if '-' in rng else rng + '-')))
    if referer is not None:
        defaults.append(('Referer', referer))
    defaults.append(('Accept', 'application/json' if json_data else '*/*'))
    if body is not None and upload is None and not get:
        defaults.append(('Content-Type', 'application/json' if json_data
                         else 'application/x-www-form-urlencoded'))
    for line in custom:
        name = re.split(r'[:;]', line, maxsplit=1)[0].strip().lower()
        removal = line.rstrip().endswith(':') and name == 'expect'
        if name in RESERVED and not removal:
            raise Refused('unsupported', f'-H {name}: std.http_client writes Host, '
                          'Content-Length, Transfer-Encoding, Expect, Trailer and Upgrade itself')
    p.headers = merge_headers(defaults, custom)
    if p.redirects == 'return' and not p.decode and p.url.startswith(f'http://{HOST}:'):
        p.trailers = declared_trailers(parts)
    return p


RESERVED = {'host', 'content-length', 'transfer-encoding', 'expect', 'trailer', 'upgrade'}


def merge_headers(defaults, custom):
    """curl's header assembly: a custom header replaces or removes the same-named default."""
    named, extra = set(), []
    for line in custom:
        colon, semi = line.find(':'), line.find(';')
        if colon > 0 and (semi == -1 or colon < semi):
            name, value = line[:colon], line[colon + 1:].strip(' \t')
            named.add(name.lower())
            if value:
                extra.append((name, value.encode('latin-1')))
        elif semi > 0 and line[semi + 1:].strip() == '':
            named.add(line[:semi].lower())
            extra.append((line[:semi], b''))
    kept = [(n, v.encode('latin-1')) for n, v in defaults if n.lower() not in named]
    return kept + extra


def parts_of(lines, number):
    get = lambda section, part: section_part(lines, section, part)
    out = {'number': number}
    for key, section, part in (('command', 'client', 'command'), ('tool', 'client', 'tool'),
                               ('setenv', 'client', 'setenv'), ('stdin', 'client', 'stdin'),
                               ('precheck', 'client', 'precheck'), ('stdout', 'verify', 'stdout'),
                               ('postcheck', 'verify', 'postcheck'),
                               ('upload', 'verify', 'upload'), ('proxy', 'verify', 'proxy'),
                               ('servercmd', 'reply', 'servercmd'),
                               ('errorcode', 'verify', 'errorcode'),
                               ('protocol', 'verify', 'protocol'), ('strip', 'verify', 'strip'),
                               ('strippart', 'verify', 'strippart'),
                               ('notexists', 'verify', 'notexists')):
        out[key] = get(section, part)
    out['stripfile'] = {n: get('verify', 'stripfile' + n) for n in ('', '1', '2', '3', '4')}
    out['client_files'] = [get('client', 'file' + n) for n in ('', '1', '2', '3', '4')]
    out['verify_files'] = {n: get('verify', 'file' + n) for n in ('', '1', '2', '3', '4')}
    out['data'] = get('reply', 'data')
    out['datacheck'] = [get('reply', 'datacheck' + n) for n in ('', '1', '2', '3', '4')]
    return out
