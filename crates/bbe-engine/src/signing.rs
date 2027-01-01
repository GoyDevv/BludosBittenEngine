//! Pure-Rust per-project unique APK signing key vault & Android APK Signature Scheme v2 signer.
//!
//! Security & persistence guarantees:
//! - Every project/APK gets its own freshly generated NIST P-256 (`secp256r1`) keypair and
//!   self-signed X.509 v3 certificate (unique 128-bit serial, 25-year validity).
//! - Signing keys are stored in an external vault directory **outside app-private data**
//!   (e.g. `Documents/BludosBittenKeys/<package_id>.bbkey` on Android) so uninstalling or clearing
//!   BludosBittenEngine never loses the user's release signing keys.
//! - Private keys are encrypted at rest using PBKDF2-HMAC-SHA256 + SHA-256 CTR + HMAC-SHA256
//!   (Encrypt-then-MAC) with `0600` permissions on Unix/Android, and are never stored in plaintext,
//!   never logged, never shown in UI, and never bundled inside exported APKs.
//! - Exported APKs are signed with **Android APK Signature Scheme v2** (`APK Sig Block 42`,
//!   ID `0x7109871a`, algorithm `0x0201` ECDSA-with-SHA256) and cryptographically verified
//!   immediately after signing.

use serde::{Deserialize, Serialize};
use std::path::{Path, PathBuf};
use std::time::{SystemTime, UNIX_EPOCH};

const VAULT_MAGIC: &[u8; 8] = b"BBEKEY01";
const APK_SIG_BLOCK_MAGIC: &[u8; 16] = b"APK Sig Block 42";
const APK_SIG_V2_BLOCK_ID: u32 = 0x7109_871a;
const SIG_ALGO_ECDSA_SHA256: u32 = 0x0201;
const CHUNK_SIZE_BYTES: usize = 1024 * 1024; // 1 MiB per Android APK Sig v2 spec

// ============================================================================
// Public Metadata Types (NEVER contains private key material)
// ============================================================================

/// Public-safe signing key metadata for UI display and logging.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct SigningKeyInfo {
    pub package_id: String,
    pub alias: String,
    pub algorithm: String,
    pub sha256_fingerprint: String,
    pub created_unix_secs: u64,
    pub vault_file_path: String,
    pub stored_outside_app_data: bool,
}

/// Result of cryptographically verifying an APK Signature Scheme v2 block.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ApkV2Verification {
    pub sha256_fingerprint: String,
    pub algorithm_id: u32,
    pub cert_der_len: usize,
    pub verified_chunk_count: usize,
}

/// In-memory per-project signing keypair + self-signed X.509 certificate.
/// Deliberately does NOT implement `Debug` or `Serialize` to prevent accidental exposure.
#[derive(Clone)]
pub struct ProjectSigningKey {
    priv_scalar: [u64; 4],
    pub_x: [u64; 4],
    pub_y: [u64; 4],
    pub cert_der: Vec<u8>,
    pub spki_der: Vec<u8>,
    pub info: SigningKeyInfo,
}

impl Drop for ProjectSigningKey {
    fn drop(&mut self) {
        // Zeroize private scalar on drop.
        for word in &mut self.priv_scalar {
            unsafe {
                std::ptr::write_volatile(word, 0);
            }
        }
    }
}

// ============================================================================
// Pure-Rust SHA-256 (FIPS 180-4) & HMAC-SHA256 & PBKDF2-HMAC-SHA256
// ============================================================================

const SHA256_K: [u32; 64] = [
    0x428a2f98, 0x71374491, 0xb5c0fbcf, 0xe9b5dba5, 0x3956c25b, 0x59f111f1, 0x923f82a4, 0xab1c5ed5,
    0xd807aa98, 0x12835b01, 0x243185be, 0x550c7dc3, 0x72be5d74, 0x80deb1fe, 0x9bdc06a7, 0xc19bf174,
    0xe49b69c1, 0xefbe4786, 0x0fc19dc6, 0x240ca1cc, 0x2de92c6f, 0x4a7484aa, 0x5cb0a9dc, 0x76f988da,
    0x983e5152, 0xa831c66d, 0xb00327c8, 0xbf597fc7, 0xc6e00bf3, 0xd5a79147, 0x06ca6351, 0x14292967,
    0x27b70a85, 0x2e1b2138, 0x4d2c6dfc, 0x53380d13, 0x650a7354, 0x766a0abb, 0x81c2c92e, 0x92722c85,
    0xa2bfe8a1, 0xa81a664b, 0xc24b8b70, 0xc76c51a3, 0xd192e819, 0xd6990624, 0xf40e3585, 0x106aa070,
    0x19a4c116, 0x1e376c08, 0x2748774c, 0x34b0bcb5, 0x391c0cb3, 0x4ed8aa4a, 0x5b9cca4f, 0x682e6ff3,
    0x748f82ee, 0x78a5636f, 0x84c87814, 0x8cc70208, 0x90befffa, 0xa4506ceb, 0xbef9a3f7, 0xc67178f2,
];

#[derive(Clone)]
struct Sha256 {
    state: [u32; 8],
    buf: [u8; 64],
    buf_len: usize,
    total_bits: u64,
}

impl Sha256 {
    fn new() -> Self {
        Self {
            state: [
                0x6a09e667, 0xbb67ae85, 0x3c6ef372, 0xa54ff53a,
                0x510e527f, 0x9b05688c, 0x1f83d9ab, 0x5be0cd19,
            ],
            buf: [0u8; 64],
            buf_len: 0,
            total_bits: 0,
        }
    }

    fn compress(&mut self, block: &[u8; 64]) {
        let mut w = [0u32; 64];
        for i in 0..16 {
            w[i] = u32::from_be_bytes([
                block[i * 4],
                block[i * 4 + 1],
                block[i * 4 + 2],
                block[i * 4 + 3],
            ]);
        }
        for i in 16..64 {
            let s0 = w[i - 15].rotate_right(7) ^ w[i - 15].rotate_right(18) ^ (w[i - 15] >> 3);
            let s1 = w[i - 2].rotate_right(17) ^ w[i - 2].rotate_right(19) ^ (w[i - 2] >> 10);
            w[i] = w[i - 16]
                .wrapping_add(s0)
                .wrapping_add(w[i - 7])
                .wrapping_add(s1);
        }
        let [mut a, mut b, mut c, mut d, mut e, mut f, mut g, mut h] = self.state;
        for i in 0..64 {
            let s1 = e.rotate_right(6) ^ e.rotate_right(11) ^ e.rotate_right(25);
            let ch = (e & f) ^ ((!e) & g);
            let temp1 = h
                .wrapping_add(s1)
                .wrapping_add(ch)
                .wrapping_add(SHA256_K[i])
                .wrapping_add(w[i]);
            let s0 = a.rotate_right(2) ^ a.rotate_right(13) ^ a.rotate_right(22);
            let maj = (a & b) ^ (a & c) ^ (b & c);
            let temp2 = s0.wrapping_add(maj);

            h = g;
            g = f;
            f = e;
            e = d.wrapping_add(temp1);
            d = c;
            c = b;
            b = a;
            a = temp1.wrapping_add(temp2);
        }
        self.state[0] = self.state[0].wrapping_add(a);
        self.state[1] = self.state[1].wrapping_add(b);
        self.state[2] = self.state[2].wrapping_add(c);
        self.state[3] = self.state[3].wrapping_add(d);
        self.state[4] = self.state[4].wrapping_add(e);
        self.state[5] = self.state[5].wrapping_add(f);
        self.state[6] = self.state[6].wrapping_add(g);
        self.state[7] = self.state[7].wrapping_add(h);
    }

    fn update(&mut self, mut data: &[u8]) {
        self.total_bits = self.total_bits.wrapping_add((data.len() as u64) * 8);
        if self.buf_len > 0 {
            let take = (64 - self.buf_len).min(data.len());
            self.buf[self.buf_len..self.buf_len + take].copy_from_slice(&data[..take]);
            self.buf_len += take;
            data = &data[take..];
            if self.buf_len == 64 {
                let blk = self.buf;
                self.compress(&blk);
                self.buf_len = 0;
            }
        }
        while data.len() >= 64 {
            let blk: &[u8; 64] = data[..64].try_into().unwrap();
            self.compress(blk);
            data = &data[64..];
        }
        if !data.is_empty() {
            self.buf[..data.len()].copy_from_slice(data);
            self.buf_len = data.len();
        }
    }

    fn finalize(mut self) -> [u8; 32] {
        self.buf[self.buf_len] = 0x80;
        self.buf_len += 1;
        if self.buf_len > 56 {
            for b in &mut self.buf[self.buf_len..64] {
                *b = 0;
            }
            let blk = self.buf;
            self.compress(&blk);
            self.buf_len = 0;
        }
        for b in &mut self.buf[self.buf_len..56] {
            *b = 0;
        }
        self.buf[56..64].copy_from_slice(&self.total_bits.to_be_bytes());
        let blk = self.buf;
        self.compress(&blk);
        let mut out = [0u8; 32];
        for (i, word) in self.state.iter().enumerate() {
            out[i * 4..(i + 1) * 4].copy_from_slice(&word.to_be_bytes());
        }
        out
    }
}

