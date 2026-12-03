//! PCM packet layouts, as the repo's notes describe them (db2-driver-plan.md, "Frame codec").
//!
//! Our reading of those notes, not verified against a capture yet:
//! - Samples are 24-bit, sent most significant bit first, one bit per byte ("bit-sliced").
//! - OUT frame (48 B): bytes 0..24 carry the odd channels (1, 3, 5, 7), bytes 24..48 the even
//!   channels (2, 4, 6, 8). In byte `i` of a half, bit `k` is bit `23 - i` of the k-th channel of
//!   that half (k = 0..3, i.e. channel pair k). The upper nibble is 0.
//! - IN frame (64 B): odd channels in bytes 0..24, even channels in bytes 32..56, same bit order,
//!   bits 0-3 only. Bytes 24..32 and 56..64 are not used.
//! - OUT packet: 10 frames (480 B), MIDI slot at 480 (0xFD idle), control byte at 481 (0xFF),
//!   30 bytes of pad (0 here).
//!
//! P1 only streams silence, for which the layout details do not matter beyond the MIDI/control
//! bytes. The bit order must be checked against a real capture before P2 plays audio through it.

use crate::protocol::*;

/// One frame: 8 channels of 24-bit signed samples held in the low bits of an i32.
pub type Frame = [i32; CHANNELS];

fn put_half(dst: &mut [u8], frame: &Frame, first: usize) {
    for (i, byte) in dst.iter_mut().take(24).enumerate() {
        let mut b = 0u8;
        for k in 0..4 {
            let s = frame[first + 2 * k] as u32;
            b |= (((s >> (23 - i)) & 1) as u8) << k;
        }
        *byte = b;
    }
}

fn get_half(src: &[u8], frame: &mut Frame, first: usize) {
    for k in 0..4 {
        let mut s = 0u32;
        for byte in src.iter().take(24) {
            s = (s << 1) | ((*byte as u32 >> k) & 1);
        }
        // sign-extend 24 bits
        frame[first + 2 * k] = ((s << 8) as i32) >> 8;
    }
}

/// Encodes 10 frames into one 512-byte OUT packet.
pub fn encode_out_packet(frames: &[Frame; OUT_FRAMES_PER_PACKET], midi: u8) -> [u8; PACKET] {
    let mut p = [0u8; PACKET];
    for (f, frame) in frames.iter().enumerate() {
        let base = f * OUT_FRAME_BYTES;
        put_half(&mut p[base..base + 24], frame, 0);
        put_half(&mut p[base + 24..base + 48], frame, 1);
    }
    p[OUT_MIDI_SLOT] = midi;
    p[OUT_CONTROL] = CONTROL_IDLE;
    p
}

/// Decodes an OUT packet back into frames (tests and the fake device).
pub fn decode_out_packet(p: &[u8]) -> [Frame; OUT_FRAMES_PER_PACKET] {
    let mut out = [[0i32; CHANNELS]; OUT_FRAMES_PER_PACKET];
    for (f, frame) in out.iter_mut().enumerate() {
        let base = f * OUT_FRAME_BYTES;
        get_half(&p[base..base + 24], frame, 0);
        get_half(&p[base + 24..base + 48], frame, 1);
    }
    out
}

/// Encodes 8 frames into one IN packet (what the device would send; for the fake and tests).
pub fn encode_in_packet(frames: &[Frame; IN_FRAMES_PER_PACKET]) -> [u8; PACKET] {
    let mut p = [0u8; PACKET];
    for (f, frame) in frames.iter().enumerate() {
        let base = f * IN_FRAME_BYTES;
        put_half(&mut p[base..base + 24], frame, 0);
        put_half(&mut p[base + 32..base + 56], frame, 1);
    }
    p
}

/// Decodes one IN packet into 8 frames.
pub fn decode_in_packet(p: &[u8]) -> [Frame; IN_FRAMES_PER_PACKET] {
    let mut out = [[0i32; CHANNELS]; IN_FRAMES_PER_PACKET];
    for (f, frame) in out.iter_mut().enumerate() {
        let base = f * IN_FRAME_BYTES;
        get_half(&p[base..base + 24], frame, 0);
        get_half(&p[base + 32..base + 56], frame, 1);
    }
    out
}

