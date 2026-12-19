#!/usr/bin/env python3
"""Check repository paths, Markdown links, Hirsel CLI names and Packing terminology.

A code-span path may name a line or range (`path:N`, `path:N-M`) or a Markdown
anchor (`doc.md#anchor`). A relative Markdown link may carry a heading or HTML
anchor fragment, or `#LN`/`#LN-LM` on a non-Markdown file. Every line must lie
inside the file and every anchor must exist in the target.

An adjacent <!-- doc-ref: historical --> preserves a path quoted from an old
revision. Use <!-- doc-ref: planned --> for planned CLI and
<!-- doc-ref: external --> for options outside the driver CLI. A marker applies
only to the preceding code span.
"""

from functools import cache
from pathlib import Path
import re
import subprocess
import sys
from urllib.parse import unquote

ROOT = Path(__file__).resolve().parents[1]
DOCS = (
    'README.md',
    'docs/index.md',
    'docs/FAQ.md',
    'docs/FIRST-DAY.md',
    'docs/building.md',
    'docs/PRIMER.md',
    'docs/COOKBOOK.md',
    'core/programs/store/STORE-SPEC.md',
    'core/programs/runner/RUNNER-SPEC.md',
)
ONBOARDING_INSTALL_SECTIONS = (
    ('README.md', 'Install'),
    ('docs/FAQ.md', 'Which release do I install?'),
    ('docs/FAQ.md', 'Ubuntu on WSL2'),
    ('docs/FIRST-DAY.md', 'Install'),
)
RELEASE_NOTE_TAG = re.compile(r'^v(\d+)\.(\d+)\.(\d+)(?:-(.+))?$')
INSTALL_DOWNLOAD_TAG = re.compile(
    r'https://github\.com/hirsel-lang/hirsel/releases/download/(v[0-9A-Za-z.+-]+)/install\.sh'
)
INSTALL_VERSION_PIN = re.compile(r'\bHIRSEL_VERSION=(v[0-9A-Za-z.+-]+)\b')
RELEASE_TAG_LINK = re.compile(
    r'https://github\.com/hirsel-lang/hirsel/releases/tag/(v[0-9A-Za-z.+-]+)'
)
MACOS_STANDALONE_TAG = 'v0.4.2-pre'
DRIVER = 'crates/hirsel-cli-args/src/lib.rs'
EXEMPT = r'<!-- doc-ref: (historical|planned|external) -->'
CODE_SPAN = re.compile(r'(?<!`)(`+)(?!`)(.+?)(?<!`)\1(?!`)(?:[ \t]*' + EXEMPT + r')?')
FENCE = re.compile(r'^\s*(`{3,}|~{3,})([^`~]*)$')
REPO_PATH = re.compile(r'(?:core|crates|docs|tools)/[^\s:#]+(?::\d+(?:-\d+)?)?(?:#[^\s]+)?$')
REPO_REF = re.compile(r'(?P<path>[^:#]+)(?::(?P<start>\d+)(?:-(?P<end>\d+))?)?(?:#(?P<anchor>\S+))?')
INLINE_LINK = re.compile(r'(?<!!)\[(?:[^\]\\]|\\.)*\]\(<?([^)\s>]+)>?(?:\s+"[^"]*")?\)')
LINK_DEFINITION = re.compile(r'^ {0,3}\[[^\]]+\]:\s*<?([^\s>]+)>?')
URL_SCHEME = re.compile(r'[a-zA-Z][a-zA-Z0-9+.-]*:')
LINE_FRAGMENT = re.compile(r'L(\d+)(?:-L(\d+))?')
ATX_HEADING = re.compile(r'^ {0,3}#{1,6}(?:[ \t]+(.*?))?(?:[ \t]+#+)?[ \t]*$')
HTML_ANCHOR = re.compile(r'<[a-zA-Z][^>]*?\s(?:id|name)\s*=\s*["\']([^"\']+)["\']')
NUMBERED_SLUG = re.compile(r'\d+-(.+)')
FLAG = re.compile(r'(?<![\w/-])--[a-zA-Z][\w-]*')
COMMAND = re.compile(r'^hirsel\s+([a-zA-Z][\w-]*)(?=\s|$)(?:\s+([a-zA-Z][\w-]*)(?=\s|$))?')
SHELL_SEPARATOR = re.compile(r'\s+(?:&&|\|\||[;|])\s+|\s+#.*$')


