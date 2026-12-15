"""LuaR experimental single-document stdio LSP (Python 3 standard library)."""
import json
import pathlib
import re
import subprocess
import sys
import tempfile
from urllib.parse import urlparse
from urllib.request import url2pathname

BIN = sys.argv[1]
IN, OUT = sys.stdin.buffer, sys.stdout.buffer
DOCS = {}
KEYS = 'local constant fn end if elseif else then while do for in break continue return struct enum match from import true false and or not mut'.split()
BUILTINS = 'print assert panic i8 i16 i32 i64 i128 isize u8 u16 u32 u64 u128 usize f32 f64 bool char string void Optional Result'.split()
TOKEN = re.compile(r'--[^\r\n]*|"(?:[^"\\\r\n]|\\.)*"|\'(?:[^\'\\\r\n]|\\.)*\'|[A-Za-z_][A-Za-z0-9_]*|[0-9]+(?:\.[0-9]+)?')
ID = re.compile(r'[A-Za-z_][A-Za-z0-9_]*\Z')
TYPES = ['keyword', 'string', 'number', 'comment', 'variable', 'function', 'type']


def send(data):
    s = json.dumps(dict(jsonrpc='2.0', **data), ensure_ascii=False).encode()
    OUT.write(f'Content-Length: {len(s)}\r\n\r\n'.encode() + s)
    OUT.flush()


def u16(s):
    return len(s.encode('utf-16-le')) // 2


def lines(text):
    return text.split('\n')


def span(row, start, end, line):
    return {'start': {'line': line, 'character': u16(row[:start])},
            'end': {'line': line, 'character': u16(row[:end])}}


def tokens(text):
    for i, row in enumerate(lines(text)):
        for t in TOKEN.finditer(row):
            yield i, row, t


def declarations(text):
    # Mask strings and comments so they cannot introduce declarations.
    for i, row in enumerate(lines(text)):
        mask = TOKEN.sub(lambda m: ' ' * len(m[0]) if m[0][0] in '\"\'' or m[0].startswith('--') else m[0], row)
        pattern = (r'\b(local\s+function|fn|struct|enum|local(?:\s+constant)?)'
                   r'\s+([A-Za-z_][A-Za-z0-9_]*)')
        for m in re.finditer(pattern, mask):
            kind = 'fn' if m[1].split() == ['local', 'function'] else m[1]
            yield m[2], kind, row.strip(), span(row, m.start(2), m.end(2), i)


def find_symbol(text, pos):
    for i, row, t in tokens(text):
        if i == pos['line'] and u16(row[:t.start()]) <= pos['character'] < u16(row[:t.end()]) and ID.fullmatch(t[0]):
            return t[0]
    return None


def filepath(uri):
    p = urlparse(uri)
    if p.scheme != 'file' or p.netloc not in ('', 'localhost'):
        raise ValueError('only local file documents are supported')
    return pathlib.Path(url2pathname(p.path))


def call_tool(command, uri, text, fmt=False):
    path = filepath(uri)
    # Close before the child opens it (Windows also requires this). Keep the
    # temporary file alongside the real path for sibling import resolution.
    with tempfile.NamedTemporaryFile(dir=path.parent, prefix='.luar-lsp-', suffix='.luar', delete=False) as f:
        name = f.name
        try:
            f.write(text.encode('utf-8'))
            f.close()
            r = subprocess.run([BIN, command, name], capture_output=True,
                               encoding='utf-8', errors='replace', timeout=12)
            return r, name, pathlib.Path(name).read_text('utf-8') if fmt and r.returncode == 0 else None
        finally:
            f.close()
            pathlib.Path(name).unlink(missing_ok=True)


def diagnose(uri, version):
    text = DOCS[uri]
    try:
        r, name, _ = call_tool('check', uri, text)
        ds = []
        rx = re.compile(r'^' + re.escape(name) +
                        r':(\d+):(\d+): (error[^:\n]*|warning[^:\n]*): ([^\n]*)'
                        r'(?:\n  \|\n[^\n]*\n  \|[ \t]*\^(~*))?', re.MULTILINE)
        rows = lines(text)
        for m in rx.finditer(r.stderr):
            i = min(len(rows) - 1, max(0, int(m[1]) - 1))
            row = rows[i]
            j = min(len(row), max(0, int(m[2]) - 1))
            width = 1 + len(m[5] or '')
            ds.append(dict(range=span(row, j, min(len(row), j + width), i), severity=1 if m[3].startswith('error') else 2, source='luar', message=f'{m[3]}: {m[4]}'))
        if r.returncode and not ds:
            ds.append(dict(range=span('', 0, 0, 0), severity=1, source='luar', message=r.stderr.replace(name, str(filepath(uri)))[:1500]))
    except (OSError, ValueError, subprocess.SubprocessError) as e:
        ds = [dict(range=span('', 0, 0, 0), severity=2, source='luar', message=f'Could not check source: {e}')]
    send(dict(method='textDocument/publishDiagnostics', params=dict(uri=uri, version=version, diagnostics=ds)))


