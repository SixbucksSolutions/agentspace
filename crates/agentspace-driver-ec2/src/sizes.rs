//! The map from a size to an instance type on each platform, and what follows from it
//! (docs/driver.md, "Sizes and instance types"; docs/decisions.md, D65, D67, D71, D94, D131, D193).
//!
//! RFC 2119 keywords, and the capitals are load-bearing.
//!
//! - **The map MUST live in this module alone.** Every other part of agentspace that needs it MUST
//!   call [`SIZES`], [`instance_type_for`], [`meets`], [`resize_target`] or, from v0.12, their
//!   platform's forms, [`instance_type_on`], [`meets_on`] and [`resize_target_keyed`], never
//!   restate the table. A caller that needs the families a platform's types belong to calls
//!   [`latest_families_on`] or [`is_latest_family_on`] (D138, O2).
//! - **A size, a platform and an instance type MUST be compared exactly, with their case**
//!   (driver.md, pins P17 and P33): the driver is only ever given normalized values, and a type
//!   comes only from the host registry.
//! - **A type MUST be judged only against its host's own platform's column** (pin P28): a type
//!   that only another column holds meets no size.
//! - **A column MAY have no type for a size** (D131): `windows/amd64` has none for `xs`. Such a
//!   size has no type on that platform, no type meets it there, and it never sets that host's type.
//! - **Every type in the map MUST be the cheapest latest-generation C, M or R type that meets its
//!   size's floors, and MUST NOT be T class** (D131; AGENTS.md, "Sizing a host before it runs
//!   agents"). This module's tests prove it from a table of each candidate type's vCPUs, memory
//!   and price.
//! - **The four items before v0.12 MUST keep their names and mean `linux/arm64`** (D101). `SIZES`
//!   is `[&str; 6]` from v1.13, `xs` first (D131) and `2xl` last (D193).
//! - **A function MUST NOT panic on any input.**

use agentspace_hosts::{HostKey, LINUX_ARM64};
use agentspace_state::Record;

use crate::NAME;

/// The sizes the driver supports, smallest first. A size's place is its index in it. `xs` is a
/// resident lease's size, on `linux/arm64` and `linux/amd64` only (D131).
pub const SIZES: [&str; 6] = ["xs", "s", "m", "l", "xl", "2xl"];

/// One platform's column: its type for each size, in [`SIZES`]'s order, or `None` where the
/// platform takes no lease of that size.
type Column = [Option<&'static str>; 6];

/// The table: each platform's column (driver.md, "Sizes and instance types", a column per platform
/// from v0.12; D65, D94, D131). The one place the map is written.
const COLUMNS: [(&str, Column); 3] = [
    (
        LINUX_ARM64,
        [
            Some("c9g.large"),
            Some("m9g.large"),
            Some("m9g.xlarge"),
            Some("m9g.2xlarge"),
            Some("m9g.4xlarge"),
            Some("m9g.8xlarge"),
        ],
    ),
    (
        "linux/amd64",
        [
            Some("c8a.large"),
            Some("m8a.large"),
            Some("m8a.xlarge"),
            Some("m8a.2xlarge"),
            Some("m8a.4xlarge"),
            Some("m8a.8xlarge"),
        ],
    ),
    (
        "windows/amd64",
        [
            None,
            Some("m8a.large"),
            Some("m8a.xlarge"),
            Some("m8a.2xlarge"),
            Some("m8a.4xlarge"),
            Some("m8a.8xlarge"),
        ],
    ),
];

/// The place of `size` in [`SIZES`], compared exactly.
fn size_place(size: &str) -> Option<usize> {
    SIZES.iter().position(|s| *s == size)
}

/// The column of `platform`, compared exactly, or `None` for a platform the table has none for.
fn column(platform: &str) -> Option<&'static Column> {
    COLUMNS
        .iter()
        .find(|(p, _)| *p == platform)
        .map(|(_, types)| types)
}

