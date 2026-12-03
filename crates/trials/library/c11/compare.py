"""c11: Mixxx .ksy walk (mx_dump.exe) against rekordcrate 0.3.0 (rc_bench.exe) on the real fixtures that ship
with rekordcrate (data/): field-by-field agreement on PDB rows and ANLZ sections, crashes, hangs and speed.
Run: python compare.py [out.json]
"""
import glob, json, os, re, subprocess, sys, time, random, shutil

HERE = os.path.dirname(os.path.abspath(__file__))
RC = os.path.join(HERE, 'rc_bench', 'target', 'release', 'rc_bench.exe')
MX = os.path.join(HERE, 'mx_bench', 'mx_dump.exe')
DATA = glob.glob(os.path.expanduser('~/.cargo/registry/src/*/rekordcrate-0.3.0/data'))[0]
TIMEOUT = 20


def run(exe, kind, path, n=0):
    cmd = [exe, kind, path] + ([str(n)] if n else [])
    t0 = time.time()
    try:
        p = subprocess.run(cmd, capture_output=True, timeout=TIMEOUT * (3 if n else 1))
    except subprocess.TimeoutExpired:
        return {'status': 'hang', 'out': '', 'time': time.time() - t0}
    out = p.stdout.decode('utf-8', 'replace')
    status = 'ok' if p.returncode == 0 else ('error' if p.returncode == 2 else f'crash({p.returncode & 0xffffffff:#x})')
    return {'status': status, 'out': out, 'time': time.time() - t0}


def unesc(s):
    s = re.sub(r'\\u\{([0-9a-fA-F]+)\}', lambda m: chr(int(m.group(1), 16)), s)
    return s.replace('\\"', '"').replace("\\'", "'").replace('\\n', '\n').replace('\\t', '\t').replace('\\r', '\r').replace('\\\\', '\\')


def unesc_mx(s):
    return re.sub(r'\\(.)', lambda m: {'n': '\n', 't': '\t', 'r': '\r', '\\': '\\'}.get(m.group(1), m.group(1)), s)


def num(row, name):
    m = re.search(r'\b' + name + r': (?:\w+\()?(-?\d+)', row)
    return int(m.group(1)) if m else None


def txt(row, name):
    m = re.search(r'\b' + name + r': (?:DeviceSQLString\()?"((?:[^"\\]|\\.)*)"', row)
    return unesc(m.group(1)) if m else None


def rc_pdb(out):
    d = {'tracks': {}, 'artists': {}, 'albums': {}, 'genres': {}, 'keys': {}, 'tree': {}, 'entries': []}
    for line in out.splitlines():
        if not line.startswith('ROW '):
            continue
        kind = line.split(' ', 2)[1]
        if kind == 'Tracks':
            t = (num(line, 'id'), txt(line, 'title'), num(line, 'artist_id'), num(line, 'album_id'), num(line, 'genre_id'), num(line, 'key_id'), num(line, 'tempo'),
                 num(line, 'duration'), num(line, 'rating'), num(line, 'bitrate'), txt(line, 'comment'), txt(line, 'file_path'), txt(line, 'analyze_path'))
            d['tracks'][t[0]] = t
        elif kind in ('Artists', 'Albums', 'Genres', 'Keys'):
            key = {'Artists': 'artists', 'Albums': 'albums', 'Genres': 'genres', 'Keys': 'keys'}[kind]
            d[key][num(line, 'id')] = txt(line, 'name')
        elif kind == 'PlaylistTree':
            d['tree'][num(line, 'id')] = (num(line, 'parent_id'), num(line, 'sort_order'), txt(line, 'name'))
        elif kind == 'PlaylistEntries':
            d['entries'].append((num(line, 'playlist_id'), num(line, 'entry_index'), num(line, 'track_id')))
    return d


def mx_pdb(out):
    d = {'tracks': {}, 'artists': {}, 'albums': {}, 'genres': {}, 'keys': {}, 'tree': {}, 'entries': []}
    for line in out.splitlines():
        f = line.split('\t')
        if f[0] == 'TRACK' and len(f) >= 14:
            kv = {x.split('=', 1)[0]: x.split('=', 1)[1] for x in f[3:] if '=' in x}
            t = (int(f[1]), unesc_mx(f[2]), int(kv['artist']), int(kv['album']), int(kv['genre']), int(kv['key']), int(kv['tempo']), int(kv['duration']), int(kv['rating']),
                 int(kv['bitrate']), unesc_mx(kv['comment']), unesc_mx(kv['path']), unesc_mx(kv['anlz']))
            d['tracks'][t[0]] = t
        elif f[0] in ('ARTIST', 'ALBUM', 'GENRE', 'KEY') and len(f) >= 3:
            d[{'ARTIST': 'artists', 'ALBUM': 'albums', 'GENRE': 'genres', 'KEY': 'keys'}[f[0]]][int(f[1])] = unesc_mx(f[2])
        elif f[0] == 'PLTREE' and len(f) >= 6:
            d['tree'][int(f[1])] = (int(f[2].split('=')[1]), int(f[3].split('=')[1]), unesc_mx(f[5]))
        elif f[0] == 'PLENTRY' and len(f) >= 4:
            d['entries'].append((int(f[1]), int(f[2]), int(f[3])))
    return d


