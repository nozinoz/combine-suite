# Harvesta 1 collection since the Traktor timeline (track.rs Timeline::Traktor, grid-sync-verify.md section 2)
id = harvesta1
app = harvesta1
versions = builds with Timeline::Traktor in load_file
unit = seconds
rounding = float64
slot_base = 0
hot_cues = 8
loops = unlimited
timeline = all_frames
confidence = measured
test_set = the same rule as traktor-4, by construction (Harvesta 1 decodes as Traktor plays)
note = Harvesta 1's own cues set before the Traktor timeline are 51 ms early on tagged MP3s: those libraries use harvesta1-gapless. Which builds wrote which is a C9 question.