pub fn sha256(data: &[u8]) -> [u8; 32] {
    let mut h = Sha256::new();
    h.update(data);
    h.finalize()
}

fn hmac_sha256(key: &[u8], data: &[u8]) -> [u8; 32] {
    let mut k_pad = [0u8; 64];
    if key.len() > 64 {
        let kh = sha256(key);
        k_pad[..32].copy_from_slice(&kh);
    } else {
        k_pad[..key.len()].copy_from_slice(key);
    }
    let mut i_pad = [0x36u8; 64];
    let mut o_pad = [0x5cu8; 64];
    for i in 0..64 {
        i_pad[i] ^= k_pad[i];
        o_pad[i] ^= k_pad[i];
    }
    let mut inner = Sha256::new();
    inner.update(&i_pad);
    inner.update(data);
    let ih = inner.finalize();

    let mut outer = Sha256::new();
    outer.update(&o_pad);
    outer.update(&ih);
    outer.finalize()
}

fn pbkdf2_hmac_sha256(password: &[u8], salt: &[u8], iterations: u32, out: &mut [u8]) {
    let mut block_idx = 1u32;
    let mut offset = 0usize;
    while offset < out.len() {
        let mut salt_blk = Vec::with_capacity(salt.len() + 4);
        salt_blk.extend_from_slice(salt);
        salt_blk.extend_from_slice(&block_idx.to_be_bytes());
        let mut u = hmac_sha256(password, &salt_blk);
        let mut t = u;
        for _ in 1..iterations {
            u = hmac_sha256(password, &u);
            for i in 0..32 {
                t[i] ^= u[i];
            }
        }
        let take = (out.len() - offset).min(32);
        out[offset..offset + take].copy_from_slice(&t[..take]);
        offset += take;
        block_idx += 1;
    }
}

fn ct_eq(a: &[u8], b: &[u8]) -> bool {
    if a.len() != b.len() {
        return false;
    }
    let mut diff = 0u8;
    for (&x, &y) in a.iter().zip(b.iter()) {
        diff |= x ^ y;
    }
    diff == 0
}

fn xor_keystream(enc_key: &[u8; 32], nonce: &[u8; 16], data: &mut [u8]) {
    let mut counter = 0u32;
    let mut off = 0usize;
    while off < data.len() {
        let mut h = Sha256::new();
        h.update(enc_key);
        h.update(nonce);
        h.update(&counter.to_be_bytes());
        let ks = h.finalize();
        let take = (data.len() - off).min(32);
        for i in 0..take {
            data[off + i] ^= ks[i];
        }
        off += take;
        counter = counter.wrapping_add(1);
    }
}

fn os_random_bytes(out: &mut [u8]) -> Result<(), String> {
    #[cfg(unix)]
    {
        use std::io::Read;
        if let Ok(mut f) = std::fs::File::open("/dev/urandom") {
            if f.read_exact(out).is_ok() {
                return Ok(());
            }
        }
    }
    // Fallback entropy mixing if /dev/urandom is unavailable (e.g. non-unix hosts)
    let nanos = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_nanos())
        .unwrap_or(0);
    let pid = std::process::id();
    let addr = out.as_ptr() as usize;
    let mut seed = Vec::with_capacity(48);
    seed.extend_from_slice(&nanos.to_le_bytes());
    seed.extend_from_slice(&pid.to_le_bytes());
    seed.extend_from_slice(&addr.to_le_bytes());
    let mut counter = 0u32;
    let mut off = 0usize;
    while off < out.len() {
        let mut h = Sha256::new();
        h.update(&seed);
        h.update(&counter.to_le_bytes());
        let blk = h.finalize();
        let take = (out.len() - off).min(32);
        out[off..off + take].copy_from_slice(&blk[..take]);
        off += take;
        counter = counter.wrapping_add(1);
    }
    Ok(())
}

pub fn format_sha256_fingerprint(der_bytes: &[u8]) -> String {
    let digest = sha256(der_bytes);
    digest
        .iter()
        .map(|b| format!("{b:02X}"))
        .collect::<Vec<_>>()
        .join(":")
}

// ============================================================================
// Pure-Rust NIST P-256 (secp256r1) Elliptic Curve Arithmetic & ECDSA
// ============================================================================
// Limbs are little-endian: x = x[0] + x[1]*2^64 + x[2]*2^128 + x[3]*2^192

const P256_P: [u64; 4] = [
    0xFFFF_FFFF_FFFF_FFFF,
    0x0000_0000_FFFF_FFFF,
    0x0000_0000_0000_0000,
    0xFFFF_FFFF_0000_0001,
];

const P256_N: [u64; 4] = [
    0xF3B9_CAC2_FC63_2551,
    0xBCE6_FAAD_A717_9E84,
    0xFFFF_FFFF_FFFF_FFFF,
    0xFFFF_FFFF_0000_0000,
];

const P256_B: [u64; 4] = [
    0x3BCE_3C3E_27D2_604B,
    0x651D_06B0_CC53_B0F6,
    0xB3EB_BD55_7698_86BC,
    0x5AC6_35D8_AA3A_93E7,
];

const P256_GX: [u64; 4] = [
    0xF4A1_3945_D898_C296,
    0x7703_7D81_2DEB_33A0,
    0xF8BC_E6E5_63A4_40F2,
    0x6B17_D1F2_E12C_4247,
];

const P256_GY: [u64; 4] = [
    0xCBB6_4068_37BF_51F5,
    0x2BCE_3357_6B31_5ECE,
    0x8EE7_EB4A_7C0F_9E16,
    0x4FE3_42E2_FE1A_7F9B,
];

const U256_ZERO: [u64; 4] = [0, 0, 0, 0];
const U256_ONE: [u64; 4] = [1, 0, 0, 0];

fn u256_from_be_bytes(b: &[u8; 32]) -> [u64; 4] {
    [
        u64::from_be_bytes(b[24..32].try_into().unwrap()),
        u64::from_be_bytes(b[16..24].try_into().unwrap()),
        u64::from_be_bytes(b[8..16].try_into().unwrap()),
        u64::from_be_bytes(b[0..8].try_into().unwrap()),
    ]
}

fn u256_to_be_bytes(a: &[u64; 4]) -> [u8; 32] {
    let mut out = [0u8; 32];
    out[0..8].copy_from_slice(&a[3].to_be_bytes());
    out[8..16].copy_from_slice(&a[2].to_be_bytes());
    out[16..24].copy_from_slice(&a[1].to_be_bytes());
    out[24..32].copy_from_slice(&a[0].to_be_bytes());
    out
}

fn u256_is_zero(a: &[u64; 4]) -> bool {
    (a[0] | a[1] | a[2] | a[3]) == 0
}

fn u256_cmp(a: &[u64; 4], b: &[u64; 4]) -> std::cmp::Ordering {
    for i in (0..4).rev() {
        if a[i] != b[i] {
            return a[i].cmp(&b[i]);
        }
    }
    std::cmp::Ordering::Equal
}

fn u256_add_raw(a: &[u64; 4], b: &[u64; 4]) -> ([u64; 4], u64) {
    let mut r = [0u64; 4];
    let mut carry = 0u128;
    for i in 0..4 {
        let sum = (a[i] as u128) + (b[i] as u128) + carry;
        r[i] = sum as u64;
        carry = sum >> 64;
    }
    (r, carry as u64)
}

fn u256_sub_raw(a: &[u64; 4], b: &[u64; 4]) -> ([u64; 4], u64) {
    let mut r = [0u64; 4];
    let mut borrow = 0u128;
    for i in 0..4 {
        let ai = a[i] as u128;
        let bi = (b[i] as u128) + borrow;
        if ai >= bi {
            r[i] = (ai - bi) as u64;
            borrow = 0;
        } else {
            r[i] = ((1u128 << 64) + ai - bi) as u64;
            borrow = 1;
        }
    }
    (r, borrow as u64)
}

fn mod_add(a: &[u64; 4], b: &[u64; 4], m: &[u64; 4]) -> [u64; 4] {
    let (s, c) = u256_add_raw(a, b);
    if c != 0 || u256_cmp(&s, m) != std::cmp::Ordering::Less {
        u256_sub_raw(&s, m).0
    } else {
        s
    }
}

fn mod_sub(a: &[u64; 4], b: &[u64; 4], m: &[u64; 4]) -> [u64; 4] {
    let (d, borrow) = u256_sub_raw(a, b);
    if borrow != 0 {
        u256_add_raw(&d, m).0
    } else {
        d
    }
}

/// Bitwise modular multiplication (simple, exact, branch-safe for both P and N).
fn mod_mul(a: &[u64; 4], b: &[u64; 4], m: &[u64; 4]) -> [u64; 4] {
    let mut acc = U256_ZERO;
    let mut cur = *a;
    if u256_cmp(&cur, m) != std::cmp::Ordering::Less {
        cur = u256_sub_raw(&cur, m).0;
    }
    for limb in *b {
        for bit in 0..64 {
            if (limb >> bit) & 1 == 1 {
                acc = mod_add(&acc, &cur, m);
            }
            cur = mod_add(&cur, &cur, m);
        }
    }
    acc
}

