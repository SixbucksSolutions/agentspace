//! A column per platform: `instance_type_on`, `meets_on` and `resize_target` by host
//! (docs/driver.md, Sizes and instance types; docs/decisions.md, D91 and D94; architect,
//! 2026-11-26, for v0.12-T01, pins P28 and P33; E0.12-T03-S01, #0254).
//!
//! RFC 2119 keywords in these comments, and the capitals are load-bearing. These tests touch no
//! file. The page names `resize_target_on`; the code's name for it is `resize_target_keyed`, which
//! takes the host's key, its project and its platform.

use agentspace_driver_ec2::{
    SIZES, instance_type_for, instance_type_on, meets, meets_on, resize_target, resize_target_keyed,
};
use agentspace_hosts::HostKey;
use agentspace_state::Record;

/// Each Linux platform's own types for `s`, `m`, `l`, `xl`, `2xl` and `4xl`, in that order, which are its C
/// types, `xs` being the first of them too (D217 M1).
const C9G: [&str; 6] = [
    "c9g.large",
    "c9g.xlarge",
    "c9g.2xlarge",
    "c9g.4xlarge",
    "c9g.8xlarge",
    "c9g.16xlarge",
];
const C8A: [&str; 6] = [
    "c8a.large",
    "c8a.xlarge",
    "c8a.2xlarge",
    "c8a.4xlarge",
    "c8a.8xlarge",
    "c8a.16xlarge",
];

/// The types with twice the memory, in the same order, which were those sizes' own until v1.16.
const M9G: [&str; 6] = [
    "m9g.large",
    "m9g.xlarge",
    "m9g.2xlarge",
    "m9g.4xlarge",
    "m9g.8xlarge",
    "m9g.16xlarge",
];
const M8A: [&str; 6] = [
    "m8a.large",
    "m8a.xlarge",
    "m8a.2xlarge",
    "m8a.4xlarge",
    "m8a.8xlarge",
    "m8a.16xlarge",
];

/// The sizes `s` to `4xl`, the places 1 to 6 of `SIZES` (D131: `xs` is place 0; D193; D206 G4d).
const S_TO_4XL: [&str; 6] = ["s", "m", "l", "xl", "2xl", "4xl"];

/// The types of `M8A` that `windows/amd64` holds none of: they have less than 32 GiB of memory
/// (D249 W1).
const UNDER_32_GIB: [&str; 2] = ["m8a.large", "m8a.xlarge"];

