//! The current region and each region's network (docs/state.md, The regions file; D183 R3 to R5,
//! D184 L4): the file `%USERPROFILE%\.agentspace\regions.json`, its one reader ([`read_regions`])
//! and its one writer ([`write_regions`]).
//!
//! RFC 2119 keywords in this module's comments, and the capitals are load-bearing.
//!
//! - **A missing file, or a missing `.agentspace` folder, reads as [`Regions::default`]**: current
//!   [`DEFAULT_CURRENT`] with no network listed (D183 R3).
//! - **No ID the file holds MUST appear in a [`RegionsFailure`]**, whose `Display` names neither the
//!   file's path nor any VPC or subnet.
//! - **The writer checks every rule the reader checks before it writes anything**, and writes the
//!   bytes the reader reads, sorted, so two writes of one set of networks are byte for byte equal.
//! - **This crate MUST NOT depend on `agentspace-operator-api`**, so the default region is this
//!   module's own [`DEFAULT_CURRENT`], equal to that crate's `DEFAULT_REGION`.

use serde_json::{Map, Value};
use std::collections::HashSet;
use std::fmt;
use std::io;
use std::path::{Path, PathBuf};

use crate::unwritten::{Unwritten, system_code};

/// The file's `version`, compared as an integer.
const VERSION: u64 = 0;
/// The schema the reader and the writer check against (`schemas/state/regions.state.schema.json`).
const SCHEMA: &str = "regions.state";

/// The current region when the file is missing, and so the region of every host made before v1.11
/// (D107, D111, D183 R3).
pub const DEFAULT_CURRENT: &str = "us-east-2";

/// The whole file: the current region and each region's network.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Regions {
    /// The region a stack `deploy` creates a host in (D183 R3, R7). It need not have a network.
    pub current: String,
    /// At most one network a region.
    pub networks: Vec<Network>,
}

/// One region's network: its VPC and one public subnet a zone.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Network {
    pub region: String,
    /// The VPC ID, `vpc-` and 8 to 17 lowercase hex digits.
    pub vpc: String,
    /// One subnet a zone, at least one.
    pub subnets: Vec<Subnet>,
}

/// One zone's public subnet.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Subnet {
    /// The zone's name: its network's region followed by one lowercase letter.
    pub zone: String,
    /// The subnet ID, `subnet-` and 8 to 17 lowercase hex digits.
    pub subnet: String,
}

impl Default for Regions {
    /// Current [`DEFAULT_CURRENT`], with no network listed: what a missing file reads as.
    fn default() -> Regions {
        Regions {
            current: DEFAULT_CURRENT.to_string(),
            networks: Vec::new(),
        }
    }
}

impl Regions {
    /// The network listed for `region`, compared exactly, or `None`.
    pub fn network(&self, region: &str) -> Option<&Network> {
        self.networks.iter().find(|n| n.region == region)
    }
}

/// Why the regions file could not be read or written (state.md, The regions file). Its `Display`
/// is one sentence in agentspace's own words, naming no path and no ID.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum RegionsFailure {
    /// The file exists and could not be read.
    Unreadable,
    /// The file, or the [`Regions`] given to the writer, breaks a rule of the file's form.
    NotValid,
    /// The `.agentspace` folder or the file could not be written, and why.
    Unwritable(Unwritten),
}

impl fmt::Display for RegionsFailure {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            RegionsFailure::Unreadable => f.write_str("The regions file could not be read."),
            RegionsFailure::NotValid => {
                f.write_str("The regions file is not in agentspace's form.")
            }
            RegionsFailure::Unwritable(why) => {
                write!(f, "The regions file could not be written: {why}.")
            }
        }
    }
}

impl std::error::Error for RegionsFailure {}

/// The file's path, `<home>\.agentspace\regions.json`, where `home` is `USERPROFILE`
/// (`AGENTSPACE_STATE_DIR` never moves it).
pub fn regions_path(home: &Path) -> PathBuf {
    home.join(".agentspace").join("regions.json")
}