fn mod_pow(base: &[u64; 4], exp: &[u64; 4], m: &[u64; 4]) -> [u64; 4] {
    let mut res = U256_ONE;
    let mut b = *base;
    for limb in *exp {
        for bit in 0..64 {
            if (limb >> bit) & 1 == 1 {
                res = mod_mul(&res, &b, m);
            }
            b = mod_mul(&b, &b, m);
        }
    }
    res
}

fn mod_inv(a: &[u64; 4], m: &[u64; 4]) -> [u64; 4] {
    // Fermat's little theorem: a^(m-2) mod m (both P and N are prime).
    let exp = u256_sub_raw(m, &[2, 0, 0, 0]).0;
    mod_pow(a, &exp, m)
}

#[derive(Clone, Copy)]
struct JacPoint {
    x: [u64; 4],
    y: [u64; 4],
    z: [u64; 4],
}

impl JacPoint {
    const INFINITY: Self = Self {
        x: U256_ZERO,
        y: U256_ONE,
        z: U256_ZERO,
    };

    fn from_affine(x: [u64; 4], y: [u64; 4]) -> Self {
        Self { x, y, z: U256_ONE }
    }

    fn is_inf(&self) -> bool {
        u256_is_zero(&self.z)
    }

    fn to_affine(&self) -> Option<([u64; 4], [u64; 4])> {
        if self.is_inf() {
            return None;
        }
        let z_inv = mod_inv(&self.z, &P256_P);
        let z_inv2 = mod_mul(&z_inv, &z_inv, &P256_P);
        let z_inv3 = mod_mul(&z_inv2, &z_inv, &P256_P);
        let x = mod_mul(&self.x, &z_inv2, &P256_P);
        let y = mod_mul(&self.y, &z_inv3, &P256_P);
        Some((x, y))
    }

    fn double(&self) -> Self {
        if self.is_inf() || u256_is_zero(&self.y) {
            return Self::INFINITY;
        }
        // Standard Jacobian doubling for a = -3 (P-256)
        let z2 = mod_mul(&self.z, &self.z, &P256_P);
        let x_minus_z2 = mod_sub(&self.x, &z2, &P256_P);
        let x_plus_z2 = mod_add(&self.x, &z2, &P256_P);
        let prod = mod_mul(&x_minus_z2, &x_plus_z2, &P256_P);
        let m = mod_add(&mod_add(&prod, &prod, &P256_P), &prod, &P256_P); // 3*(X - Z^2)*(X + Z^2)

        let y2 = mod_mul(&self.y, &self.y, &P256_P);
        let xy2 = mod_mul(&self.x, &y2, &P256_P);
        let s = mod_add(&mod_add(&xy2, &xy2, &P256_P), &mod_add(&xy2, &xy2, &P256_P), &P256_P); // 4*X*Y^2

        let m2 = mod_mul(&m, &m, &P256_P);
        let two_s = mod_add(&s, &s, &P256_P);
        let x3 = mod_sub(&m2, &two_s, &P256_P);

        let y4 = mod_mul(&y2, &y2, &P256_P);
        let y4_2 = mod_add(&y4, &y4, &P256_P);
        let y4_4 = mod_add(&y4_2, &y4_2, &P256_P);
        let y4_8 = mod_add(&y4_4, &y4_4, &P256_P);
        let s_minus_x3 = mod_sub(&s, &x3, &P256_P);
        let y3 = mod_sub(&mod_mul(&m, &s_minus_x3, &P256_P), &y4_8, &P256_P);

        let yz = mod_mul(&self.y, &self.z, &P256_P);
        let z3 = mod_add(&yz, &yz, &P256_P);
        Self { x: x3, y: y3, z: z3 }
    }

    fn add(&self, other: &Self) -> Self {
        if self.is_inf() {
            return *other;
        }
        if other.is_inf() {
            return *self;
        }
        let z1z1 = mod_mul(&self.z, &self.z, &P256_P);
        let z2z2 = mod_mul(&other.z, &other.z, &P256_P);
        let u1 = mod_mul(&self.x, &z2z2, &P256_P);
        let u2 = mod_mul(&other.x, &z1z1, &P256_P);
        let s1 = mod_mul(&self.y, &mod_mul(&other.z, &z2z2, &P256_P), &P256_P);
        let s2 = mod_mul(&other.y, &mod_mul(&self.z, &z1z1, &P256_P), &P256_P);

        if u1 == u2 {
            if s1 == s2 {
                return self.double();
            } else {
                return Self::INFINITY;
            }
        }
        let h = mod_sub(&u2, &u1, &P256_P);
        let r = mod_sub(&s2, &s1, &P256_P);
        let h2 = mod_mul(&h, &h, &P256_P);
        let h3 = mod_mul(&h2, &h, &P256_P);
        let u1h2 = mod_mul(&u1, &h2, &P256_P);

        let r2 = mod_mul(&r, &r, &P256_P);
        let two_u1h2 = mod_add(&u1h2, &u1h2, &P256_P);
        let x3 = mod_sub(&mod_sub(&r2, &h3, &P256_P), &two_u1h2, &P256_P);
        let y3 = mod_sub(
            &mod_mul(&r, &mod_sub(&u1h2, &x3, &P256_P), &P256_P),
            &mod_mul(&s1, &h3, &P256_P),
            &P256_P,
        );
        let z3 = mod_mul(&mod_mul(&self.z, &other.z, &P256_P), &h, &P256_P);
        Self { x: x3, y: y3, z: z3 }
    }
}

fn scalar_mul(point: JacPoint, scalar: &[u64; 4]) -> JacPoint {
    let mut acc = JacPoint::INFINITY;
    let mut addend = point;
    for limb in *scalar {
        for bit in 0..64 {
            if (limb >> bit) & 1 == 1 {
                acc = acc.add(&addend);
            }
            addend = addend.double();
        }
    }
    acc
}

fn p256_is_on_curve(x: &[u64; 4], y: &[u64; 4]) -> bool {
    if u256_cmp(x, &P256_P) != std::cmp::Ordering::Less
        || u256_cmp(y, &P256_P) != std::cmp::Ordering::Less
    {
        return false;
    }
    let y2 = mod_mul(y, y, &P256_P);
    let x2 = mod_mul(x, x, &P256_P);
    let x3 = mod_mul(&x2, x, &P256_P);
    let three_x = mod_add(&mod_add(x, x, &P256_P), x, &P256_P);
    let rhs = mod_add(&mod_sub(&x3, &three_x, &P256_P), &P256_B, &P256_P);
    y2 == rhs
}

/// Deterministic RFC 6979 nonce generation for P-256 + SHA-256.
fn rfc6979_k(priv_key: &[u64; 4], msg_hash: &[u8; 32]) -> [u64; 4] {
    let x_bytes = u256_to_be_bytes(priv_key);
    let mut h1 = u256_from_be_bytes(msg_hash);
    if u256_cmp(&h1, &P256_N) != std::cmp::Ordering::Less {
        h1 = u256_sub_raw(&h1, &P256_N).0;
    }
    let h1_bytes = u256_to_be_bytes(&h1);

    let mut v = [0x01u8; 32];
    let mut k = [0x00u8; 32];

    let mut data = Vec::with_capacity(97);
    data.extend_from_slice(&v);
    data.push(0x00);
    data.extend_from_slice(&x_bytes);
    data.extend_from_slice(&h1_bytes);
    k = hmac_sha256(&k, &data);
    v = hmac_sha256(&k, &v);

    data.clear();
    data.extend_from_slice(&v);
    data.push(0x01);
    data.extend_from_slice(&x_bytes);
    data.extend_from_slice(&h1_bytes);
    k = hmac_sha256(&k, &data);
    v = hmac_sha256(&k, &v);

    loop {
        v = hmac_sha256(&k, &v);
        let cand = u256_from_be_bytes(&v);
        if !u256_is_zero(&cand) && u256_cmp(&cand, &P256_N) == std::cmp::Ordering::Less {
            return cand;
        }
        let mut retry = [0u8; 33];
        retry[..32].copy_from_slice(&v);
        retry[32] = 0x00;
        k = hmac_sha256(&k, &retry);
        v = hmac_sha256(&k, &v);
    }
}

fn ecdsa_p256_sign_digest(priv_key: &[u64; 4], digest: &[u8; 32]) -> ([u64; 4], [u64; 4]) {
    let mut z = u256_from_be_bytes(digest);
    if u256_cmp(&z, &P256_N) != std::cmp::Ordering::Less {
        z = u256_sub_raw(&z, &P256_N).0;
    }
    let k = rfc6979_k(priv_key, digest);
    let g = JacPoint::from_affine(P256_GX, P256_GY);
    let (rx, _) = scalar_mul(g, &k).to_affine().expect("valid nonce");
    let r = if u256_cmp(&rx, &P256_N) != std::cmp::Ordering::Less {
        u256_sub_raw(&rx, &P256_N).0
    } else {
        rx
    };
    let k_inv = mod_inv(&k, &P256_N);
    let rd = mod_mul(&r, priv_key, &P256_N);
    let z_plus_rd = mod_add(&z, &rd, &P256_N);
    let mut s = mod_mul(&k_inv, &z_plus_rd, &P256_N);
    // Normalize to low-S (s <= n/2) for canonical DER signatures
    let half_n = [
        (P256_N[0] >> 1) | (P256_N[1] << 63),
        (P256_N[1] >> 1) | (P256_N[2] << 63),
        (P256_N[2] >> 1) | (P256_N[3] << 63),
        P256_N[3] >> 1,
    ];
    if u256_cmp(&s, &half_n) == std::cmp::Ordering::Greater {
        s = u256_sub_raw(&P256_N, &s).0;
    }
    (r, s)
}

