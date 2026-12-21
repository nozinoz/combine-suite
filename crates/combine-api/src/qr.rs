//! Pure-std QR Code matrix encoder & SVG renderer (Version 2..6 EC-Level L, Byte mode).
//!
//! Zero external dependencies so every Combine app and crate (`combine-sync`, `combine-console`,
//! etc.) shares one canonical QR generator.

/// Encodes `data` into a square boolean module matrix (`true` = dark module).
pub fn encode_qr_matrix(data: &[u8]) -> Vec<Vec<bool>> {
    // (version, size, total_data_codewords, ec_codewords_per_block, align_center)
    let (version, size, data_cw, ec_cw, align_pos): (u8, usize, usize, usize, Option<usize>) =
        if data.len() <= 32 {
            (2, 25, 34, 10, Some(18))
        } else if data.len() <= 53 {
            (3, 29, 55, 15, Some(22))
        } else if data.len() <= 78 {
            (4, 33, 80, 20, Some(26))
        } else {
            (6, 41, 136, 18, Some(34))
        };

    let mut bits = Vec::with_capacity(data_cw * 8);
    // Mode indicator: Byte = 0100 (4 bits)
    push_bits(&mut bits, 0b0100, 4);
    let max_bytes = (data_cw.saturating_sub(2)).min(data.len());
    push_bits(&mut bits, max_bytes as u32, 8);
    for &b in &data[..max_bytes] {
        push_bits(&mut bits, b as u32, 8);
    }
    let rem = (data_cw * 8).saturating_sub(bits.len());
    push_bits(&mut bits, 0, rem.min(4));
    while bits.len() % 8 != 0 {
        bits.push(false);
    }
    let mut codewords = Vec::with_capacity(data_cw);
    for chunk in bits.chunks(8) {
        let mut v = 0u8;
        for (i, &bit) in chunk.iter().enumerate() {
            if bit {
                v |= 1 << (7 - i);
            }
        }
        codewords.push(v);
    }
    let pad_bytes = [0xECu8, 0x11u8];
    let mut pad_idx = 0;
    while codewords.len() < data_cw {
        codewords.push(pad_bytes[pad_idx & 1]);
        pad_idx += 1;
    }

    // Version 6 EC-L uses 2 blocks of 68 data + 18 EC each; Versions 2..4 use 1 block.
    let final_bytes = if version == 6 {
        let b1 = &codewords[..68];
        let b2 = &codewords[68..136];
        let ec1 = rs_remainder(b1, ec_cw);
        let ec2 = rs_remainder(b2, ec_cw);
        let mut out = Vec::with_capacity(data_cw + ec_cw * 2);
        for i in 0..68 {
            out.push(b1[i]);
            out.push(b2[i]);
        }
        for i in 0..ec_cw {
            out.push(ec1[i]);
            out.push(ec2[i]);
        }
        out
    } else {
        let ec = rs_remainder(&codewords, ec_cw);
        let mut out = codewords;
        out.extend_from_slice(&ec);
        out
    };

    let mut grid = vec![vec![false; size]; size];
    let mut reserved = vec![vec![false; size]; size];

    place_finder(&mut grid, &mut reserved, 0, 0);
    place_finder(&mut grid, &mut reserved, 0, size - 7);
    place_finder(&mut grid, &mut reserved, size - 7, 0);

    // Timing patterns
    for i in 8..(size - 8) {
        let dark = (i % 2) == 0;
        grid[6][i] = dark;
        reserved[6][i] = true;
        grid[i][6] = dark;
        reserved[i][6] = true;
    }

    // Dark module
    grid[size - 8][8] = true;
    reserved[size - 8][8] = true;

    // Alignment pattern
    if let Some(pos) = align_pos {
        for dr in -2isize..=2 {
            for dc in -2isize..=2 {
                let r = (pos as isize + dr) as usize;
                let c = (pos as isize + dc) as usize;
                let dark = dr.abs().max(dc.abs()) != 1;
                grid[r][c] = dark;
                reserved[r][c] = true;
            }
        }
    }

    // Reserve format info areas
    for i in 0..9 {
        if i != 6 {
            reserved[8][i] = true;
            reserved[i][8] = true;
        }
    }
    for i in (size - 8)..size {
        reserved[8][i] = true;
        reserved[i][8] = true;
    }

    // Data bit placement (mask 0: (r + c) % 2 == 0)
    let mut bit_idx = 0usize;
    let total_bits = final_bytes.len() * 8;
    let mut col = (size as isize) - 1;
    let mut going_up = true;
    while col > 0 {
        if col == 6 {
            col -= 1;
        }
        for step in 0..size {
            let r = if going_up { size - 1 - step } else { step };
            for offset in [0isize, -1isize] {
                let c = (col + offset) as usize;
                if !reserved[r][c] {
                    let bit = if bit_idx < total_bits {
                        let byte = final_bytes[bit_idx / 8];
                        ((byte >> (7 - (bit_idx % 8))) & 1) != 0
                    } else {
                        false
                    };
                    bit_idx += 1;
                    let mask = ((r + c) % 2) == 0;
                    grid[r][c] = bit ^ mask;
                }
            }
        }
        going_up = !going_up;
        col -= 2;
    }

    // Format info: EC-L (01) + Mask 0 (000) -> 15-bit BCH + XOR 0x5412 = 0x77C4
    let fmt: u16 = 0x77C4;
    for i in 0..6 {
        let bit = ((fmt >> (14 - i)) & 1) != 0;
        grid[8][i] = bit;
        grid[size - 1 - i][8] = bit;
    }
    grid[8][7] = ((fmt >> 8) & 1) != 0;
    grid[size - 7][8] = ((fmt >> 8) & 1) != 0;
    grid[8][8] = ((fmt >> 7) & 1) != 0;
    grid[8][size - 8] = ((fmt >> 7) & 1) != 0;
    grid[7][8] = ((fmt >> 6) & 1) != 0;
    grid[8][size - 7] = ((fmt >> 6) & 1) != 0;
    for i in 0..6 {
        let bit = ((fmt >> (5 - i)) & 1) != 0;
        grid[5 - i][8] = bit;
        grid[8][size - 6 + i] = bit;
    }

    grid
}