/// A platform the table has a column for: its name, its type for `xs`, if any, and its types for `s`
/// to `4xl`, each where it has one.
type Column = (
    &'static str,
    Option<&'static str>,
    [Option<&'static str>; 6],
);

/// The table's columns. `windows/amd64` has a type for `l`, `xl`, `2xl` and `4xl` alone (D206 G4d; D249
/// W1), and its `l` and its `xl` each ask for more memory than Linux's (D206 G4f, D217 M1).
const COLUMNS: [Column; 3] = [
    ("linux/arm64", Some("c9g.large"), all_of(C9G)),
    ("linux/amd64", Some("c8a.large"), all_of(C8A)),
    (
        "windows/amd64",
        None,
        [
            None,
            None,
            Some("m8a.2xlarge"),
            Some("m8a.4xlarge"),
            Some("c8a.8xlarge"),
            Some("c8a.16xlarge"),
        ],
    ),
];

const fn all_of(types: [&'static str; 6]) -> [Option<&'static str>; 6] {
    [
        Some(types[0]),
        Some(types[1]),
        Some(types[2]),
        Some(types[3]),
        Some(types[4]),
        Some(types[5]),
    ]
}

/// A platform's whole column, in `SIZES`'s order: its `xs` type, then `s` to `4xl`.
fn whole(xs: Option<&'static str>, types: [Option<&'static str>; 6]) -> [Option<&'static str>; 7] {
    [
        xs, types[0], types[1], types[2], types[3], types[4], types[5],
    ]
}

fn record(state: &str, project: &str, platform: &str, driver: Option<&str>, size: &str) -> Record {
    Record {
        sized_for: None,
        plan: None,
        plan_source: None,
        resident: false,
        gpu: None,
        class: None,
        memory_gib: None,
        disks: Vec::new(),
        fast_scratch: false,
        for_project: None,
        label: None,
        touched_at: None,
        disks_end: false,
        retain: Vec::new(),
        silent: false,
        continues: None,
        id: "3f2a9c1e-5b7d-4a60-8c11-0d2e4f6a8b90".to_string(),
        project: project.to_string(),
        state: state.to_string(),
        platform: platform.to_string(),
        host: None,
        profile: "agent-linux".to_string(),
        size: size.to_string(),
        ttl_seconds: 3600,
        created_at: "2026-11-26T10:00:00Z".to_string(),
        expires_at: None,
        released_at: None,
        ssh: None,
        reasons: None,
        driver: driver.map(str::to_string),
    }
}

fn pending_on(project: &str, platform: &str, size: &str) -> Record {
    record("pending", project, platform, Some("ec2"), size)
}

// ---- instance_type_on -----------------------------------------------------------------------------

#[test]
fn instance_type_on_gives_each_platforms_column() {
    assert_eq!(SIZES, ["xs", "s", "m", "l", "xl", "2xl", "4xl"]);
    for (platform, xs, types) in COLUMNS {
        for (size, want) in SIZES.into_iter().zip(whole(xs, types)) {
            assert_eq!(instance_type_on(platform, size), want, "{platform} {size}");
        }
    }
    // The spec's own example.
    assert_eq!(instance_type_on("windows/amd64", "xl"), Some("m8a.4xlarge"));
    assert_eq!(instance_type_on("windows/amd64", "l"), Some("m8a.2xlarge"));
    assert_eq!(instance_type_on("windows/amd64", "m"), None);
    assert_eq!(instance_type_on("linux/amd64", "s"), Some("c8a.large"));
}

#[test]
fn xs_is_c9g_large_on_linux_arm64() {
    assert_eq!(instance_type_on("linux/arm64", "xs"), Some("c9g.large"));
}

#[test]
fn xs_is_c8a_large_on_linux_amd64() {
    assert_eq!(instance_type_on("linux/amd64", "xs"), Some("c8a.large"));
}

#[test]
fn a_size_under_l_has_no_type_on_windows_amd64() {
    // D131 for `xs`, and D249 W1 for the rest: no host of that platform has under 32 GiB.
    for size in ["xs", "s", "m"] {
        assert_eq!(instance_type_on("windows/amd64", size), None, "{size}");
    }
}

#[test]
fn a_c8a_large_host_meets_xs_and_s_and_not_m() {
    assert!(meets_on("linux/amd64", "c8a.large", "xs"));
    assert!(meets_on("linux/amd64", "c8a.large", "s"));
    assert!(!meets_on("linux/amd64", "c8a.large", "m"));
}

#[test]
fn no_windows_type_meets_xs() {
    for ty in M8A.into_iter().chain(["c8a.large"]) {
        assert!(!meets_on("windows/amd64", ty, "xs"), "{ty}");
    }
}

#[test]
fn a_type_under_32_gib_meets_no_size_on_windows_amd64_and_its_own_on_linux_amd64() {
    // D249 W1: the map holds none of them for that platform, so such a host is one it does not know.
    for (ty, own) in UNDER_32_GIB.into_iter().zip(["s", "m"]) {
        for size in SIZES {
            assert!(!meets_on("windows/amd64", ty, size), "{ty} {size}");
        }
        assert!(meets_on("linux/amd64", ty, own), "{ty} {own}");
    }
}

#[test]
fn a_pending_xs_lease_sets_its_hosts_xs_type_and_none_on_windows() {
    for (platform, xs, _) in COLUMNS {
        let one = [pending_on("p", platform, "xs")];
        assert_eq!(
            resize_target_keyed(&one, &HostKey::new("p", platform)),
            xs,
            "{platform}"
        );
    }
}

#[test]
fn instance_type_on_gives_none_for_a_platform_with_no_column() {
    // driver.md: `windows/arm64` and `Linux/amd64` are none; both arguments are compared exactly.
    for platform in [
        "windows/arm64",
        "Linux/amd64",
        "linux/AMD64",
        " linux/amd64",
        "linux/amd64 ",
        "linux/amd64/v3",
        "linux/aarch64",
        "darwin/arm64",
        "linux",
        "",
    ] {
        assert_eq!(instance_type_on(platform, "l"), None, "{platform:?}");
    }
}

#[test]
fn instance_type_on_gives_none_for_a_size_outside_sizes_on_every_column() {
    for size in [
        "xxl", "XL", " m", "m ", "", "2XL", " 2xl", "2 xl", "4XL", " 4xl", "3xl", "8xl", "XS",
        "xxs",
    ] {
        for (platform, _, _) in COLUMNS {
            assert_eq!(
                instance_type_on(platform, size),
                None,
                "{platform} {size:?}"
            );
        }
    }
}

#[test]
fn the_first_four_judgments_mean_linux_arm64() {
    // driver.md: `instance_type_for(s)` is `instance_type_on("linux/arm64", s)`, and `meets` is
    // `meets_on("linux/arm64", ...)`.
    for size in SIZES.into_iter().chain(["xxl", "XL", ""]) {
        assert_eq!(
            instance_type_for(size),
            instance_type_on("linux/arm64", size),
            "{size:?}"
        );
    }
    for ty in M9G.into_iter().chain(M8A).chain(C9G).chain(C8A).chain([
        "c9g.large",
        "c8a.large",
        "m9g.24xlarge",
        "",
    ]) {
        for size in SIZES.into_iter().chain(["xxl"]) {
            assert_eq!(
                meets(ty, size),
                meets_on("linux/arm64", ty, size),
                "{ty} {size}"
            );
        }
    }
}

// ---- meets_on -------------------------------------------------------------------------------------------

#[test]
fn meets_on_is_each_columns_truth_table() {
    // A type meets a size when its place is at or after the size's, and the column has a type for
    // the size: on windows/amd64, no type meets a size under l (D131, D249 W1). `xs`'s type, at place 0,
    // is `s`'s too, so it meets both (D217 M1).
    let mut cases = 0;
    for (platform, xs, types) in COLUMNS {
        let column = whole(xs, types);
        for (place, ty) in column.iter().enumerate() {
            let Some(ty) = ty else { continue };
            for (want_place, size) in SIZES.into_iter().enumerate() {
                assert_eq!(
                    meets_on(platform, ty, size),
                    column[want_place].is_some() && place.max(1) >= want_place,
                    "meets_on({platform:?}, {ty:?}, {size:?})"
                );
                cases += 1;
            }
        }
    }
    assert_eq!(cases, 126);
    // And the type with twice the memory meets just what the platform's own of its size does.
    for (platform, own, twice) in [("linux/arm64", C9G, M9G), ("linux/amd64", C8A, M8A)] {
        for (own, twice) in own.into_iter().zip(twice) {
            for size in SIZES {
                let met = meets_on(platform, own, size);
                assert_eq!(meets_on(platform, twice, size), met, "{twice} {size}");
            }
        }
    }
}

#[test]
fn the_specs_own_examples_of_meets_on() {
    // driver.md: `meets_on("linux/amd64", "m8a.2xlarge", "m")` is true,
    // `meets_on("linux/amd64", "m9g.2xlarge", "m")` is false and
    // `meets_on("windows/amd64", "m8a.4xlarge", "2xl")` is false.
    assert!(meets_on("linux/amd64", "m8a.2xlarge", "m"));
    assert!(!meets_on("linux/amd64", "m9g.2xlarge", "m"));
    assert!(!meets_on("windows/amd64", "m8a.4xlarge", "2xl"));
}

#[test]
fn a_type_that_only_another_column_holds_meets_no_size() {
    // Pin P28: `m9g.xlarge` on a linux/amd64 host is a type the map does not hold for it, and an
    // m8a type on linux/arm64 is the same.
    for size in SIZES {
        assert!(!meets_on("linux/amd64", "m9g.xlarge", size), "amd64 {size}");
        assert!(
            !meets_on("windows/amd64", "m9g.4xlarge", size),
            "windows {size}"
        );
        assert!(
            !meets_on("linux/arm64", "m8a.4xlarge", size),
            "arm64 {size}"
        );
        assert!(!meets("m8a.4xlarge", size), "meets {size}");
    }
}

#[test]
fn meets_on_is_false_for_a_platform_with_no_column() {
    for size in SIZES {
        for platform in ["windows/arm64", "Linux/amd64", "linux/amd64/v3", ""] {
            assert!(
                !meets_on(platform, "m8a.4xlarge", size),
                "{platform:?} {size}"
            );
            assert!(
                !meets_on(platform, "m9g.4xlarge", size),
                "{platform:?} {size}"
            );
        }
    }
}

#[test]
fn meets_on_is_false_for_a_missing_type_a_type_in_another_case_and_a_size_outside_sizes() {
    for (platform, _, types) in COLUMNS {
        for size in SIZES {
            assert!(!meets_on(platform, "", size), "{platform} empty type");
            assert!(
                !meets_on(
                    platform,
                    &types[3]
                        .expect("Every column has an xl type")
                        .to_uppercase(),
                    size
                ),
                "{platform} case"
            );
        }
        for ty in types.into_iter().flatten() {
            for size in ["xxl", "XL", "", " m"] {
                assert!(!meets_on(platform, ty, size), "{platform} {ty} {size:?}");
            }
        }
    }
}

// ---- resize_target by host -------------------------------------------------------------------------------

#[test]
fn resize_target_gives_the_largest_pending_size_in_the_hosts_column() {
    for (platform, _, types) in COLUMNS {
        let key = HostKey::new("swimcoach", platform);
        assert_eq!(resize_target_keyed(&[], &key), None, "{platform}");
        for (size, want) in S_TO_4XL.into_iter().zip(types) {
            let one = [pending_on("swimcoach", platform, size)];
            assert_eq!(resize_target_keyed(&one, &key), want, "{platform} {size}");
        }
        // The largest of several, wherever it stands: on windows/amd64 a size with no type there is
        // passed over (D249 W1).
        let (smallest, between, largest, target) = if platform == "windows/amd64" {
            ("m", "xl", "2xl", types[4])
        } else {
            ("s", "m", "l", types[2])
        };
        let several = [
            pending_on("swimcoach", platform, smallest),
            pending_on("swimcoach", platform, largest),
            pending_on("swimcoach", platform, between),
        ];
        assert_eq!(resize_target_keyed(&several, &key), target, "{platform}");
    }
}

#[test]
fn resize_target_counts_the_projects_leases_on_that_platform_alone() {
    // driver.md's example: `pending` records of the project at `l` on linux/amd64 and at `xl` on
    // linux/arm64: the amd64 host's target is `c8a.2xlarge`, and the arm64 host's `c9g.4xlarge`.
    let leases = [
        pending_on("swimcoach", "linux/amd64", "l"),
        pending_on("swimcoach", "linux/arm64", "xl"),
    ];
    assert_eq!(
        resize_target_keyed(&leases, &HostKey::new("swimcoach", "linux/amd64")),
        Some("c8a.2xlarge")
    );
    assert_eq!(
        resize_target_keyed(&leases, &HostKey::new("swimcoach", "linux/arm64")),
        Some("c9g.4xlarge")
    );
    assert_eq!(
        resize_target_keyed(&leases, &HostKey::new("swimcoach", "windows/amd64")),
        None,
        "A host with no pending lease of its own has no target"
    );
}

#[test]
fn a_pending_lease_on_another_platform_never_sets_this_hosts_type() {
    let leases = [pending_on("swimcoach", "windows/amd64", "xl")];
    assert_eq!(
        resize_target_keyed(&leases, &HostKey::new("swimcoach", "linux/amd64")),
        None
    );
    assert_eq!(
        resize_target_keyed(&leases, &HostKey::new("swimcoach", "linux/arm64")),
        None
    );
    assert_eq!(
        resize_target_keyed(&leases, &HostKey::new("swimcoach", "windows/amd64")),
        Some("m8a.4xlarge")
    );
}

#[test]
fn resize_target_keeps_every_other_selection_rule_on_each_platform() {
    // The same selection as v0.09's: another project's, another driver's, a record with no driver,
    // a size outside SIZES and a record not stored `pending` are ignored, and the platform is
    // compared exactly.
    let key = HostKey::new("p", "linux/amd64");
    let mut ready = pending_on("p", "linux/amd64", "xl");
    ready.state = "ready".to_string();
    let leases = [
        pending_on("other", "linux/amd64", "xl"),
        record("pending", "p", "linux/amd64", Some("fake"), "xl"),
        record("pending", "p", "linux/amd64", None, "xl"),
        pending_on("p", "linux/amd64", "xxl"),
        ready,
        pending_on("p", "Linux/amd64", "xl"),
        pending_on("p", "linux/amd64", "m"),
    ];
    assert_eq!(resize_target_keyed(&leases, &key), Some("c8a.xlarge"));
}

#[test]
fn a_platform_with_no_column_has_no_target() {
    for platform in ["windows/arm64", "Linux/amd64", "linux/amd64/v3"] {
        let leases = [pending_on("p", platform, "m")];
        assert_eq!(
            resize_target_keyed(&leases, &HostKey::new("p", platform)),
            None,
            "{platform}"
        );
    }
}

#[test]
fn resize_target_means_linux_arm64_and_passes_over_every_other_platform() {
    // driver.md: `resize_target(<leases>, <project>)` is the arm64 host's, so a pending lease of
    // the project on another platform is passed over, whatever its size.
    let leases = [
        pending_on("p", "windows/amd64", "xl"),
        pending_on("p", "linux/amd64", "xl"),
        pending_on("p", "linux/arm64", "m"),
    ];
    assert_eq!(resize_target(&leases, "p"), Some("c9g.xlarge"));
    let only_others = [pending_on("p", "windows/amd64", "xl")];
    assert_eq!(resize_target(&only_others, "p"), None);
}