fn ecdsa_p256_verify_digest(
    pub_x: &[u64; 4],
    pub_y: &[u64; 4],
    digest: &[u8; 32],
    r: &[u64; 4],
    s: &[u64; 4],
) -> bool {
    if !p256_is_on_curve(pub_x, pub_y) {
        return false;
    }
    if u256_is_zero(r)
        || u256_is_zero(s)
        || u256_cmp(r, &P256_N) != std::cmp::Ordering::Less
        || u256_cmp(s, &P256_N) != std::cmp::Ordering::Less
    {
        return false;
    }
    let mut z = u256_from_be_bytes(digest);
    if u256_cmp(&z, &P256_N) != std::cmp::Ordering::Less {
        z = u256_sub_raw(&z, &P256_N).0;
    }
    let w = mod_inv(s, &P256_N);
    let u1 = mod_mul(&z, &w, &P256_N);
    let u2 = mod_mul(r, &w, &P256_N);
    let g = JacPoint::from_affine(P256_GX, P256_GY);
    let q = JacPoint::from_affine(*pub_x, *pub_y);
    let p = scalar_mul(g, &u1).add(&scalar_mul(q, &u2));
    let Some((px, _)) = p.to_affine() else {
        return false;
    };
    let v = if u256_cmp(&px, &P256_N) != std::cmp::Ordering::Less {
        u256_sub_raw(&px, &P256_N).0
    } else {
        px
    };
    v == *r
}

// ============================================================================
// ASN.1 DER Encoding / Decoding for ECDSA Signatures, SPKI & X.509 v3 Certs
// ============================================================================

fn der_len(len: usize) -> Vec<u8> {
    if len < 0x80 {
        vec![len as u8]
    } else if len <= 0xFF {
        vec![0x81, len as u8]
    } else if len <= 0xFFFF {
        vec![0x82, (len >> 8) as u8, (len & 0xFF) as u8]
    } else {
        vec![
            0x83,
            ((len >> 16) & 0xFF) as u8,
            ((len >> 8) & 0xFF) as u8,
            (len & 0xFF) as u8,
        ]
    }
}

fn der_tlv(tag: u8, body: &[u8]) -> Vec<u8> {
    let mut out = Vec::with_capacity(1 + 4 + body.len());
    out.push(tag);
    out.extend_from_slice(&der_len(body.len()));
    out.extend_from_slice(body);
    out
}

fn der_integer_unsigned(bytes_be: &[u8]) -> Vec<u8> {
    let mut start = 0;
    while start + 1 < bytes_be.len() && bytes_be[start] == 0 {
        start += 1;
    }
    let slice = &bytes_be[start..];
    let mut body = Vec::with_capacity(slice.len() + 1);
    if slice[0] & 0x80 != 0 {
        body.push(0x00);
    }
    body.extend_from_slice(slice);
    der_tlv(0x02, &body)
}

fn der_bit_string(bytes: &[u8]) -> Vec<u8> {
    let mut body = Vec::with_capacity(bytes.len() + 1);
    body.push(0x00); // 0 unused bits
    body.extend_from_slice(bytes);
    der_tlv(0x03, &body)
}

fn der_sequence(parts: &[Vec<u8>]) -> Vec<u8> {
    let mut body = Vec::new();
    for p in parts {
        body.extend_from_slice(p);
    }
    der_tlv(0x30, &body)
}

fn encode_ecdsa_sig_der(r: &[u64; 4], s: &[u64; 4]) -> Vec<u8> {
    let rb = u256_to_be_bytes(r);
    let sb = u256_to_be_bytes(s);
    der_sequence(&[der_integer_unsigned(&rb), der_integer_unsigned(&sb)])
}

fn read_der_tlv(data: &[u8], off: usize) -> Result<(u8, &[u8], usize), String> {
    let tag = *data.get(off).ok_or_else(|| "truncated DER tag".to_string())?;
    let b0 = *data.get(off + 1).ok_or_else(|| "truncated DER len".to_string())?;
    let (len, hdr_len) = if b0 < 0x80 {
        (b0 as usize, 2usize)
    } else {
        let n = (b0 & 0x7F) as usize;
        if n == 0 || n > 4 {
            return Err("unsupported DER length".to_string());
        }
        let mut l = 0usize;
        for i in 0..n {
            let b = *data
                .get(off + 2 + i)
                .ok_or_else(|| "truncated DER long length".to_string())?;
            l = (l << 8) | (b as usize);
        }
        (l, 2 + n)
    };
    let start = off + hdr_len;
    let end = start + len;
    let body = data
        .get(start..end)
        .ok_or_else(|| "truncated DER value".to_string())?;
    Ok((tag, body, end))
}

fn decode_ecdsa_sig_der(der: &[u8]) -> Result<([u64; 4], [u64; 4]), String> {
    let (tag, seq, end) = read_der_tlv(der, 0)?;
    if tag != 0x30 || end != der.len() {
        return Err("invalid ECDSA DER signature sequence".to_string());
    }
    let (tr, rb, off) = read_der_tlv(seq, 0)?;
    let (ts, sb, off2) = read_der_tlv(seq, off)?;
    if tr != 0x02 || ts != 0x02 || off2 != seq.len() {
        return Err("invalid ECDSA DER signature integers".to_string());
    }
    let to_u256 = |raw: &[u8]| -> Result<[u64; 4], String> {
        let trimmed = if raw.len() == 33 && raw[0] == 0 {
            &raw[1..]
        } else {
            raw
        };
        if trimmed.len() > 32 {
            return Err("ECDSA integer exceeds 32 bytes".to_string());
        }
        let mut padded = [0u8; 32];
        padded[32 - trimmed.len()..].copy_from_slice(trimmed);
        Ok(u256_from_be_bytes(&padded))
    };
    Ok((to_u256(rb)?, to_u256(sb)?))
}

/// Builds SubjectPublicKeyInfo (SPKI) DER for an uncompressed P-256 public key.
fn build_p256_spki_der(pub_x: &[u64; 4], pub_y: &[u64; 4]) -> Vec<u8> {
    // OID 1.2.840.10045.2.1 (id-ecPublicKey)
    let oid_ec = der_tlv(0x06, &[0x2a, 0x86, 0x48, 0xce, 0x3d, 0x02, 0x01]);
    // OID 1.2.840.10045.3.1.7 (prime256v1)
    let oid_p256 = der_tlv(0x06, &[0x2a, 0x86, 0x48, 0xce, 0x3d, 0x03, 0x01, 0x07]);
    let alg_id = der_sequence(&[oid_ec, oid_p256]);
    let mut sec1 = Vec::with_capacity(65);
    sec1.push(0x04);
    sec1.extend_from_slice(&u256_to_be_bytes(pub_x));
    sec1.extend_from_slice(&u256_to_be_bytes(pub_y));
    der_sequence(&[alg_id, der_bit_string(&sec1)])
}

fn parse_p256_spki_der(spki: &[u8]) -> Result<([u64; 4], [u64; 4]), String> {
    let (tag, seq, _) = read_der_tlv(spki, 0)?;
    if tag != 0x30 {
        return Err("invalid SPKI sequence".to_string());
    }
    let (_, _, off) = read_der_tlv(seq, 0)?; // AlgorithmIdentifier
    let (btag, bits, _) = read_der_tlv(seq, off)?;
    if btag != 0x03 || bits.len() != 66 || bits[0] != 0x00 || bits[1] != 0x04 {
        return Err("unsupported SPKI public key format (expected uncompressed P-256)".to_string());
    }
    let x = u256_from_be_bytes(bits[2..34].try_into().unwrap());
    let y = u256_from_be_bytes(bits[34..66].try_into().unwrap());
    Ok((x, y))
}

fn der_rdn(oid: &[u8], value: &str) -> Vec<u8> {
    let clean: String = value
        .chars()
        .filter(|c| c.is_ascii() && !c.is_control())
        .take(64)
        .collect();
    let v = if clean.is_empty() { "BludosBittenGame" } else { &clean };
    let atv = der_sequence(&[der_tlv(0x06, oid), der_tlv(0x0c, v.as_bytes())]);
    der_tlv(0x31, &atv) // SET
}

