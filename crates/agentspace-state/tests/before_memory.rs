//! What a program built before v1.16 (#0606) reads in a lease state file that this build wrote. Every
//! host's leases are in the one file, and programs are installed minutes apart, so a file with no record
//! that asks for memory or a disk MUST read the same in both, while one record that does makes the whole
//! file unreadable to the older one: no older build MAY be installed while a record holds either member
//! (docs/decisions.md, D217, D206 G2; docs/state.md, What a lease's memory and disks add).
//!
//! `fixtures/leases.state.before-memory.schema.json` is the schema as such a program holds it, copied
//! from the commit before #0606. It MUST NOT be changed.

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

const BEFORE: &str = include_str!("fixtures/leases.state.before-memory.schema.json");

/// Every kind of record there was before #0606.
const FILES: [(&str, &str); 8] = [
    ("without-plan", sample!("without-plan")),
    ("plan-leases", sample!("plan-leases")),
    ("resident", sample!("resident")),
    ("gpu", sample!("gpu")),
    ("class", sample!("class")),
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
fn a_file_with_neither_member_reads_the_same_in_a_program_built_before_v1_16() {
    for (name, text) in FILES {
        let doc = rewritten(text);
        assert_eq!(doc, serde_json::from_str::<Value>(text).unwrap(), "{name}");
        assert!(takes(&doc), "{name}");
    }
}

/// One such record is enough, with every other project's leases beside it.
#[test]
fn a_record_with_either_member_makes_the_whole_file_unreadable_to_a_program_built_before_v1_16() {
    let plain = rewritten(sample!("without-plan"));
    assert!(takes(&plain));
    for (member, value) in [
        ("memory_gib", serde_json::json!(64)),
        (
            "disks",
            serde_json::json!([{"name": "git-repo", "gib": 128, "iops": 3000}]),
        ),
    ] {
        let mut doc = plain.clone();
        doc["leases"][0][member] = value.clone();
        assert_eq!(
            validate_schema("leases.state", &doc),
            Some(true),
            "{member}"
        );
        // This build keeps it when it writes the file.
        assert_eq!(rewritten(&doc.to_string())["leases"][0][member], value);
        assert!(!takes(&doc), "{member}");
    }
}
