#![no_std]

//! Raw FFI bindings to the Kanti Tiny C99 voice engine (`engine/kt.h`).
//!
//! This crate is `no_std` compatible and compiles `engine/kt.c` and `engine/g2p.c`
//! with `-DKT_WEIGHTS="kt_weights.h"` and `-ffp-contract=off`.
//!
//! # Safety
//!
//! The underlying C engine stores synthesis state in static buffers and is NOT thread-safe.
//! Callers must serialise all calls to `kt_init`, `kt_say`, and `kt_ids` behind a lock.

use core::ffi::{c_char, c_int, c_void};

pub const KT_SAMPLE_RATE: u32 = 24_000;
pub const KT_DEFAULT_SEED: u32 = 0x5EED_1234;
pub const KT_HOP: usize = 192;

pub type KtSink = Option<unsafe extern "C" fn(pcm: *const i16, n: c_int, user: *mut c_void)>;

extern "C" {
    pub fn kt_init();
    pub fn kt_say(text: *const c_char, seed: u32, out: KtSink, user: *mut c_void) -> c_int;
    pub fn kt_ids(
        ids: *const u8,
        n: c_int,
        seed: u32,
        out: KtSink,
        user: *mut c_void,
    ) -> c_int;
}
