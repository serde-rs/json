//! Checks which allocations still hold parsed secrets when they are returned
//! to the allocator. The allocator inspects each block while it is still
//! allocated, at the start of `dealloc`; freed memory is never read.

use serde::de::{Deserialize, Visitor};
use serde_json::de::{DefaultScratch, Scratch, SliceRead, ZeroizingScratch};
use serde_json::Deserializer;
use std::alloc::{GlobalAlloc, Layout, System};
use std::fmt;
use std::panic::{self, AssertUnwindSafe};
use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};
use std::sync::{Mutex, MutexGuard};

const SECRET: &[u8] = b"S3CR3T";
const DIGITS: &[u8] = b"1701411834604692";

struct Inspecting;

static RECORDING: AtomicBool = AtomicBool::new(false);
static SECRET_BLOCKS: AtomicUsize = AtomicUsize::new(0);
static EXCLUSIVE: Mutex<()> = Mutex::new(());

fn contains(haystack: &[u8], needle: &[u8]) -> bool {
    haystack
        .windows(needle.len())
        .any(|window| window == needle)
}

// SAFETY: forwards to `System`. Allocations are zeroed and only byte buffers
// are inspected, so every inspected byte is initialized: a typed write into a
// wider-aligned block can leave its padding uninitialized. `realloc` keeps the
// default alloc-copy-dealloc behavior so retired blocks pass through
// `dealloc`.
unsafe impl GlobalAlloc for Inspecting {
    unsafe fn alloc(&self, layout: Layout) -> *mut u8 {
        unsafe { System.alloc_zeroed(layout) }
    }

    unsafe fn dealloc(&self, ptr: *mut u8, layout: Layout) {
        if layout.align() == 1 && RECORDING.load(Ordering::SeqCst) {
            let block = unsafe { std::slice::from_raw_parts(ptr, layout.size()) };
            if contains(block, SECRET) || contains(block, DIGITS) {
                SECRET_BLOCKS.fetch_add(1, Ordering::SeqCst);
            }
        }
        unsafe { System.dealloc(ptr, layout) }
    }
}

#[global_allocator]
static ALLOCATOR: Inspecting = Inspecting;

/// Keeps other tests from freeing secrets while this one counts them.
fn exclusive() -> MutexGuard<'static, ()> {
    EXCLUSIVE
        .lock()
        .unwrap_or_else(std::sync::PoisonError::into_inner)
}

/// Runs `f` and counts the secret-bearing blocks freed while it runs. The
/// output of `f` is dropped after counting stops.
fn secret_blocks_freed<T>(f: impl FnOnce() -> T) -> usize {
    SECRET_BLOCKS.store(0, Ordering::SeqCst);
    RECORDING.store(true, Ordering::SeqCst);
    let output = f();
    RECORDING.store(false, Ordering::SeqCst);
    drop(output);
    SECRET_BLOCKS.load(Ordering::SeqCst)
}

/// Asserts that the scenario frees secret-bearing blocks under the default
/// policy and none under the zeroizing policy.
fn assert_wiped<T>(scenario: fn(DefaultScratch) -> T, zeroizing: fn(ZeroizingScratch) -> T) {
    assert_ne!(
        secret_blocks_freed(|| scenario(DefaultScratch)),
        0,
        "control"
    );
    assert_eq!(secret_blocks_freed(|| zeroizing(ZeroizingScratch)), 0);
}

/// A JSON string whose unescaped value is assembled in scratch space across
/// several growths.
macro_rules! escaped {
    () => {
        r#""S3CR3T\nS3CR3T\nS3CR3T\nS3CR3T\nS3CR3T\nS3CR3T\nS3CR3T\nS3CR3T\nS3CR3T\nS3CR3T""#
    };
}

fn escaped_json() -> &'static [u8] {
    escaped!().as_bytes()
}

fn string_from_slice<S: Scratch>(scratch: S) -> String {
    let mut de = Deserializer::with_scratch(SliceRead::new(escaped_json()), scratch);
    let s = String::deserialize(&mut de).unwrap();
    de.end().unwrap();
    s
}

fn string_from_reader<S: Scratch>(scratch: S) -> String {
    let read = serde_json::de::IoRead::new(escaped_json());
    let mut de = Deserializer::with_scratch(read, scratch);
    String::deserialize(&mut de).unwrap()
}

fn invalid_escape<S: Scratch>(scratch: S) -> serde_json::Result<String> {
    let input = br#""S3CR3T\nS3CR3T\nS3CR3T\nS3CR3T\nS3CR3T\nS3CR3T\nS3CR3T\q""#;
    let mut de = Deserializer::with_scratch(SliceRead::new(input), scratch);
    let result = String::deserialize(&mut de);
    assert!(result.is_err());
    result
}

fn reused<S: Scratch>(scratch: S) -> (String, String, String) {
    let input = concat!("[", escaped!(), ",", escaped!(), ",", escaped!(), "]");
    let mut de = Deserializer::with_scratch(SliceRead::new(input.as_bytes()), scratch);
    <(String, String, String)>::deserialize(&mut de).unwrap()
}

fn stream<S: Scratch>(scratch: S) -> (String, String) {
    let input = concat!(escaped!(), " ", escaped!());
    let de = Deserializer::with_scratch(SliceRead::new(input.as_bytes()), scratch);
    let mut stream = de.into_iter::<String>();
    let strings = (
        stream.next().unwrap().unwrap(),
        stream.next().unwrap().unwrap(),
    );
    assert!(stream.next().is_none());
    strings
}

