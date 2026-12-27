#![cfg(feature = "arbitrary_precision")]

use serde::Deserialize as _;
use serde_json::{from_value, Number, Value};

#[test]
fn test() {
    let value: Value = serde_json::from_str("1e400").unwrap();
    assert_eq!(value.as_f64(), None);
    assert!(from_value::<f64>(value.clone()).is_err());
    assert!(f64::deserialize(&value).is_err());

    let value: Value = serde_json::from_str("-1e400").unwrap();
    assert!(from_value::<f64>(value).is_err());

    let value: Value = serde_json::from_str("1e100").unwrap();
    assert!(from_value::<f32>(value.clone()).is_err());
    assert!(f32::deserialize(&value).is_err());
    // The same number is in range for f64.
    assert_eq!(from_value::<f64>(value).unwrap(), 1e100);

    let number: Number = serde_json::from_str("1e400").unwrap();
    assert!(f64::deserialize(number.clone()).is_err());
    assert!(f64::deserialize(&number).is_err());
}
