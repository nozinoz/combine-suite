# Harvesta 1 collection written before the Traktor timeline (symphonia's gapless decode)
id = harvesta1-gapless
app = harvesta1
versions = builds before Timeline::Traktor
unit = seconds
rounding = float64
slot_base = 0
hot_cues = 8
loops = unlimited
timeline = symphonia_gapless
confidence = measured
test_set = results/cp1.md: symphonia 0.6.1 gapless against cp1 on every fixture class (differs only for a LAME tag with a bad CRC: 1105 frames)
