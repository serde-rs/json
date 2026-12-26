use serde_json::ser::{CompactFormatter, PrettyFormatter};
use serde_json::{to_string_with_formatter, to_vec_with_formatter, to_writer_with_formatter};

#[test]
fn custom_indent() {
    let value: &[u8] = &[1, 2];
    let expected = "[\n\t1,\n\t2\n]";
    let formatter = || PrettyFormatter::with_indent(b"\t");

    let mut writer = Vec::new();
    to_writer_with_formatter(&mut writer, value, formatter()).unwrap();
    assert_eq!(writer, expected.as_bytes());
    assert_eq!(to_vec_with_formatter(value, formatter()).unwrap(), writer);
    assert_eq!(
        to_string_with_formatter(value, formatter()).unwrap(),
        expected
    );
}

#[test]
fn non_utf8_indent() {
    let formatter = || PrettyFormatter::with_indent(b"\xff");
    let bytes = to_vec_with_formatter(&[1], formatter()).unwrap();
    assert_eq!(bytes, b"[\n\xff1\n]");
    let err = to_string_with_formatter(&[1], formatter()).unwrap_err();
    assert!(err.is_data());
}

#[test]
fn writer_error() {
    let mut buf = [0; 1];
    let err = to_writer_with_formatter(&mut buf[..], &42, CompactFormatter).unwrap_err();
    assert!(err.is_io());
}
