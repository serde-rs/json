//! Heap scratch space owned by the deserializer, with a type-level policy for
//! erasing it.

use alloc::vec::Vec;
use core::ops::Deref;
use core::ptr;
use core::sync::atomic::{compiler_fence, Ordering};

/// Policy for the heap scratch space a [`Deserializer`] uses internally.
///
/// [`DefaultScratch`] is the default and has no erasure overhead.
/// [`ZeroizingScratch`] overwrites the scratch space with zeros before any of
/// its allocations is reused for other content or returned to the allocator.
///
/// Select a policy per deserializer with [`Deserializer::with_scratch`].
///
/// # Covered storage
///
/// The policy governs the heap buffers that the deserializer itself owns while
/// parsing:
///
/// - the buffer into which strings containing escape sequences, and all
///   strings read through [`IoRead`], are unescaped before being handed to a
///   visitor;
/// - the digits of 128-bit integers, of every number under the
///   `arbitrary_precision` feature, and, with the `float_roundtrip` feature,
///   of floats too long for the fast path;
/// - the nesting stack used to skip ignored values;
/// - with the `raw_value` feature, the copy of a [`RawValue`] accumulated
///   while reading through [`IoRead`].
///
/// Under [`ZeroizingScratch`] these buffers are wiped before the deserializer
/// reuses them, when they outgrow an allocation, and when the deserializer is
/// dropped, including during unwinding. A live deserializer retains the most
/// recent contents, including after an error, until then.
///
/// # Uncovered storage
///
/// - The caller's input and the reader it is read from.
/// - Values produced by deserialization, including partially built values a
///   visitor discards, the `String` or `Box<RawValue>` handed to a visitor,
///   and the text of a `Number` returned under `arbitrary_precision`.
/// - [`Error`] messages, which may quote input text.
/// - Big-integer arithmetic in the `float_roundtrip` slow path.
/// - Serialization. The serializer writes directly to the caller's
///   [`io::Write`]; pass a writer that erases its own buffers to
///   [`to_writer`] instead of using [`to_vec`] or [`to_string`].
/// - Copies on the stack or in registers, copies made by the allocator or the
///   operating system, and memory that is leaked or never dropped.
///
/// [`Deserializer`]: crate::Deserializer
/// [`Deserializer::with_scratch`]: crate::Deserializer::with_scratch
/// [`IoRead`]: crate::de::IoRead
/// [`RawValue`]: crate::value::RawValue
/// [`Error`]: crate::Error
/// [`io::Write`]: std::io::Write
/// [`to_writer`]: crate::to_writer
/// [`to_vec`]: crate::to_vec
/// [`to_string`]: crate::to_string
///
/// This trait is sealed and cannot be implemented for types outside of
/// `serde_json`.
pub trait Scratch: Wipe {}

/// Scratch policy that frees scratch space without erasing it.
#[derive(Copy, Clone, Debug, Default)]
pub struct DefaultScratch;

/// Scratch policy that overwrites scratch space with zeros before releasing
/// or reusing it.
#[derive(Copy, Clone, Debug, Default)]
pub struct ZeroizingScratch;

impl Scratch for DefaultScratch {}
impl Scratch for ZeroizingScratch {}

mod private {
    pub trait Wipe: Copy {
        fn wipes(self) -> bool;
    }
}

pub use self::private::Wipe;

impl Wipe for DefaultScratch {
    #[inline]
    fn wipes(self) -> bool {
        false
    }
}

impl Wipe for ZeroizingScratch {
    #[inline]
    fn wipes(self) -> bool {
        true
    }
}

/// Policy chosen at runtime, for buffers whose owner cannot be generic over a
/// [`Scratch`] type.
impl Wipe for bool {
    #[inline]
    fn wipes(self) -> bool {
        self
    }
}

/// Byte buffer that erases its contents according to `P`.
///
/// Under a wiping policy, the spare capacity holds only bytes that were never
/// written or were wiped.
pub struct ScratchBuf<P: Wipe> {
    vec: Vec<u8>,
    policy: P,
}

impl<P: Wipe> ScratchBuf<P> {
    #[inline]
    pub fn new(policy: P) -> Self {
        ScratchBuf {
            vec: Vec::new(),
            policy,
        }
    }

    #[inline]
    pub fn policy(&self) -> P {
        self.policy
    }

    #[inline]
    pub fn clear(&mut self) {
        if self.policy.wipes() {
            wipe(&mut self.vec);
        }
        self.vec.clear();
    }

    #[inline]
    pub fn push(&mut self, byte: u8) {
        self.reserve(1);
        self.vec.push(byte);
    }

    #[inline]
    pub fn extend_from_slice(&mut self, bytes: &[u8]) {
        self.reserve(bytes.len());
        self.vec.extend_from_slice(bytes);
    }

    #[cfg(feature = "float_roundtrip")]
    pub fn extend_zeros(&mut self, count: usize) {
        self.reserve(count);
        self.vec.resize(self.vec.len() + count, b'0');
    }

