"""HV-084 stems speed trial (mini PC; no downloads; MUSDB-7 and NI demo test copies only).
Each config runs the bench build's separation child on the speed song with HARVESTA_BENCH_* set,
in a store of its own (no cached stems), timed. Quality: the stems vs the baseline's (SDR); configs
that change the maths also run the 50 MUSDB-7 clips against their true stems."""
import subprocess, os, sys, time, json, glob, shutil
import numpy as np

EXE = r'C:\Claude\ArtCraft\Harvesta-bench\app\target-bench\release\harvesta.exe'
MODELS = os.path.expandvars(r'%APPDATA%\Harvesta\models')
ROOT = r'C:\HvCapture\bench'
SONG = r'C:\HvCapture\stems-tk\songs\Bumpin Flava - Bumpy.mp3'
MUSDB = r'C:\HvCapture\musdb7'
SR = 44100
NAMES = ['drums', 'bass', 'other', 'vocals']
OUT = os.path.join(ROOT, 'results.jsonl')

def dec(path, stream=None):
    cmd = ['ffmpeg', '-v', 'error', '-i', path] + (['-map', f'0:a:{stream}'] if stream is not None else []) + ['-f', 'f32le', '-ac', '2', '-ar', str(SR), '-']
    return np.frombuffer(subprocess.run(cmd, capture_output=True, check=True).stdout, dtype=np.float32).reshape(-1, 2).astype(np.float64)

def sdr(r, e):
    n = min(len(r), len(e)); r, e = r[:n], e[:n]
    return 10 * np.log10((np.sum(r ** 2) + 1e-12) / (np.sum((r - e) ** 2) + 1e-12))

def seconds(path):
    out = subprocess.run(['ffprobe', '-v', 'error', '-show_entries', 'format=duration', '-of', 'csv=p=0', path], capture_output=True, text=True).stdout
    return float(out.strip())

def separate(song, env, store):
    e = dict(os.environ); e.update(env)
    t0 = time.time()
    p = subprocess.Popen([EXE, '--separate', song, 'standard', MODELS, store], stdin=subprocess.PIPE, stdout=subprocess.PIPE, stderr=subprocess.STDOUT, text=True, env=e)
    last = ''
    for line in p.stdout:
        if not line.startswith('progress'):
            last = line.strip()
    rc = p.wait()
    return time.time() - t0, rc, last

def stems_of(last):
    d = last[5:] if last.startswith('done ') else None
    return [dec(os.path.join(d, f'{n}.flac')) for n in NAMES] if d else None

def run(name, env, musdb=False):
    store = os.path.join(ROOT, 'store', name)
    shutil.rmtree(store, ignore_errors=True)
    os.makedirs(store)
    took, rc, last = separate(SONG, env, store)
    r = {'name': name, 'env': env, 'seconds': round(took, 2), 'x_realtime': round(seconds(SONG) / took, 3), 'rc': rc}
    st = stems_of(last)
    base = os.path.join(ROOT, 'baseline_stems.npy')
    if st is not None:
        if not os.path.exists(base):
            np.save(base, np.stack(st))
        else:
            b = np.load(base)
            r['sdr_vs_baseline'] = [round(sdr(b[k], st[k]), 2) for k in range(4)]
    if musdb:
        rows = []
        mstore = os.path.join(ROOT, 'store', name + '-musdb')
        shutil.rmtree(mstore, ignore_errors=True)
        os.makedirs(mstore)
        for c in sorted(glob.glob(os.path.join(MUSDB, 'data', 'test', '*.stem.mp4'))):
            wav = os.path.join(MUSDB, 'wav', os.path.basename(c)[:-9] + '.wav')
            _, rc2, last2 = separate(wav, env, mstore)
            est = stems_of(last2)
            if est is None:
                continue
            rows.append([sdr(dec(c, i + 1), est[i]) for i in range(4)])
        med = np.median(np.array(rows), axis=0)
        r['musdb_median'] = [round(x, 3) for x in med]
        r['musdb_mean_of_medians'] = round(float(np.mean(med)), 3)
        shutil.rmtree(mstore, ignore_errors=True)
    shutil.rmtree(store, ignore_errors=True)
    with open(OUT, 'a') as f:
        f.write(json.dumps(r) + '\n')
    print(json.dumps(r), flush=True)
    return r

