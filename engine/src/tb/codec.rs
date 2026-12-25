use crate::tb::{TbError, Wdl};

const POW5: [u8; 3] = [1, 5, 25];

/// Packs 3 WDL values (each `0..=4`) into a single base-5 byte (`0..125`).
#[inline]
pub const fn pack_wdl_triplet(a: Wdl, b: Wdl, c: Wdl) -> u8 {
    a.to_packed_u8() + b.to_packed_u8() * 5 + c.to_packed_u8() * 25
}

/// Unpacks one WDL value at slot `sub` (`0..3`) from a base-5 byte.
#[inline]
pub const fn unpack_wdl_byte(byte: u8, sub: usize) -> Option<Wdl> {
    if byte >= 125 || sub >= 3 {
        return None;
    }
    Wdl::from_packed_u8((byte / POW5[sub]) % 5)
}

/// Packs a slice of `Wdl` values (3 per byte) into `out`.
pub fn pack_wdl_base5(values: &[Wdl]) -> Vec<u8> {
    let mut out = Vec::with_capacity(values.len().div_ceil(3));
    let mut i = 0usize;
    while i < values.len() {
        let a = values[i];
        let b = if i + 1 < values.len() {
            values[i + 1]
        } else {
            Wdl::Draw
        };
        let c = if i + 2 < values.len() {
            values[i + 2]
        } else {
            Wdl::Draw
        };
        out.push(pack_wdl_triplet(a, b, c));
        i += 3;
    }
    out
}

// ============================================================================
// Safe Zero-Dependency Standard LZ4 Block Encoder & Decoder
// ============================================================================

const MIN_MATCH: usize = 4;
const LAST_LITERALS: usize = 5;
const MFLIMIT: usize = 12;
const MAX_DISTANCE: usize = 65_535;
const HASH_BITS: usize = 12;
const HASH_SIZE: usize = 1 << HASH_BITS;

#[inline]
fn read_u32_le(src: &[u8], pos: usize) -> u32 {
    u32::from_le_bytes([src[pos], src[pos + 1], src[pos + 2], src[pos + 3]])
}

#[inline]
fn hash4(val: u32) -> usize {
    (val.wrapping_mul(2_654_435_761) >> (32 - HASH_BITS)) as usize
}

fn write_ext_len(out: &mut Vec<u8>, mut extra: usize) {
    while extra >= 255 {
        out.push(255);
        extra -= 255;
    }
    out.push(extra as u8);
}

/// Compresses `src` using the standard LZ4 block format.
/// Returns `Some(compressed)` only if `compressed.len() < src.len()`, otherwise `None`
/// (signaling the caller to store the raw block uncompressed).
pub fn compress_lz4_block(src: &[u8]) -> Option<Vec<u8>> {
    if src.len() <= MFLIMIT {
        return None;
    }

    let mut table = [u32::MAX; HASH_SIZE];
    let mut out = Vec::with_capacity(src.len());
    let limit = src.len() - MFLIMIT;
    let match_limit = src.len() - LAST_LITERALS;

    let mut anchor = 0usize;
    let mut ip = 0usize;

    while ip <= limit {
        let seq = read_u32_le(src, ip);
        let h = hash4(seq);
        let cand = table[h];
        table[h] = ip as u32;

        if cand == u32::MAX {
            ip += 1;
            continue;
        }
        let cand = cand as usize;
        let dist = ip - cand;
        if dist == 0 || dist > MAX_DISTANCE || read_u32_le(src, cand) != seq {
            ip += 1;
            continue;
        }

        // Extend match forward.
        let mut match_len = MIN_MATCH;
        while ip + match_len < match_limit && src[cand + match_len] == src[ip + match_len] {
            match_len += 1;
        }

        // Emit token + literals + offset + match length.
        let lit_len = ip - anchor;
        let ml_code = match_len - MIN_MATCH;
        let token = ((lit_len.min(15) as u8) << 4) | (ml_code.min(15) as u8);
        out.push(token);
        if lit_len >= 15 {
            write_ext_len(&mut out, lit_len - 15);
        }
        out.extend_from_slice(&src[anchor..ip]);
        out.extend_from_slice(&(dist as u16).to_le_bytes());
        if ml_code >= 15 {
            write_ext_len(&mut out, ml_code - 15);
        }

        ip += match_len;
        anchor = ip;

        if out.len() >= src.len() {
            return None;
        }
    }

    // Emit final literals.
    let last_lit = src.len() - anchor;
    let token = (last_lit.min(15) as u8) << 4;
    out.push(token);
    if last_lit >= 15 {
        write_ext_len(&mut out, last_lit - 15);
    }
    out.extend_from_slice(&src[anchor..]);

    if out.len() < src.len() {
        Some(out)
    } else {
        None
    }
}

