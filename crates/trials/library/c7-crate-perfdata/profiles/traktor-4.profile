# Traktor Pro 4, collection NML (crate-record.md 7.3)
id = traktor-4
app = traktor
versions = 4.x (measured on 4.4.1)
unit = ms
rounding = float64
slot_base = 0
hot_cues = 8
loops = unlimited
# Traktor plays every MP3 frame: the tag frame as one frame of silence, nothing cut.
timeline = all_frames
confidence = measured
test_set = reference/parity/grid-sync-verify.md section 2: 198 tagged MP3s (class b and Lavc) median 50.9 ms against 51.18 predicted, 9 untagged files shift 0 (Traktor 4.4.1, the user's collection)
note = Class c with a bad LAME CRC and Info frames without a LAME extension follow the same rule in the model but no such file was in the measured set. MPEG 2 files (576-sample frames) not measured.