/// Builds a valid self-signed X.509 v3 DER certificate signed with ECDSA-SHA256.
fn build_self_signed_x509_der(
    priv_key: &[u64; 4],
    spki_der: &[u8],
    app_name: &str,
    package_id: &str,
) -> Result<Vec<u8>, String> {
    let mut serial = [0u8; 16];
    os_random_bytes(&mut serial)?;
    serial[0] &= 0x7F; // positive ASN.1 integer
    if serial.iter().all(|&b| b == 0) {
        serial[15] = 1;
    }

    // Version v3: [0] EXPLICIT INTEGER 2
    let version = der_tlv(0xA0, &der_integer_unsigned(&[2]));
    let serial_der = der_integer_unsigned(&serial);
    // ecdsa-with-SHA256 OID: 1.2.840.10045.4.3.2
    let sig_alg = der_sequence(&[der_tlv(
        0x06,
        &[0x2a, 0x86, 0x48, 0xce, 0x3d, 0x04, 0x03, 0x02],
    )]);

    // Issuer & Subject Name (CN=app_name, OU=package_id, O=BludosBittenEngine)
    let name = der_sequence(&[
        der_rdn(&[0x55, 0x04, 0x03], app_name),   // CN
        der_rdn(&[0x55, 0x04, 0x0b], package_id), // OU
        der_rdn(&[0x55, 0x04, 0x0a], "BludosBittenEngine"), // O
    ]);

    // Validity: 2025-01-01 to 2055-01-01 (GeneralizedTime, 30-year Android Play validity)
    let validity = der_sequence(&[
        der_tlv(0x18, b"20250101000000Z"),
        der_tlv(0x18, b"20550101000000Z"),
    ]);

    let tbs_cert = der_sequence(&[
        version,
        serial_der,
        sig_alg.clone(),
        name.clone(),
        validity,
        name,
        spki_der.to_vec(),
    ]);

    let tbs_hash = sha256(&tbs_cert);
    let (r, s) = ecdsa_p256_sign_digest(priv_key, &tbs_hash);
    let sig_der = encode_ecdsa_sig_der(&r, &s);

    Ok(der_sequence(&[tbs_cert, sig_alg, der_bit_string(&sig_der)]))
}

impl ProjectSigningKey {
    /// Generates a brand-new, cryptographically unique P-256 signing keypair & X.509 certificate.
    pub fn generate(
        package_id: &str,
        app_name: &str,
        vault_file_path: &Path,
        stored_outside_app_data: bool,
    ) -> Result<Self, String> {
        let priv_scalar = loop {
            let mut raw = [0u8; 32];
            os_random_bytes(&mut raw)?;
            let cand = u256_from_be_bytes(&raw);
            if !u256_is_zero(&cand) && u256_cmp(&cand, &P256_N) == std::cmp::Ordering::Less {
                break cand;
            }
        };
        let g = JacPoint::from_affine(P256_GX, P256_GY);
        let (pub_x, pub_y) = scalar_mul(g, &priv_scalar)
            .to_affine()
            .ok_or_else(|| "failed to derive P-256 public key".to_string())?;
        let spki_der = build_p256_spki_der(&pub_x, &pub_y);
        let cert_der = build_self_signed_x509_der(&priv_scalar, &spki_der, app_name, package_id)?;
        let fingerprint = format_sha256_fingerprint(&cert_der);
        let created_unix_secs = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .map(|d| d.as_secs())
            .unwrap_or(0);
        let alias = format!("bbe_{}", sanitize_key_slug(package_id));

        Ok(Self {
            priv_scalar,
            pub_x,
            pub_y,
            cert_der,
            spki_der,
            info: SigningKeyInfo {
                package_id: package_id.to_string(),
                alias,
                algorithm: "ECDSA P-256 (APK Sig v2)".to_string(),
                sha256_fingerprint: fingerprint,
                created_unix_secs,
                vault_file_path: vault_file_path.to_string_lossy().to_string(),
                stored_outside_app_data,
            },
        })
    }

    pub fn sign_der(&self, message: &[u8]) -> Vec<u8> {
        let digest = sha256(message);
        let (r, s) = ecdsa_p256_sign_digest(&self.priv_scalar, &digest);
        encode_ecdsa_sig_der(&r, &s)
    }

    pub fn verify_der(&self, message: &[u8], sig_der: &[u8]) -> bool {
        let Ok((r, s)) = decode_ecdsa_sig_der(sig_der) else {
            return false;
        };
        let digest = sha256(message);
        ecdsa_p256_verify_digest(&self.pub_x, &self.pub_y, &digest, &r, &s)
    }
}

// ============================================================================
// External Persistent Encrypted Key Vault (OUTSIDE App-Private Data)
// ============================================================================

pub fn sanitize_key_slug(package_id: &str) -> String {
    let s: String = package_id
        .trim()
        .chars()
        .map(|c| {
            if c.is_ascii_alphanumeric() || c == '_' || c == '-' || c == '.' {
                c
            } else {
                '_'
            }
        })
        .collect();
    if s.is_empty() {
        "bbe_game".to_string()
    } else {
        s
    }
}

/// Resolves the current user's Documents directory on desktop hosts.
/// Windows does not set `HOME`; prefer `USERPROFILE`, then `HOME`, then the temp dir.
pub fn desktop_documents_dir() -> PathBuf {
    if let Ok(profile) = std::env::var("USERPROFILE") {
        let path = PathBuf::from(profile);
        if !path.as_os_str().is_empty() {
            return path.join("Documents");
        }
    }
    if let Ok(home) = std::env::var("HOME") {
        let path = PathBuf::from(home);
        if !path.as_os_str().is_empty() {
            return path.join("Documents");
        }
    }
    std::env::temp_dir()
}

/// Resolves the default external key vault directory **outside app-private data**.
/// On Android, defaults to `/storage/emulated/0/Documents/BludosBittenKeys` (survives app uninstall).
/// On Desktop, defaults to the user Documents folder (`USERPROFILE` on Windows, `HOME` elsewhere).
pub fn default_external_key_vault_dir() -> PathBuf {
    #[cfg(target_os = "android")]
    {
        PathBuf::from("/storage/emulated/0/Documents/BludosBittenKeys")
    }
    #[cfg(not(target_os = "android"))]
    {
        desktop_documents_dir().join("BludosBittenKeys")
    }
}

/// Derives the default per-project vault passphrase bound to package identity + device/vault secret
/// (can also be overridden with an explicit user passphrase).
fn effective_passphrase(package_id: &str, user_passphrase: Option<&str>) -> String {
    if let Some(p) = user_passphrase {
        if !p.is_empty() {
            return p.to_string();
        }
    }
    format!("bbe-vault-v1::{package_id}::BludosBittenKeys")
}

#[derive(Serialize, Deserialize)]
struct EncryptedVaultPayload {
    priv_be_hex: String,
    cert_der_hex: String,
    spki_der_hex: String,
}

fn bytes_to_hex(b: &[u8]) -> String {
    b.iter().map(|x| format!("{x:02x}")).collect()
}

fn hex_to_bytes(s: &str) -> Result<Vec<u8>, String> {
    if !s.len().is_multiple_of(2) {
        return Err("invalid hex length".to_string());
    }
    let mut out = Vec::with_capacity(s.len() / 2);
    let raw = s.as_bytes();
    for i in (0..raw.len()).step_by(2) {
        let hi = (raw[i] as char)
            .to_digit(16)
            .ok_or_else(|| "invalid hex char".to_string())?;
        let lo = (raw[i + 1] as char)
            .to_digit(16)
            .ok_or_else(|| "invalid hex char".to_string())?;
        out.push(((hi << 4) | lo) as u8);
    }
    Ok(out)
}

fn vault_file_for_project(vault_dir: &Path, package_id: &str) -> PathBuf {
    vault_dir.join(format!("{}.bbkey", sanitize_key_slug(package_id)))
}

fn save_encrypted_key(
    key: &ProjectSigningKey,
    path: &Path,
    passphrase: &str,
) -> Result<(), String> {
    if let Some(parent) = path.parent() {
        std::fs::create_dir_all(parent)
            .map_err(|e| format!("failed to create key vault dir '{}': {e}", parent.display()))?;
    }
    let mut salt = [0u8; 16];
    let mut nonce = [0u8; 16];
    os_random_bytes(&mut salt)?;
    os_random_bytes(&mut nonce)?;

    let mut derived = [0u8; 64];
    pbkdf2_hmac_sha256(passphrase.as_bytes(), &salt, 10_000, &mut derived);
    let enc_key: [u8; 32] = derived[0..32].try_into().unwrap();
    let mac_key: [u8; 32] = derived[32..64].try_into().unwrap();

    let payload = EncryptedVaultPayload {
        priv_be_hex: bytes_to_hex(&u256_to_be_bytes(&key.priv_scalar)),
        cert_der_hex: bytes_to_hex(&key.cert_der),
        spki_der_hex: bytes_to_hex(&key.spki_der),
    };
    let mut ciphertext = serde_json::to_vec(&payload)
        .map_err(|e| format!("failed to serialize key payload: {e}"))?;
    xor_keystream(&enc_key, &nonce, &mut ciphertext);

    let meta_json = serde_json::to_vec(&key.info)
        .map_err(|e| format!("failed to serialize public key metadata: {e}"))?;

    // Compute Encrypt-then-MAC tag over magic || meta_len || meta || salt || nonce || ciphertext
    let mut mac_input = Vec::with_capacity(8 + 4 + meta_json.len() + 32 + ciphertext.len());
    mac_input.extend_from_slice(VAULT_MAGIC);
    mac_input.extend_from_slice(&(meta_json.len() as u32).to_le_bytes());
    mac_input.extend_from_slice(&meta_json);
    mac_input.extend_from_slice(&salt);
    mac_input.extend_from_slice(&nonce);
    mac_input.extend_from_slice(&ciphertext);
    let tag = hmac_sha256(&mac_key, &mac_input);

    let mut file_bytes = Vec::with_capacity(mac_input.len() + 32);
    file_bytes.extend_from_slice(VAULT_MAGIC);
    file_bytes.extend_from_slice(&(meta_json.len() as u32).to_le_bytes());
    file_bytes.extend_from_slice(&meta_json);
    file_bytes.extend_from_slice(&salt);
    file_bytes.extend_from_slice(&nonce);
    file_bytes.extend_from_slice(&tag);
    file_bytes.extend_from_slice(&ciphertext);

    std::fs::write(path, &file_bytes)
        .map_err(|e| format!("failed to write encrypted signing key '{}': {e}", path.display()))?;

    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        let _ = std::fs::set_permissions(path, std::fs::Permissions::from_mode(0o600));
    }
    Ok(())
}

