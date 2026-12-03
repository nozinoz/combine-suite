//! The `grid.anchors` blob (blob kind `grid_anchors`): a variable beat grid as a list of anchors.
//! The layout is documented in trials/library/c4-crate-schema/ANCHORS.md (the schema folder); this is
//! its reader and writer. Ruled by Strategy on 27 Nov: a small header, then little-endian i64 frame
//! plus f64 bpm pairs.
//!
//! ```text
//! offset  size  field
//!      0     4  magic   b"CGRD"
//!      4     2  version u16 LE, 1
//!      6     2  reserved u16 LE, 0 (must be 0 in version 1)
//!      8     4  count   u32 LE, number of anchors
//!     12  16*n  anchors: i64 LE frame, f64 LE bpm, repeated `count` times
//! ```
//! An anchor is a beat position in frames at the record's `sample_rate` where the tempo, from there
//! up to the next anchor, is `bpm`. Anchors are strictly ascending by frame; every bpm is finite and
//! above zero. `grid.anchor_count` equals `count`. The blob's key in `blob` is its BLAKE3 hash.

pub const MAGIC: [u8; 4] = *b"CGRD";
pub const VERSION: u16 = 1;
pub const HEADER: usize = 12;
/// A sanity cap, far above any real grid (one anchor per beat of a 3-hour set is under 40,000).
pub const MAX_ANCHORS: u32 = 1_000_000;

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Anchor {
    pub frame: i64,
    pub bpm: f64,
}

#[derive(Debug, PartialEq, Eq)]
pub enum AnchorError {
    Short,
    BadMagic,
    UnknownVersion(u16),
    ReservedNotZero,
    TooMany(u32),
    LengthMismatch { count: u32, bytes: usize },
    BadBpm(usize),
    NotAscending(usize),
}

fn check(a: &[Anchor]) -> Result<(), AnchorError> {
    for (i, x) in a.iter().enumerate() {
        if !x.bpm.is_finite() || x.bpm <= 0.0 {
            return Err(AnchorError::BadBpm(i));
        }
        if i > 0 && x.frame <= a[i - 1].frame {
            return Err(AnchorError::NotAscending(i));
        }
    }
    Ok(())
}

pub fn encode(a: &[Anchor]) -> Result<Vec<u8>, AnchorError> {
    if a.len() as u64 > MAX_ANCHORS as u64 {
        return Err(AnchorError::TooMany(a.len() as u32));
    }
    check(a)?;
    let mut b = Vec::with_capacity(HEADER + 16 * a.len());
    b.extend_from_slice(&MAGIC);
    b.extend_from_slice(&VERSION.to_le_bytes());
    b.extend_from_slice(&0u16.to_le_bytes());
    b.extend_from_slice(&(a.len() as u32).to_le_bytes());
    for x in a {
        b.extend_from_slice(&x.frame.to_le_bytes());
        b.extend_from_slice(&x.bpm.to_le_bytes());
    }
    Ok(b)
}

pub fn decode(b: &[u8]) -> Result<Vec<Anchor>, AnchorError> {
    if b.len() < HEADER {
        return Err(AnchorError::Short);
    }
    if b[0..4] != MAGIC {
        return Err(AnchorError::BadMagic);
    }
    let ver = u16::from_le_bytes([b[4], b[5]]);
    if ver != VERSION {
        return Err(AnchorError::UnknownVersion(ver));
    }
    if b[6] != 0 || b[7] != 0 {
        return Err(AnchorError::ReservedNotZero);
    }
    let count = u32::from_le_bytes([b[8], b[9], b[10], b[11]]);
    if count > MAX_ANCHORS {
        return Err(AnchorError::TooMany(count));
    }
    if b.len() != HEADER + 16 * count as usize {
        return Err(AnchorError::LengthMismatch { count, bytes: b.len() });
    }
    let mut out = Vec::with_capacity(count as usize);
    for i in 0..count as usize {
        let at = HEADER + 16 * i;
        let frame = i64::from_le_bytes(b[at..at + 8].try_into().unwrap());
        let bpm = f64::from_le_bytes(b[at + 8..at + 16].try_into().unwrap());
        out.push(Anchor { frame, bpm });
    }
    check(&out)?;
    Ok(out)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn sample() -> Vec<Anchor> {
        vec![Anchor { frame: 1102, bpm: 128.0 }, Anchor { frame: 1_323_000, bpm: 130.5 }, Anchor { frame: 9_999_999_999, bpm: 87.25 }]
    }

    #[test]
    fn round_trip_is_exact() {
        let a = sample();
        let b = encode(&a).unwrap();
        assert_eq!(b.len(), HEADER + 16 * 3);
        assert_eq!(decode(&b).unwrap(), a);
        assert_eq!(encode(&decode(&b).unwrap()).unwrap(), b, "bytes are stable");
        assert_eq!(decode(&encode(&[]).unwrap()).unwrap(), vec![]);
    }

    #[test]
    fn the_bytes_are_as_documented() {
        let b = encode(&[Anchor { frame: 1, bpm: 1.0 }]).unwrap();
        let mut want = Vec::new();
        want.extend_from_slice(b"CGRD");
        want.extend_from_slice(&[1, 0, 0, 0]); // version 1, reserved 0
        want.extend_from_slice(&[1, 0, 0, 0]); // count 1
        want.extend_from_slice(&[1, 0, 0, 0, 0, 0, 0, 0]); // frame 1 LE
        want.extend_from_slice(&1.0f64.to_le_bytes());
        assert_eq!(b, want);
    }

    #[test]
    fn bad_input_is_refused_not_panicked_on() {
        let good = encode(&sample()).unwrap();
        assert_eq!(decode(&good[..5]), Err(AnchorError::Short));
        let mut m = good.clone();
        m[0] = b'X';
        assert_eq!(decode(&m), Err(AnchorError::BadMagic));
        let mut v = good.clone();
        v[4] = 2;
        assert_eq!(decode(&v), Err(AnchorError::UnknownVersion(2)));
        let mut r = good.clone();
        r[6] = 1;
        assert_eq!(decode(&r), Err(AnchorError::ReservedNotZero));
        assert!(matches!(decode(&good[..good.len() - 1]), Err(AnchorError::LengthMismatch { .. })));
        let mut lie = good.clone();
        lie[8] = 9; // says 9 anchors, holds 3
        assert!(matches!(decode(&lie), Err(AnchorError::LengthMismatch { .. })));
        let mut huge = good.clone();
        huge[8..12].copy_from_slice(&u32::MAX.to_le_bytes());
        assert!(matches!(decode(&huge), Err(AnchorError::TooMany(_))));
        let mut nan = good.clone();
        nan[HEADER + 8..HEADER + 16].copy_from_slice(&f64::NAN.to_le_bytes());
        assert_eq!(decode(&nan), Err(AnchorError::BadBpm(0)));
        assert_eq!(encode(&[Anchor { frame: 5, bpm: 0.0 }]), Err(AnchorError::BadBpm(0)));
        assert_eq!(encode(&[Anchor { frame: 5, bpm: 100.0 }, Anchor { frame: 5, bpm: 100.0 }]), Err(AnchorError::NotAscending(1)));
        for n in 0..good.len() {
            let _ = decode(&good[..n]);
        }
    }
}
