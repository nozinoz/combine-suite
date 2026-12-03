# Serato DJ (cue tags in the files), starting values as Mixxx publishes them (crate-record.md 7.3)
id = serato-published
app = serato
versions = DJ Pro 3.x (not checked)
unit = ms
rounding = whole_ms
slot_base = 0
hot_cues = 8
loops = 8
timeline = cp1
# minus one MPEG 1 frame (26 ms at 44.1 kHz, 24 ms at 48 kHz) for MP3s with a tag frame
extra_offset_frames.b = -1152
extra_offset_frames.c = -1152
confidence = published
test_set = none: the constant is Mixxx's, relative to Mixxx's decoder, not checked against cp1
note = Unverified against cp1. The adapter's report must say so until the MP3 test set is loaded in Serato (crate-record.md 8.3 "MP3 classes"). MPEG 2 would be 576, not 1152.
