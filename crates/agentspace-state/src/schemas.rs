//! The twenty-five schemas, embedded at build time, and the validator that checks against them:
//! the contract's eighteen (`lease-touch.input` from v1.05, #0432, and `project-create.output` from
//! v1.13, #0510), `schemas/*.schema.json`, v3's from v1.2 (lease-api.md, Schemas; D76, D87;
//! D138 R3, ruled for #0352), and seven state schemas, the regions file's from v1.11 (D184 L4). The kept schemas of v0, v1 and v2, under
//! `schemas/v0/`, `schemas/v1/` and `schemas/v2/`, are not embedded.
//!
//! The validator is draft 2020-12 and fetches nothing: the `jsonschema` crate is built without its
//! `resolve-http` and `resolve-file` features, and every schema here is self-contained, so a
//! reference outside its own document cannot be followed (D38).

use jsonschema::Validator;
use serde_json::Value;
use std::sync::OnceLock;

macro_rules! schema {
    ($path:literal) => {
        include_str!(concat!("../../../schemas/", $path))
    };
}

/// Each schema's name (its file name without `.schema.json`) and its text.
const SCHEMAS: [(&str, &str); 25] = [
    ("copy-make.output", schema!("copy-make.output.schema.json")),
    ("copy-list.output", schema!("copy-list.output.schema.json")),
    (
        "copy-delete.output",
        schema!("copy-delete.output.schema.json"),
    ),
    ("error.output", schema!("error.output.schema.json")),
    (
        "lease-create.input",
        schema!("lease-create.input.schema.json"),
    ),
    ("lease-get.input", schema!("lease-get.input.schema.json")),
    ("lease-list.input", schema!("lease-list.input.schema.json")),
    (
        "lease-list.output",
        schema!("lease-list.output.schema.json"),
    ),
    (
        "lease-release.input",
        schema!("lease-release.input.schema.json"),
    ),
    (
        "lease-renew.input",
        schema!("lease-renew.input.schema.json"),
    ),
    (
        "lease-resize.input",
        schema!("lease-resize.input.schema.json"),
    ),
    // The touch request, from v1.05 within contract v3 (D153 F11; #0432).
    (
        "lease-touch.input",
        schema!("lease-touch.input.schema.json"),
    ),
    ("lease.output", schema!("lease.output.schema.json")),
    // The plan document, new in contract v1 (D74, D76).
    ("plan.input", schema!("plan.input.schema.json")),
    // The document of `project create`, from v1.13 within contract v3 (D191 P1 to P7; #0510).
    (
        "project-create.output",
        schema!("project-create.output.schema.json"),
    ),
    (
        "project-disks.output",
        schema!("project-disks.output.schema.json"),
    ),
    (
        "project-limits.output",
        schema!("project-limits.output.schema.json"),
    ),
    (
        "project-show.output",
        schema!("project-show.output.schema.json"),
    ),
    (
        "board-holder-launch-result.state",
        schema!("state/board-holder-launch-result.state.schema.json"),
    ),
    (
        "board-holder-launch.state",
        schema!("state/board-holder-launch.state.schema.json"),
    ),
    (
        "board-holder.state",
        schema!("state/board-holder.state.schema.json"),
    ),
    ("leases.state", schema!("state/leases.state.schema.json")),
    // The host registry (D45) and the project list (D54), for agentspace-hosts.
    ("hosts.state", schema!("state/hosts.state.schema.json")),
    (
        "projects.state",
        schema!("state/projects.state.schema.json"),
    ),
    // The current region and each region's network, from v1.11 (D183 R3, D184 L4).
    ("regions.state", schema!("state/regions.state.schema.json")),
];

/// A schema's validator, or `None` if the schema could not be built, which would be a defect.
type Built = Option<Validator>;

fn build(text: &str) -> Built {
    let schema: Value = serde_json::from_str(text).ok()?;
    jsonschema::draft202012::new(&schema).ok()
}