def cli_names(root):
    driver = root / DRIVER
    source = driver.read_text(encoding='utf-8')
    catalogue = source.split('\ncommands! {', 1)[1].split('\n}', 1)[0]
    commands = {}
    for name, usage in re.findall(r'^\s*"([\w -]+)", "((?:[^"\\]|\\.)*)"', catalogue, re.M):
        parent, _, child = name.partition(' ')
        children = commands.setdefault(parent, set())
        if child:
            children.add(child)
        elif match := re.match(r'[\w-]+ ([a-z][\w-]*)\b', usage):
            children.add(match[1])

    flag_source = driver.with_name('flags.rs').read_text(encoding='utf-8')
    options = flag_source.split('\nflags! {', 1)[1].split('\n}', 1)[0]
    flags = {
        flag
        for names in re.findall(r'^\s*\w+ \[([^\]]+)\]', options, re.M)
        for flag in FLAG.findall(names)
    }
    if not flags:
        raise ValueError('empty flag declarations')
    help_flag = source.split('\nconst HELP: Flag = Flag {', 1)[1].split('\n};', 1)[0]
    flags.update(FLAG.findall(help_flag))
    # Top-level switches such as --version are handled directly by parse().
    parser = driver.with_name('parsing.rs').read_text(encoding='utf-8')
    flags.update(re.findall(r'\bif name == "(--[\w-]+)"', parser))
    if not commands or not flags:
        raise ValueError('empty command or option catalogue')
    return commands, flags


def references(document):
    fence = None
    for line_no, line in enumerate(document.splitlines(), 1):
        marker = FENCE.fullmatch(line)
        info = marker[2].strip() if marker else ''
        if fence:
            delimiter, shell = fence
            if marker and not info and marker[1].startswith(delimiter):
                fence = None
            elif shell:
                for command in SHELL_SEPARATOR.split(line):
                    command = command.strip().removeprefix('$ ').lstrip()
                    if command.startswith('hirsel '):
                        yield line_no, command
        elif marker:
            fence = marker[1], info in ('', 'sh', 'bash', 'shell', 'console', 'text')
        else:
            for span in CODE_SPAN.finditer(line):
                if not span[3]:
                    yield line_no, span[2].strip()


def outside_fences(document):
    fence = None
    for line_no, line in enumerate(document.splitlines(), 1):
        marker = FENCE.fullmatch(line)
        if fence:
            if marker and not marker[2].strip() and marker[1].startswith(fence):
                fence = None
        elif marker:
            fence = marker[1]
        else:
            yield line_no, line


def heading_slug(text):
    text = re.sub(r'!?\[([^\]]*)\]\([^)]*\)', r'\1', text)
    text = re.sub(r'<[^>]+>', '', text).replace('`', '')
    return re.sub(r'[^\w\- ]', '', text.strip().lower()).replace(' ', '-')


@cache
def markdown_anchors(path):
    anchors = set()
    seen = {}
    for _, line in outside_fences(path.read_text(encoding='utf-8')):
        anchors.update(HTML_ANCHOR.findall(CODE_SPAN.sub('', line)))
        heading = ATX_HEADING.fullmatch(line)
        if heading:
            base = slug = heading_slug(heading[1] or '')
            while slug in seen:
                seen[base] += 1
                slug = f'{base}-{seen[base]}'
            seen[slug] = 0
            anchors.add(slug)
    return frozenset(anchors)


@cache
def line_count(path):
    return len(path.read_bytes().splitlines())


def relocation(root, target, anchor):
    """Name the anchor's new home only when exactly one candidate holds it."""
    renumbered = NUMBERED_SLUG.fullmatch(anchor)
    if renumbered:
        found = [a for a in markdown_anchors(target)
                 if (m := NUMBERED_SLUG.fullmatch(a)) and m[1] == renumbered[1]]
        if len(found) == 1:
            return f'{target.relative_to(root)}#{found[0]}'
    found = [doc for doc in sorted(target.parent.glob('*.md'))
             if doc != target and anchor in markdown_anchors(doc)]
    if len(found) == 1:
        return f'{found[0].relative_to(root)}#{anchor}'
    return None