/// One whole OUT transfer of silence (`packets` packets).
pub fn silent_out_transfer(packets: usize) -> Vec<u8> {
    let p = encode_out_packet(&[[0; CHANNELS]; OUT_FRAMES_PER_PACKET], MIDI_IDLE);
    let mut v = Vec::with_capacity(packets * PACKET);
    for _ in 0..packets {
        v.extend_from_slice(&p);
    }
    v
}

/// Decodes the whole packets of a completed IN transfer (a trailing partial packet is dropped,
/// as the stock driver does) and returns (frames decoded, peak absolute sample).
pub fn scan_in_transfer(data: &[u8]) -> (usize, i32) {
    let mut frames = 0;
    let mut peak = 0i32;
    for pkt in data.chunks_exact(PACKET) {
        if pkt.iter().all(|&b| b == 0) {
            frames += IN_FRAMES_PER_PACKET;
            continue;
        }
        for f in decode_in_packet(pkt) {
            frames += 1;
            for s in f {
                peak = peak.max(s.saturating_abs());
            }
        }
    }
    (frames, peak)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn pattern(n: usize, seed: i32) -> Vec<Frame> {
        (0..n)
            .map(|f| {
                let mut fr = [0i32; CHANNELS];
                for (c, s) in fr.iter_mut().enumerate() {
                    let v = (seed + f as i32 * 7919 + c as i32 * 104_729) % 8_388_607;
                    *s = if c % 2 == 0 { v } else { -v };
                }
                fr
            })
            .collect()
    }

    #[test]
    fn out_packet_round_trips_and_keeps_the_trailer() {
        let fr: [Frame; 10] = pattern(10, 12345).try_into().unwrap();
        let p = encode_out_packet(&fr, MIDI_IDLE);
        assert_eq!(decode_out_packet(&p), fr);
        assert_eq!(p[OUT_MIDI_SLOT], 0xFD);
        assert_eq!(p[OUT_CONTROL], 0xFF);
        assert!(p[482..].iter().all(|&b| b == 0), "30 bytes of pad");
        assert!(p[..480].iter().all(|&b| b & 0xF0 == 0), "upper nibble is 0");
    }

    #[test]
    fn in_packet_round_trips_and_leaves_gaps_unused() {
        let fr: [Frame; 8] = pattern(8, -999).try_into().unwrap();
        let p = encode_in_packet(&fr);
        assert_eq!(decode_in_packet(&p), fr);
        for f in 0..8 {
            let b = f * 64;
            assert!(p[b + 24..b + 32].iter().chain(&p[b + 56..b + 64]).all(|&x| x == 0));
        }
    }

    #[test]
    fn bit_order_is_msb_first_with_channel_pairs_on_bits() {
        // channel 1 (index 0) = 0x800000 sets only bit 0 of the first byte of the odd half;
        // channel 8 (index 7) = 1 sets only bit 3 of the last byte of the even half.
        let mut fr = [[0i32; CHANNELS]; 10];
        fr[0][0] = 0x80_0000; // top bit of a 24-bit sample
        fr[0][7] = 1;
        let p = encode_out_packet(&fr, MIDI_IDLE);
        assert_eq!(p[0], 0b0001);
        assert_eq!(p[47], 0b1000);
        assert_eq!(p[1..47].iter().filter(|&&b| b != 0).count(), 0);
    }

    #[test]
    fn negative_samples_sign_extend() {
        let mut fr = [[0i32; CHANNELS]; 8];
        fr[3][2] = -1;
        fr[5][6] = -8_388_608;
        let d = decode_in_packet(&encode_in_packet(&fr));
        assert_eq!(d[3][2], -1);
        assert_eq!(d[5][6], -8_388_608);
    }

    #[test]
    fn silent_transfer_is_whole_packets() {
        let t = silent_out_transfer(24);
        assert_eq!(t.len(), 12_288);
        assert!(t.chunks_exact(512).all(|p| p[480] == 0xFD && p[481] == 0xFF));
    }

    #[test]
    fn scan_drops_a_partial_packet() {
        let fr: [Frame; 8] = pattern(8, 77).try_into().unwrap();
        let mut data = encode_in_packet(&fr).to_vec();
        data.extend_from_slice(&[0u8; 100]);
        let (frames, peak) = scan_in_transfer(&data);
        assert_eq!(frames, 8);
        assert!(peak > 0);
    }
}