FIELDS = ['id', 'title', 'artist_id', 'album_id', 'genre_id', 'key_id', 'tempo', 'duration', 'rating', 'bitrate', 'comment', 'file_path', 'analyze_path']


def compare_pdb(rc, mx):
    r = {'tracks_rc': len(rc['tracks']), 'tracks_mx': len(mx['tracks']), 'field_mismatch': {}, 'tracks_compared': 0}
    for tid, t in rc['tracks'].items():
        if tid not in mx['tracks']:
            r.setdefault('missing_in_mx', []).append(tid)
            continue
        r['tracks_compared'] += 1
        for i, fn in enumerate(FIELDS):
            if t[i] != mx['tracks'][tid][i]:
                r['field_mismatch'].setdefault(fn, []).append((tid, t[i], mx['tracks'][tid][i]))
    r['missing_in_rc'] = [t for t in mx['tracks'] if t not in rc['tracks']]
    for k in ('artists', 'albums', 'genres', 'keys', 'tree'):
        a, b = rc[k], mx[k]
        r[k] = {'rc': len(a), 'mx': len(b), 'differ': [(i, a.get(i), b.get(i)) for i in sorted(set(a) | set(b)) if a.get(i) != b.get(i)][:5]}
    ea, eb = rc['entries'], mx['entries']
    r['entries'] = {'rc': len(ea), 'mx': len(eb), 'set_equal': sorted(ea) == sorted(eb), 'rc_unique': len(set(ea)), 'mx_unique': len(set(eb)),
                    'only_in_mx': len(set(eb) - set(ea)), 'only_in_rc': len(set(ea) - set(eb))}
    return r


def rc_anlz(out):
    beats, cues, paths, err = [], [], [], None
    for line in out.splitlines():
        if line.startswith('ERROR'):
            err = line
        if not line.startswith('SEC '):
            continue
        if line.startswith('SEC BeatGrid'):
            beats += [(int(a), int(b), int(c)) for a, b, c in re.findall(r'Beat \{ beat_number: (\d+), tempo: (\d+), time: (\d+) \}', line)]
        elif line.startswith('SEC CueList'):
            lt = re.search(r'list_type: (\w+)', line).group(1)
            for c in re.findall(r'Cue \{.*?\}\s*(?=,\s*Cue \{|\])', line):
                pass
            for m in re.finditer(r'hot_cue: (\d+), status: (\d+).*?cue_type: (\w+),.*?time: (\d+), loop_time: (\d+)', line):
                cues.append(('CUE', 0 if lt == 'MemoryCues' else 1, {'Point': 1, 'Loop': 2}.get(m.group(3), -1), int(m.group(1)), int(m.group(4)), int(m.group(5))))
        elif line.startswith('SEC ExtendedCueList'):
            lt = re.search(r'list_type: (\w+)', line).group(1)
            for m in re.finditer(r'hot_cue: (\d+).*?cue_type: (\w+),.*?time: (\d+), loop_time: (\d+)', line):
                cues.append(('CUE2', 0 if lt == 'MemoryCues' else 1, {'Point': 1, 'Loop': 2}.get(m.group(2), -1), int(m.group(1)), int(m.group(3)), int(m.group(4))))
        elif line.startswith('SEC Path'):
            m = re.search(r'path: "((?:[^"\\]|\\.)*)"', line)
            if m:
                paths.append(unesc(m.group(1)))
    return {'beats': beats, 'cues': cues, 'paths': paths, 'err': err}


def mx_anlz(out):
    beats, cues, paths, err = [], [], [], None
    for line in out.splitlines():
        f = line.split('\t')
        if f[0] == 'ERROR':
            err = line
        elif f[0] == 'BEAT':
            beats.append((int(f[1]), int(f[2]), int(f[3])))
        elif f[0] in ('CUE', 'CUE2'):
            kv = {x.split('=')[0]: int(x.split('=')[1]) for x in f[1:]}
            cues.append((f[0], kv['list'], kv['type'], kv['hot'], kv['time'], kv['loop']))
        elif f[0] == 'PATH':
            paths.append(f[1])
    return {'beats': beats, 'cues': cues, 'paths': paths, 'err': err}


