//! What a program built before D206 G4b (#0573) reads in a lease state file that this build wrote.
//! Every host's leases are in the one file, and programs are installed minutes apart, so a file with
//! no resident `xl` record MUST read the same in both (docs/operator.md, "Windows hosts smaller than
//! 64 GiB, at the install").
//!
//! `fixtures/leases.state.before-g4b.schema.json` is the schema as such a program holds it, copied
//! from the commit before #0573. It MUST NOT be changed.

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

const BEFORE: &str = include_str!("fixtures/leases.state.before-g4b.schema.json");

/// Every kind of record there was before #0573, a Windows and a GPU lease's among them.
const FILES: [(&str, &str); 6] = [
    ("without-plan", sample!("without-plan")),
    ("plan-leases", sample!("plan-leases")),
    ("resident", sample!("resident")),
    ("gpu", sample!("gpu")),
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
fn a_file_with_no_resident_xl_record_reads_the_same_in_a_program_built_before_g4b() {
    for (name, text) in FILES {
        let doc = rewritten(text);
        assert_eq!(doc, serde_json::from_str::<Value>(text).unwrap(), "{name}");
        assert!(takes(&doc), "{name}");
    }
}

/// Why the programs go in together: such a record makes the older program refuse the whole file, every
/// other project's leases with it.
#[test]
fn a_resident_xl_record_makes_the_whole_file_unreadable_to_a_program_built_before_g4b() {
    let mut doc = rewritten(sample!("resident"));
    let record = doc["leases"]
        .as_array_mut()
        .unwrap()
        .iter_mut()
        .find(|r| r["resident"] == true)
        .unwrap();
    record["platform"] = "windows/amd64".into();
    record["profile"] = "agent-windows".into();
    record["size"] = "xl".into();
    if record["ssh"].is_object() {
        record["ssh"]["user"] = "agent".into();
    }
    assert_eq!(validate_schema("leases.state", &doc), Some(true));
    assert!(!takes(&doc));
}