/// Whether `text` is a region's name, `^[a-z]{2}(-[a-z]+)+-[0-9]{1,2}\z`, such as `us-east-2`.
pub fn is_region(text: &str) -> bool {
    let parts: Vec<&str> = text.split('-').collect();
    let lower = |p: &str| !p.is_empty() && p.bytes().all(|b| b.is_ascii_lowercase());
    match parts.as_slice() {
        [first, middle @ .., last] if !middle.is_empty() => {
            first.len() == 2
                && lower(first)
                && middle.iter().all(|p| lower(p))
                && (1..=2).contains(&last.len())
                && last.bytes().all(|b| b.is_ascii_digit())
        }
        _ => false,
    }
}

/// Whether `text` is `<prefix>` followed by 8 to 17 lowercase hexadecimal digits.
fn is_id(text: &str, prefix: &str) -> bool {
    text.strip_prefix(prefix).is_some_and(|hex| {
        (8..=17).contains(&hex.len())
            && hex
                .bytes()
                .all(|b| b.is_ascii_digit() || (b'a'..=b'f').contains(&b))
    })
}

/// Whether `text` is a VPC ID's shape, `^vpc-[0-9a-f]{8,17}\z`.
pub fn is_vpc_id(text: &str) -> bool {
    is_id(text, "vpc-")
}

/// Whether `text` is a subnet ID's shape, `^subnet-[0-9a-f]{8,17}\z`.
pub fn is_subnet_id(text: &str) -> bool {
    is_id(text, "subnet-")
}

/// Whether `zone` is `region` followed by exactly one lowercase letter.
pub fn is_zone_of(zone: &str, region: &str) -> bool {
    zone.strip_prefix(region)
        .is_some_and(|rest| rest.len() == 1 && rest.bytes().all(|b| b.is_ascii_lowercase()))
}

/// Every rule of the file that is not its JSON's shape alone: each region's name, each ID's
/// shape, each zone its network's region's, at least one subnet a network, and no region or zone
/// listed twice.
fn follows_the_rules(regions: &Regions) -> bool {
    if !is_region(&regions.current) {
        return false;
    }
    let mut seen_regions = HashSet::new();
    let mut seen_zones = HashSet::new();
    regions.networks.iter().all(|n| {
        is_region(&n.region)
            && seen_regions.insert(n.region.as_str())
            && is_vpc_id(&n.vpc)
            && !n.subnets.is_empty()
            && n.subnets.iter().all(|s| {
                is_zone_of(&s.zone, &n.region)
                    && is_subnet_id(&s.subnet)
                    && seen_zones.insert(s.zone.as_str())
            })
    })
}

/// The file's JSON, its members in the written order: version, current, networks; region, vpc,
/// subnets; zone, subnet.
fn to_value(regions: &Regions) -> Value {
    let networks = regions
        .networks
        .iter()
        .map(|n| {
            let subnets = n
                .subnets
                .iter()
                .map(|s| {
                    let mut o = Map::new();
                    o.insert("zone".into(), s.zone.clone().into());
                    o.insert("subnet".into(), s.subnet.clone().into());
                    Value::Object(o)
                })
                .collect();
            let mut o = Map::new();
            o.insert("region".into(), n.region.clone().into());
            o.insert("vpc".into(), n.vpc.clone().into());
            o.insert("subnets".into(), Value::Array(subnets));
            Value::Object(o)
        })
        .collect();
    let mut o = Map::new();
    o.insert("version".into(), VERSION.into());
    o.insert("current".into(), regions.current.clone().into());
    o.insert("networks".into(), Value::Array(networks));
    Value::Object(o)
}

/// A string member of `value`, which the schema has already checked is one.
fn text(value: &Value, name: &str) -> Option<String> {
    value.get(name)?.as_str().map(str::to_string)
}

