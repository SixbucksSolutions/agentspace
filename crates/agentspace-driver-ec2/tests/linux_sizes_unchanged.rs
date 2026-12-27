//! What each Linux platform gives every size and every two sizes, written out as text: the type a lease
//! asks for, the sizes a host meets and the type a run gives its host (docs/driver.md, Sizes and instance
//! types). **None of it MAY change when `windows/amd64`'s sizes and classes do** (docs/decisions.md, D206
//! G4f; E1.15-T02-S18, #0594), so every expected value here is a literal, and none is worked out from the
//! map. These tests touch no file.
//!
//! RFC 2119 keywords, and the capitals are load-bearing.

use agentspace_driver_ec2::{
    SIZES, gpu_of_type, instance_type_on, lease_type_on, meets_lease_on, meets_on,
    resize_target_keyed, sizes_on, types_on,
};
use agentspace_hosts::HostKey;
use agentspace_state::Record;

/// One size's row: the size, the type it asks for, the sizes that type meets, and the type a run gives a
/// host for which a lease of this size waits beside one of each size, in the order `xs` to `4xl`.
type Row = (
    &'static str,
    &'static str,
    &'static [&'static str],
    [&'static str; 7],
);

const ARM: (&str, [Row; 7]) = (
    "linux/arm64",
    [
        (
            "xs",
            "c9g.large",
            &["xs"],
            [
                "c9g.large",
                "m9g.large",
                "m9g.xlarge",
                "m9g.2xlarge",
                "m9g.4xlarge",
                "m9g.8xlarge",
                "m9g.16xlarge",
            ],
        ),
        (
            "s",
            "m9g.large",
            &["xs", "s"],
            [
                "m9g.large",
                "m9g.large",
                "m9g.xlarge",
                "m9g.2xlarge",
                "m9g.4xlarge",
                "m9g.8xlarge",
                "m9g.16xlarge",
            ],
        ),
        (
            "m",
            "m9g.xlarge",
            &["xs", "s", "m"],
            [
                "m9g.xlarge",
                "m9g.xlarge",
                "m9g.xlarge",
                "m9g.2xlarge",
                "m9g.4xlarge",
                "m9g.8xlarge",
                "m9g.16xlarge",
            ],
        ),
        (
            "l",
            "m9g.2xlarge",
            &["xs", "s", "m", "l"],
            [
                "m9g.2xlarge",
                "m9g.2xlarge",
                "m9g.2xlarge",
                "m9g.2xlarge",
                "m9g.4xlarge",
                "m9g.8xlarge",
                "m9g.16xlarge",
            ],
        ),
        (
            "xl",
            "m9g.4xlarge",
            &["xs", "s", "m", "l", "xl"],
            [
                "m9g.4xlarge",
                "m9g.4xlarge",
                "m9g.4xlarge",
                "m9g.4xlarge",
                "m9g.4xlarge",
                "m9g.8xlarge",
                "m9g.16xlarge",
            ],
        ),
        (
            "2xl",
            "m9g.8xlarge",
            &["xs", "s", "m", "l", "xl", "2xl"],
            [
                "m9g.8xlarge",
                "m9g.8xlarge",
                "m9g.8xlarge",
                "m9g.8xlarge",
                "m9g.8xlarge",
                "m9g.8xlarge",
                "m9g.16xlarge",
            ],
        ),
        (
            "4xl",
            "m9g.16xlarge",
            &["xs", "s", "m", "l", "xl", "2xl", "4xl"],
            [
                "m9g.16xlarge",
                "m9g.16xlarge",
                "m9g.16xlarge",
                "m9g.16xlarge",
                "m9g.16xlarge",
                "m9g.16xlarge",
                "m9g.16xlarge",
            ],
        ),
    ],
);

