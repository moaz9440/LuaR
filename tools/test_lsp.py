import json
import pathlib
import subprocess
import sys

bin_path, directory = sys.argv[1:]
uri = (pathlib.Path(directory) / 'lsp.luar').as_uri()
doc = dict(uri=uri)
text = 'local name = "é"\nif true then\nprint(name)\nend\n'

def msg(method, params=None, id=None):
    data = dict(jsonrpc='2.0', method=method, params=params or {})
    if id is not None:
        data['id'] = id
    raw = json.dumps(data).encode()
    return f'Content-Length: {len(raw)}\r\n\r\n'.encode()+raw

position = dict(textDocument=doc, position=dict(line=2, character=7))
wire = b''.join([
    msg('initialize', {}, 1), msg('initialized'),
    msg('textDocument/didOpen', dict(textDocument=dict(uri=uri, text=text, version=1))),
    msg('textDocument/completion', dict(textDocument=doc), 2),
    msg('textDocument/definition', position, 3), msg('textDocument/hover', position, 4),
    msg('textDocument/formatting', dict(textDocument=doc), 5),
    msg('textDocument/semanticTokens/full', dict(textDocument=doc), 6),
    msg('textDocument/didChange', dict(textDocument=dict(uri=uri, version=2), contentChanges=[dict(text='local x = 0\nx = "s"\n')])),
    msg('textDocument/didChange', dict(textDocument=dict(uri=uri, version=3), contentChanges=[dict(text='local a = ;\nlocal b : = 3\n')])),
    msg('textDocument/didChange', dict(textDocument=dict(uri=uri, version=4), contentChanges=[dict(text='local function broken()\n    print("🦀", absent)\nend\n')])),
    msg('shutdown', {}, 7), msg('exit')])
r = subprocess.run([bin_path, 'lsp'], input=wire, capture_output=True, timeout=40, check=True)
responses, diagnostics = {}, []
body = r.stdout
while body:
    header, body = body.split(b'\r\n\r\n', 1)
    size = int(header.split(b':', 1)[1])
    reply, body = json.loads(body[:size]), body[size:]
    if 'id' in reply:
        responses[reply['id']] = reply['result']
    else:
        diagnostics.append(reply['params']['diagnostics'])
assert responses[1]['capabilities']['textDocumentSync'] == 1
assert {'label': 'name'} in responses[2]
assert responses[3]['range']['start']['line'] == 0
assert responses[4]['contents']['value'].startswith('local name')
assert '    print(name)' in responses[5][0]['newText']
assert responses[6]['data'] and len(responses[6]['data']) % 5 == 0
assert responses[7] is None
assert len(diagnostics) == 4 and diagnostics[0] == [] and 'mismatched types' in diagnostics[1][0]['message']
assert len(diagnostics[2]) == 2 and diagnostics[2][1]['range']['start']['line'] == 1
assert diagnostics[3][0]['range'] == {'start': {'line': 1, 'character': 16}, 'end': {'line': 1, 'character': 22}}, diagnostics[3]
local_fn = 'local function answer() -> i32\nreturn 42\nend\nprint(answer())\n'
extra_wire = b''.join([msg('initialize', {}, 1),
    msg('textDocument/didOpen', dict(textDocument=dict(uri=uri, text=local_fn, version=1))),
    msg('textDocument/completion', dict(textDocument=doc), 2),
    msg('textDocument/formatting', dict(textDocument=doc), 3), msg('shutdown', {}, 4), msg('exit')])
extra = subprocess.run([bin_path, 'lsp'], input=extra_wire, capture_output=True, timeout=40, check=True).stdout
assert b'"label": "answer"' in extra and b'    return 42' in extra
assert not list(pathlib.Path(directory).glob('.luar-lsp-*'))
print('PASS LSP initialize, diagnostics, completion, definition, hover, formatting, and semantic tokens')
