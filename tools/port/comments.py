#!/usr/bin/env python3
"""Rewrite source comments in bulk without touching the code.

Usage:
  comments.py extract OUT.txt PATH...   list every comment that is still in Spanish
  comments.py apply IN.txt PATH...      replace them with the text in IN.txt
  comments.py check REV PATH...         code without comments identical to REV

One entry per line, `ID<TAB>text`. `¶` separates lines that must stay apart
(lists, tables, code). In IN.txt, `-` deletes the comment. A final
`Original: ...` is left out of the listing and put back when applying.
IDs are hashes of the text, so repeated comments appear once.
"""
import hashlib
import os
import re
import subprocess
import sys

SLASH = {'.rs', '.java', '.glsl', '.gradle', '.kt'}
HASH = {'.py', '.sh', '.toml', '.yml'}
SPANISH = re.compile(
    r"[áéíóúñ¿¡Ññ«»]|\b(de|la|el|los|las|que|con|para|una|un|del|por|se|sin|si|en|al|como|cada|lo|su|sus|y|o|"
    r"tabla|tarea|pantalla|ciclos|rutina|hijo|hijos|copia|resto|vuelta|inicio|bucle|igual|sonido|bala|"
    r"jugador|paleta|espera|cae|salto|posici|velocidad|muerte|borra|suelta|dibuja|registro|puntos|vida)\b", re.I)
ORIG = re.compile(r"(?:^|\s)((?:Original|Originales):\s.*)$", re.S)
WIDTH = 80


def scan(src, ext):
    """Yields (start, end) of each comment, skipping strings and chars."""
    i, n = 0, len(src)
    while i < n:
        c = src[i]
        if ext == '.rs' and c == 'r' and re.match(r'r#*"', src[i:i + 8]) and not (i and (src[i - 1].isalnum() or src[i - 1] == '_') and src[i - 1] != 'b'):
            h = re.match(r'r(#*)"', src[i:i + 8])[1]
            i = src.index('"' + h, i + 2 + len(h)) + 1 + len(h)
        elif c == '"':
            if ext in HASH and src.startswith('"""', i):
                i = src.index('"""', i + 3) + 3
                continue
            i += 1
            while i < n and src[i] != '"':
                i += 2 if src[i] == '\\' else 1
            i += 1
        elif c == "'":
            if ext in SLASH:
                m = re.match(r"'(\\u\{[0-9a-fA-F]+\}|\\x..|\\.|[^\\'\n])'", src[i:i + 14])
                i += len(m[0]) if m else 1
            elif src.startswith("'''", i):
                i = src.index("'''", i + 3) + 3
            else:
                i += 1
                while i < n and src[i] != "'":
                    i += 2 if src[i] == '\\' and ext != '.sh' else 1
                i += 1
        elif ext in SLASH and src.startswith('//', i):
            j = src.find('\n', i)
            j = n if j < 0 else j
            yield i, j
            i = j
        elif ext in SLASH and src.startswith('/*', i):
            j = src.index('*/', i) + 2
            yield i, j
            i = j
        elif ext in HASH and c == '#' and (i == 0 or src[i - 1] in ' \t\n;') and not src.startswith('#!', i):
            j = src.find('\n', i)
            j = n if j < 0 else j
            yield i, j
            i = j
        else:
            i += 1


MARK = re.compile(r'(//[/!]?|#)( ?)')


def structured(s):
    return bool(re.match(r'\s*([-*+] |\d+[.)] |\||```|#|>|={3}|-{3})', s)) or s.startswith('  ')


def blocks(src, ext):
    """Comments grouped in blocks: dicts with start, end, indent, mark, text, trailing."""
    out = []
    for a, b in scan(src, ext):
        ls = src.rfind('\n', 0, a) + 1
        lead = src[ls:a]
        own = lead.strip() == ''
        text = src[a:b]
        if text.startswith('/*'):
            out.append(dict(a=a, b=b, own=own, lead=lead, mark='/*', lines=text.split('\n')))
            continue
        m = MARK.match(text)
        mark, body = m[1], text[m.end():]
        p = out[-1] if out else None
        if own and p and p['own'] and p['mark'] == mark and p['lead'] == lead and src[p['b']:ls].strip(' \t') == '\n':
            p['b'] = b
            p['lines'].append(body)
        else:
            out.append(dict(a=a, b=b, own=own, lead=lead, mark=mark, lines=[body]))
    return out


def join(bl):
    """Block text: paragraphs in one line, `¶` where the break matters."""
    if bl['mark'] == '/*':
        ls = [re.sub(r'^\s*(/\*\*?|\*/|\*(?!/)) ?', '', l).replace('*/', '').rstrip() for l in bl['lines']]
        while ls and not ls[0]:
            ls.pop(0)
        while ls and not ls[-1]:
            ls.pop()
    else:
        ls = [l.rstrip() for l in bl['lines']]
    out, code, item = [], False, False
    for l in ls:
        if l.strip().startswith('```'):
            code = not code
            out.append(l)
            item = False
            continue
        if code or not l.strip() or l.lstrip().startswith(('|', '#')):
            out.append(l)
            item = False
        elif re.match(r'\s*([-*+]|\d+[.)]) ', l):
            out.append(l)
            item = True
        elif item and l.startswith('  '):
            out[-1] += ' ' + l.strip()
        elif l.startswith('  '):
            out.append(l)
            item = False
        elif out and out[-1].strip() and not item and not structured(out[-1]):
            out[-1] += ' ' + l.strip()
        else:
            out.append(l)
            item = False
    return '¶'.join(out)