    /// Adds a WTF-8 codepoint to the end of the buffer. This is a more efficient
    /// implementation of String::push. The codepoint may be a surrogate.
    #[inline]
    pub fn push_wtf8_codepoint(&mut self, n: u32) {
        if n < 0x80 {
            self.push(n as u8);
            return;
        }

        self.reserve(4);
        self.vec.reserve(4);

        // SAFETY: After the `reserve` call, the buffer has at least 4 bytes of
        // allocated but uninitialized memory after its last initialized byte, which
        // is where `ptr` points. All reachable match arms write `encoded_len` bytes
        // to that region and update the length accordingly, and `encoded_len` is
        // always <= 4.
        unsafe {
            let ptr = self.vec.as_mut_ptr().add(self.vec.len());

            let encoded_len = match n {
                0..=0x7F => unreachable!(),
                0x80..=0x7FF => {
                    ptr.write(((n >> 6) & 0b0001_1111) as u8 | 0b1100_0000);
                    2
                }
                0x800..=0xFFFF => {
                    ptr.write(((n >> 12) & 0b0000_1111) as u8 | 0b1110_0000);
                    ptr.add(1)
                        .write(((n >> 6) & 0b0011_1111) as u8 | 0b1000_0000);
                    3
                }
                0x1_0000..=0x10_FFFF => {
                    ptr.write(((n >> 18) & 0b0000_0111) as u8 | 0b1111_0000);
                    ptr.add(1)
                        .write(((n >> 12) & 0b0011_1111) as u8 | 0b1000_0000);
                    ptr.add(2)
                        .write(((n >> 6) & 0b0011_1111) as u8 | 0b1000_0000);
                    4
                }
                0x11_0000.. => unreachable!(),
            };
            ptr.add(encoded_len - 1)
                .write((n & 0b0011_1111) as u8 | 0b1000_0000);

            self.vec.set_len(self.vec.len() + encoded_len);
        }
    }

    #[inline]
    pub fn pop(&mut self) -> Option<u8> {
        let byte = self.vec.pop();
        if self.policy.wipes() && byte.is_some() {
            let len = self.vec.len();
            // SAFETY: the popped byte is within the allocation and was
            // initialized.
            unsafe { ptr::write_volatile(self.vec.as_mut_ptr().add(len), 0) };
            compiler_fence(Ordering::SeqCst);
        }
        byte
    }

    /// Moves the contents into a `Vec` the caller owns, leaving `self` empty.
    #[cfg(all(feature = "std", feature = "raw_value"))]
    pub fn take_vec(&mut self) -> Vec<u8> {
        if self.policy.wipes() {
            let copy = self.vec.as_slice().to_vec();
            self.clear();
            copy
        } else {
            core::mem::take(&mut self.vec)
        }
    }

    #[inline]
    fn reserve(&mut self, additional: usize) {
        if self.policy.wipes() && self.vec.capacity() - self.vec.len() < additional {
            self.grow_wiping(additional);
        }
    }

    #[cold]
    #[inline(never)]
    fn grow_wiping(&mut self, additional: usize) {
        let required = self
            .vec
            .len()
            .checked_add(additional)
            .expect("capacity overflow");
        let capacity = required.max(self.vec.capacity() * 2).max(8);
        let mut grown = Vec::with_capacity(capacity);
        grown.extend_from_slice(&self.vec);
        wipe(&mut self.vec);
        self.vec = grown;
    }
}

impl<P: Wipe> Deref for ScratchBuf<P> {
    type Target = [u8];

    #[inline]
    fn deref(&self) -> &[u8] {
        &self.vec
    }
}

impl<P: Wipe> Drop for ScratchBuf<P> {
    #[inline]
    fn drop(&mut self) {
        if self.policy.wipes() {
            wipe(&mut self.vec);
        }
    }
}

/// Overwrites the bytes with zeros in a way the optimizer does not elide.
fn wipe(bytes: &mut [u8]) {
    for byte in bytes {
        // SAFETY: `byte` is a valid, aligned, exclusive reference.
        unsafe { ptr::write_volatile(byte, 0) };
    }
    compiler_fence(Ordering::SeqCst);
}

#[cfg(test)]
mod tests {
    use super::*;

    fn allocation(buf: &ScratchBuf<impl Wipe>) -> &[u8] {
        // SAFETY: every byte up to the capacity was initialized by a write
        // or a wipe in these tests.
        unsafe { core::slice::from_raw_parts(buf.vec.as_ptr(), buf.vec.capacity()) }
    }

    fn filled(policy: impl Wipe) -> ScratchBuf<impl Wipe> {
        let mut buf = ScratchBuf::new(policy);
        buf.extend_from_slice(&[0xAA; 8]);
        buf
    }

    #[test]
    fn zeroizing_clear_and_pop_erase_retained_capacity() {
        let mut buf = filled(ZeroizingScratch);
        assert_eq!(buf.pop(), Some(0xAA));
        assert_eq!(allocation(&buf)[7], 0);
        buf.clear();
        assert!(allocation(&buf).iter().all(|&b| b == 0));
    }

    #[test]
    fn default_clear_retains_bytes() {
        let mut buf = filled(DefaultScratch);
        let capacity = buf.vec.capacity();
        buf.pop();
        buf.clear();
        assert_eq!(buf.vec.capacity(), capacity);
        assert!(allocation(&buf)[..8].iter().all(|&b| b == 0xAA));
    }
}
