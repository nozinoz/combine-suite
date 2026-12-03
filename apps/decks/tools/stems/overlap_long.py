"""HV-084: overlap on audio longer than one model segment. MUSDB-7 clips are 7 s, shorter than
the model's 7.8 s segment, so they never cross a chunk boundary and cannot show what overlap does.
Here 8 test clips are joined into 56-second pieces (their true stems joined the same way), 6 pieces,
and each overlap is scored against the true stems (median SDR per stem). Test material only."""
import subprocess, os, glob, json, shutil, time, sys
import numpy as np

EXE = r'C:\Claude\ArtCraft\Harvesta-bench\app\target-bench\release\harvesta.exe'
MODELS = os.path.expandvars(r'%APPDATA%\Harvesta\models')
ROOT = r'C:\HvCapture\bench\long'
SR = 44100
NAMES = ['drums', 'bass', 'other', 'vocals']

def dec(path, stream=None):
    cmd = ['ffmpeg', '-v', 'error', '-i', path] + (['-map', f'0:a:{stream}'] if stream is not None else []) + ['-f', 'f32le', '-ac', '2', '-ar', str(SR), '-']
    return np.frombuffer(subprocess.run(cmd, capture_output=True, check=True).stdout, dtype=np.float32).reshape(-1, 2).astype(np.float64)

def sdr(r, e):
    n = min(len(r), len(e)); r, e = r[:n], e[:n]
    return 10 * np.log10((np.sum(r ** 2) + 1e-12) / (np.sum((r - e) ** 2) + 1e-12))

def write_wav(path, x):
    pcm = (np.clip(x, -1, 1) * 32767).round().astype('<i2').tobytes()
    n = len(pcm)
    hdr = b'RIFF' + (36 + n).to_bytes(4, 'little') + b'WAVEfmt ' + (16).to_bytes(4, 'little') + (1).to_bytes(2, 'little') + (2).to_bytes(2, 'little') + SR.to_bytes(4, 'little') + (SR * 4).to_bytes(4, 'little') + (4).to_bytes(2, 'little') + (16).to_bytes(2, 'little') + b'data' + n.to_bytes(4, 'little')
    open(path, 'wb').write(hdr + pcm)

def build():
    os.makedirs(ROOT, exist_ok=True)
    clips = sorted(glob.glob(r'C:\HvCapture\musdb7\data\test\*.stem.mp4'))[:48]
    pieces = []
    for g in range(6):
        group = clips[g * 8:(g + 1) * 8]
        mix = np.concatenate([dec(c, 0) for c in group])
        stems = [np.concatenate([dec(c, i + 1) for c in group]) for i in range(4)]
        wav = os.path.join(ROOT, f'piece{g}.wav')
        write_wav(wav, mix)
        np.save(os.path.join(ROOT, f'piece{g}-stems.npy'), np.stack(stems))
        pieces.append(wav)
    return pieces

def run(overlap, pieces):
    store = os.path.join(ROOT, 'store-' + overlap)
    shutil.rmtree(store, ignore_errors=True)
    os.makedirs(store)
    env = dict(os.environ, HARVESTA_BENCH_OVERLAP=overlap, HARVESTA_BENCH_PRIORITY='normal', HARVESTA_BENCH_ECOQOS='off')
    rows, took = [], 0.0
    for g, wav in enumerate(pieces):
        t0 = time.time()
        p = subprocess.Popen([EXE, '--separate', wav, 'standard', MODELS, store], stdin=subprocess.PIPE, stdout=subprocess.PIPE, stderr=subprocess.STDOUT, text=True, env=env)
        last = ''
        for line in p.stdout:
            if not line.startswith('progress'):
                last = line.strip()
        p.wait()
        took += time.time() - t0
        d = last[5:]
        truth = np.load(os.path.join(ROOT, f'piece{g}-stems.npy'))
        rows.append([sdr(truth[k], dec(os.path.join(d, f'{n}.flac'))) for k, n in enumerate(NAMES)])
    med = np.median(np.array(rows), axis=0)
    r = {'overlap': overlap, 'median': [round(x, 3) for x in med], 'mean_of_medians': round(float(np.mean(med)), 3), 'seconds': round(took, 1), 'audio_s': 6 * 56}
    print(json.dumps(r), flush=True)
    with open(os.path.join(ROOT, 'results.jsonl'), 'a') as f:
        f.write(json.dumps(r) + '\n')
    shutil.rmtree(store, ignore_errors=True)

pieces = build()
for o in sys.argv[1:] or ['0.25', '0.15', '0.1', '0.0']:
    run(o, pieces)
print('ALLDONE')