/// Renders a crisp, scannable QR Code SVG for `data` (Version 2..6 EC-L Byte-mode).
pub fn render_qr_svg(data: &str, module_px: usize) -> String {
    let matrix = encode_qr_matrix(data.as_bytes());
    let n = matrix.len();
    let quiet = 2;
    let total = (n + quiet * 2) * module_px;
    let mut svg = String::with_capacity(total * 4);
    svg.push_str(&format!(
        "<svg xmlns=\"http://www.w3.org/2000/svg\" viewBox=\"0 0 {total} {total}\" width=\"{total}\" height=\"{total}\" shape-rendering=\"crispEdges\">"
    ));
    svg.push_str(&format!(
        "<rect width=\"{total}\" height=\"{total}\" fill=\"#FFFFFF\"/>"
    ));
    for (r, row) in matrix.iter().enumerate() {
        for (c, &dark) in row.iter().enumerate() {
            if dark {
                let x = (c + quiet) * module_px;
                let y = (r + quiet) * module_px;
                svg.push_str(&format!(
                    "<rect x=\"{x}\" y=\"{y}\" width=\"{module_px}\" height=\"{module_px}\" fill=\"#0F172A\"/>"
                ));
            }
        }
    }
    svg.push_str("</svg>");
    svg
}

fn push_bits(out: &mut Vec<bool>, val: u32, count: usize) {
    for i in (0..count).rev() {
        out.push(((val >> i) & 1) != 0);
    }
}

fn place_finder(grid: &mut [Vec<bool>], reserved: &mut [Vec<bool>], top: usize, left: usize) {
    let n = grid.len();
    for dr in -1isize..=7 {
        for dc in -1isize..=7 {
            let r = top as isize + dr;
            let c = left as isize + dc;
            if r < 0 || c < 0 || r >= n as isize || c >= n as isize {
                continue;
            }
            let ru = r as usize;
            let cu = c as usize;
            reserved[ru][cu] = true;
            let in_box = (0..=6).contains(&dr) && (0..=6).contains(&dc);
            let dark = in_box
                && (dr == 0
                    || dr == 6
                    || dc == 0
                    || dc == 6
                    || ((2..=4).contains(&dr) && (2..=4).contains(&dc)));
            grid[ru][cu] = dark;
        }
    }
}

fn rs_remainder(data: &[u8], ec_count: usize) -> Vec<u8> {
    let mut poly_gen = vec![1u8];
    for i in 0..ec_count {
        let root = gf_pow2(i);
        let mut next = vec![0u8; poly_gen.len() + 1];
        for (idx, &coeff) in poly_gen.iter().enumerate() {
            next[idx] ^= coeff;
            next[idx + 1] ^= gf_mul(coeff, root);
        }
        poly_gen = next;
    }
    let mut rem = vec![0u8; ec_count];
    for &b in data {
        let factor = b ^ rem[0];
        rem.rotate_left(1);
        rem[ec_count - 1] = 0;
        for j in 0..ec_count {
            rem[j] ^= gf_mul(poly_gen[j + 1], factor);
        }
    }
    rem
}

fn gf_pow2(exp: usize) -> u8 {
    let mut v = 1u16;
    for _ in 0..exp {
        v <<= 1;
        if (v & 0x100) != 0 {
            v ^= 0x11D;
        }
    }
    v as u8
}

fn gf_mul(mut a: u8, mut b: u8) -> u8 {
    let mut res = 0u8;
    while b != 0 {
        if (b & 1) != 0 {
            res ^= a;
        }
        let hi = a & 0x80;
        a <<= 1;
        if hi != 0 {
            a ^= 0x1D;
        }
        b >>= 1;
    }
    res
}