/// The place of `instance_type` in `platform`'s column, compared exactly.
fn type_place(platform: &str, instance_type: &str) -> Option<usize> {
    column(platform)?
        .iter()
        .position(|t| *t == Some(instance_type))
}

/// The instance type for `size` on `linux/arm64`, or `None` for text that is not in [`SIZES`]: it
/// is [`instance_type_on`]`("linux/arm64", size)`. The size is compared exactly, with its case, so
/// `"XL"` and `" m"` are `None`.
pub fn instance_type_for(size: &str) -> Option<&'static str> {
    instance_type_on(LINUX_ARM64, size)
}

/// driver.md's `instance_type_on(<platform>, <size>)`: the type in `platform`'s column for a size
/// in [`SIZES`], and `None` for a size outside it, for a platform the table has no column for, both
/// compared exactly, and for a size the platform's column has no type for. So
/// `instance_type_on("windows/amd64", "l")` is `m8a.2xlarge`, `instance_type_on("windows/arm64",
/// "l")` is `None`, and `instance_type_on("windows/amd64", "xs")` is `None` (D131).
pub fn instance_type_on(platform: &str, size: &str) -> Option<&'static str> {
    column(platform)?[size_place(size)?]
}

/// Whether a `linux/arm64` host of `instance_type` meets a lease of `size`: it is
/// [`meets_on`]`("linux/arm64", instance_type, size)`. A type the map does not hold in that column,
/// the empty text among them, meets no size, and no type meets a size outside [`SIZES`].
pub fn meets(instance_type: &str, size: &str) -> bool {
    meets_on(LINUX_ARM64, instance_type, size)
}

/// driver.md's `meets_on(<platform>, <instance type>, <size>)`: true only when the platform has a
/// column, the type is one that column holds, the size is in [`SIZES`] with a type in that column,
/// and the type's place in the column is at or after the size's place. A type that only another
/// column holds meets no size, and no type meets `xs` on `windows/amd64` (D131).
pub fn meets_on(platform: &str, instance_type: &str, size: &str) -> bool {
    let want = instance_type_on(platform, size).and(size_place(size));
    match (type_place(platform, instance_type), want) {
        (Some(have), Some(want)) => have >= want,
        _ => false,
    }
}

/// The latest-generation C, M and R families of `platform`'s column (D138, O2; #0314): for each
/// type in the column, the part of its name before the dot with its class letter replaced by `c`,
/// `m` and `r`, each family once, in the order the column and its types give them: `c9g`, `m9g`
/// and `r9g` on `linux/arm64`; `c8a`, `m8a` and `r8a` on `linux/amd64` and `windows/amd64`.
/// **They are derived from [`COLUMNS`], never restated**, so a new generation in a column is a
/// family here with no other change, and T class is never one. A platform the table has no column
/// for has none. `-InstanceType`'s family check is this list, for the command's `-Platform`.
pub fn latest_families_on(platform: &str) -> Vec<String> {
    let mut families: Vec<String> = Vec::new();
    for instance_type in column(platform).into_iter().flatten().flatten() {
        let family = instance_type.split('.').next().unwrap_or("");
        let mut chars = family.chars();
        if chars.next().is_none() {
            continue;
        }
        let generation = chars.as_str();
        for class in ["c", "m", "r"] {
            let derived = format!("{class}{generation}");
            if !families.contains(&derived) {
                families.push(derived);
            }
        }
    }
    families
}

/// Whether `family`, the part of an instance type before its dot, is one of
/// [`latest_families_on`]`(platform)`, compared exactly, with its case.
pub fn is_latest_family_on(platform: &str, family: &str) -> bool {
    latest_families_on(platform).iter().any(|f| f == family)
}

/// Whether `platform`'s column holds `instance_type`: a type outside it meets no size (D67; pins
/// P14 and P28).
pub(crate) fn is_mapped_on(platform: &str, instance_type: &str) -> bool {
    type_place(platform, instance_type).is_some()
}