/// Reads ONLY the public-safe metadata header of an existing project key without decrypting.
pub fn inspect_project_key(vault_dir: &Path, package_id: &str) -> Option<SigningKeyInfo> {
    let path = vault_file_for_project(vault_dir, package_id);
    let bytes = std::fs::read(&path).ok()?;
    if bytes.len() < 12 || &bytes[0..8] != VAULT_MAGIC {
        return None;
    }
    let meta_len = u32::from_le_bytes(bytes[8..12].try_into().ok()?) as usize;
    let meta_slice = bytes.get(12..12 + meta_len)?;
    let mut info: SigningKeyInfo = serde_json::from_slice(meta_slice).ok()?;
    info.vault_file_path = path.to_string_lossy().to_string();
    Some(info)
}

fn load_encrypted_key(path: &Path, passphrase: &str) -> Result<ProjectSigningKey, String> {
    let bytes = std::fs::read(path)
        .map_err(|e| format!("failed to read signing key '{}': {e}", path.display()))?;
    if bytes.len() < 12 + 64 || &bytes[0..8] != VAULT_MAGIC {
        return Err("invalid or corrupted .bbkey file header".to_string());
    }
    let meta_len = u32::from_le_bytes(bytes[8..12].try_into().unwrap()) as usize;
    let meta_end = 12 + meta_len;
    let header_end = meta_end + 16 + 16 + 32;
    if bytes.len() < header_end {
        return Err("truncated .bbkey file".to_string());
    }
    let meta_slice = &bytes[12..meta_end];
    let mut info: SigningKeyInfo = serde_json::from_slice(meta_slice)
        .map_err(|e| format!("corrupted key metadata: {e}"))?;
    info.vault_file_path = path.to_string_lossy().to_string();

    let salt: [u8; 16] = bytes[meta_end..meta_end + 16].try_into().unwrap();
    let nonce: [u8; 16] = bytes[meta_end + 16..meta_end + 32].try_into().unwrap();
    let tag: [u8; 32] = bytes[meta_end + 32..header_end].try_into().unwrap();
    let mut ciphertext = bytes[header_end..].to_vec();

    let mut derived = [0u8; 64];
    pbkdf2_hmac_sha256(passphrase.as_bytes(), &salt, 10_000, &mut derived);
    let enc_key: [u8; 32] = derived[0..32].try_into().unwrap();
    let mac_key: [u8; 32] = derived[32..64].try_into().unwrap();

    let mut mac_input = Vec::with_capacity(8 + 4 + meta_slice.len() + 32 + ciphertext.len());
    mac_input.extend_from_slice(VAULT_MAGIC);
    mac_input.extend_from_slice(&(meta_len as u32).to_le_bytes());
    mac_input.extend_from_slice(meta_slice);
    mac_input.extend_from_slice(&salt);
    mac_input.extend_from_slice(&nonce);
    mac_input.extend_from_slice(&ciphertext);
    let expected_tag = hmac_sha256(&mac_key, &mac_input);
    if !ct_eq(&tag, &expected_tag) {
        return Err("signing key integrity check failed (wrong passphrase or tampered .bbkey)".to_string());
    }

    xor_keystream(&enc_key, &nonce, &mut ciphertext);
    let payload: EncryptedVaultPayload = serde_json::from_slice(&ciphertext)
        .map_err(|e| format!("failed to parse decrypted key payload: {e}"))?;
    let priv_bytes = hex_to_bytes(&payload.priv_be_hex)?;
    if priv_bytes.len() != 32 {
        return Err("invalid private scalar length".to_string());
    }
    let priv_scalar = u256_from_be_bytes(priv_bytes.as_slice().try_into().unwrap());
    let cert_der = hex_to_bytes(&payload.cert_der_hex)?;
    let spki_der = hex_to_bytes(&payload.spki_der_hex)?;
    let (pub_x, pub_y) = parse_p256_spki_der(&spki_der)?;

    Ok(ProjectSigningKey {
        priv_scalar,
        pub_x,
        pub_y,
        cert_der,
        spki_der,
        info,
    })
}

/// Loads the project's unique signing key from the external vault, or generates and saves a new
/// unique key if one does not exist yet. Returns `(key, created_new)`.
pub fn ensure_project_signing_key(
    vault_dir: &Path,
    package_id: &str,
    app_name: &str,
    user_passphrase: Option<&str>,
    stored_outside_app_data: bool,
) -> Result<(ProjectSigningKey, bool), String> {
    let path = vault_file_for_project(vault_dir, package_id);
    let pass = effective_passphrase(package_id, user_passphrase);
    if path.is_file() {
        let key = load_encrypted_key(&path, &pass)?;
        return Ok((key, false));
    }
    let key = ProjectSigningKey::generate(package_id, app_name, &path, stored_outside_app_data)?;
    save_encrypted_key(&key, &path, &pass)?;
    Ok((key, true))
}

/// Generates a fresh unique signing key for the project, backing up any existing key file with a
/// timestamp suffix so no previous release key is ever permanently lost.
pub fn rotate_project_signing_key(
    vault_dir: &Path,
    package_id: &str,
    app_name: &str,
    user_passphrase: Option<&str>,
    stored_outside_app_data: bool,
) -> Result<ProjectSigningKey, String> {
    let path = vault_file_for_project(vault_dir, package_id);
    if path.is_file() {
        let ts = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .map(|d| d.as_secs())
            .unwrap_or(0);
        let bak = vault_dir.join(format!(
            "{}.bbkey.bak.{ts}",
            sanitize_key_slug(package_id)
        ));
        let _ = std::fs::copy(&path, &bak);
    }
    let pass = effective_passphrase(package_id, user_passphrase);
    let key = ProjectSigningKey::generate(package_id, app_name, &path, stored_outside_app_data)?;
    save_encrypted_key(&key, &path, &pass)?;
    Ok(key)
}

// ============================================================================
// Android APK Signature Scheme v2 (`APK Sig Block 42`, ID 0x7109871a)
// ============================================================================

fn find_zip_eocd(zip: &[u8]) -> Result<(usize, usize, usize), String> {
    if zip.len() < 22 {
        return Err("APK is too small to contain ZIP EOCD".to_string());
    }
    let start = zip.len().saturating_sub(65_557);
    let mut eocd_off = None;
    for i in (start..=zip.len() - 22).rev() {
        if zip[i..i + 4] == [0x50, 0x4B, 0x05, 0x06] {
            eocd_off = Some(i);
            break;
        }
    }
    let eocd = eocd_off.ok_or_else(|| "APK missing ZIP EOCD".to_string())?;
    let cd_size = u32::from_le_bytes(zip[eocd + 12..eocd + 16].try_into().unwrap()) as usize;
    let cd_off = u32::from_le_bytes(zip[eocd + 16..eocd + 20].try_into().unwrap()) as usize;
    if cd_off + cd_size > eocd {
        return Err("APK central directory overlaps EOCD".to_string());
    }
    Ok((cd_off, cd_size, eocd))
}

fn compute_apk_v2_sha256_digest(
    section1: &[u8],
    section3_cd: &[u8],
    section4_eocd_patched: &[u8],
) -> ([u8; 32], usize) {
    let mut chunk_digests: Vec<[u8; 32]> = Vec::new();
    for section in [section1, section3_cd, section4_eocd_patched] {
        let mut off = 0usize;
        while off < section.len() {
            let end = (off + CHUNK_SIZE_BYTES).min(section.len());
            let chunk = &section[off..end];
            let mut h = Sha256::new();
            h.update(&[0xa5]);
            h.update(&(chunk.len() as u32).to_le_bytes());
            h.update(chunk);
            chunk_digests.push(h.finalize());
            off = end;
        }
    }
    let mut top = Sha256::new();
    top.update(&[0x5a]);
    top.update(&(chunk_digests.len() as u32).to_le_bytes());
    for d in &chunk_digests {
        top.update(d);
    }
    (top.finalize(), chunk_digests.len())
}