const AMD: (&str, [Row; 7]) = (
    "linux/amd64",
    [
        (
            "xs",
            "c8a.large",
            &["xs"],
            [
                "c8a.large",
                "m8a.large",
                "m8a.xlarge",
                "m8a.2xlarge",
                "m8a.4xlarge",
                "m8a.8xlarge",
                "m8a.16xlarge",
            ],
        ),
        (
            "s",
            "m8a.large",
            &["xs", "s"],
            [
                "m8a.large",
                "m8a.large",
                "m8a.xlarge",
                "m8a.2xlarge",
                "m8a.4xlarge",
                "m8a.8xlarge",
                "m8a.16xlarge",
            ],
        ),
        (
            "m",
            "m8a.xlarge",
            &["xs", "s", "m"],
            [
                "m8a.xlarge",
                "m8a.xlarge",
                "m8a.xlarge",
                "m8a.2xlarge",
                "m8a.4xlarge",
                "m8a.8xlarge",
                "m8a.16xlarge",
            ],
        ),
        (
            "l",
            "m8a.2xlarge",
            &["xs", "s", "m", "l"],
            [
                "m8a.2xlarge",
                "m8a.2xlarge",
                "m8a.2xlarge",
                "m8a.2xlarge",
                "m8a.4xlarge",
                "m8a.8xlarge",
                "m8a.16xlarge",
            ],
        ),
        (
            "xl",
            "m8a.4xlarge",
            &["xs", "s", "m", "l", "xl"],
            [
                "m8a.4xlarge",
                "m8a.4xlarge",
                "m8a.4xlarge",
                "m8a.4xlarge",
                "m8a.4xlarge",
                "m8a.8xlarge",
                "m8a.16xlarge",
            ],
        ),
        (
            "2xl",
            "m8a.8xlarge",
            &["xs", "s", "m", "l", "xl", "2xl"],
            [
                "m8a.8xlarge",
                "m8a.8xlarge",
                "m8a.8xlarge",
                "m8a.8xlarge",
                "m8a.8xlarge",
                "m8a.8xlarge",
                "m8a.16xlarge",
            ],
        ),
        (
            "4xl",
            "m8a.16xlarge",
            &["xs", "s", "m", "l", "xl", "2xl", "4xl"],
            [
                "m8a.16xlarge",
                "m8a.16xlarge",
                "m8a.16xlarge",
                "m8a.16xlarge",
                "m8a.16xlarge",
                "m8a.16xlarge",
                "m8a.16xlarge",
            ],
        ),
    ],
);

fn waits(platform: &str, size: &str) -> Record {
    Record {
        sized_for: None,
        plan: None,
        plan_source: None,
        resident: false,
        gpu: None,
        class: None,
        memory_gib: None,
        disks: Vec::new(),
        label: None,
        touched_at: None,
        id: "3f2a9c1e-5b7d-4a60-8c11-0d2e4f6a8b90".to_string(),
        project: "p".to_string(),
        state: "pending".to_string(),
        platform: platform.to_string(),
        profile: "agent-linux".to_string(),
        size: size.to_string(),
        ttl_seconds: 3600,
        created_at: "2026-12-26T10:00:00Z".to_string(),
        expires_at: None,
        released_at: None,
        ssh: None,
        reasons: None,
        driver: Some("ec2".to_string()),
    }
}

#[test]
fn every_linux_size_asks_for_the_type_written_out() {
    for (platform, rows) in [ARM, AMD] {
        assert_eq!(rows.map(|(size, ..)| size), SIZES);
        assert_eq!(sizes_on(platform), SIZES);
        assert_eq!(types_on(platform), rows.map(|(_, ty, ..)| ty));
        for (size, ty, ..) in rows {
            assert_eq!(instance_type_on(platform, size), Some(ty));
            assert_eq!(lease_type_on(platform, size, None, None), Some(ty));
            assert_eq!(gpu_of_type(platform, ty), None);
            // Class m on Linux is refused at create, and a record made by hand has the plain type.
            assert_eq!(lease_type_on(platform, size, None, Some("m")), Some(ty));
            assert_eq!(lease_type_on(platform, size, None, Some("c")), None);
            assert_eq!(lease_type_on(platform, size, None, Some("r")), None);
            assert_eq!(lease_type_on(platform, size, Some("l4"), None), None);
        }
    }
}

#[test]
fn every_linux_type_meets_the_sizes_written_out() {
    for (platform, rows) in [ARM, AMD] {
        for (_, ty, meets, _) in rows {
            for size in SIZES {
                let want = meets.contains(&size);
                assert_eq!(meets_on(platform, ty, size), want, "{platform} {ty} {size}");
                assert_eq!(
                    meets_lease_on(platform, ty, size, None, None),
                    want,
                    "{platform} {ty} {size}"
                );
            }
        }
    }
}

#[test]
fn every_linux_size_and_every_two_set_the_type_written_out() {
    for (platform, rows) in [ARM, AMD] {
        let key = HostKey::new("p", platform);
        assert_eq!(resize_target_keyed(&[], &key), None);
        for (size, ty, _, beside) in rows {
            let one = [waits(platform, size)];
            assert_eq!(
                resize_target_keyed(&one, &key),
                Some(ty),
                "{platform} {size}"
            );
            for (other, want) in SIZES.into_iter().zip(beside) {
                let two = [waits(platform, size), waits(platform, other)];
                assert_eq!(
                    resize_target_keyed(&two, &key),
                    Some(want),
                    "{platform} {size} beside {other}"
                );
            }
        }
    }
}
