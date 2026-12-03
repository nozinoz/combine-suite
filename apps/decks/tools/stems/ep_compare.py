"""HV-084: DirectML and OpenVINO against the CPU (the adopted defaults), on the speed song, then
the 50 MUSDB-7 clips against their true stems (the 0.05 dB bar). Mini PC; runtimes in C:\HvTools\gpu-rt."""
import os, sys
sys.path.insert(0, r'C:\HvCapture\bench')
import run_bench as rb
os.environ['PATH'] = r'C:\HvTools\gpu-rt\ov\dll;' + os.environ['PATH']
DML = {'HARVESTA_BENCH_EP': 'dml', 'HARVESTA_BENCH_ORT': r'C:\HvTools\gpu-rt\dml\dll'}
OV = {'HARVESTA_BENCH_EP': 'ov-cpu', 'HARVESTA_BENCH_ORT': r'C:\HvTools\gpu-rt\ov\dll'}
for k in range(2):
    rb.run(f'ep-cpu-{k}', {}, k == 0)
    rb.run(f'ep-dml-{k}', DML, k == 0)
    rb.run(f'ep-ovcpu-{k}', OV, k == 0)
print('ALLDONE', flush=True)