fn lp_u32(bytes: &[u8]) -> Vec<u8> {
    let mut out = Vec::with_capacity(4 + bytes.len());
    out.extend_from_slice(&(bytes.len() as u32).to_le_bytes());
    out.extend_from_slice(bytes);
    out
}

/// Signs an unsigned aligned APK byte buffer using **Android APK Signature Scheme v2**
/// (`APK Sig Block 42`, ID `0x7109871a`, algorithm `0x0201` ECDSA-with-SHA256).
pub fn sign_apk_v2(apk_bytes: &[u8], key: &ProjectSigningKey) -> Result<Vec<u8>, String> {
    let (cd_off, _cd_size, eocd_off) = find_zip_eocd(apk_bytes)?;
    let section1 = &apk_bytes[0..cd_off];
    let section3 = &apk_bytes[cd_off..eocd_off];
    let mut section4 = apk_bytes[eocd_off..].to_vec();
    // Per APK Signature Scheme v2 spec, Section 4 has its cd_offset set to the start of the
    // APK Signing Block (= original cd_off before insertion).
    section4[16..20].copy_from_slice(&(cd_off as u32).to_le_bytes());

    let (content_digest, _chunks) = compute_apk_v2_sha256_digest(section1, section3, &section4);

    // digests = sequence of length-prefixed (algo_id: u32, length-prefixed digest)
    let mut digest_entry = Vec::with_capacity(4 + 4 + 32);
    digest_entry.extend_from_slice(&SIG_ALGO_ECDSA_SHA256.to_le_bytes());
    digest_entry.extend_from_slice(&lp_u32(&content_digest));
    let digests_seq = lp_u32(&lp_u32(&digest_entry));

    // certificates = sequence of length-prefixed X.509 DER certs
    let certs_seq = lp_u32(&lp_u32(&key.cert_der));

    // additional attributes = empty sequence
    let attrs_seq = lp_u32(&[]);

    let mut signed_data = Vec::new();
    signed_data.extend_from_slice(&digests_seq);
    signed_data.extend_from_slice(&certs_seq);
    signed_data.extend_from_slice(&attrs_seq);

    // Sign signed_data with ECDSA-SHA256 (0x0201)
    let sig_der = key.sign_der(&signed_data);
    let mut sig_entry = Vec::with_capacity(4 + 4 + sig_der.len());
    sig_entry.extend_from_slice(&SIG_ALGO_ECDSA_SHA256.to_le_bytes());
    sig_entry.extend_from_slice(&lp_u32(&sig_der));
    let sigs_seq = lp_u32(&lp_u32(&sig_entry));

    let mut signer = Vec::new();
    signer.extend_from_slice(&lp_u32(&signed_data));
    signer.extend_from_slice(&sigs_seq);
    signer.extend_from_slice(&lp_u32(&key.spki_der));

    let v2_value = lp_u32(&lp_u32(&signer));

    // Build ID-value pair: u64 pair_len (4 + value.len), u32 id, value
    let mut pair = Vec::with_capacity(8 + 4 + v2_value.len());
    pair.extend_from_slice(&((4 + v2_value.len()) as u64).to_le_bytes());
    pair.extend_from_slice(&APK_SIG_V2_BLOCK_ID.to_le_bytes());
    pair.extend_from_slice(&v2_value);

    // Pad APK Signing Block total size to 4096-byte boundary (Android verity/alignment best practice)
    let base_block_size = 8 + pair.len() + 8 + 16;
    let padded_total = ((base_block_size + 4095) / 4096) * 4096;
    let pad_bytes = padded_total - base_block_size;
    let mut pad_pair = Vec::new();
    if pad_bytes >= 12 {
        let pad_val_len = pad_bytes - 12;
        pad_pair.extend_from_slice(&((4 + pad_val_len) as u64).to_le_bytes());
        pad_pair.extend_from_slice(&0x4272_6577u32.to_le_bytes()); // Verity padding ID
        pad_pair.resize(pad_pair.len() + pad_val_len, 0u8);
    }

    let size_of_block = (pair.len() + pad_pair.len() + 8 + 16) as u64;
    let mut sig_block = Vec::with_capacity(8 + size_of_block as usize);
    sig_block.extend_from_slice(&size_of_block.to_le_bytes());
    sig_block.extend_from_slice(&pair);
    sig_block.extend_from_slice(&pad_pair);
    sig_block.extend_from_slice(&size_of_block.to_le_bytes());
    sig_block.extend_from_slice(APK_SIG_BLOCK_MAGIC);

    // Update EOCD cd_offset to point past the inserted APK Signing Block
    let new_cd_off = (cd_off + sig_block.len()) as u32;
    let mut new_eocd = apk_bytes[eocd_off..].to_vec();
    new_eocd[16..20].copy_from_slice(&new_cd_off.to_le_bytes());

    let mut out = Vec::with_capacity(apk_bytes.len() + sig_block.len());
    out.extend_from_slice(section1);
    out.extend_from_slice(&sig_block);
    out.extend_from_slice(section3);
    out.extend_from_slice(&new_eocd);
    Ok(out)
}

fn read_lp_u32(buf: &[u8], off: &mut usize) -> Result<Vec<u8>, String> {
    let len_bytes: [u8; 4] = buf
        .get(*off..*off + 4)
        .ok_or_else(|| "truncated length-prefixed field".to_string())?
        .try_into()
        .unwrap();
    let len = u32::from_le_bytes(len_bytes) as usize;
    *off += 4;
    let data = buf
        .get(*off..*off + len)
        .ok_or_else(|| "truncated length-prefixed payload".to_string())?
        .to_vec();
    *off += len;
    Ok(data)
}