def check_target(root, target, start=None, end=None, anchor=None):
    """Return the problem with a repository target, or None when it resolves."""
    shown = target.relative_to(root) if target.is_relative_to(root) else target
    if not target.is_relative_to(root) or not target.exists():
        return f'missing repo path {shown}'
    if start is not None:
        if not target.is_file():
            return f'line reference into directory {shown}'
        last = start if end is None else end
        if not 1 <= start <= last:
            return f'invalid line range {start}-{last} in {shown}'
        if last > line_count(target):
            return f'line {last} is past the end of {shown} ({line_count(target)} lines)'
    if anchor is not None:
        if not target.is_file() or target.suffix != '.md':
            return f'anchor #{anchor} needs a Markdown file, not {shown}'
        if anchor not in markdown_anchors(target):
            moved = relocation(root, target, anchor)
            hint = f' (now {moved}?)' if moved else ''
            return f'missing anchor #{anchor} in {shown}{hint}'
    return None


def markdown_links(document):
    for line_no, line in outside_fences(document):
        line = CODE_SPAN.sub('', line)
        for link in (*INLINE_LINK.finditer(line), LINK_DEFINITION.match(line)):
            if link and not URL_SCHEME.match(link[1]):
                yield line_no, link[1]


def reference_errors(root, doc, text):
    """Report each repository path span and relative Markdown link that does not resolve."""
    shown = doc.relative_to(root)
    for line, ref in references(text):
        if REPO_PATH.fullmatch(ref):
            parts = REPO_REF.fullmatch(ref)
            start, end = (int(n) if n else None for n in parts.group('start', 'end'))
            target = (root / parts['path']).resolve()
            if problem := check_target(root, target, start, end, parts['anchor']):
                yield f'{shown}:{line}: {problem}'
    for line, target in markdown_links(text):
        if problem := check_link(root, doc, target):
            yield f'{shown}:{line}: {problem}'


def check_link(root, doc, target):
    path, _, fragment = unquote(target).partition('#')
    resolved = doc if not path else ((root if path.startswith('/') else doc.parent) / path.lstrip('/')).resolve()
    if not fragment:
        return check_target(root, resolved)
    lines = LINE_FRAGMENT.fullmatch(fragment)
    if lines and resolved.suffix != '.md':
        start, end = lines.groups()
        return check_target(root, resolved, int(start), end and int(end))
    return check_target(root, resolved, anchor=fragment)


def release_tag_key(tag):
    match = RELEASE_NOTE_TAG.fullmatch(tag)
    if not match:
        return None
    major, minor, patch, pre = match.groups()
    return int(major), int(minor), int(patch), pre is None, pre or ''


def git_release_tags(root):
    if not (root / '.git').exists():
        return set()
    result = subprocess.run(
        ['git', 'tag', '-l', 'v*'],
        cwd=root,
        capture_output=True,
        text=True,
    )
    if result.returncode != 0:
        return set()
    return {line.strip() for line in result.stdout.splitlines() if line.strip()}


def latest_release_tag(root):
    releases_dir = root / 'docs/releases'
    candidates = {}
    for path in releases_dir.glob('v*.md'):
        key = release_tag_key(path.stem)
        if key is not None:
            candidates[path.stem] = key
    if not candidates:
        raise ValueError('docs/releases: no release note files found')
    git_tags = git_release_tags(root)
    published = {tag: key for tag, key in candidates.items() if tag in git_tags}
    pool = published or candidates
    return max(pool, key=pool.__getitem__)


def markdown_section(document, heading):
    marker = f'## {heading}\n'
    _, found, rest = document.partition(marker)
    if not found:
        return None
    return rest.partition('\n## ')[0]


def check_onboarding_release_versions(root):
    latest = latest_release_tag(root)
    canonical = (
        f'curl -fsSL https://github.com/hirsel-lang/hirsel/releases/download/{latest}/install.sh'
        f' | env HIRSEL_VERSION={latest} sh'
    )
    checked_docs = {}
    for rel_path, heading in ONBOARDING_INSTALL_SECTIONS:
        text = checked_docs.setdefault(rel_path, (root / rel_path).read_text(encoding='utf-8'))
        section = markdown_section(text, heading)
        if section is None:
            yield f'{rel_path}: missing section ## {heading}'
            continue
        if canonical not in section:
            yield f'{rel_path} (## {heading}): Linux install command must target {latest}'
        for tag in RELEASE_TAG_LINK.findall(section):
            if tag != latest and tag != MACOS_STANDALONE_TAG:
                yield f'{rel_path} (## {heading}): release tag link {tag} drifts from latest {latest}'
    for rel_path, text in checked_docs.items():
        for tag in INSTALL_DOWNLOAD_TAG.findall(text):
            if tag != latest:
                yield f'{rel_path}: installer URL tag {tag} drifts from latest {latest}'
        for tag in INSTALL_VERSION_PIN.findall(text):
            if tag != latest:
                yield f'{rel_path}: HIRSEL_VERSION={tag} drifts from latest {latest}'


