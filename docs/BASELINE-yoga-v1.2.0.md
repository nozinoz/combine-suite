# Yoga (`DESKTOP-SIT3UNJ`) Baseline — `v1.2.0` (`3d3ea8b5`)

Recorded 2026-12-04 via SSH (`nozzi@192.168.0.218`) running `C:\HvTest\rel-1.2.0\harvesta.exe`.

- **Build info:** `version=1.2.0 asio=on stems=on test_build=no commit=3d3ea8b5 dirty=no`
- **Benchmark:** `--keylock-bench` (4 decks, 20 s per tempo, 512 frames @ 48000 Hz = 10.67 ms block budget)

## Signalsmith Stretch

| Tempo | Per-Deck Mean | Callback Mean | Callback 99.9% | Worst | Late | Underruns |
|---|---|---|---|---|---|---|
| `-10 %` | 2.2 % | 8.9 % | 20.4 % | 2.20 ms (21 %) | 0 | 0 |
| `-3 %` | 2.2 % | 8.9 % | 20.9 % | 2.63 ms (25 %) | 0 | 0 |
| `+3 %` | 2.2 % | 9.0 % | 21.4 % | 2.34 ms (22 %) | 0 | 0 |
| `+10 %` | 2.4 % | 9.6 % | 29.4 % | 3.15 ms (30 %) | 0 | 0 |

## Rubber Band R3

| Tempo | Per-Deck Mean | Callback Mean | Callback 99.9% | Worst | Late | Underruns |
|---|---|---|---|---|---|---|
| `-10 %` | 15.4–15.5 % | 61.8 % | 90.2 % | 9.63 ms (90 %) | 0 | 0 |
| `-3 %` | 22.1–22.6 % | 89.1 % | 287.3 % | 151.35 ms (1419 %) | 627 | 0 |
| `+3 %` | 21.1–21.2 % | 84.6 % | 171.2 % | 19.72 ms (185 %) | 316 | 0 |
| `+10 %` | 19.8 % | 79.3 % | 152.0 % | 20.73 ms (194 %) | 221 | 0 |