/// The instance type a resizing run gives `project`'s `linux/arm64` host: it is
/// [`resize_target_keyed`] of `HostKey::linux_arm64(project)`, so from v0.12 it also passes over a
/// record whose `platform` is not `linux/arm64`. `None` when there is no such record.
pub fn resize_target(leases: &[Record], project: &str) -> Option<&'static str> {
    resize_target_keyed(leases, &HostKey::linux_arm64(project))
}

/// driver.md's `resize_target_on(<leases>, <project>, <platform>)`, for the host `key`: the type,
/// in the key's platform's column, of the largest size among the records stored `pending`, whose
/// `project` and `platform` equal the key's, compared exactly, placed by this driver, and whose
/// size is in [`SIZES`] with a type in that column; `None` when there is none, or the platform has
/// no column. **It counts the project's leases on that platform alone** (D91), and reads no member
/// of a record but `state`, `project`, `platform`, `driver` and `size`.
pub fn resize_target_keyed(leases: &[Record], key: &HostKey) -> Option<&'static str> {
    let types = column(&key.platform)?;
    leases
        .iter()
        .filter(|r| is_runs(r, key))
        .filter_map(|r| size_place(&r.size))
        .filter(|place| types[*place].is_some())
        .max()
        .and_then(|place| types[place])
}