def request(method, p):
    if method == 'initialize':
        return dict(capabilities=dict(textDocumentSync=1, completionProvider={}, definitionProvider=True, hoverProvider=True, documentFormattingProvider=True, semanticTokensProvider=dict(legend=dict(tokenTypes=TYPES, tokenModifiers=[]), full=True)), serverInfo=dict(name='LuaR LSP', version='0.1.0'))
    if method == 'shutdown':
        return None
    uri = p['textDocument']['uri']
    text = DOCS.get(uri)
    if text is None:
        text = filepath(uri).read_text('utf-8')
    decls = list(declarations(text))
    if method == 'textDocument/completion':
        return [dict(label=x) for x in sorted(set(KEYS + BUILTINS + [n for n, _, _, _ in decls]))]
    if method == 'textDocument/semanticTokens/full':
        data, last_line, last_col = [], 0, 0
        known = {n: kind for n, kind, _, _ in decls}
        for i, row, tok in tokens(text):
            s = tok[0]
            typ = 3 if s.startswith('--') else 1 if s[0] in '\"\'' else 2 if s[0].isdigit() else 0 if s in KEYS else 5 if known.get(s) == 'fn' else 6 if known.get(s) in ('struct', 'enum') else 4
            col = u16(row[:tok.start()])
            data.extend((i-last_line, col-last_col if i == last_line else col, u16(s), typ, 0))
            last_line, last_col = i, col
        return dict(data=data)
    if method == 'textDocument/formatting':
        r, _, formatted = call_tool('fmt', uri, text, fmt=True)
        rows = lines(text)
        if r.returncode != 0 or formatted == text:
            return []
        return [dict(range={'start': {'line': 0, 'character': 0}, 'end': {'line': len(rows)-1, 'character': u16(rows[-1])}}, newText=formatted)]
    if method in ('textDocument/definition', 'textDocument/hover'):
        matches = [d for d in decls if d[0] == find_symbol(text, p['position'])]
        if len(matches) != 1:
            return None
        _, _, declaration, where = matches[0]
        if method.endswith('definition'):
            return dict(uri=uri, range=where)
        return dict(contents=dict(kind='plaintext', value=declaration))
    raise NotImplementedError(method)


def serve():
    shutting = False
    while (first := IN.readline()):
        headers = {}
        while first not in (b'\r\n', b'\n', b''):
            k, _, v = first.partition(b':')
            headers[k.lower()] = v.strip()
            first = IN.readline()
        try:
            count = int(headers[b'content-length'])
            if not 0 < count <= 8 * 1024 * 1024:
                return 1
            msg = json.loads(IN.read(count))
            method, p = msg.get('method'), msg.get('params') or {}
            if method == 'exit':
                return int(not shutting)
            if 'id' in msg:
                try:
                    result = request(method, p)
                    shutting |= method == 'shutdown'
                    send(dict(id=msg['id'], result=result))
                except NotImplementedError:
                    send(dict(id=msg['id'], error=dict(code=-32601, message='Method not found')))
                except (OSError, ValueError, KeyError, subprocess.SubprocessError) as e:
                    send(dict(id=msg['id'], error=dict(code=-32602, message=str(e))))
            elif method in ('textDocument/didOpen', 'textDocument/didChange'):
                doc = p['textDocument']
                uri = doc['uri']
                DOCS[uri] = doc['text'] if method.endswith('didOpen') else p['contentChanges'][-1]['text']
                diagnose(uri, doc.get('version'))
            elif method == 'textDocument/didClose':
                uri = p['textDocument']['uri']
                DOCS.pop(uri, None)
                send(dict(method='textDocument/publishDiagnostics', params=dict(uri=uri, diagnostics=[])))
        except (KeyError, ValueError, IndexError):
            continue
    return 0


sys.exit(serve())
