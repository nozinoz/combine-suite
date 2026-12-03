import sys, subprocess, os
sys.path.insert(0, r'C:\HvCapture\bench')
import run_bench as rb
# what the adopted default really uses (OVERLAP=0.25 is the default; it only makes the child print its threads)
e = dict(os.environ, HARVESTA_BENCH_OVERLAP='0.25')
p = subprocess.run([rb.EXE, '--separate', rb.SONG, 'standard', rb.MODELS, os.path.join(rb.ROOT, 'store', 'probe')], input='', capture_output=True, text=True, env=e)
print([l for l in p.stdout.splitlines() if l.startswith('bench')], flush=True)
for k in range(2):
    rb.run(f'why-adopted-{k}', {}, False)
    rb.run(f'why-trialbest-{k}', {'HARVESTA_BENCH_PRIORITY': 'normal', 'HARVESTA_BENCH_ECOQOS': 'off', 'HARVESTA_BENCH_SPIN': '0', 'HARVESTA_BENCH_THREADS': '8'}, False)
    rb.run(f'why-adopted-below-{k}', {'HARVESTA_BENCH_PRIORITY': 'below'}, False)
print('ALLDONE', flush=True)