def split(text):
    """(text to translate, `Original: ...` tail)."""
    if '¶' in text:
        head, _, last = text.rpartition('¶')
        m = ORIG.search(last)
        if m and not SPANISH.search(m[1].replace('Originales', '').replace('Original', '')):
            rest = last[:m.start()].strip()
            return (head + '¶' + rest if rest else head.rstrip('¶'), m[1])
        return text, ''
    m = ORIG.search(text)
    if m and not SPANISH.search(re.sub(r'`[^`]*`', '', m[1])[9:].replace(' y ', ' ')):
        return text[:m.start()].strip(), m[1]
    return text, ''


def key(t):
    return hashlib.md5(t.encode()).hexdigest()[:5]


def files(paths):
    r = subprocess.run(['git', 'ls-files', '-z', '--', *paths], capture_output=True, text=True, check=True).stdout
    for f in r.split('\0'):
        if os.path.splitext(f)[1] in SLASH | HASH and os.path.isfile(f):
            yield f


def wrap(text, width):
    out = []
    code = False
    for l in text.split('¶'):
        if l.strip().startswith('```'):
            code = not code
            out.append(l)
            continue
        if code or not l.strip() or l.lstrip().startswith(('|', '#')) or (l.startswith('  ') and not re.match(r'\s*([-*+]|\d+[.)]) ', l)):
            out.append(l)
            continue
        m = re.match(r'(\s*(?:[-*+]|\d+[.)]) )?', l)
        first = m[0] or ''
        cur, hang = first, ' ' * len(first)
        # Code spans are not broken.
        for w in re.findall(r'(?:`[^`]*`|\S)+', l[len(first):]):
            if cur.strip() and len(cur) + len(w) + (cur != first and cur != hang) > width and cur not in (first, hang):
                out.append(cur)
                cur = hang + w
            else:
                cur += w if cur in (first, hang) else ' ' + w
        out.append(cur)
    return out


def render(bl, text):
    ind, mark = bl['lead'], bl['mark']
    if not bl['own']:
        return (mark if mark != '/*' else '/*') + ' ' + text.replace('¶', ' ') + (' */' if mark == '/*' else '')
    ls = wrap(text, max(WIDTH - len(ind) - len(mark) - 1, 40))
    if mark == '/*':
        doc = bl['lines'][0].lstrip().startswith('/**')
        o = '/**' if doc else '/*'
        if len(ls) == 1:
            return f'{o} {ls[0]} */'
        return o + '\n' + '\n'.join((ind + ' * ' + l).rstrip() for l in ls) + '\n' + ind + ' */'
    return ('\n' + ind).join((mark + ' ' + l).rstrip() for l in ls)


def bare(src, ext):
    """The code without comments or blank lines, whitespace collapsed."""
    out, at = [], 0
    for a, b in scan(src, ext):
        out.append(src[at:a])
        at = b
    out.append(src[at:])
    t = ''.join(out)
    return '\n'.join(l.rstrip() for l in t.split('\n') if l.strip())


def pending(bl):
    t = join(bl)
    if t.startswith(('SAFETY', '!/')):
        return None
    head, tail = split(t)
    return (head, tail) if SPANISH.search(re.sub(r'`[^`]*`', '', head)) or (tail and 'Originales' in tail) else None


def main():
    mode, arg, paths = sys.argv[1], sys.argv[2], sys.argv[3:]
    if mode == 'extract':
        seen, n = set(), 0
        with open(arg, 'w') as o:
            for f in files(paths):
                src = open(f).read()
                new = []
                for bl in blocks(src, os.path.splitext(f)[1]):
                    p = pending(bl)
                    if p and key(p[0]) not in seen:
                        seen.add(key(p[0]))
                        new.append(f'{key(p[0])}\t{p[0]}\n')
                if new:
                    o.write(f'== {f}\n' + ''.join(new))
                    n += len(new)
        print(n, 'comments')
    elif mode == 'apply':
        new = {}
        for l in open(arg):
            if '\t' in l:
                k, t = l.rstrip('\n').split('\t', 1)
                new[k] = t
        used, left = set(), 0
        for f in files(paths):
            ext = os.path.splitext(f)[1]
            src = open(f).read()
            out, at = [], 0
            for bl in blocks(src, ext):
                p = pending(bl)
                if not p:
                    continue
                k = key(p[0])
                if k not in new:
                    left += 1
                    continue
                used.add(k)
                t = '' if new[k].strip() == '-' else new[k]
                tail = p[1].replace('Originales:', 'Original:')
                t = (t + ('¶' if '¶' in t else ' ') + tail).strip(' ¶') if tail else t
                a, b = bl['a'], bl['b']
                if t:
                    out += [src[at:a], render(bl, t)]
                    at = b
                elif bl['own']:
                    a -= len(bl['lead'])
                    b += src[b:b + 1] == '\n'
                    out.append(src[at:a])
                    at = b
                else:
                    out.append(src[at:a].rstrip(' \t'))
                    at = b
            res = ''.join(out) + src[at:]
            if res != src:
                assert bare(res, ext) == bare(src, ext), f
                open(f, 'w').write(res)
        print(len(used), 'texts used;', len(set(new) - used), 'unknown ids;', left, 'comments left')
        if set(new) - used:
            print(' '.join(sorted(set(new) - used))[:600])
    elif mode == 'check':
        bad = 0
        for f in files(paths):
            r = subprocess.run(['git', 'show', f'{arg}:{f}'], capture_output=True, text=True)
            if r.returncode == 0:
                ext = os.path.splitext(f)[1]
                if bare(r.stdout, ext) != bare(open(f).read(), ext):
                    bad += 1
                    print('code differs:', f)
        print(bad, 'files with different code')


if __name__ == '__main__':
    main()