def fuzz(path, kind, n, seed):
    rnd = random.Random(seed)
    raw = open(path, 'rb').read()
    res = {'rc': {'ok': 0, 'error': 0, 'hang': 0, 'crash': 0}, 'mx': {'ok': 0, 'error': 0, 'hang': 0, 'crash': 0}}
    tmp = os.path.join(HERE, '_fuzz.bin')
    for i in range(n):
        b = bytearray(raw)
        mode = i % 4
        if mode == 0:  # flip random bytes
            for _ in range(rnd.randint(1, 20)):
                b[rnd.randrange(len(b))] = rnd.randrange(256)
        elif mode == 1:  # truncate
            b = b[:rnd.randrange(16, len(b))]
        elif mode == 2:  # zero a block
            a = rnd.randrange(len(b)); b[a:a + rnd.choice([64, 512, 4096])] = bytes(min(len(b) - a, rnd.choice([64, 512, 4096])))
        else:  # random 32-bit values over the header region
            for _ in range(8):
                a = rnd.randrange(min(len(b) - 4, 4096)); b[a:a + 4] = rnd.getrandbits(32).to_bytes(4, 'little')
        open(tmp, 'wb').write(bytes(b))
        for tag, exe in (('rc', RC), ('mx', MX)):
            s = run(exe, kind, tmp)['status']
            res[tag]['ok' if s == 'ok' else 'error' if s == 'error' else 'hang' if s == 'hang' else 'crash'] += 1
    if os.path.exists(tmp):
        os.remove(tmp)
    return res


def main():
    out_path = sys.argv[1] if len(sys.argv) > 1 else os.path.join(HERE, 'c11_results.json')
    R = {'pdb': {}, 'anlz': {}, 'speed': {}, 'fuzz': {}}
    pdbs = sorted(glob.glob(DATA + '/**/*.pdb', recursive=True))
    for p in pdbs:
        name = os.path.relpath(p, DATA).replace('\\', '/')
        a, b = run(RC, 'pdb', p), run(MX, 'pdb', p)
        e = {'rc_status': a['status'], 'mx_status': b['status'], 'size': os.path.getsize(p)}
        if a['status'] == 'ok' and b['status'] == 'ok':
            e['compare'] = compare_pdb(rc_pdb(a['out']), mx_pdb(b['out']))
        R['pdb'][name] = e
    anlz = sorted(glob.glob(DATA + '/**/ANLZ*', recursive=True))
    agg = {'files': 0, 'rc_fail': 0, 'mx_fail': 0, 'beats_equal': 0, 'cues_equal': 0, 'paths_equal': 0, 'diff_examples': []}
    for p in anlz:
        a, b = run(RC, 'anlz', p), run(MX, 'anlz', p)
        agg['files'] += 1
        if a['status'] != 'ok':
            agg['rc_fail'] += 1
            agg.setdefault('rc_fail_examples', []).append((os.path.relpath(p, DATA).replace('\\', '/'), a['out'][:200]))
        if b['status'] != 'ok':
            agg['mx_fail'] += 1
            agg.setdefault('mx_fail_examples', []).append((os.path.relpath(p, DATA).replace('\\', '/'), b['out'][:200]))
        if a['status'] == 'ok' and b['status'] == 'ok':
            x, y = rc_anlz(a['out']), mx_anlz(b['out'])
            agg['beats_equal'] += x['beats'] == y['beats']
            agg['cues_equal'] += sorted(x['cues']) == sorted(y['cues'])
            agg['paths_equal'] += x['paths'] == y['paths']
            if x['beats'] != y['beats'] or sorted(x['cues']) != sorted(y['cues']) or x['paths'] != y['paths']:
                agg['diff_examples'].append({'file': os.path.relpath(p, DATA).replace('\\', '/'), 'beats': (len(x['beats']), len(y['beats'])), 'cues': (len(x['cues']), len(y['cues'])),
                                             'rc_cues': x['cues'][:3], 'mx_cues': y['cues'][:3], 'paths': (x['paths'][:1], y['paths'][:1])})
    R['anlz'] = agg
    big = DATA + '/pdb/num_rows/export.pdb'
    small = DATA + '/complete_export/demo_tracks/PIONEER/rekordbox/export.pdb'
    dat = DATA + '/complete_export/demo_tracks/PIONEER/USBANLZ/P016/0000875E/ANLZ0000.DAT'
    ext = DATA + '/complete_export/demo_tracks/PIONEER/USBANLZ/P016/0000875E/ANLZ0000.EXT'
    for label, kind, path, n in (('pdb 2.9 MB (3886 tracks)', 'pdb', big, 20), ('pdb 172 KB (2 tracks)', 'pdb', small, 500), ('anlz .DAT', 'anlz', dat, 500), ('anlz .EXT', 'anlz', ext, 200)):
        R['speed'][label] = {'size': os.path.getsize(path), 'rc_s_per_parse': float(re.search(r'ok ([\d.]+) s', run(RC, kind, path, n)['out']).group(1)),
                             'mx_s_per_parse': float(re.search(r'ok ([\d.]+) s', run(MX, kind, path, n)['out']).group(1))}
    R['fuzz'] = {'pdb small x40': fuzz(small, 'pdb', 40, 1), 'pdb big x20': fuzz(big, 'pdb', 20, 2), 'anlz .DAT x40': fuzz(dat, 'anlz', 40, 3), 'anlz .EXT x40': fuzz(ext, 'anlz', 40, 4)}
    json.dump(R, open(out_path, 'w'), indent=1, default=str)
    print(json.dumps(R, indent=1, default=str)[:12000])


if __name__ == '__main__':
    main()
