//! What a program built before v1.20 (#0664) reads in a lease state file that this build wrote, as
//! `before_memory.rs` shows it for v1.16: a file with no record that has `for`, or a word behind a label's
//! ticket, MUST read the same in both, while one record that has either makes the whole file unreadable to
//! the older one. So no older build MAY be installed while a record holds one (docs/decisions.md, D248;
//! docs/state.md, What `for` adds).
//!
//! `fixtures/leases.state.before-for.schema.json` is the schema as such a program holds it, copied from the
//! commit before #0664. It MUST NOT be changed.

use agentspace_state::{parse, serialize, validate_schema};
use serde_json::Value;

macro_rules! sample {
    ($name:literal) => {
        include_str!(concat!(
            "../../../schemas/state/samples/leases.state.",
            $name,
            ".json"
        ))
    };
}

const BEFORE: &str = include_str!("fixtures/leases.state.before-for.schema.json");

/// Every kind of record there was before #0664.
const FILES: [(&str, &str); 10] = [
    ("without-plan", sample!("without-plan")),
    ("plan-leases", sample!("plan-leases")),
    ("resident", sample!("resident")),
    ("gpu", sample!("gpu")),
    ("class", sample!("class")),
    ("memory", sample!("memory")),
    ("disks", sample!("disks")),
    ("label", sample!("label")),
    ("touched-at", sample!("touched-at")),
    ("windows-agent", sample!("windows-agent")),
];

fn takes(doc: &Value) -> bool {
    let schema = serde_json::from_str(BEFORE).unwrap();
    jsonschema::draft202012::new(&schema).unwrap().is_valid(doc)
}

/// The file `text`, read and written by this build, as a document.
fn rewritten(text: &str) -> Value {
    let file = parse(text.as_bytes()).unwrap();
    serde_json::from_slice(&serialize(&file).unwrap()).unwrap()
}

#[test]
fn a_file_with_neither_reads_the_same_in_a_program_built_before_v1_20() {
    for (name, text) in FILES {
        let doc = rewritten(text);
        assert_eq!(doc, serde_json::from_str::<Value>(text).unwrap(), "{name}");
        assert!(takes(&doc), "{name}");
    }
}

/// One such record is enough, with every other project's leases beside it. A ticket alone is not one.
#[test]
fn a_record_with_either_makes_the_whole_file_unreadable_to_a_program_built_before_v1_20() {
    let plain = rewritten(sample!("without-plan"));
    assert!(takes(&plain));
    for (member, value, before) in [
        ("for", "agentspace", false),
        ("label", "#0660-win-11", false),
        ("label", "#0660", true),
        ("label", "win-11", true),
    ] {
        let mut doc = plain.clone();
        doc["leases"][0][member] = value.into();
        assert_eq!(validate_schema("leases.state", &doc), Some(true), "{value}");
        // This build keeps it when it writes the file.
        assert_eq!(rewritten(&doc.to_string())["leases"][0][member], value);
        assert_eq!(takes(&doc), before, "{value}");
    }
}
