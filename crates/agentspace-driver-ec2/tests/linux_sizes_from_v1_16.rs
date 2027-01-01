//! What each Linux platform gives every size, every two sizes and every size with a memory from v1.16,
//! written out as text: the type a lease asks for, the sizes a host meets and the type a run gives its host
//! (docs/driver.md, Sizes and instance types; docs/decisions.md, D217 M1 to M3; E1.16-T02-S01, #0608). A
//! size's own type is a C type, with 2 GiB for each vCPU, and `xs` and `s` are one machine. The table before
//! v1.16's, whose types from `s` up were the M types, was held here until then (D206 G4f).
//!
//! RFC 2119 keywords, and the capitals are load-bearing. **Every expected value here MUST be a literal**,
//! and none is worked out from the map, so that a change to the map, or to `windows/amd64`'s sizes and
//! classes, cannot change what a Linux lease gets unseen. These tests touch no file.

use agentspace_driver_ec2::{
    Asks, SIZES, gpu_of_type, instance_type_on, lease_type_on, meets_lease_on, meets_on,
    memory_ladder_on, resize_target_keyed, sizes_on, types_on,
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

/// One size's types by their memory: the GiB each has, and the type, the C, the M and the R one.
type MemoryRow = (&'static str, [(u32, &'static str); 3]);