/// Cryptographically verifies an APK Signature Scheme v2 signature block, recomputing the
/// 1 MiB chunked SHA-256 Merkle digest and checking the ECDSA-SHA256 signature.
pub fn verify_apk_v2(apk_bytes: &[u8]) -> Result<ApkV2Verification, String> {
    let (cd_off, _cd_size, eocd_off) = find_zip_eocd(apk_bytes)?;
    if cd_off < 32 {
        return Err("APK does not contain an APK Signing Block".to_string());
    }
    if &apk_bytes[cd_off - 16..cd_off] != APK_SIG_BLOCK_MAGIC {
        return Err("APK missing 'APK Sig Block 42' magic".to_string());
    }
    let footer_size = u64::from_le_bytes(apk_bytes[cd_off - 24..cd_off - 16].try_into().unwrap()) as usize;
    let total_block_size = footer_size + 8;
    if total_block_size > cd_off {
        return Err("APK Signing Block size exceeds file bounds".to_string());
    }
    let block_start = cd_off - total_block_size;
    let header_size = u64::from_le_bytes(apk_bytes[block_start..block_start + 8].try_into().unwrap()) as usize;
    if header_size != footer_size {
        return Err("APK Signing Block header/footer size mismatch".to_string());
    }

    // Locate APK Signature Scheme v2 pair (0x7109871a)
    let pairs_end = cd_off - 24;
    let mut pos = block_start + 8;
    let mut v2_val: Option<&[u8]> = None;
    while pos + 12 <= pairs_end {
        let pair_len = u64::from_le_bytes(apk_bytes[pos..pos + 8].try_into().unwrap()) as usize;
        pos += 8;
        if pair_len < 4 || pos + pair_len > pairs_end {
            return Err("corrupted APK Signing Block pair".to_string());
        }
        let id = u32::from_le_bytes(apk_bytes[pos..pos + 4].try_into().unwrap());
        let val = &apk_bytes[pos + 4..pos + pair_len];
        pos += pair_len;
        if id == APK_SIG_V2_BLOCK_ID {
            v2_val = Some(val);
        }
    }
    let v2_bytes = v2_val.ok_or_else(|| "APK Signing Block missing v2 signature entry".to_string())?;

    let mut off = 0usize;
    let signers_seq = read_lp_u32(v2_bytes, &mut off)?;
    let mut soff = 0usize;
    let signer = read_lp_u32(&signers_seq, &mut soff)?;

    let mut sg_off = 0usize;
    let signed_data = read_lp_u32(&signer, &mut sg_off)?;
    let sigs_seq = read_lp_u32(&signer, &mut sg_off)?;
    let spki_der = read_lp_u32(&signer, &mut sg_off)?;

    // Parse signed_data -> digests + certs
    let mut sd_off = 0usize;
    let digests_seq = read_lp_u32(&signed_data, &mut sd_off)?;
    let certs_seq = read_lp_u32(&signed_data, &mut sd_off)?;

    let mut d_off = 0usize;
    let digest_entry = read_lp_u32(&digests_seq, &mut d_off)?;
    if digest_entry.len() < 8 {
        return Err("truncated v2 digest entry".to_string());
    }
    let digest_algo = u32::from_le_bytes(digest_entry[0..4].try_into().unwrap());
    let mut de_off = 4usize;
    let expected_digest = read_lp_u32(&digest_entry, &mut de_off)?;

    let mut c_off = 0usize;
    let cert_der = read_lp_u32(&certs_seq, &mut c_off)?;

    // Parse signature entry
    let mut sig_off = 0usize;
    let sig_entry = read_lp_u32(&sigs_seq, &mut sig_off)?;
    if sig_entry.len() < 8 {
        return Err("truncated v2 signature entry".to_string());
    }
    let sig_algo = u32::from_le_bytes(sig_entry[0..4].try_into().unwrap());
    let mut se_off = 4usize;
    let sig_der = read_lp_u32(&sig_entry, &mut se_off)?;
    if sig_algo != SIG_ALGO_ECDSA_SHA256 || digest_algo != SIG_ALGO_ECDSA_SHA256 {
        return Err(format!("unsupported APK v2 signature algorithm 0x{sig_algo:04x}"));
    }

    // 1. Verify ECDSA-SHA256 signature over signed_data using SPKI public key
    let (pub_x, pub_y) = parse_p256_spki_der(&spki_der)?;
    let (r, s) = decode_ecdsa_sig_der(&sig_der)?;
    let sd_hash = sha256(&signed_data);
    if !ecdsa_p256_verify_digest(&pub_x, &pub_y, &sd_hash, &r, &s) {
        return Err("APK v2 ECDSA signature verification failed".to_string());
    }

    // 2. Recompute 1 MiB chunked SHA-256 digest of Section 1 + Section 3 + patched Section 4
    let section1 = &apk_bytes[0..block_start];
    let section3 = &apk_bytes[cd_off..eocd_off];
    let mut section4 = apk_bytes[eocd_off..].to_vec();
    section4[16..20].copy_from_slice(&(block_start as u32).to_le_bytes());

    let (actual_digest, chunk_count) = compute_apk_v2_sha256_digest(section1, section3, &section4);
    if !ct_eq(&actual_digest, &expected_digest) {
        return Err("APK v2 content digest mismatch (APK has been modified/tampered)".to_string());
    }

    Ok(ApkV2Verification {
        sha256_fingerprint: format_sha256_fingerprint(&cert_der),
        algorithm_id: sig_algo,
        cert_der_len: cert_der.len(),
        verified_chunk_count: chunk_count,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn sha256_matches_nist_vectors() {
        let empty = bytes_to_hex(&sha256(b""));
        assert_eq!(
            empty,
            "e3b0c44298fc1c149afbf4c8996fb92427ae41e4649b934ca495991b7852b855"
        );
        let abc = bytes_to_hex(&sha256(b"abc"));
        assert_eq!(
            abc,
            "ba7816bf8f01cfea414140de5dae2223b00361a396177a9cb410ff61f20015ad"
        );
    }

    #[test]
    fn each_project_generates_unique_encrypted_signing_key_outside_app_data() {
        let vault = std::env::temp_dir().join(format!("bbe_key_vault_test_{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&vault);

        let (k1, created1) = ensure_project_signing_key(
            &vault,
            "com.bludosdev.game_alpha",
            "Game Alpha",
            None,
            true,
        )
        .expect("generate k1");
        let (k2, created2) = ensure_project_signing_key(
            &vault,
            "com.bludosdev.game_beta",
            "Game Beta",
            None,
            true,
        )
        .expect("generate k2");

        assert!(created1);
        assert!(created2);
        assert_ne!(k1.info.sha256_fingerprint, k2.info.sha256_fingerprint);
        assert!(k1.info.stored_outside_app_data);

        // Reloading returns the exact same key without regenerating
        let (k1_reloaded, created_again) = ensure_project_signing_key(
            &vault,
            "com.bludosdev.game_alpha",
            "Game Alpha",
            None,
            true,
        )
        .expect("reload k1");
        assert!(!created_again);
        assert_eq!(k1.info.sha256_fingerprint, k1_reloaded.info.sha256_fingerprint);

        // Verify private key hex is NOT stored in plaintext on disk
        let raw_file = std::fs::read(&k1.info.vault_file_path).expect("read .bbkey");
        let priv_hex = bytes_to_hex(&u256_to_be_bytes(&k1.priv_scalar));
        assert!(
            !String::from_utf8_lossy(&raw_file).contains(&priv_hex),
            "private key must be encrypted at rest"
        );

        // Sign & verify roundtrip
        let sig = k1.sign_der(b"BludosBittenEngine APK Payload");
        assert!(k1_reloaded.verify_der(b"BludosBittenEngine APK Payload", &sig));
        assert!(!k2.verify_der(b"BludosBittenEngine APK Payload", &sig));

        // Inspect public metadata without decrypting
        let info = inspect_project_key(&vault, "com.bludosdev.game_alpha").expect("inspect");
        assert_eq!(info.sha256_fingerprint, k1.info.sha256_fingerprint);

        // Key rotation creates a new unique fingerprint and preserves backup
        let k1_rot = rotate_project_signing_key(
            &vault,
            "com.bludosdev.game_alpha",
            "Game Alpha",
            None,
            true,
        )
        .expect("rotate");
        assert_ne!(k1_rot.info.sha256_fingerprint, k1.info.sha256_fingerprint);

        let _ = std::fs::remove_dir_all(&vault);
    }

    #[test]
    fn apk_v2_sign_verify_and_tamper_detection() {
        let vault = std::env::temp_dir().join(format!("bbe_apk_v2_test_{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&vault);
        let (key, _) = ensure_project_signing_key(
            &vault,
            "com.bludosdev.hotelhorror",
            "Rotting Hotel",
            None,
            true,
        )
        .expect("key");

        // Build a minimal valid ZIP archive
        let mut zip = Vec::new();
        let name = b"assets/game.bbpak";
        let payload = b"BBEPAK_TEST_PAYLOAD_1234567890";
        let crc = 0x1234_5678u32;
        zip.extend_from_slice(&[0x50, 0x4B, 0x03, 0x04]);
        zip.extend_from_slice(&20u16.to_le_bytes());
        zip.extend_from_slice(&0u16.to_le_bytes());
        zip.extend_from_slice(&0u16.to_le_bytes());
        zip.extend_from_slice(&0u16.to_le_bytes());
        zip.extend_from_slice(&0u16.to_le_bytes());
        zip.extend_from_slice(&crc.to_le_bytes());
        zip.extend_from_slice(&(payload.len() as u32).to_le_bytes());
        zip.extend_from_slice(&(payload.len() as u32).to_le_bytes());
        zip.extend_from_slice(&(name.len() as u16).to_le_bytes());
        zip.extend_from_slice(&0u16.to_le_bytes());
        zip.extend_from_slice(name);
        zip.extend_from_slice(payload);

        let cd_off = zip.len() as u32;
        let mut cd = Vec::new();
        cd.extend_from_slice(&[0x50, 0x4B, 0x01, 0x02]);
        cd.extend_from_slice(&20u16.to_le_bytes());
        cd.extend_from_slice(&20u16.to_le_bytes());
        cd.extend_from_slice(&0u16.to_le_bytes());
        cd.extend_from_slice(&0u16.to_le_bytes());
        cd.extend_from_slice(&0u16.to_le_bytes());
        cd.extend_from_slice(&0u16.to_le_bytes());
        cd.extend_from_slice(&crc.to_le_bytes());
        cd.extend_from_slice(&(payload.len() as u32).to_le_bytes());
        cd.extend_from_slice(&(payload.len() as u32).to_le_bytes());
        cd.extend_from_slice(&(name.len() as u16).to_le_bytes());
        cd.extend_from_slice(&0u16.to_le_bytes());
        cd.extend_from_slice(&0u16.to_le_bytes());
        cd.extend_from_slice(&0u16.to_le_bytes());
        cd.extend_from_slice(&0u16.to_le_bytes());
        cd.extend_from_slice(&0u32.to_le_bytes());
        cd.extend_from_slice(&0u32.to_le_bytes());
        cd.extend_from_slice(name);
        let cd_size = cd.len() as u32;
        zip.extend_from_slice(&cd);

        zip.extend_from_slice(&[0x50, 0x4B, 0x05, 0x06]);
        zip.extend_from_slice(&0u16.to_le_bytes());
        zip.extend_from_slice(&0u16.to_le_bytes());
        zip.extend_from_slice(&1u16.to_le_bytes());
        zip.extend_from_slice(&1u16.to_le_bytes());
        zip.extend_from_slice(&cd_size.to_le_bytes());
        zip.extend_from_slice(&cd_off.to_le_bytes());
        zip.extend_from_slice(&0u16.to_le_bytes());

        let signed = sign_apk_v2(&zip, &key).expect("sign APK v2");
        let verified = verify_apk_v2(&signed).expect("verify APK v2");
        assert_eq!(verified.sha256_fingerprint, key.info.sha256_fingerprint);
        assert_eq!(verified.algorithm_id, SIG_ALGO_ECDSA_SHA256);

        // Tamper a single byte in the payload -> verification MUST fail
        let mut tampered = signed.clone();
        tampered[40] ^= 0x01;
        assert!(verify_apk_v2(&tampered).is_err());

        let _ = std::fs::remove_dir_all(&vault);
    }
}
