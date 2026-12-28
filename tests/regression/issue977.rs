#![cfg(feature = "arbitrary_precision")]

use serde_json::{from_str, to_string, Number, Value};
use std::collections::hash_map::DefaultHasher;
use std::hash::{Hash, Hasher};

fn hash_of<T: Hash>(value: &T) -> u64 {
    let mut hasher = DefaultHasher::new();
    value.hash(&mut hasher);
    hasher.finish()
}

// https://github.com/serde-rs/json/issues/977
#[test]
fn test_equal_values_different_formats() {
    let equal_pairs = [
        ("0.00005", "0.5e-4"),
        ("0.00005", "5e-5"),
        ("10", "1e1"),
        ("10", "10.0"),
        ("100", "1e+2"),
        ("100.00", "10e1"),
        ("123.4500", "12345e-2"),
        ("123.4500", "1.2345E+2"),
        ("-1.5E+3", "-1500"),
        ("-1.5e3", "-1500.00"),
        ("1e1000000000", "10e999999999"),
        ("1e-1000000000", "0.1e-999999999"),
        ("0", "0.0"),
        ("0", "0.000e3"),
        ("0", "0e1000000000000000000000000000000000000000000"),
        ("-0", "-0.0"),
        ("-0", "-0.0e7"),
        ("-0.0", "-0e99999999999999999999999999999999999999999"),
        ("1e+000000000000000000000000000000000000000001", "10"),
        (
            "0.05e170141183460469231731687303715884105728",
            "0.5e170141183460469231731687303715884105727",
        ),
        (
            "5e-170141183460469231731687303715884105728",
            "0.5e-170141183460469231731687303715884105727",
        ),
    ];

    for (a_str, b_str) in equal_pairs {
        let a_val: Value = from_str(a_str).unwrap();
        let b_val: Value = from_str(b_str).unwrap();
        assert_eq!(a_val, b_val, "{a_str} should equal {b_str}");
        assert_eq!(b_val, a_val, "{b_str} should equal {a_str}");
        assert_eq!(
            hash_of(&a_val),
            hash_of(&b_val),
            "hash({a_str}) should equal hash({b_str})"
        );

        let a_num: Number = from_str(a_str).unwrap();
        let b_num: Number = from_str(b_str).unwrap();
        assert_eq!(a_num, b_num, "Number({a_str}) should equal Number({b_str})");
        assert_eq!(
            hash_of(&a_num),
            hash_of(&b_num),
            "hash(Number({a_str})) should equal hash(Number({b_str}))"
        );
    }

    // Original text representation is still preserved when serializing.
    let v: Value = from_str("0.5e-4").unwrap();
    assert_eq!(to_string(&v).unwrap(), "0.5e-4");
}

#[test]
fn test_unequal_values() {
    let unequal_pairs = [
        ("1", "-1"),
        ("0.0", "-0.0"),
        ("0", "-0"),
        ("1e1000000000", "1e1000000001"),
        ("0.1", "0.10000000000000000001"),
        ("10", "100"),
        ("123.45", "123.451"),
        ("1e-5", "1e-6"),
        (
            "1e99999999999999999999999999999999999999999",
            "1e99999999999999999999999999999999999999998",
        ),
    ];

    for (a_str, b_str) in unequal_pairs {
        let a: Value = from_str(a_str).unwrap();
        let b: Value = from_str(b_str).unwrap();
        assert_ne!(a, b, "{a_str} should not equal {b_str}");
        assert_ne!(b, a, "{b_str} should not equal {a_str}");
    }
}
