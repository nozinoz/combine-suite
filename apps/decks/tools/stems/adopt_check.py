import os, sys, subprocess, time, json
sys.path.insert(0, r'C:\HvCapture\bench')
import run_bench as rb
def go(name, env, models):
    store = os.path.join(rb.ROOT, 'store', name); os.makedirs(store, exist_ok=True)
    e = dict(os.environ); e.update(env)
    t0 = time.time()
    p = subprocess.Popen([rb.EXE, '--separate', rb.SONG, 'standard', models, store], stdin=subprocess.PIPE, stdout=subprocess.PIPE, stderr=subprocess.PIPE, text=True, env=e)
    out = ''.join(l for l in p.stdout)
    p.wait()
    err = p.stderr.read()
    took = time.time() - t0
    last = [l for l in out.splitlines() if not l.startswith('progress')][-1]
    st = rb.stems_of(last)
    import numpy as np
    b = np.load(os.path.join(rb.ROOT, 'baseline_stems.npy'))
    sdr = [round(rb.sdr(b[k], st[k]), 1) for k in range(4)] if st else None
    rt = [l for l in err.splitlines() if 'stems runtime' in l]
    print(json.dumps({'name': name, 'x_realtime': round(rb.seconds(rb.SONG) / took, 2), 'runtime': rt, 'sdr_vs_cpu_baseline': sdr, 'last': last[:60]}), flush=True)
M = os.path.expandvars(r'%APPDATA%\Harvesta\models')
go('adopt-default-0', {}, M)
go('adopt-forced-cpu', {'HARVESTA_BENCH_EP': 'cpu'}, M)
go('adopt-broken-ov', {}, r'C:\HvCapture\bench\fb')
go('adopt-default-1', {}, M)
