"""Builds the synthetic Harvesta 1 data folders used to test the dry-run reader (every record
type v1 writes, plus the faults the report must catch). Synthetic data only."""
import os
import struct

BASE = os.path.join(os.path.dirname(os.path.abspath(__file__)), "input")
F = os.path.join(BASE, "synthetic-full")
R = os.path.join(BASE, "synthetic-recover")
BS = chr(92)  # a backslash


def e(s):
    """v1's escape."""
    return s.replace(BS, BS + BS).replace("\t", BS + "t").replace(";", BS + "s")


def fnv(s):
    h = 0xCBF29CE484222325
    for b in s.encode("utf-8"):
        h ^= b
        h = (h * 0x100000001B3) & 0xFFFFFFFFFFFFFFFF
    return "%016x" % h


def p(*parts):
    return BS.join(parts)


tone = p("C:", "HvCapture", "Test Tone 124 BPM.wav")
gone = p("D:", "Gone", "missing track.mp3")
gone2 = p("d:", "gone", "MISSING TRACK.mp3")
flac = p("C:", "Music", "flac song.flac")
cover = p("C:", "nowhere", "cover.jpg")
orphan = p("C:", "Not", "In collection.mp3")
cues = ";".join([
    "0,0.120000,0.000000,0,Intro", "0,15.600000,0.000000,1,Drop%2C big", "5,30.000000,7.741935,2,Loop 16",
    "1,0.000000,0.000000,-1,n.n.", "2,58.000000,0.000000,-1,n.n.", "3,0.120000,0.000000,-1,n.n.",
    "4,0.120000,0.000000,-1,Beat Marker", "0,40.000000,0.000000,9,bad slot", "7,1,0,0,bad type",
])
L = [
    "#HARVESTA-COLLECTION 2",
    "T\tref=demo:0\ttitle=Demo Groove 1\tflags=a",
    "T\tref=" + e(tone) + "\ttitle=Test Tone\tartist=Synthetic\tgenre=Test\tcomment2=my note\trating=4\tcolor=3\timported=2026-11-01"
    "\tlastplayed=2026-11-10\tplays=3\tbpm=124.0000\tsecs=60.000\tkey=9\tgrid=0.120000\tgain=-1.50\tgridm="
    + e("0.120000@124.000000;30.120000@126.000000") + "\tcues=" + e(cues) + "\tflags=palc\tkeytext=10m\tmystery=1",
    "T\tref=" + e(gone) + "\ttitle=Missing\tartist=Nobody\tbpm=128.0000\tsecs=300.000\tgrid=0.050000\tcues=" + e("0,10.000000,0.000000,3,Hot 4") + "\tflags=af",
    "T\tref=" + e(gone2) + "\ttitle=Missing again\tflags=a",
    "T\tref=" + e(flac) + "\ttitle=Flac\tcover=" + e(cover) + "\tflags=x",
    "N\t1\t0\tF\tGigs", "N\t2\t1\tP\tSaturday", "N\t3\t1\tS\tFast house", "N\t4\t0\tP\tPreparation", "N\t5\t99\tP\tOrphan parent",
    "I\t2\t" + e(tone), "I\t2\tdemo:0", "I\t2\t" + e(orphan), "I\t2\t" + e(tone), "I\t4\t" + e(gone),
    "M\t3\tall", "R\t3\tBPM\tis in range\t120-130", "R\t3\tGenre\tcontains\thouse", "R\t3\tMood\tis\thappy",
    "PREP\t4", "Z\tsomething from a newer v1", "END 5",
]
for d in ["History", "Stripes", "Analysis", os.path.join("Stems", "00000000000000aa000000001000-standard"), os.path.join("Backup", "Collection")]:
    os.makedirs(os.path.join(F, d), exist_ok=True)
os.makedirs(R, exist_ok=True)


def w(path, text):
    with open(path, "w", newline="\n", encoding="utf-8") as f:
        f.write(text)


full = "\n".join(L) + "\n"
w(os.path.join(F, "collection.txt"), full)
w(os.path.join(R, "collection.txt"), "\n".join(L[:4]) + "\n")  # truncated: no END
w(os.path.join(R, "collection.txt.bak"), full)
w(os.path.join(F, "History", "history_2026-11-10_21-00-00.m3u"),
  "#EXTM3U\n#HARVESTA-HISTORY\t2026-11-10\t21:00:00\t310.0\t1\n#EXTINF:60,Synthetic - Test Tone\n" + tone +
  "\n#HARVESTA-HISTORY\t2026-11-10\t21:05:00\t100.0\t2\n#EXTINF:103,Harvesta PRO demo - Demo\ndemo:0\n")
w(os.path.join(F, "History", "history_live.part"), "#EXTM3U\n#HARVESTA-HISTORY\t2026-11-11\t22:00:00\t50.0\t1\n#EXTINF:300,Nobody - Missing\n" + gone + "\n")
sd = os.path.join(F, "Stems", "00000000000000aa000000001000-standard")
w(os.path.join(sd, "stems.txt"), "key=00000000000000aa000000001000\nname=Test Tone 124 BPM.wav\npath=" + tone + "\nmode=standard\nmodels=htdemucs-onnx-1\nframes=2646000\n")
open(os.path.join(sd, "drums.flac"), "wb").write(bytes(1000))
open(os.path.join(F, "Stripes", fnv(tone) + ".stripe"), "wb").write(bytes(1600))
open(os.path.join(F, "Stripes", "0123456789abcdef.stripe"), "wb").write(bytes(1601))
bits = lambda x: "%016x" % struct.unpack("<Q", struct.pack("<d", x))[0]
an = "#HARVESTA-ANALYSIS 1\npath={}\nversion=1\nsize=1\nmtime=1.0\nrate=44100\nframes=2646000\nrange={},{}\nbpm={}\ngrid={}\nkey=9\n#END\n"
w(os.path.join(F, "Analysis", fnv(tone) + ".analysis"), an.format(tone, bits(85.0), bits(170.0), bits(124.0), bits(5292.0)))
other = p("C:", "Other", "song.mp3")
w(os.path.join(F, "Analysis", fnv(other) + ".analysis"), an.format(other, bits(85.0), bits(170.0), bits(124.0), bits(5292.0)))
w(os.path.join(F, "Analysis", "eeeeeeeeeeeeeeee.analysis"), "#HARVESTA-ANALYSIS 1\npath=x\n")
w(os.path.join(F, "browser.txt"), "inline_edit=1\n")
print("fixtures written; tone hash", fnv(tone))
