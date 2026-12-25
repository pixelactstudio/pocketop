//! People and AIs copy what docs/api.md shows, so it has to be what the program takes and gives.

use pocketop_core::protocol::{Call, Message};
use serde_json::{Deserializer, Value};

const DOCS: &str = include_str!("../../../../../docs/api.md");

#[test]
fn every_example_is_a_real_message() {
    let mut examples = 0;
    for block in DOCS.split("```json\n").skip(1) {
        let block = block.split("\n```").next().unwrap();
        for example in Deserializer::from_str(block).into_iter::<Value>() {
            let example = example.unwrap_or_else(|error| panic!("{error}:\n{block}"));
            let text = example.to_string();
            let result = if example.get("request").is_some() {
                serde_json::from_str::<Call>(&text).map(|_| ())
            } else {
                // Nothing may be missing or invented either.
                serde_json::from_str::<Message>(&text).map(|message| {
                    let again = serde_json::to_string(&message).unwrap();
                    let again: Value = serde_json::from_str(&again).unwrap();
                    assert_eq!(shape(&again), shape(&example), "{text}");
                })
            };
            result.unwrap_or_else(|error| panic!("{error}:\n{text}"));
            examples += 1;
        }
    }
    assert!(examples > 40, "found only {examples}");
}

/// The names of all fields. 8 and 8.0 are the same here.
fn shape(value: &Value) -> Value {
    match value {
        Value::Object(fields) => {
            let fields = fields
                .iter()
                .map(|(name, value)| (name.clone(), shape(value)));
            Value::Object(fields.collect())
        }
        Value::Array(values) => values.iter().map(shape).collect(),
        Value::Number(_) => Value::from(0),
        other => other.clone(),
    }
}

#[test]
fn every_request_has_an_example() {
    // The reason lists all that exist: unknown variant `?`, expected one of `watch`, `status`, …
    let error = serde_json::from_str::<Call>(r#"{"id":1,"request":{"type":"?"}}"#).unwrap_err();
    let error = error.to_string();
    let requests: Vec<&str> = error.split('`').skip(3).step_by(2).collect();
    assert!(
        requests.contains(&"watch") && requests.len() > 20,
        "{error}"
    );
    for request in requests {
        // forceKill is described together with kill.
        let is_shown = DOCS.contains(&format!(r#""request": {{ "type": "{request}""#));
        assert!(is_shown || request == "forceKill", "{request}");
    }
}