/// Decompresses a standard LZ4 block into `dst`, validating exact output size and bounds.
pub fn decompress_lz4_block(src: &[u8], dst: &mut [u8]) -> Result<usize, TbError> {
    let mut ip = 0usize;
    let mut op = 0usize;

    while ip < src.len() {
        let token = src[ip];
        ip += 1;

        let mut lit_len = (token >> 4) as usize;
        if lit_len == 15 {
            loop {
                if ip >= src.len() {
                    return Err(TbError::InvalidBlock("truncated LZ4 literal length"));
                }
                let b = src[ip] as usize;
                ip += 1;
                lit_len = lit_len
                    .checked_add(b)
                    .ok_or(TbError::InvalidBlock("LZ4 literal length overflow"))?;
                if b != 255 {
                    break;
                }
            }
        }

        if ip + lit_len > src.len() || op + lit_len > dst.len() {
            return Err(TbError::InvalidBlock("LZ4 literal out of bounds"));
        }
        dst[op..op + lit_len].copy_from_slice(&src[ip..ip + lit_len]);
        ip += lit_len;
        op += lit_len;

        // End of block after final literals.
        if ip == src.len() {
            break;
        }

        if ip + 2 > src.len() {
            return Err(TbError::InvalidBlock("truncated LZ4 match offset"));
        }
        let offset = u16::from_le_bytes([src[ip], src[ip + 1]]) as usize;
        ip += 2;
        if offset == 0 || offset > op {
            return Err(TbError::InvalidBlock("invalid LZ4 match offset"));
        }

        let mut match_len = ((token & 0x0F) as usize) + MIN_MATCH;
        if (token & 0x0F) == 15 {
            loop {
                if ip >= src.len() {
                    return Err(TbError::InvalidBlock("truncated LZ4 match length"));
                }
                let b = src[ip] as usize;
                ip += 1;
                match_len = match_len
                    .checked_add(b)
                    .ok_or(TbError::InvalidBlock("LZ4 match length overflow"))?;
                if b != 255 {
                    break;
                }
            }
        }

        if op + match_len > dst.len() {
            return Err(TbError::InvalidBlock("LZ4 match overflows destination"));
        }

        // Byte-wise copy handles overlapping RLE-style matches (`offset < match_len`).
        for match_pos in (op - offset..).take(match_len) {
            dst[op] = dst[match_pos];
            op += 1;
        }
    }

    Ok(op)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn base5_wdl_roundtrip() {
        let all = [
            Wdl::Loss,
            Wdl::BlessedLoss,
            Wdl::Draw,
            Wdl::CursedWin,
            Wdl::Win,
        ];
        for &a in &all {
            for &b in &all {
                for &c in &all {
                    let byte = pack_wdl_triplet(a, b, c);
                    assert!(byte < 125);
                    assert_eq!(unpack_wdl_byte(byte, 0), Some(a));
                    assert_eq!(unpack_wdl_byte(byte, 1), Some(b));
                    assert_eq!(unpack_wdl_byte(byte, 2), Some(c));
                }
            }
        }
        assert_eq!(unpack_wdl_byte(125, 0), None);
    }

    #[test]
    fn lz4_roundtrip_runs_patterns_and_incompressible() {
        // Long uniform run (exercises overlapping offset=1 copy and >255 length extensions)
        let runs = vec![42u8; 16_384];
        let comp = compress_lz4_block(&runs).expect("uniform block should compress");
        assert!(comp.len() < 128);
        let mut dec = vec![0u8; runs.len()];
        assert_eq!(decompress_lz4_block(&comp, &mut dec).unwrap(), runs.len());
        assert_eq!(dec, runs);

        // Mixed periodic + varied bytes (typical smoothed WDL/DTZ block)
        let mut mixed = Vec::with_capacity(16_384);
        for i in 0..16_384usize {
            let v = if (i / 37) % 3 == 0 {
                62
            } else {
                ((i * 7 + (i >> 5)) % 125) as u8
            };
            mixed.push(v);
        }
        let comp_m = compress_lz4_block(&mixed).expect("mixed block should compress");
        let mut dec_m = vec![0u8; mixed.len()];
        assert_eq!(
            decompress_lz4_block(&comp_m, &mut dec_m).unwrap(),
            mixed.len()
        );
        assert_eq!(dec_m, mixed);

        // High-entropy pseudo-random bytes may return None (raw fallback) or roundtrip cleanly.
        let mut x = 0x1234_5678_9ABC_DEF0u64;
        let mut rng = vec![0u8; 4096];
        for b in &mut rng {
            x = x.wrapping_mul(6364136223846793005).wrapping_add(1);
            *b = (x >> 33) as u8;
        }
        if let Some(comp_r) = compress_lz4_block(&rng) {
            let mut dec_r = vec![0u8; rng.len()];
            assert_eq!(decompress_lz4_block(&comp_r, &mut dec_r).unwrap(), rng.len());
            assert_eq!(dec_r, rng);
        }
    }
}