/// Reads the file's bytes, strictly (state.md, The regions file). `None` is
/// [`RegionsFailure::NotValid`].
/// - UTF-8, after an optional UTF-8 byte order mark; one JSON value, whitespace around it only.
/// - No object names one member twice, at any depth.
/// - Valid against `regions.state.schema.json`, and every rule of [`follows_the_rules`].
fn parse(bytes: &[u8]) -> Option<Regions> {
    let rest = bytes.strip_prefix(&[0xEF, 0xBB, 0xBF]).unwrap_or(bytes);
    let text_ = std::str::from_utf8(rest).ok()?;
    if !crate::has_no_repeated_member(text_) {
        return None;
    }
    let doc: Value = serde_json::from_str(text_).ok()?;
    if crate::schemas::validate(SCHEMA, &doc) != Some(true) {
        return None;
    }
    let mut networks = Vec::new();
    for n in doc.get("networks")?.as_array()? {
        let mut subnets = Vec::new();
        for s in n.get("subnets")?.as_array()? {
            subnets.push(Subnet {
                zone: text(s, "zone")?,
                subnet: text(s, "subnet")?,
            });
        }
        networks.push(Network {
            region: text(n, "region")?,
            vpc: text(n, "vpc")?,
            subnets,
        });
    }
    let regions = Regions {
        current: text(&doc, "current")?,
        networks,
    };
    follows_the_rules(&regions).then_some(regions)
}

/// The bytes the writer writes for `regions`, or `None` when it breaks a rule: networks sorted by
/// region and subnets by zone, serde_json's pretty form (two spaces an indent), then one LF.
fn render(regions: &Regions) -> Option<Vec<u8>> {
    if !follows_the_rules(regions) {
        return None;
    }
    let mut sorted = regions.clone();
    sorted.networks.sort_by(|a, b| a.region.cmp(&b.region));
    for n in &mut sorted.networks {
        n.subnets.sort_by(|a, b| a.zone.cmp(&b.zone));
    }
    let value = to_value(&sorted);
    if crate::schemas::validate(SCHEMA, &value) != Some(true) {
        return None;
    }
    let mut bytes = serde_json::to_vec_pretty(&value).ok()?;
    bytes.push(b'\n');
    Some(bytes)
}

/// Whether an error says the file, or a folder on its way, is not there.
fn missing(e: &io::Error) -> bool {
    // A file in place of the `.agentspace` folder makes Windows answer "path not found" and Unix
    // "not a directory"; neither is a regions file that exists.
    e.kind() == io::ErrorKind::NotFound || e.kind() == io::ErrorKind::NotADirectory
}

/// Reads the regions file (D184 L4; state.md, The regions file). `home` is `USERPROFILE`.
/// - **The file, or its `.agentspace` folder, missing:** `Ok(`[`Regions::default`]`)`.
/// - **A file that cannot be read**, a folder in its place included: [`RegionsFailure::Unreadable`].
/// - **Bytes that are not UTF-8 JSON valid against the schema, or that break a rule of the file:**
///   [`RegionsFailure::NotValid`].
pub fn read_regions(home: &Path) -> Result<Regions, RegionsFailure> {
    let bytes = match crate::read_state(&regions_path(home)) {
        Ok(bytes) => bytes,
        Err(e) if missing(&e) => return Ok(Regions::default()),
        Err(_) => return Err(RegionsFailure::Unreadable),
    };
    parse(&bytes).ok_or(RegionsFailure::NotValid)
}

