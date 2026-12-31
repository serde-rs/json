use serde_json::{json, Value};

// https://github.com/serde-rs/json/issues/1120

#[test]
fn flat_object_at_default_recursion_limit() {
    let interpolated = 42;
    let value = json!({
        "key0": 0,
        "key1": 1,
        "key2": 2,
        "key3": 3,
        "key4": 4,
        "key5": 5,
        "key6": 6,
        "key7": 7,
        "key8": 8,
        "key9": 9,
        "key10": 10,
        "key11": 11,
        "key12": 12,
        "key13": 13,
        "key14": 14,
        "key15": 15,
        "key16": 16,
        "key17": 17,
        "key18": 18,
        "key19": 19,
        "key20": 20,
        "key21": 21,
        "key22": 22,
        "key23": 23,
        "key24": 24,
        "key25": 25,
        "key26": 26,
        "key27": 27,
        "key28": 28,
        "key29": 29,
        "key30": 30,
        "key31": 31,
        "key32": 32,
        "key33": 33,
        "key34": 34,
        "key35": 35,
        "key36": 36,
        "key37": 37,
        "key38": 38,
        "key39": 39,
        "key40": 40,
        "key41": 41,
        "key42": 42,
        "string": "value",
        "true": true,
        "false": false,
        "null": null,
        "array": [1, null],
        "object": {"nested": true},
        "variable": interpolated,
    });

    assert_flat_object(&value);
}

fn assert_flat_object(value: &Value) {
    let object = value.as_object().unwrap();
    assert_eq!(object.len(), 50);
    for i in 0..43 {
        assert_eq!(object[&format!("key{i}")].as_u64(), Some(i));
    }
    assert_eq!(object["string"], "value");
    assert_eq!(object["true"], true);
    assert_eq!(object["false"], false);
    assert_eq!(object["null"], Value::Null);
    assert_eq!(
        object["array"],
        serde_json::from_str::<Value>("[1,null]").unwrap()
    );
    assert_eq!(
        object["object"],
        serde_json::from_str::<Value>(r#"{"nested":true}"#).unwrap()
    );
    assert_eq!(object["variable"], 42);
}

#[test]
fn flat_object_without_trailing_comma() {
    let interpolated = 42;
    let value = json!({
        "key0": 0,
        "key1": 1,
        "key2": 2,
        "key3": 3,
        "key4": 4,
        "key5": 5,
        "key6": 6,
        "key7": 7,
        "key8": 8,
        "key9": 9,
        "key10": 10,
        "key11": 11,
        "key12": 12,
        "key13": 13,
        "key14": 14,
        "key15": 15,
        "key16": 16,
        "key17": 17,
        "key18": 18,
        "key19": 19,
        "key20": 20,
        "key21": 21,
        "key22": 22,
        "key23": 23,
        "key24": 24,
        "key25": 25,
        "key26": 26,
        "key27": 27,
        "key28": 28,
        "key29": 29,
        "key30": 30,
        "key31": 31,
        "key32": 32,
        "key33": 33,
        "key34": 34,
        "key35": 35,
        "key36": 36,
        "key37": 37,
        "key38": 38,
        "key39": 39,
        "key40": 40,
        "key41": 41,
        "key42": 42,
        "string": "value",
        "true": true,
        "false": false,
        "null": null,
        "array": [1, null],
        "object": {"nested": true},
        "variable": interpolated
    });

    assert_flat_object(&value);
}