def commands_gated_docs(root):
    registry = root / 'docs/gated-documents.txt'
    if not registry.is_file():
        return []
    found = []
    for line in registry.read_text(encoding='utf-8').splitlines():
        if not line.strip() or line.startswith('#'):
            continue
        path, _, rest = line.partition(' ')
        if path.startswith('rendered:') or rest.startswith('exempt:'):
            continue
        if 'commands' in rest.split():
            found.append(root / path)
    return found


def check_command_refs(root, doc, text, commands, flags):
    refs = list(references(text))
    # Positive control: every checked doc quotes code, so a doc with no
    # references means extraction (CODE_SPAN, FENCE) stopped matching.
    if not refs:
        yield f'{doc.relative_to(root)}: no code spans or shell commands extracted'
    for line, ref in refs:
        location = f'{doc.relative_to(root)}:{line}'
        if REPO_PATH.fullmatch(ref):
            continue

        command = COMMAND.match(ref)
        if command:
            name, child = command.groups()
            if name not in commands:
                yield f'{location}: unknown Hirsel command {name}'
            elif child and commands[name] and child not in commands[name]:
                yield f'{location}: unknown Hirsel command {name} {child}'
            elif name == 'help' and child and child not in commands:
                yield f'{location}: unknown Hirsel command {child}'
        if command or ref.startswith(('--', 'hirsel --')) or ref.split(' ', 1)[0] in commands:
            # A bare -- forwards the rest of the example to the program.
            arguments = re.split(r'(?<![\w/-])--(?=\s|$)|\s+#', ref, maxsplit=1)[0]
            for flag in FLAG.findall(arguments):
                if flag not in flags:
                    yield f'{location}: unknown Hirsel flag {flag}'


def check(root):
    yield from check_onboarding_release_versions(root)
    packing_terms = subprocess.run(
        ['git', 'grep', '--untracked', '-nIiE', '(^|[^[:alnum:]])workshops?([^[:alnum:]]|$)',
         '--', 'docs/spec', 'crates', 'tools/buck2'],
        cwd=root, capture_output=True, text=True)
    if packing_terms.returncode > 1:
        raise ValueError(packing_terms.stderr.strip())
    for hit in packing_terms.stdout.splitlines():
        yield f'{hit} (use the actual Packing grant or native entry name)'

    installer_source = (root / 'compiler/hirsel-guest-eval/package_report.hirsel').read_text(encoding='utf-8')
    installer = re.search(r'^const STANDALONE_INSTALLER: String = "([^"]+)"$', installer_source, re.M)
    building = (root / 'docs/building.md').read_text(encoding='utf-8')
    section = building.partition('## The installation\n')[2].partition('\n## ')[0]
    documented = re.search(r'with `(curl [^`]+)`', section)
    if not installer or not documented or installer[1] != documented[1]:
        yield 'docs/building.md: The installation command must match STANDALONE_INSTALLER'

    commands, flags = cli_names(root)
    ref_docs = set([*(root / name for name in DOCS), *(root / 'docs/spec').glob('*.md')])
    all_docs = sorted(ref_docs | set(commands_gated_docs(root)))
    for doc in all_docs:
        text = doc.read_text(encoding='utf-8')
        if doc in ref_docs:
            yield from reference_errors(root, doc, text)
        yield from check_command_refs(root, doc, text, commands, flags)


def main():
    try:
        errors = list(check(ROOT))
    except (IndexError, OSError, ValueError) as error:
        print(f'{DRIVER}: could not check documentation references ({error})', file=sys.stderr)
        return 1
    if errors:
        print('\n'.join(errors), file=sys.stderr)
    return bool(errors)


if __name__ == '__main__':
    sys.exit(main())