/// Writes the regions file (D184 L4; state.md, The regions file). `home` is `USERPROFILE`.
/// - **`regions` that break a rule of the file:** [`RegionsFailure::NotValid`], and nothing is
///   written.
/// - **Otherwise** `<home>\.agentspace` is made when missing, and the file is replaced through
///   [`crate::write_atomically_within`] and its 5 seconds with the bytes the reader reads, networks sorted by region and
///   subnets by zone. A folder or a file that cannot be written: [`RegionsFailure::Unwritable`] with
///   the step and the system's error number.
pub fn write_regions(home: &Path, regions: &Regions) -> Result<(), RegionsFailure> {
    let bytes = render(regions).ok_or(RegionsFailure::NotValid)?;
    let agentspace = home.join(".agentspace");
    match std::fs::create_dir(&agentspace) {
        Ok(()) => {}
        Err(e) if e.kind() == io::ErrorKind::AlreadyExists && agentspace.is_dir() => {}
        Err(e) => {
            let why = Unwritten::CannotMakeFolder(system_code(&e));
            return Err(RegionsFailure::Unwritable(why));
        }
    }
    crate::write_atomically_within(&regions_path(home), &bytes, crate::atomic::REPLACE_WAIT)
        .map_err(|why| RegionsFailure::Unwritable(why.into()))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn subnet(zone: &str, id: &str) -> Subnet {
        Subnet {
            zone: zone.to_string(),
            subnet: id.to_string(),
        }
    }

    /// us-east-2 with three made-up zones, and us-east-1 with two, in an order the writer sorts.
    fn two() -> Regions {
        Regions {
            current: "us-east-1".to_string(),
            networks: vec![
                Network {
                    region: "us-east-2".to_string(),
                    vpc: "vpc-0a0a0a0a0a0a0a0a0".to_string(),
                    subnets: vec![
                        subnet("us-east-2c", "subnet-0b0b0b0b0b0b0b0b3"),
                        subnet("us-east-2a", "subnet-0b0b0b0b0b0b0b0b1"),
                        subnet("us-east-2b", "subnet-0b0b0b0b0b0b0b0b2"),
                    ],
                },
                Network {
                    region: "us-east-1".to_string(),
                    vpc: "vpc-0c0c0c0c".to_string(),
                    subnets: vec![
                        subnet("us-east-1b", "subnet-0d0d0d02"),
                        subnet("us-east-1a", "subnet-0d0d0d01"),
                    ],
                },
            ],
        }
    }

    fn samples() -> PathBuf {
        Path::new(env!("CARGO_MANIFEST_DIR")).join("../../schemas/state/samples")
    }

    /// As the lease state file (store.rs): the regions file is never missing while it is being replaced, or a
    /// new host would be made in the default region.
    #[test]
    fn a_regions_file_that_is_being_replaced_is_never_a_missing_one() {
        let home = tempfile::tempdir().unwrap();
        let folder = home.path().join(".agentspace");
        std::fs::create_dir(&folder).unwrap();
        std::fs::write(
            folder.join("regions.json.0123456789abcdef0123456789abcdef.tmp"),
            b"{}",
        )
        .unwrap();
        assert!(matches!(
            read_regions(home.path()),
            Err(RegionsFailure::Unreadable)
        ));
    }

    #[test]
    fn a_missing_file_or_folder_reads_as_the_default() {
        let home = tempfile::tempdir().unwrap();
        let want = Regions {
            current: "us-east-2".to_string(),
            networks: Vec::new(),
        };
        assert_eq!(read_regions(home.path()), Ok(want.clone()));
        std::fs::create_dir(home.path().join(".agentspace")).unwrap();
        assert_eq!(read_regions(home.path()), Ok(want.clone()));
        assert_eq!(Regions::default(), want);
        assert_eq!(DEFAULT_CURRENT, "us-east-2");
    }

    #[test]
    fn a_file_in_place_of_the_folder_reads_as_the_default() {
        let home = tempfile::tempdir().unwrap();
        std::fs::write(home.path().join(".agentspace"), b"x").unwrap();
        assert_eq!(read_regions(home.path()), Ok(Regions::default()));
    }

    #[test]
    fn a_folder_in_place_of_the_file_is_unreadable() {
        let home = tempfile::tempdir().unwrap();
        std::fs::create_dir_all(regions_path(home.path())).unwrap();
        assert_eq!(read_regions(home.path()), Err(RegionsFailure::Unreadable));
    }

    #[test]
    fn the_path_is_the_homes_agentspace_folder() {
        let home = Path::new("home");
        assert_eq!(
            regions_path(home),
            home.join(".agentspace").join("regions.json")
        );
    }

    #[test]
    fn a_write_reads_back_sorted_and_makes_the_folder() {
        let home = tempfile::tempdir().unwrap();
        write_regions(home.path(), &two()).unwrap();
        let read = read_regions(home.path()).unwrap();
        let mut want = two();
        want.networks.reverse();
        for n in &mut want.networks {
            n.subnets.sort_by(|a, b| a.zone.cmp(&b.zone));
        }
        assert_eq!(read, want);
        // A second write of what was read is byte for byte the first.
        let first = std::fs::read(regions_path(home.path())).unwrap();
        write_regions(home.path(), &read).unwrap();
        assert_eq!(std::fs::read(regions_path(home.path())).unwrap(), first);
        assert_eq!(read.network("us-east-2").unwrap().subnets.len(), 3);
        assert_eq!(read.network("us-east-1").unwrap().vpc, "vpc-0c0c0c0c");
        assert!(read.network("us-west-2").is_none());
    }

    /// The bytes are serde_json's pretty form, members in the pinned order, one LF, no BOM: the
    /// valid sample of two regions, which is written so, byte for byte.
    #[test]
    fn the_bytes_are_the_pinned_form() {
        let home = tempfile::tempdir().unwrap();
        write_regions(home.path(), &two()).unwrap();
        let written = std::fs::read(regions_path(home.path())).unwrap();
        let sample = std::fs::read(samples().join("regions.state.two-regions.json")).unwrap();
        assert_eq!(
            String::from_utf8(written.clone()).unwrap(),
            String::from_utf8(sample).unwrap()
        );
        assert!(written.ends_with(b"]\n}\n"));
        assert!(!written.ends_with(b"\n\n"));
        assert!(!written.contains(&b'\r'));
        assert!(!written.starts_with(&[0xEF]));

        let none = render(&Regions::default()).unwrap();
        assert_eq!(
            String::from_utf8(none).unwrap(),
            "{\n  \"version\": 0,\n  \"current\": \"us-east-2\",\n  \"networks\": []\n}\n"
        );
    }

    #[test]
    fn a_write_leaves_no_temporary_file() {
        let home = tempfile::tempdir().unwrap();
        write_regions(home.path(), &two()).unwrap();
        write_regions(home.path(), &Regions::default()).unwrap();
        let names: Vec<String> = std::fs::read_dir(home.path().join(".agentspace"))
            .unwrap()
            .map(|e| e.unwrap().file_name().to_string_lossy().into_owned())
            .collect();
        assert_eq!(names, vec!["regions.json".to_string()]);
    }

    #[test]
    fn a_write_that_cannot_make_the_folder_is_unwritable() {
        let home = tempfile::tempdir().unwrap();
        std::fs::write(home.path().join(".agentspace"), b"x").unwrap();
        // A file is there already: Windows error 183, and EEXIST elsewhere.
        let there = if cfg!(windows) { 183 } else { 17 };
        assert_eq!(
            write_regions(home.path(), &Regions::default()),
            Err(RegionsFailure::Unwritable(Unwritten::CannotMakeFolder(
                Some(there)
            )))
        );
        // The path is not found: Windows error 3, and ENOENT elsewhere.
        let missing = if cfg!(windows) { 3 } else { 2 };
        let gone = home.path().join("no-such-home");
        assert_eq!(
            write_regions(&gone, &Regions::default()),
            Err(RegionsFailure::Unwritable(Unwritten::CannotMakeFolder(
                Some(missing)
            )))
        );
    }

    #[test]
    fn the_name_and_id_shapes() {
        for good in ["us-east-2", "us-east-1", "ap-southeast-10", "us-gov-west-1"] {
            assert!(is_region(good), "{good}");
        }
        for bad in [
            "",
            "us-east",
            "us-east-2a",
            "US-EAST-2",
            "us-2",
            "use-east-2",
            "u-east-2",
            "us--east-2",
            "us-east-200",
            "us-east-2\n",
            " us-east-2",
            "us_east_2",
        ] {
            assert!(!is_region(bad), "{bad:?}");
        }
        assert!(is_vpc_id("vpc-0a0a0a0a"));
        assert!(is_vpc_id("vpc-0a0a0a0a0a0a0a0a0"));
        assert!(!is_vpc_id("vpc-0a0a0a0"));
        assert!(!is_vpc_id("vpc-0a0a0a0a0a0a0a0a0a"));
        assert!(!is_vpc_id("vpc-0A0A0A0A"));
        assert!(!is_vpc_id("subnet-0a0a0a0a"));
        assert!(is_subnet_id("subnet-0b0b0b0b0b0b0b0b1"));
        assert!(!is_subnet_id("subnet-0b0b0b0g"));
        assert!(is_zone_of("us-east-2a", "us-east-2"));
        assert!(!is_zone_of("us-east-2", "us-east-2"));
        assert!(!is_zone_of("us-east-2ab", "us-east-2"));
        assert!(!is_zone_of("us-east-2A", "us-east-2"));
        assert!(!is_zone_of("us-east-1a", "us-east-2"));
    }

    /// One way to break a rule, named for the message.
    type Break = (&'static str, Box<dyn Fn(&mut Regions)>);

    /// Every rule is refused by the writer, before anything is written, and by the reader.
    #[test]
    fn each_rule_is_refused_by_the_writer_and_the_reader() {
        let breaks: Vec<Break> = vec![
            ("current", Box::new(|r| r.current = "us-east".into())),
            (
                "a network's region",
                Box::new(|r| r.networks[0].region = "useast2".into()),
            ),
            ("a VPC", Box::new(|r| r.networks[0].vpc = "vpc-xyz".into())),
            (
                "a subnet",
                Box::new(|r| r.networks[0].subnets[0].subnet = "subnet-1".into()),
            ),
            (
                "a zone of another region",
                Box::new(|r| r.networks[0].subnets[0].zone = "us-east-1c".into()),
            ),
            (
                "a zone of two letters",
                Box::new(|r| r.networks[0].subnets[0].zone = "us-east-2aa".into()),
            ),
            ("no subnet", Box::new(|r| r.networks[0].subnets.clear())),
            (
                "two networks of one region",
                Box::new(|r| {
                    let again = r.networks[0].clone();
                    r.networks.push(again);
                }),
            ),
            (
                "two subnets of one zone",
                Box::new(|r| {
                    let again = r.networks[0].subnets[0].clone();
                    r.networks[0].subnets.push(again);
                }),
            ),
        ];
        for (what, break_it) in breaks {
            let home = tempfile::tempdir().unwrap();
            let mut bad = two();
            break_it(&mut bad);
            assert_eq!(
                write_regions(home.path(), &bad),
                Err(RegionsFailure::NotValid),
                "{what}"
            );
            assert!(!home.path().join(".agentspace").exists(), "{what}");

            // The same file, written by hand, is refused by the reader.
            std::fs::create_dir(home.path().join(".agentspace")).unwrap();
            let mut bytes = serde_json::to_vec_pretty(&to_value(&bad)).unwrap();
            bytes.push(b'\n');
            std::fs::write(regions_path(home.path()), &bytes).unwrap();
            assert_eq!(
                read_regions(home.path()),
                Err(RegionsFailure::NotValid),
                "{what}"
            );
        }
    }

    #[test]
    fn the_reader_refuses_what_is_not_the_form() {
        let good = "{\"version\":0,\"current\":\"us-east-2\",\"networks\":[]}";
        assert!(parse(good.as_bytes()).is_some());
        let with_mark = [&[0xEF, 0xBB, 0xBF][..], good.as_bytes()].concat();
        assert!(
            parse(&with_mark).is_some(),
            "A byte order mark is read past"
        );
        for (what, bytes) in [
            ("not UTF-8", b"{\"version\":0,\"current\":\"us-east-2\xff\",\"networks\":[]}".to_vec()),
            ("not JSON", b"version=0".to_vec()),
            ("empty", Vec::new()),
            ("two values", format!("{good}{good}").into_bytes()),
            (
                "a member twice",
                b"{\"version\":0,\"current\":\"us-east-2\",\"current\":\"us-east-1\",\"networks\":[]}".to_vec(),
            ),
            (
                "a member twice, deep",
                b"{\"version\":0,\"current\":\"us-east-2\",\"networks\":[{\"region\":\"us-east-2\",\"vpc\":\"vpc-0a0a0a0a\",\"vpc\":\"vpc-0a0a0a0b\",\"subnets\":[{\"zone\":\"us-east-2a\",\"subnet\":\"subnet-0b0b0b0b\"}]}]}".to_vec(),
            ),
            ("a version of 1", b"{\"version\":1,\"current\":\"us-east-2\",\"networks\":[]}".to_vec()),
            ("an extra member", b"{\"version\":0,\"current\":\"us-east-2\",\"networks\":[],\"x\":1}".to_vec()),
        ] {
            assert!(parse(&bytes).is_none(), "{what}");
        }
    }

    /// The schema's samples (schemas/state/samples, and its invalid folder): the reader takes every
    /// valid one and refuses every invalid one, and the schema agrees, so neither is looser than
    /// the other on them.
    #[test]
    fn the_reader_and_the_schema_agree_with_the_samples() {
        let mut seen = (0, 0);
        for (dir, valid) in [(samples(), true), (samples().join("invalid"), false)] {
            for entry in std::fs::read_dir(&dir).unwrap() {
                let name = entry.unwrap().file_name().to_string_lossy().into_owned();
                if !name.starts_with("regions.state.") {
                    continue;
                }
                let bytes = std::fs::read(dir.join(&name)).unwrap();
                assert_eq!(parse(&bytes).is_some(), valid, "{name}");
                let doc: Value = serde_json::from_slice(&bytes).unwrap();
                assert_eq!(
                    crate::schemas::validate(SCHEMA, &doc),
                    Some(valid),
                    "{name}"
                );
                if valid {
                    seen.0 += 1;
                } else {
                    seen.1 += 1;
                }
            }
        }
        assert!(seen.0 >= 3 && seen.1 >= 15, "Samples found: {seen:?}");
    }

    /// Each failure is one fixed sentence naming the regions file, and no path or ID.
    #[test]
    fn every_failure_reads_as_one_sentence_with_no_path_or_id() {
        assert_eq!(
            RegionsFailure::Unreadable.to_string(),
            "The regions file could not be read."
        );
        assert_eq!(
            RegionsFailure::NotValid.to_string(),
            "The regions file is not in agentspace's form."
        );
        let unwritable = RegionsFailure::Unwritable(crate::WriteFailure::CannotReplace(5).into());
        assert_eq!(
            unwritable.to_string(),
            if cfg!(windows) {
                "The regions file could not be written: the file could not be replaced: Windows error 5."
            } else {
                "The regions file could not be written: the file could not be replaced: error 5."
            }
        );
        for f in [
            RegionsFailure::Unreadable,
            RegionsFailure::NotValid,
            unwritable,
        ] {
            let text = f.to_string();
            for shape in ["vpc-", "subnet-", "regions.json", "/", "\\"] {
                assert!(!text.contains(shape), "{text}");
            }
        }
    }
}
