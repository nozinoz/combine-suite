#!/usr/bin/env python3
"""HV-176: read-only check of MP3 lengths. For every MP3 under a folder:
  walk   = the length of the audio by walking the MPEG frame headers (frames x samples per frame / rate): what a decoder that reads every
           frame produces (symphonia and ffmpeg agreed with it on the file that raised the question);
  lost   = bytes that were not part of a frame chain (a decoder resyncs over them) and the bytes after the last frame;
  ffprobe= the container's own duration (Xing/size estimate), when ffprobe is on the PATH;
  nml    = Traktor's PLAYTIME_FLOAT for the same file name from a COPY of collection.nml, when one is given.
Prints the files where walk is more than `--tol` seconds (default 1) shorter than the NML playtime or than ffprobe, with the numbers.
Never writes to a music file or the NML (everything is opened for reading).

  python tools/mp3-length-check.py <music folder> [--nml <collection.nml copy>] [--tol 1.0] [--csv out.csv]
"""
import argparse, os, struct, subprocess
import xml.etree.ElementTree as ET

BR = {
    (3, 1): [0, 32, 64, 96, 128, 160, 192, 224, 256, 288, 320, 352, 384, 416, 448, 0],   # MPEG1 layer I (unused here)
    (3, 2): [0, 32, 48, 56, 64, 80, 96, 112, 128, 160, 192, 224, 256, 320, 384, 0],
    (3, 3): [0, 32, 40, 48, 56, 64, 80, 96, 112, 128, 160, 192, 224, 256, 320, 0],
    (2, 3): [0, 8, 16, 24, 32, 40, 48, 56, 64, 80, 96, 112, 128, 144, 160, 0],
}
SR = {3: [44100, 48000, 32000], 2: [22050, 24000, 16000], 0: [11025, 12000, 8000]}


def walk(path):
    with open(path, 'rb') as f:
        d = f.read()
    n = len(d)
    pos = 0
    if d[:3] == b'ID3' and n > 10:
        sz = ((d[6] & 0x7f) << 21) | ((d[7] & 0x7f) << 14) | ((d[8] & 0x7f) << 7) | (d[9] & 0x7f)
        pos = 10 + sz + (10 if d[5] & 0x10 else 0)
    t = 0.0
    frames = 0
    lost = 0
    last_end = pos
    while pos + 4 <= n:
        h = struct.unpack('>I', d[pos:pos + 4])[0]
        if (h >> 21) & 0x7ff != 0x7ff:
            j = d.find(b'\xff', pos + 1)
            if j < 0:
                break
            lost += j - pos
            pos = j
            continue
        ver, layer, bri, sri, pad = (h >> 19) & 3, (h >> 17) & 3, (h >> 12) & 15, (h >> 10) & 3, (h >> 9) & 1
        if ver == 1 or layer != 1 or sri == 3 or bri in (0, 15):
            pos += 1
            lost += 1
            continue
        br = BR[(3, 3) if ver == 3 else (2, 3)][bri]  # Layer III (layer bits 1): MPEG 1, or MPEG 2 / 2.5
        sr = SR[ver][sri]
        spf = 1152 if ver == 3 else 576
        size = (144000 if ver == 3 else 72000) * br // sr + pad
        if size < 4 or pos + size > n:
            break
        frames += 1
        t += spf / sr
        pos += size
        last_end = pos
    return t, frames, lost, n - last_end


def ffprobe_duration(path):
    try:
        out = subprocess.run(['ffprobe', '-v', 'error', '-show_entries', 'format=duration', '-of', 'default=nw=1:nk=1', path], capture_output=True, text=True, timeout=60).stdout.strip()
        return float(out)
    except Exception:
        return None


def nml_playtimes(path):
    """file name (lower case) -> [PLAYTIME_FLOAT or PLAYTIME] seconds, from a copy of collection.nml."""
    out = {}
    for _, e in ET.iterparse(path, events=('end',)):
        if e.tag != 'ENTRY':
            continue
        loc = e.find('LOCATION')
        info = e.find('INFO')
        if loc is not None and info is not None:
            pt = info.get('PLAYTIME_FLOAT') or info.get('PLAYTIME')
            if pt:
                try:
                    out.setdefault(loc.get('FILE', '').lower(), []).append(float(pt))
                except ValueError:
                    pass
        e.clear()
    return out


def main():
    ap = argparse.ArgumentParser()
    ap.add_argument('folder')
    ap.add_argument('--nml')
    ap.add_argument('--tol', type=float, default=1.0)
    ap.add_argument('--csv')
    a = ap.parse_args()
    nml = nml_playtimes(a.nml) if a.nml else {}
    rows = []
    for root, _, files in os.walk(a.folder):
        for fn in files:
            if not fn.lower().endswith('.mp3'):
                continue
            p = os.path.join(root, fn)
            w, frames, lost, tail = walk(p)
            fp = ffprobe_duration(p)
            nt = nml.get(fn.lower())
            rows.append((p, w, frames, lost, tail, fp, nt[0] if nt else None))
    bad = 0
    for p, w, frames, lost, tail, fp, nt in rows:
        short_nml = nt is not None and nt - w > a.tol
        short_fp = fp is not None and fp - w > a.tol
        long_fp = fp is not None and w - fp > a.tol
        if short_nml or short_fp or long_fp or lost > 4096 or tail > 4096 + 128:
            bad += 1
            print(f"{os.path.basename(p)}: walk {w:.2f} s, container {fp if fp is None else round(fp, 2)}, NML {nt}, lost {lost} B, tail {tail} B"
                  + ('  <-- walk SHORTER than NML' if short_nml else '') + ('  <-- walk shorter than container' if short_fp else '') + ('  (walk longer than container)' if long_fp else ''))
    print(f"{len(rows)} MP3, {bad} listed (tolerance {a.tol} s)")
    with_nml = [r for r in rows if r[6] is not None]
    print(f"{len(with_nml)} of them found in the NML; walk shorter than NML by more than {a.tol} s: {sum(1 for r in with_nml if r[6] - r[1] > a.tol)}")
    if a.csv:
        with open(a.csv, 'w', encoding='utf-8') as f:
            f.write('file,walk_s,frames,lost_bytes,tail_bytes,container_s,nml_s\n')
            for r in rows:
                f.write(','.join(['"%s"' % r[0]] + [str(x) for x in r[1:]]) + '\n')


if __name__ == '__main__':
    main()