fn validators() -> &'static [(&'static str, Built)] {
    static VALIDATORS: OnceLock<Vec<(&'static str, Built)>> = OnceLock::new();
    VALIDATORS.get_or_init(|| SCHEMAS.iter().map(|&(n, t)| (n, build(t))).collect())
}

/// Checks a document against the named schema. `None` if there is no such schema. A schema that
/// could not be built refuses every document.
pub fn validate(name: &str, doc: &Value) -> Option<bool> {
    let (_, v) = validators().iter().find(|(n, _)| *n == name)?;
    Some(v.as_ref().is_some_and(|v| v.is_valid(doc)))
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A schema that failed to build would refuse every document, so each of the twenty-five MUST
    /// build, the three board-holder schemas, the plan's and the regions file's included.
    #[test]
    fn every_embedded_schema_builds_with_the_validator() {
        assert_eq!(SCHEMAS.len(), 25);
        for (name, text) in SCHEMAS {
            assert!(build(text).is_some(), "Schema {name} must build");
        }
        for (name, built) in validators() {
            assert!(built.is_some(), "Schema {name} must build");
        }
        for name in [
            "board-holder.state",
            "board-holder-launch.state",
            "board-holder-launch-result.state",
            "plan.input",
            "regions.state",
        ] {
            assert!(SCHEMAS.iter().any(|(n, _)| *n == name), "{name}");
        }
    }

    #[test]
    fn the_twenty_five_names_are_distinct() {
        let mut names: Vec<&str> = SCHEMAS.iter().map(|(n, _)| *n).collect();
        names.sort_unstable();
        names.dedup();
        assert_eq!(names.len(), 25);
    }

    /// The embedded contract schemas are v3's (D138 R3, as the architect ruled it for #0352): every
    /// one of the eighteen in `schemas/` is embedded, under its file's name, and each carries a v3
    /// `$id` (lease-api.md, Schemas). None of the kept schemas of v0, v1 and v2 is embedded.
    #[test]
    fn the_embedded_contract_schemas_are_v3s_eighteen() {
        let contract: Vec<&(&str, &str)> = SCHEMAS
            .iter()
            .filter(|(n, _)| !n.ends_with(".state"))
            .collect();
        assert_eq!(contract.len(), 18);
        let dir = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../schemas");
        let mut on_disk = 0;
        for entry in std::fs::read_dir(&dir).unwrap() {
            let path = entry.unwrap().path();
            let file = path.file_name().unwrap().to_string_lossy().into_owned();
            let Some(name) = file.strip_suffix(".schema.json") else {
                continue;
            };
            on_disk += 1;
            let embedded = SCHEMAS.iter().find(|(n, _)| *n == name);
            assert!(embedded.is_some(), "Schema {name} is not embedded");
            assert_eq!(
                embedded.unwrap().1,
                std::fs::read_to_string(&path).unwrap(),
                "{name}"
            );
        }
        assert_eq!(on_disk, 18);
        for (name, text) in contract {
            let doc: Value = serde_json::from_str(text).unwrap();
            let id = doc["$id"].as_str().unwrap();
            assert_eq!(
                id,
                format!(
                    "https://github.com/SixbucksSolutions/agentspace/schemas/v3/{name}.schema.json"
                ),
                "{name}"
            );
        }
    }

    /// The two v0.07 schemas, and from v1.11 the regions file's, accept their samples and refuse
    /// their invalid ones (D45, D54, D184 L4).
    #[test]
    fn the_host_registry_project_list_and_regions_schemas_check_their_samples() {
        let dir =
            std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../schemas/state/samples");
        let mut checked = 0;
        for (sub, valid) in [("", true), ("invalid", false)] {
            for entry in std::fs::read_dir(dir.join(sub)).unwrap() {
                let path = entry.unwrap().path();
                let name = path.file_name().unwrap().to_string_lossy().into_owned();
                let schema = if name.starts_with("hosts.state.") {
                    "hosts.state"
                } else if name.starts_with("projects.state.") {
                    "projects.state"
                } else if name.starts_with("regions.state.") {
                    "regions.state"
                } else {
                    continue;
                };
                let doc: Value =
                    serde_json::from_str(&std::fs::read_to_string(&path).unwrap()).unwrap();
                assert_eq!(validate(schema, &doc), Some(valid), "{name}");
                checked += 1;
            }
        }
        assert!(checked >= 20, "Only {checked} samples were found");
    }
}