fn integer128<S: Scratch>(scratch: S) -> i128 {
    let input = b"170141183460469231731687303715884105727";
    let mut de = Deserializer::with_scratch(SliceRead::new(input), scratch);
    i128::deserialize(&mut de).unwrap()
}

struct PanicOnStr;

impl<'de> Deserialize<'de> for PanicOnStr {
    fn deserialize<D: serde::Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
        struct PanicVisitor;
        impl Visitor<'_> for PanicVisitor {
            type Value = PanicOnStr;
            fn expecting(&self, f: &mut fmt::Formatter) -> fmt::Result {
                f.write_str("a string")
            }
            fn visit_str<E>(self, _: &str) -> Result<PanicOnStr, E> {
                panic!("visitor rejected the string");
            }
        }
        deserializer.deserialize_str(PanicVisitor)
    }
}

fn unwinding<S: Scratch>(scratch: S) {
    let result = panic::catch_unwind(AssertUnwindSafe(|| {
        let mut de = Deserializer::with_scratch(SliceRead::new(escaped_json()), scratch);
        PanicOnStr::deserialize(&mut de)
    }));
    assert!(result.is_err());
}

#[test]
fn escaped_string_from_slice() {
    let _exclusive = exclusive();
    assert_wiped(string_from_slice, string_from_slice);
}

#[test]
fn string_from_io_reader() {
    let _exclusive = exclusive();
    assert_wiped(string_from_reader, string_from_reader);
}

#[test]
fn parse_failure() {
    let _exclusive = exclusive();
    assert_wiped(invalid_escape, invalid_escape);
}

#[test]
fn scratch_reused_across_strings() {
    let _exclusive = exclusive();
    assert_wiped(reused, reused);
}

#[test]
fn stream_deserializer_keeps_policy() {
    let _exclusive = exclusive();
    assert_wiped(stream, stream);
}

#[test]
fn integer128_digits() {
    let _exclusive = exclusive();
    assert_wiped(integer128, integer128);
}

#[test]
fn unwinding_visitor() {
    let _exclusive = exclusive();
    let hook = panic::take_hook();
    panic::set_hook(Box::new(|_| {}));
    assert_wiped(unwinding, unwinding);
    panic::set_hook(hook);
}

#[test]
fn zeroizing_output_matches_default() {
    let _exclusive = exclusive();
    assert_eq!(
        string_from_slice(DefaultScratch),
        string_from_slice(ZeroizingScratch)
    );
    assert_eq!(reused(DefaultScratch), reused(ZeroizingScratch));
    assert_eq!(integer128(DefaultScratch), integer128(ZeroizingScratch));
}

#[cfg(feature = "raw_value")]
mod raw_value {
    use super::*;
    use serde_json::value::RawValue;

    fn raw_from_reader<S: Scratch>(scratch: S) -> Box<RawValue> {
        let input = br#"{"a":"S3CR3T S3CR3T S3CR3T","b":["S3CR3T S3CR3T S3CR3T"]}"#;
        let read = serde_json::de::IoRead::new(&input[..]);
        let mut de = Deserializer::with_scratch(read, scratch);
        Box::<RawValue>::deserialize(&mut de).unwrap()
    }

    fn invalid_utf8_raw<S: Scratch>(scratch: S) -> serde_json::Result<Box<RawValue>> {
        let input = b"[\"S3CR3T S3CR3T S3CR3T S3CR3T\", \"\xFF\"]";
        let read = serde_json::de::IoRead::new(&input[..]);
        let mut de = Deserializer::with_scratch(read, scratch);
        let result = Box::<RawValue>::deserialize(&mut de);
        assert!(result.is_err());
        result
    }

    #[test]
    fn raw_value_from_io_reader() {
        let _exclusive = exclusive();
        assert_wiped(raw_from_reader, raw_from_reader);
        assert_eq!(
            raw_from_reader(DefaultScratch).get(),
            raw_from_reader(ZeroizingScratch).get(),
        );
    }

    #[test]
    fn raw_value_invalid_utf8() {
        let _exclusive = exclusive();
        assert_wiped(invalid_utf8_raw, invalid_utf8_raw);
    }
}

#[cfg(feature = "arbitrary_precision")]
mod arbitrary_precision {
    use super::*;

    fn u64_digits<S: Scratch>(scratch: S) -> serde_json::Value {
        let input = b"1701411834604692123";
        let mut de = Deserializer::with_scratch(SliceRead::new(input), scratch);
        serde_json::Value::deserialize(&mut de).unwrap()
    }

    fn malformed_number<S: Scratch>(scratch: S) -> serde_json::Result<serde_json::Value> {
        let input = b"1701411834604692123.e";
        let mut de = Deserializer::with_scratch(SliceRead::new(input), scratch);
        let result = serde_json::Value::deserialize(&mut de);
        assert!(result.is_err());
        result
    }

    #[test]
    fn number_scanned_into_scratch() {
        let _exclusive = exclusive();
        assert_wiped(u64_digits, u64_digits);
        assert_eq!(u64_digits(ZeroizingScratch), 1_701_411_834_604_692_123_u64);
    }

    #[test]
    fn malformed_number_text() {
        let _exclusive = exclusive();
        assert_wiped(malformed_number, malformed_number);
    }
}