/// Whether `record` is a `pending` lease a run for the host `key` would place, its size aside: stored
/// `pending`, of the key's project and platform, compared exactly, placed by this driver (driver.md,
/// "On a `ready` host", the fourth bullet; pins P2, P18 and P20; D91).
pub(crate) fn is_runs(record: &Record, key: &HostKey) -> bool {
    record.state == "pending"
        && record.project == key.project
        && record.platform == key.platform
        && record.driver.as_deref() == Some(NAME)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::reasons::PLATFORMS;

    /// Each size's floors, vCPUs and GiB, as lease-api.md's Size table gives them (D65, D131).
    const FLOORS: [(&str, u32, u32); 6] = [
        ("xs", 2, 4),
        ("s", 2, 8),
        ("m", 4, 16),
        ("l", 8, 32),
        ("xl", 16, 64),
        ("2xl", 32, 128),
    ];

    /// The spec table: every latest-generation C, M and R type from `large` to `8xlarge`, the
    /// candidates for a size's floors, with its vCPUs, its GiB and its us-east-2 on-demand price in
    /// hundred-thousandths of a dollar an hour, on Linux and on Windows (none for an arm64 type).
    /// The latest generations in us-east-2 are Graviton's 9th and AMD's 8th (the keeper's Pricing
    /// API read of 2026-12-01). Prices read: `m9g` (D65), `m8a` (D92, Q20), `c9g.large`,
    /// `c8a.large`, `r8a.large` to `r8a.2xlarge` and `r9g.2xlarge` (the keeper's read, D131), and
    /// every family's `8xlarge`: on Linux all six, on Windows `m8a`'s alone (the keeper's read of
    /// 2026-12-24, on demand, shared tenancy; D193). Every other price is derived from its family's
    /// read one by AWS's in-family rule, each step up twice the price, and is marked so.
    const SPECS: [(&str, u32, u32, u32, Option<u32>); 30] = [
        // Graviton, 9th generation: c 2 GiB a vCPU, m 4, r 8.
        ("c9g.large", 2, 4, 8_660, None),
        ("c9g.xlarge", 4, 8, 17_320, None),    // Derived.
        ("c9g.2xlarge", 8, 16, 34_640, None),  // Derived.
        ("c9g.4xlarge", 16, 32, 69_280, None), // Derived.
        ("c9g.8xlarge", 32, 64, 138_624, None),
        ("m9g.large", 2, 8, 9_780, None),
        ("m9g.xlarge", 4, 16, 19_570, None),
        ("m9g.2xlarge", 8, 32, 39_140, None),
        ("m9g.4xlarge", 16, 64, 78_270, None),
        ("m9g.8xlarge", 32, 128, 156_544, None),
        ("r9g.large", 2, 16, 12_842, None),  // Derived.
        ("r9g.xlarge", 4, 32, 25_684, None), // Derived.
        ("r9g.2xlarge", 8, 64, 51_368, None),
        ("r9g.4xlarge", 16, 128, 102_736, None), // Derived.
        ("r9g.8xlarge", 32, 256, 205_472, None),
        // AMD, 8th generation.
        ("c8a.large", 2, 4, 10_777, Some(19_977)),
        ("c8a.xlarge", 4, 8, 21_554, Some(39_954)), // Derived.
        ("c8a.2xlarge", 8, 16, 43_108, Some(79_908)), // Derived.
        ("c8a.4xlarge", 16, 32, 86_216, Some(159_816)), // Derived.
        ("c8a.8xlarge", 32, 64, 172_432, Some(319_632)), // Windows derived.
        ("m8a.large", 2, 8, 12_170, Some(21_370)),
        ("m8a.xlarge", 4, 16, 24_340, Some(42_740)),
        ("m8a.2xlarge", 8, 32, 48_690, Some(85_490)),
        ("m8a.4xlarge", 16, 64, 97_380, Some(170_980)),
        ("m8a.8xlarge", 32, 128, 194_752, Some(341_952)),
        ("r8a.large", 2, 16, 15_976, Some(25_176)),
        ("r8a.xlarge", 4, 32, 31_952, Some(50_352)),
        ("r8a.2xlarge", 8, 64, 63_904, Some(100_704)),
        ("r8a.4xlarge", 16, 128, 127_808, Some(201_408)), // Derived.
        ("r8a.8xlarge", 32, 256, 255_616, Some(402_816)), // Windows derived.
    ];

    /// The latest-generation C, M and R families for an architecture: Graviton's 9th on arm64 and
    /// AMD's 8th on amd64 (the keeper's read, 2026-12-01; D131).
    fn latest_families(platform: &str) -> &'static [&'static str] {
        if platform.ends_with("/arm64") {
            &["c9g", "m9g", "r9g"]
        } else {
            &["c8a", "m8a", "r8a"]
        }
    }

    fn family(instance_type: &str) -> &str {
        instance_type.split('.').next().unwrap_or("")
    }

    fn spec(instance_type: &str) -> (u32, u32) {
        let (_, vcpus, gib, _, _) = SPECS
            .iter()
            .find(|(t, ..)| *t == instance_type)
            .unwrap_or_else(|| panic!("{instance_type} is not in the spec table"));
        (*vcpus, *gib)
    }

    /// A candidate's price on `platform`, or `None` when it is not offered there.
    fn price_on(platform: &str, row: &(&str, u32, u32, u32, Option<u32>)) -> Option<u32> {
        if platform.starts_with("windows/") {
            row.4
        } else {
            Some(row.3)
        }
    }

    fn record(state: &str, project: &str, driver: Option<&str>, size: &str) -> Record {
        on("linux/arm64", state, project, driver, size)
    }

    fn on(platform: &str, state: &str, project: &str, driver: Option<&str>, size: &str) -> Record {
        Record {
            sized_for: None,
            plan: None,
            plan_source: None,
            resident: false,
            gpu: None,
            touched_at: None,
            id: "id".to_string(),
            project: project.to_string(),
            state: state.to_string(),
            platform: platform.to_string(),
            profile: "agent-linux".to_string(),
            size: size.to_string(),
            ttl_seconds: 3600,
            created_at: "2026-11-23T00:00:00Z".to_string(),
            expires_at: None,
            released_at: None,
            ssh: None,
            reasons: None,
            driver: driver.map(str::to_string),
        }
    }

    #[test]
    fn the_map_is_the_tables() {
        assert_eq!(SIZES, ["xs", "s", "m", "l", "xl", "2xl"]);
        assert_eq!(instance_type_for("xs"), Some("c9g.large"));
        assert_eq!(instance_type_for("s"), Some("m9g.large"));
        assert_eq!(instance_type_for("m"), Some("m9g.xlarge"));
        assert_eq!(instance_type_for("l"), Some("m9g.2xlarge"));
        assert_eq!(instance_type_for("xl"), Some("m9g.4xlarge"));
        assert_eq!(instance_type_for("2xl"), Some("m9g.8xlarge"));
        for odd in ["XL", " m", "xxl", "", "XS", " xs"] {
            assert_eq!(instance_type_for(odd), None, "{odd:?}");
        }
    }

    #[test]
    fn the_sizes_are_xs_first_then_the_floors_order() {
        let names: Vec<&str> = FLOORS.iter().map(|(n, ..)| *n).collect();
        assert_eq!(names, SIZES);
    }

    #[test]
    fn each_amd64_platform_takes_the_m8a_ladder_from_s() {
        for platform in ["linux/amd64", "windows/amd64"] {
            let got: Vec<_> = SIZES[1..]
                .iter()
                .map(|s| instance_type_on(platform, s))
                .collect();
            assert_eq!(
                got,
                [
                    Some("m8a.large"),
                    Some("m8a.xlarge"),
                    Some("m8a.2xlarge"),
                    Some("m8a.4xlarge"),
                    Some("m8a.8xlarge")
                ],
                "{platform}"
            );
        }
        for size in SIZES {
            assert_eq!(
                instance_type_on("linux/arm64", size),
                instance_type_for(size)
            );
        }
    }

    #[test]
    fn xs_is_c9g_large_on_arm64_and_c8a_large_on_linux_amd64() {
        assert_eq!(instance_type_on("linux/arm64", "xs"), Some("c9g.large"));
        assert_eq!(instance_type_on("linux/amd64", "xs"), Some("c8a.large"));
    }

    #[test]
    fn xs_has_no_type_on_windows_amd64() {
        assert_eq!(instance_type_on("windows/amd64", "xs"), None);
    }

    #[test]
    fn no_type_meets_xs_on_windows_amd64() {
        for ty in ["m8a.large", "m8a.4xlarge", "c8a.large"] {
            assert!(!meets_on("windows/amd64", ty, "xs"), "{ty}");
        }
    }

    #[test]
    fn a_pending_xs_lease_on_windows_amd64_sets_no_type() {
        // Only a hand edit stores one; it never sets the host's type, and a larger one still does.
        let key = HostKey::new("p", "windows/amd64");
        let xs = [on("windows/amd64", "pending", "p", Some(NAME), "xs")];
        assert_eq!(resize_target_keyed(&xs, &key), None);
        let both = [
            on("windows/amd64", "pending", "p", Some(NAME), "xs"),
            on("windows/amd64", "pending", "p", Some(NAME), "s"),
        ];
        assert_eq!(resize_target_keyed(&both, &key), Some("m8a.large"));
    }

    #[test]
    fn every_mapped_type_meets_its_sizes_floors() {
        for (platform, types) in COLUMNS {
            for ((size, want_vcpus, want_gib), ty) in FLOORS.iter().zip(types) {
                let Some(ty) = ty else { continue };
                let (vcpus, gib) = spec(ty);
                assert!(
                    vcpus >= *want_vcpus && gib >= *want_gib,
                    "{platform} {size}: {ty} has {vcpus} vCPUs and {gib} GiB"
                );
            }
        }
    }

    #[test]
    fn every_mapped_type_is_the_cheapest_latest_generation_c_m_or_r_type_meeting_its_floors() {
        for (platform, types) in COLUMNS {
            let families = latest_families(platform);
            for ((size, want_vcpus, want_gib), ty) in FLOORS.iter().zip(types) {
                let Some(ty) = ty else { continue };
                let cheapest = SPECS
                    .iter()
                    .filter(|row| families.contains(&family(row.0)))
                    .filter(|row| row.1 >= *want_vcpus && row.2 >= *want_gib)
                    .filter_map(|row| price_on(platform, row).map(|p| (p, row.0)))
                    .min()
                    .map(|(_, t)| t);
                assert_eq!(cheapest, Some(ty), "{platform} {size}");
            }
        }
    }

    #[test]
    fn every_arm64_type_is_c9g_m9g_or_r9g() {
        for ty in COLUMNS[0].1.iter().flatten() {
            assert!(
                ["c9g", "m9g", "r9g"].contains(&family(ty)),
                "linux/arm64 {ty}"
            );
        }
    }

    #[test]
    fn every_amd64_type_is_c8a_m8a_or_r8a() {
        for (platform, types) in &COLUMNS[1..] {
            for ty in types.iter().flatten() {
                assert!(
                    ["c8a", "m8a", "r8a"].contains(&family(ty)),
                    "{platform} {ty}"
                );
            }
        }
    }

    #[test]
    fn no_mapped_type_is_t_class() {
        for (platform, types) in COLUMNS {
            for ty in types.iter().flatten() {
                assert!(!ty.starts_with('t'), "{platform} {ty}");
            }
        }
    }

    #[test]
    fn a_c9g_large_host_meets_xs_and_no_larger_size() {
        assert!(meets("c9g.large", "xs"));
        for size in ["s", "m", "l", "xl", "2xl"] {
            assert!(!meets("c9g.large", size), "{size}");
        }
        assert!(meets_on("linux/amd64", "c8a.large", "xs"));
        assert!(!meets_on("linux/amd64", "c8a.large", "s"));
    }

    #[test]
    fn every_s_or_larger_type_meets_xs() {
        for (platform, types) in &COLUMNS[..2] {
            for ty in types.iter().flatten() {
                assert!(meets_on(platform, ty, "xs"), "{platform} {ty}");
            }
        }
    }

    #[test]
    fn a_platform_with_no_column_or_another_case_has_no_type() {
        for platform in ["windows/arm64", "Linux/amd64", "linux/amd64/v3", ""] {
            assert_eq!(instance_type_on(platform, "l"), None, "{platform:?}");
            assert!(!meets_on(platform, "m8a.4xlarge", "s"), "{platform:?}");
        }
        assert_eq!(instance_type_on("linux/amd64", "xxl"), None);
        assert_eq!(instance_type_on("linux/amd64", "L"), None);
    }

    #[test]
    fn every_supported_platform_has_a_column_and_no_other_does() {
        let platforms: Vec<&str> = COLUMNS.iter().map(|(p, _)| *p).collect();
        let supported: Vec<&str> = PLATFORMS.iter().map(|p| p.name).collect();
        assert_eq!(platforms, supported);
    }

    #[test]
    fn meets_compares_places_exactly() {
        assert!(meets("m9g.2xlarge", "m"));
        assert!(meets("m9g.xlarge", "m"));
        assert!(!meets("m9g.xlarge", "l"));
        assert!(!meets("m9g.16xlarge", "s"));
        assert!(!meets("", "s"));
        assert!(!meets("M9G.xlarge", "m"));
        assert!(!meets("m9g.4xlarge", "xxl"));
    }

    #[test]
    fn an_8xlarge_host_meets_every_smaller_size_and_a_4xlarge_one_does_not_meet_2xl() {
        for (platform, have_8x, have_4x, smaller) in [
            ("linux/arm64", "m9g.8xlarge", "m9g.4xlarge", &SIZES[..5]),
            ("linux/amd64", "m8a.8xlarge", "m8a.4xlarge", &SIZES[..5]),
            // windows/amd64 takes no xs (D131).
            ("windows/amd64", "m8a.8xlarge", "m8a.4xlarge", &SIZES[1..5]),
        ] {
            assert_eq!(instance_type_on(platform, "2xl"), Some(have_8x));
            for size in smaller.iter().chain(&["2xl"]) {
                assert!(meets_on(platform, have_8x, size), "{platform} {size}");
            }
            assert!(meets_on(platform, have_4x, "xl"), "{platform}");
            assert!(!meets_on(platform, have_4x, "2xl"), "{platform}");
            // A size is compared exactly, with its case (D193 keeps pins P17 and P33).
            for odd in ["2XL", " 2xl", "2 xl"] {
                assert_eq!(instance_type_on(platform, odd), None, "{platform} {odd:?}");
                assert!(!meets_on(platform, have_8x, odd), "{platform} {odd:?}");
            }
        }
    }

    #[test]
    fn a_pending_2xl_lease_sets_the_8xlarge_type_of_its_platforms_column() {
        for (platform, ty) in [
            ("linux/arm64", "m9g.8xlarge"),
            ("linux/amd64", "m8a.8xlarge"),
            ("windows/amd64", "m8a.8xlarge"),
        ] {
            let leases = [
                on(platform, "pending", "p", Some(NAME), "xl"),
                on(platform, "pending", "p", Some(NAME), "2xl"),
            ];
            let key = HostKey::new("p", platform);
            assert_eq!(resize_target_keyed(&leases, &key), Some(ty), "{platform}");
        }
    }

    #[test]
    fn meets_on_reads_only_the_host_platforms_column() {
        assert!(meets_on("linux/amd64", "m8a.2xlarge", "m"));
        assert!(!meets_on("linux/amd64", "m9g.2xlarge", "m"));
        assert!(!meets_on("windows/amd64", "m8a.xlarge", "l"));
        assert!(meets_on("windows/amd64", "m8a.4xlarge", "xl"));
        // The first four mean linux/arm64: an m8a or c8a type meets nothing there.
        assert!(!meets("m8a.4xlarge", "s"));
        assert!(!meets_on("linux/arm64", "m8a.4xlarge", "s"));
        assert!(!meets_on("linux/arm64", "c8a.large", "xs"));
        assert!(!meets_on("linux/amd64", "c9g.large", "xs"));
        for t in [
            "c9g.large",
            "m9g.large",
            "m9g.xlarge",
            "m9g.2xlarge",
            "m9g.4xlarge",
            "m9g.8xlarge",
        ] {
            for s in SIZES {
                assert_eq!(meets(t, s), meets_on("linux/arm64", t, s), "{t} {s}");
            }
        }
        assert!(is_mapped_on("linux/amd64", "m8a.large"));
        assert!(is_mapped_on("linux/amd64", "c8a.large"));
        assert!(!is_mapped_on("windows/amd64", "c8a.large"));
        assert!(!is_mapped_on("linux/amd64", "m9g.large"));
        assert!(!is_mapped_on("windows/arm64", "m8a.large"));
    }

    #[test]
    fn resize_target_takes_the_largest_matching_pending_size() {
        let leases = [
            record("pending", "p", Some(NAME), "s"),
            record("pending", "p", Some(NAME), "l"),
            record("pending", "p", Some(NAME), "xxl"),
            record("ready", "p", Some(NAME), "xl"),
            record("pending", "q", Some(NAME), "xl"),
            record("pending", "p", Some("other"), "xl"),
            record("pending", "p", None, "xl"),
            // From v0.12, a lease of the project on another platform never sets this host's type.
            on("linux/amd64", "pending", "p", Some(NAME), "xl"),
            on("windows/amd64", "pending", "p", Some(NAME), "xl"),
        ];
        assert_eq!(resize_target(&leases, "p"), Some("m9g.2xlarge"));
        assert_eq!(resize_target(&leases, "none"), None);
        assert_eq!(resize_target(&[], "p"), None);
    }

    #[test]
    fn the_latest_families_are_the_maps_c_m_and_r_families_and_never_t_class() {
        // D138, O2: derived from each platform's column, in its types' order.
        assert_eq!(latest_families_on("linux/arm64"), ["c9g", "m9g", "r9g"]);
        assert_eq!(latest_families_on("linux/amd64"), ["c8a", "m8a", "r8a"]);
        assert_eq!(latest_families_on("windows/amd64"), ["c8a", "m8a", "r8a"]);
        assert!(latest_families_on("windows/arm64").is_empty());
        assert!(latest_families_on("").is_empty());
        // Every type a platform's column holds is in one of that platform's families, and in none
        // of another architecture's.
        for (platform, column) in COLUMNS.iter() {
            for instance_type in column.iter().flatten() {
                assert!(
                    is_latest_family_on(platform, family(instance_type)),
                    "{platform} {instance_type}"
                );
            }
        }
        assert!(!is_latest_family_on("linux/arm64", "m8a"));
        assert!(!is_latest_family_on("linux/amd64", "m9g"));
        assert!(!is_latest_family_on("windows/amd64", "c9g"));
        // The spec table's families, per architecture, are exactly the derived ones.
        for platform in ["linux/arm64", "linux/amd64", "windows/amd64"] {
            let derived = latest_families_on(platform);
            assert_eq!(
                derived,
                latest_families(platform)
                    .iter()
                    .map(|f| f.to_string())
                    .collect::<Vec<_>>(),
                "{platform}"
            );
        }
        for not in [
            "t3",
            "t4g",
            "t3a",
            "m8g",
            "m7i",
            "c8g",
            "m9a",
            "x9g",
            "",
            "M9G",
            "m9g ",
            "m9g.large",
        ] {
            for platform in ["linux/arm64", "linux/amd64", "windows/amd64"] {
                assert!(!is_latest_family_on(platform, not), "{platform} {not:?}");
            }
        }
    }

    #[test]
    fn a_pending_xs_lease_alone_sets_c9g_large() {
        let leases = [record("pending", "p", Some(NAME), "xs")];
        assert_eq!(resize_target(&leases, "p"), Some("c9g.large"));
    }

    #[test]
    fn a_pending_s_lease_beside_an_xs_one_sets_m9g_large() {
        let leases = [
            record("pending", "p", Some(NAME), "xs"),
            record("pending", "p", Some(NAME), "s"),
        ];
        assert_eq!(resize_target(&leases, "p"), Some("m9g.large"));
    }

    #[test]
    fn resize_target_keyed_counts_the_projects_leases_on_its_platform_alone() {
        // driver.md's example: `l` on linux/amd64 and `xl` on linux/arm64.
        let leases = [
            on("linux/amd64", "pending", "p", Some(NAME), "l"),
            on("linux/arm64", "pending", "p", Some(NAME), "xl"),
            on("linux/amd64", "pending", "p", Some("other"), "xl"),
            on("linux/amd64", "ready", "p", Some(NAME), "xl"),
            on("linux/amd64", "pending", "q", Some(NAME), "xl"),
        ];
        assert_eq!(
            resize_target_keyed(&leases, &HostKey::new("p", "linux/amd64")),
            Some("m8a.2xlarge")
        );
        assert_eq!(
            resize_target_keyed(&leases, &HostKey::linux_arm64("p")),
            Some("m9g.4xlarge")
        );
        assert_eq!(
            resize_target_keyed(&leases, &HostKey::new("p", "windows/amd64")),
            None
        );
        // A platform with no column gives none, whatever its records.
        let odd = [on("windows/arm64", "pending", "p", Some(NAME), "s")];
        assert_eq!(
            resize_target_keyed(&odd, &HostKey::new("p", "windows/arm64")),
            None
        );
        assert_eq!(
            resize_target(&leases, "p"),
            resize_target_keyed(&leases, &HostKey::linux_arm64("p"))
        );
    }
}