if __name__ == '__main__':
    N = 'normal'
    base = {'HARVESTA_BENCH_PRIORITY': N, 'HARVESTA_BENCH_ECOQOS': 'off'}
    plan = []
    # 0 the app's own setting (14 threads, below normal), three times: the noise
    for k in range(3):
        plan.append((f'app-default-{k}', {'HARVESTA_BENCH_PRIORITY': 'below'}, k == 0))
    # 1 priority and EcoQoS
    plan += [('prio-normal-eco-off', dict(base), False), ('prio-below-eco-off', {'HARVESTA_BENCH_PRIORITY': 'below', 'HARVESTA_BENCH_ECOQOS': 'off'}, False),
             ('prio-below-eco-on', {'HARVESTA_BENCH_PRIORITY': 'below', 'HARVESTA_BENCH_ECOQOS': 'on'}, False), ('prio-normal-eco-on', {'HARVESTA_BENCH_PRIORITY': N, 'HARVESTA_BENCH_ECOQOS': 'on'}, False)]
    # 2 intra-op threads, inter-op, spinning
    for t in [16, 12, 8, 6, 4, 2, 1]:
        plan.append((f'threads-{t}', dict(base, HARVESTA_BENCH_THREADS=str(t)), False))
    plan += [('inter-2', dict(base, HARVESTA_BENCH_INTER='2'), False), ('inter-4', dict(base, HARVESTA_BENCH_INTER='4', HARVESTA_BENCH_THREADS='12'), False),
             ('spin-off', dict(base, HARVESTA_BENCH_SPIN='0'), False)]
    # 3 overlap (changes the result: MUSDB too)
    for o in ['0.15', '0.1', '0.0']:
        plan.append((f'overlap-{o}', dict(base, HARVESTA_BENCH_OVERLAP=o), True))
    # 4 cores: physical cores only (one thread each), and fewer cores (the Carbon has 4 fast ones)
    plan += [('cores-8phys', dict(base, HARVESTA_BENCH_AFFINITY='5555', HARVESTA_BENCH_THREADS='8'), False),
             ('cores-4phys', dict(base, HARVESTA_BENCH_AFFINITY='55', HARVESTA_BENCH_THREADS='4'), False),
             ('cores-4smt', dict(base, HARVESTA_BENCH_AFFINITY='FF', HARVESTA_BENCH_THREADS='8'), False),
             ('cores-6phys', dict(base, HARVESTA_BENCH_AFFINITY='555', HARVESTA_BENCH_THREADS='6'), False)]
    # 5 the safe changes together
    plan += [('combo-spinoff-t8', dict(base, HARVESTA_BENCH_SPIN='0', HARVESTA_BENCH_THREADS='8'), False),
             ('combo-spinoff-t8-below', {'HARVESTA_BENCH_PRIORITY': 'below', 'HARVESTA_BENCH_ECOQOS': 'off', 'HARVESTA_BENCH_SPIN': '0', 'HARVESTA_BENCH_THREADS': '8'}, False),
             ('combo-spinoff-t4', dict(base, HARVESTA_BENCH_SPIN='0', HARVESTA_BENCH_THREADS='4'), False),
             ('combo-spinoff-4smt-t8', dict(base, HARVESTA_BENCH_SPIN='0', HARVESTA_BENCH_AFFINITY='FF', HARVESTA_BENCH_THREADS='8'), False),
             ('combo-spinoff-4smt-t6', dict(base, HARVESTA_BENCH_SPIN='0', HARVESTA_BENCH_AFFINITY='FF', HARVESTA_BENCH_THREADS='6'), False),
             ('app-default-3', {'HARVESTA_BENCH_PRIORITY': 'below'}, False)]
    only = sys.argv[1:]
    for name, env, musdb in plan:
        if only and not any(name.startswith(o) for o in only):
            continue
        run(name, env, musdb)
    print('ALLDONE', flush=True)
