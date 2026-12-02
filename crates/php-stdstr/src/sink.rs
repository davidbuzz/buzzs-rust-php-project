// buzzs-rust-php-project - Copyright (c) 2025-2026 David Buzz <davidbuzz@gmail.com>
// Licensed under the BSD-3-Clause, the license PHP master uses; see LICENSE.
//! Where an algorithm writes its result bytes.
//!
//! The `Vec<u8>` returning functions of this crate are copied into a
//! `zend_string` by the VM; a function generic over a [`ByteSink`] can write
//! into the string's own block instead (the C functions write into the
//! `zend_string` they return), with no intermediate buffer.

/// A growable destination for result bytes.
pub trait ByteSink {
    /// Called once before the first write with the number of bytes the
    /// result is expected to take (a hint, not a limit).
    fn init(&mut self, capacity: usize);
    /// Appends one byte.
    fn push_byte(&mut self, b: u8);
    /// Appends `s`.
    fn push_slice(&mut self, s: &[u8]);
}

impl ByteSink for Vec<u8> {
    #[inline]
    fn init(&mut self, capacity: usize) {
        self.reserve(capacity);
    }

    #[inline]
    fn push_byte(&mut self, b: u8) {
        self.push(b);
    }

    #[inline]
    fn push_slice(&mut self, s: &[u8]) {
        self.extend_from_slice(s);
    }
}