const ARM: (&str, [Row; 7]) = (
    "linux/arm64",
    [
        (
            "xs",
            "c9g.large",
            &["xs", "s"],
            [
                "c9g.large",
                "c9g.large",
                "c9g.xlarge",
                "c9g.2xlarge",
                "c9g.4xlarge",
                "c9g.8xlarge",
                "c9g.16xlarge",
            ],
        ),
        (
            "s",
            "c9g.large",
            &["xs", "s"],
            [
                "c9g.large",
                "c9g.large",
                "c9g.xlarge",
                "c9g.2xlarge",
                "c9g.4xlarge",
                "c9g.8xlarge",
                "c9g.16xlarge",
            ],
        ),
        (
            "m",
            "c9g.xlarge",
            &["xs", "s", "m"],
            [
                "c9g.xlarge",
                "c9g.xlarge",
                "c9g.xlarge",
                "c9g.2xlarge",
                "c9g.4xlarge",
                "c9g.8xlarge",
                "c9g.16xlarge",
            ],
        ),
        (
            "l",
            "c9g.2xlarge",
            &["xs", "s", "m", "l"],
            [
                "c9g.2xlarge",
                "c9g.2xlarge",
                "c9g.2xlarge",
                "c9g.2xlarge",
                "c9g.4xlarge",
                "c9g.8xlarge",
                "c9g.16xlarge",
            ],
        ),
        (
            "xl",
            "c9g.4xlarge",
            &["xs", "s", "m", "l", "xl"],
            [
                "c9g.4xlarge",
                "c9g.4xlarge",
                "c9g.4xlarge",
                "c9g.4xlarge",
                "c9g.4xlarge",
                "c9g.8xlarge",
                "c9g.16xlarge",
            ],
        ),
        (
            "2xl",
            "c9g.8xlarge",
            &["xs", "s", "m", "l", "xl", "2xl"],
            [
                "c9g.8xlarge",
                "c9g.8xlarge",
                "c9g.8xlarge",
                "c9g.8xlarge",
                "c9g.8xlarge",
                "c9g.8xlarge",
                "c9g.16xlarge",
            ],
        ),
        (
            "4xl",
            "c9g.16xlarge",
            &["xs", "s", "m", "l", "xl", "2xl", "4xl"],
            [
                "c9g.16xlarge",
                "c9g.16xlarge",
                "c9g.16xlarge",
                "c9g.16xlarge",
                "c9g.16xlarge",
                "c9g.16xlarge",
                "c9g.16xlarge",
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
            &["xs", "s"],
            [
                "c8a.large",
                "c8a.large",
                "c8a.xlarge",
                "c8a.2xlarge",
                "c8a.4xlarge",
                "c8a.8xlarge",
                "c8a.16xlarge",
            ],
        ),
        (
            "s",
            "c8a.large",
            &["xs", "s"],
            [
                "c8a.large",
                "c8a.large",
                "c8a.xlarge",
                "c8a.2xlarge",
                "c8a.4xlarge",
                "c8a.8xlarge",
                "c8a.16xlarge",
            ],
        ),
        (
            "m",
            "c8a.xlarge",
            &["xs", "s", "m"],
            [
                "c8a.xlarge",
                "c8a.xlarge",
                "c8a.xlarge",
                "c8a.2xlarge",
                "c8a.4xlarge",
                "c8a.8xlarge",
                "c8a.16xlarge",
            ],
        ),
        (
            "l",
            "c8a.2xlarge",
            &["xs", "s", "m", "l"],
            [
                "c8a.2xlarge",
                "c8a.2xlarge",
                "c8a.2xlarge",
                "c8a.2xlarge",
                "c8a.4xlarge",
                "c8a.8xlarge",
                "c8a.16xlarge",
            ],
        ),
        (
            "xl",
            "c8a.4xlarge",
            &["xs", "s", "m", "l", "xl"],
            [
                "c8a.4xlarge",
                "c8a.4xlarge",
                "c8a.4xlarge",
                "c8a.4xlarge",
                "c8a.4xlarge",
                "c8a.8xlarge",
                "c8a.16xlarge",
            ],
        ),
        (
            "2xl",
            "c8a.8xlarge",
            &["xs", "s", "m", "l", "xl", "2xl"],
            [
                "c8a.8xlarge",
                "c8a.8xlarge",
                "c8a.8xlarge",
                "c8a.8xlarge",
                "c8a.8xlarge",
                "c8a.8xlarge",
                "c8a.16xlarge",
            ],
        ),
        (
            "4xl",
            "c8a.16xlarge",
            &["xs", "s", "m", "l", "xl", "2xl", "4xl"],
            [
                "c8a.16xlarge",
                "c8a.16xlarge",
                "c8a.16xlarge",
                "c8a.16xlarge",
                "c8a.16xlarge",
                "c8a.16xlarge",
                "c8a.16xlarge",
            ],
        ),
    ],
);

const ARM_MEMORY: (&str, [MemoryRow; 7]) = (
    "linux/arm64",
    [
        (
            "xs",
            [(4, "c9g.large"), (8, "m9g.large"), (16, "r9g.large")],
        ),
        ("s", [(4, "c9g.large"), (8, "m9g.large"), (16, "r9g.large")]),
        (
            "m",
            [(8, "c9g.xlarge"), (16, "m9g.xlarge"), (32, "r9g.xlarge")],
        ),
        (
            "l",
            [
                (16, "c9g.2xlarge"),
                (32, "m9g.2xlarge"),
                (64, "r9g.2xlarge"),
            ],
        ),
        (
            "xl",
            [
                (32, "c9g.4xlarge"),
                (64, "m9g.4xlarge"),
                (128, "r9g.4xlarge"),
            ],
        ),
        (
            "2xl",
            [
                (64, "c9g.8xlarge"),
                (128, "m9g.8xlarge"),
                (256, "r9g.8xlarge"),
            ],
        ),
        (
            "4xl",
            [
                (128, "c9g.16xlarge"),
                (256, "m9g.16xlarge"),
                (512, "r9g.16xlarge"),
            ],
        ),
    ],
);

const AMD_MEMORY: (&str, [MemoryRow; 7]) = (
    "linux/amd64",
    [
        (
            "xs",
            [(4, "c8a.large"), (8, "m8a.large"), (16, "r8a.large")],
        ),
        ("s", [(4, "c8a.large"), (8, "m8a.large"), (16, "r8a.large")]),
        (
            "m",
            [(8, "c8a.xlarge"), (16, "m8a.xlarge"), (32, "r8a.xlarge")],
        ),
        (
            "l",
            [
                (16, "c8a.2xlarge"),
                (32, "m8a.2xlarge"),
                (64, "r8a.2xlarge"),
            ],
        ),
        (
            "xl",
            [
                (32, "c8a.4xlarge"),
                (64, "m8a.4xlarge"),
                (128, "r8a.4xlarge"),
            ],
        ),
        (
            "2xl",
            [
                (64, "c8a.8xlarge"),
                (128, "m8a.8xlarge"),
                (256, "r8a.8xlarge"),
            ],
        ),
        (
            "4xl",
            [
                (128, "c8a.16xlarge"),
                (256, "m8a.16xlarge"),
                (512, "r8a.16xlarge"),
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
        fast_scratch: false,
        for_project: None,
        label: None,
        touched_at: None,
        disks_end: false,
        retain: Vec::new(),
        silent: false,
        continues: None,
        id: "3f2a9c1e-5b7d-4a60-8c11-0d2e4f6a8b90".to_string(),
        project: "p".to_string(),
        state: "pending".to_string(),
        platform: platform.to_string(),
        host: None,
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

/// A lease of `size` that waits on `platform`, asking for `gib` GiB of memory.
fn waits_with(platform: &str, size: &str, gib: u32) -> Record {
    Record {
        memory_gib: Some(gib),
        ..waits(platform, size)
    }
}

/// What a lease of `size` with `gib` GiB asks for.
fn with(size: &str, gib: u32) -> Asks<'_> {
    Asks {
        memory_gib: Some(gib),
        ..Asks::plain(size)
    }
}

#[test]
fn every_linux_size_asks_for_the_type_written_out() {
    for (platform, rows) in [ARM, AMD] {
        assert_eq!(rows.map(|(size, ..)| size), SIZES);
        assert_eq!(sizes_on(platform), SIZES);
        for (size, ty, ..) in rows {
            assert_eq!(instance_type_on(platform, size), Some(ty));
            let plain = Asks::plain(size);
            assert_eq!(lease_type_on(platform, plain), Some(ty));
            assert_eq!(gpu_of_type(platform, ty), None);
            // Class m on Linux is refused at create, and a record made by hand has the plain type.
            for (class, want) in [("m", Some(ty)), ("c", None), ("r", None)] {
                let asks = Asks {
                    class: Some(class),
                    ..plain
                };
                assert_eq!(lease_type_on(platform, asks), want, "{class}");
            }
            let gpu = Asks {
                gpu: Some("l4"),
                ..plain
            };
            assert_eq!(lease_type_on(platform, gpu), None);
        }
    }
}

/// The 18 types of each platform: its own sizes' first, then the M types, then the R types.
#[test]
fn the_linux_types_are_the_eighteen_written_out_and_their_nvme_twins() {
    for (platform, c, m, r) in [
        ("linux/arm64", "c9g", "m9g", "r9g"),
        ("linux/amd64", "c8a", "m8a", "r8a"),
    ] {
        let names = [
            "large", "xlarge", "2xlarge", "4xlarge", "8xlarge", "16xlarge",
        ];
        let of = |families: &[&str]| -> Vec<String> {
            let types = |f: &&str| names.map(|n| format!("{f}.{n}"));
            families.iter().flat_map(types).collect()
        };
        let twins = if platform == "linux/arm64" {
            ["c9gd", "m9gd", "r9gd"]
        } else {
            ["c8id", "m8id", "r8id"]
        };
        let mut all = of(&[c, m, r]);
        all.extend(of(&twins));
        assert_eq!(types_on(platform), all);
        assert_eq!(memory_ladder_on(platform), of(&[m, r]));
    }
}

#[test]
fn every_linux_type_meets_the_sizes_written_out() {
    for ((platform, rows), (_, memory)) in [(ARM, ARM_MEMORY), (AMD, AMD_MEMORY)] {
        for ((_, ty, meets, _), (_, types)) in rows.into_iter().zip(memory) {
            assert_eq!(types[0].1, ty);
            // The M and the R type of its vCPUs meet the same plain sizes.
            for (_, ty) in types {
                for size in SIZES {
                    let want = meets.contains(&size);
                    assert_eq!(meets_on(platform, ty, size), want, "{platform} {ty} {size}");
                    assert_eq!(
                        meets_lease_on(platform, ty, Asks::plain(size)),
                        want,
                        "{platform} {ty} {size}"
                    );
                }
            }
        }
    }
}

/// Each size with each memory at the edges of what its three types have (D217 M2, M3): never another size's
/// vCPUs, and nothing past the R type's.
#[test]
fn every_linux_size_with_a_memory_asks_for_the_type_written_out_and_sets_it() {
    for (platform, rows) in [ARM_MEMORY, AMD_MEMORY] {
        let key = HostKey::new("p", platform);
        assert_eq!(rows.map(|(size, _)| size), SIZES);
        for (size, types) in rows {
            let mut above = 0;
            for (gib, ty) in types {
                for asked in [above + 1, gib] {
                    let what = format!("{platform} {size} with {asked}");
                    assert_eq!(
                        lease_type_on(platform, with(size, asked)),
                        Some(ty),
                        "{what}"
                    );
                    let one = [waits_with(platform, size, asked)];
                    assert_eq!(resize_target_keyed(&one, &key), Some(ty), "{what}");
                    // Each of the three meets it from that one up, and none below.
                    for (has, of) in types {
                        let met = meets_lease_on(platform, of, with(size, asked));
                        assert_eq!(met, has >= gib, "{what}: {of}");
                    }
                }
                above = gib;
            }
            for asked in [above + 1, 65536] {
                assert_eq!(lease_type_on(platform, with(size, asked)), None, "{size}");
                let one = [waits_with(platform, size, asked)];
                assert_eq!(resize_target_keyed(&one, &key), None, "{size}");
                for ty in types_on(platform) {
                    assert!(!meets_lease_on(platform, ty, with(size, asked)), "{size}");
                }
            }
        }
    }
}

/// A run's type for leases with a memory beside others (D217 M2): one no lease asks for by itself among them.
#[test]
fn the_waiting_leases_with_a_memory_set_the_type_written_out() {
    type Lease = (&'static str, Option<u32>);
    let cases: [(&[Lease], &str, &str); 9] = [
        (&[("m", Some(16))], "m9g.xlarge", "m8a.xlarge"),
        (
            &[("m", Some(32)), ("l", None)],
            "m9g.2xlarge",
            "m8a.2xlarge",
        ),
        (&[("s", Some(16)), ("m", None)], "m9g.xlarge", "m8a.xlarge"),
        (&[("m", None)], "c9g.xlarge", "c8a.xlarge"),
        (&[("m", Some(32))], "r9g.xlarge", "r8a.xlarge"),
        (
            &[("m", Some(16)), ("l", None)],
            "c9g.2xlarge",
            "c8a.2xlarge",
        ),
        (
            &[("s", Some(5)), ("xs", Some(16))],
            "r9g.large",
            "r8a.large",
        ),
        (
            &[("2xl", Some(256)), ("4xl", None), ("xs", None)],
            "m9g.16xlarge",
            "m8a.16xlarge",
        ),
        // One with more memory than its size can have counts for nothing.
        (&[("m", Some(33)), ("s", None)], "c9g.large", "c8a.large"),
    ];
    for (leases, arm, amd) in cases {
        for (platform, want) in [("linux/arm64", arm), ("linux/amd64", amd)] {
            let key = HostKey::new("p", platform);
            let mut waiting: Vec<Record> = leases
                .iter()
                .map(|(size, gib)| Record {
                    memory_gib: *gib,
                    ..waits(platform, size)
                })
                .collect();
            for _ in 0..2 {
                assert_eq!(
                    resize_target_keyed(&waiting, &key),
                    Some(want),
                    "{platform} {leases:?}"
                );
                waiting.reverse();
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
