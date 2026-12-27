//! What the EC2 driver supports, and the reasons for what it does not (docs/driver.md, "What it
//! supports" and "Unsatisfiable requests"; docs/lease-api.md, "Fields"; D93, D98).
//!
//! RFC 2119 keywords, and the capitals are load-bearing.
//!
//! - **Matching MUST be exact on the normalized values** (pin P21). `agent-linux@1` is not
//!   `agent-linux`, and `linux/amd64/v3` is not `linux/amd64`.
//! - **Every reason that applies MUST be listed, each code once, in lease-api.md's order:** the
//!   platform, then the profile, then the size (pin P26), then the memory, then the disks (D218 G3).
//! - **On a supported platform, a profile other than that platform's own MUST be
//!   `unsupported_profile`; on a platform that is not supported, the profile MUST be
//!   `unsupported_profile` only when no supported platform supports it** (D93; pin P2).
//! - **On a supported platform, a size its column has no type for MUST be `unsupported_size`**, so
//!   every size under `xl` is on `windows/amd64` (D206 G4b), where the message says what to ask for;
//!   **on a platform that is not supported, the size MUST be `unsupported_size` only when no supported
//!   platform takes it**, as for the profile.
//! - **A request that asks for a GPU MUST be judged by two rules in place of the platform's and the
//!   size's own** (D206 G3): on any platform but `windows/amd64`, one that is not supported at all
//!   included, it is `unsupported_platform`, and at a size no GPU lease takes ([`gpu_takes`]) it is
//!   `unsupported_size` whatever the platform. Each has a message that names the GPU and says what to
//!   ask for. The profile's rule is unchanged.
//! - **A request that asks for a class MUST be judged by the class's rules** (D206 G4c): on any platform
//!   but `windows/amd64` it is `unsupported_platform`, with a message that names the class. Class `c`
//!   or `r` at a size its table has no type for is `unsupported_size` whatever the platform, with a message
//!   that names the class; class `m` is judged by the platform's own size rule. The profile's rule is
//!   unchanged.
//! - **The sizes that `windows/amd64`'s message, the GPU's and the class's list MUST be the map's**,
//!   never typed again here (D206 G4b).
//! - **Until v1.16-T02, a request that asks for memory MUST have `unsupported_memory`, and one that asks for
//!   a disk `unsupported_disk`**, whatever the platform and size, after every other reason that applies
//!   ([`reasons_of`]; D218 G2, G9): this build gives a lease neither, and says so.
//! - **A request that asks for no GPU and no class, on any platform but `windows/amd64`, MUST give the reasons and
//!   messages it gave before v1.15.**
//! - **A reason's message MUST quote the value that cannot be met, MUST name no backend, and MUST
//!   be driver.md's byte for byte.**

use agentspace_driver_api::{DiskAsked, PlaceRequest, Reason};

use crate::sizes::{
    CLASS_PLATFORM, CLASSES, GPU_PLATFORM, class_sizes_on, class_type_on, gpu_sizes_on,
    gpu_type_on, instance_type_on, sizes_on,
};
use crate::text::quote;

/// One supported platform: its normalized name, its one profile, which has no version, and the
/// user a lease on it logs in as.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Platform {
    pub name: &'static str,
    pub profile: &'static str,
    pub user: &'static str,
}

/// The platforms the driver supports (driver.md, "What it supports"; D91, D93, D95, D97). The one
/// place the table is written.
pub const PLATFORMS: [Platform; 3] = [
    Platform {
        name: "linux/arm64",
        profile: "agent-linux",
        user: "ubuntu",
    },
    Platform {
        name: "linux/amd64",
        profile: "agent-linux",
        user: "ubuntu",
    },
    Platform {
        name: "windows/amd64",
        profile: "agent-windows",
        user: "agent",
    },
];

/// The platform whose every host has at least 64 GiB of memory (D206 G4b).
const WINDOWS: &str = "windows/amd64";

/// The supported platform `platform` names, compared exactly.
pub fn supported(platform: &str) -> Option<&'static Platform> {
    PLATFORMS.iter().find(|p| p.name == platform)
}

/// The user a lease on `platform` logs in as: the certificate's principal, the returned user and
/// the alias's `User` (driver.md, "What it supports"; D95; pin P19): `agent` on `windows/amd64` and
/// `ubuntu` on both Linux platforms. Only a supported request is ever issued anything, so the
/// `ubuntu` given for any other platform is never written for one.
pub fn login_user(platform: &str) -> &'static str {
    supported(platform).map_or("ubuntu", |p| p.user)
}

/// Whether a lease that asks for the GPU `gpu` MAY be of `size`, compared exactly (D206 G3, G4b). The
/// answer is the GPU table's (`sizes.rs`, D206 G4), the one place the GPU sizes are written, and never
/// depends on the platform asked for.
fn gpu_takes(gpu: &str, size: &str) -> bool {
    gpu_type_on(GPU_PLATFORM, gpu, size).is_some()
}

/// Every reason a request cannot be met, in lease-api.md's order: empty when nothing in it is
/// unsupported. `no_capacity` is decided by the host, never here.
pub fn reasons_of(req: &PlaceRequest<'_>) -> Vec<Reason> {
    let mut out = reasons(req.platform, req.profile, req.size, req.gpu, req.class);
    if let Some(gib) = req.memory_gib {
        out.push(Reason {
            code: "unsupported_memory",
            message: no_memory_yet(gib),
        });
    }
    if !req.disks.is_empty() {
        out.push(Reason {
            code: "unsupported_disk",
            message: no_disk_yet(req.disks),
        });
    }
    out
}

/// `unsupported_memory`'s message until this driver serves a lease's memory (D218 G2, G9).
fn no_memory_yet(gib: u32) -> String {
    format!(
        "Memory of {gib} GiB cannot be served yet; this build of agentspace gives a lease its size's own memory alone. Leave --memory out."
    )
}

/// `unsupported_disk`'s message until this driver serves a lease's disks (D218 G2, G9), which names each
/// of them in the order given.
fn no_disk_yet(disks: &[DiskAsked<'_>]) -> String {
    let names: Vec<String> = disks
        .iter()
        .map(|d| format!("'{}'", quote(d.name)))
        .collect();
    let names: Vec<&str> = names.iter().map(String::as_str).collect();
    let word = if names.len() == 1 { "Disk" } else { "Disks" };
    format!(
        "{word} {} cannot be served yet; this build of agentspace adds no disk to a lease. Leave --disk out.",
        listed(&names)
    )
}

/// The reasons of a request's platform, profile, size, and GPU or class, in lease-api.md's order: empty
/// when nothing among them is unsupported. `gpu` is the GPU model asked for and `class` the class, each `None` for none; a request
/// has at most one of the two. `no_capacity` is decided by the host, never here.
fn reasons(
    platform: &str,
    profile: &str,
    size: &str,
    gpu: Option<&str>,
    class: Option<&str>,
) -> Vec<Reason> {
    let mut out = Vec::new();
    let on = supported(platform);
    let platform_unmet = match (gpu, class) {
        (Some(gpu), _) => (platform != GPU_PLATFORM).then(|| no_gpu_on(platform, gpu)),
        (None, Some(class)) => (platform != CLASS_PLATFORM).then(|| no_class_on(platform, class)),
        (None, None) => on.is_none().then(|| unsupported_platform(platform)),
    };
    if let Some(message) = platform_unmet {
        out.push(Reason {
            code: "unsupported_platform",
            message,
        });
    }
    let profile_unmet = match on {
        Some(p) => p.profile != profile,
        None => !PLATFORMS.iter().any(|p| p.profile == profile),
    };
    if profile_unmet {
        out.push(Reason {
            code: "unsupported_profile",
            message: format!(
                "Profile '{}' is not supported on platform '{}'; agentspace supports agent-linux on linux/arm64 and linux/amd64, and agent-windows on windows/amd64, each with no version only.",
                quote(profile),
                quote(platform)
            ),
        });
    }
    // A size is met on a supported platform when that platform's column has a type for it, so `l`
    // on `windows/amd64` is `unsupported_size` (D206 G4b). On a platform that is not supported, as
    // for the profile, the size is `unsupported_size` only when no supported platform takes it. With
    // a GPU asked, the GPU's sizes alone decide, whatever the platform (D206 G3), and so do class `c`'s
    // and class `r`'s with one of them asked (D206 G4c, G4f). Class `m` takes the platform's own sizes, so it
    // has no size rule of its own.
    let own_sizes = class.filter(|class| *class != CLASSES[1]);
    let size_unmet = match (gpu, own_sizes, on) {
        (Some(gpu), ..) => (!gpu_takes(gpu, size)).then(|| no_gpu_at(size, gpu)),
        (None, Some(class), _) => class_type_on(CLASS_PLATFORM, class, size)
            .is_none()
            .then(|| no_class_at(size, class)),
        (None, None, Some(p)) => instance_type_on(p.name, size)
            .is_none()
            .then(|| unsupported_size_on(p.name, size)),
        (None, None, None) => (!PLATFORMS
            .iter()
            .any(|p| instance_type_on(p.name, size).is_some()))
        .then(|| unsupported_size(size)),
    };
    if let Some(message) = size_unmet {
        out.push(Reason {
            code: "unsupported_size",
            message,
        });
    }
    out
}

/// `unsupported_platform`'s message for `platform`, with no GPU and no class asked.
fn unsupported_platform(platform: &str) -> String {
    format!(
        "Platform '{}' is not supported; agentspace supports linux/arm64, linux/amd64 and windows/amd64.",
        quote(platform)
    )
}

/// `unsupported_platform`'s message for a GPU asked on any platform but `windows/amd64` (D206 G3).
fn no_gpu_on(platform: &str, gpu: &str) -> String {
    format!(
        "Platform '{}' has no GPU '{}'; a GPU lease is for windows/amd64 alone. Ask for one with --platform windows/amd64.",
        quote(platform),
        quote(gpu)
    )
}

/// `unsupported_platform`'s message for a class asked on any platform but `windows/amd64` (D206 G4c).
fn no_class_on(platform: &str, class: &str) -> String {
    format!(
        "Platform '{}' has no class '{}'; a class is for {CLASS_PLATFORM} alone. Ask for one with --platform {CLASS_PLATFORM}, or leave --class out.",
        quote(platform),
        quote(class)
    )
}

/// `words`, in their order, as a message lists them: `xl, 2xl and 4xl`.
fn listed(words: &[&str]) -> String {
    match words.split_last() {
        Some((last, rest)) if !rest.is_empty() => format!("{} and {last}", rest.join(", ")),
        _ => words.concat(),
    }
}

/// The sizes a message says to ask for, smallest first, as `takes sizes xl, 2xl and 4xl. Ask for one with
/// --size xl, or a larger size.`
fn takes_sizes(sizes: &[&str]) -> String {
    format!(
        "takes sizes {}. Ask for one with --size {}, or a larger size.",
        listed(sizes),
        sizes.first().unwrap_or(&"")
    )
}

/// The sizes the class message says to ask for, smallest first, as `takes sizes 2xl and 4xl. Ask for one
/// with --size 2xl, or for --class m.`, and with one alone as `takes size 2xl. Ask for it with --size
/// 2xl, or for --class m.`
fn class_takes_sizes(sizes: &[&str]) -> String {
    let (sizes_word, it) = match sizes {
        [_] => ("size", "it"),
        _ => ("sizes", "one"),
    };
    format!(
        "takes {sizes_word} {}. Ask for {it} with --size {}, or for --class {}.",
        listed(sizes),
        sizes.first().unwrap_or(&""),
        CLASSES[1]
    )
}

/// `unsupported_size`'s message for a class asked at a size it has no type for (D206 G4c, G4f). A class
/// that starts above the platform's smallest size says that class `m` takes that one; one that starts there
/// says what a lease with no class is told.
fn no_class_at(size: &str, class: &str) -> String {
    let sizes = class_sizes_on(CLASS_PLATFORM, class);
    let takes = if sizes.first() == sizes_on(CLASS_PLATFORM).first() {
        takes_sizes(&sizes)
    } else {
        class_takes_sizes(&sizes)
    };
    format!(
        "Size '{}' has no class '{}' on {CLASS_PLATFORM}, where every host has at least 64 GiB of memory; class {} {}",
        quote(size),
        quote(class),
        quote(class),
        takes
    )
}

/// `unsupported_size`'s message for a GPU asked at a size no GPU lease takes (D206 G3, G4b).
fn no_gpu_at(size: &str, gpu: &str) -> String {
    format!(
        "Size '{}' has no GPU '{}'; a GPU lease {}",
        quote(size),
        quote(gpu),
        takes_sizes(&gpu_sizes_on(GPU_PLATFORM, gpu))
    )
}

/// `unsupported_size`'s message for `size` on the supported platform `platform`, with no GPU asked, and
/// no class but `m`:
/// `windows/amd64`'s own, which gives the reason and what to ask for (D206 G4b), and
/// [`unsupported_size`]'s on every other.
fn unsupported_size_on(platform: &str, size: &str) -> String {
    if platform != WINDOWS {
        return unsupported_size(size);
    }
    format!(
        "Size '{}' is not supported on {WINDOWS}, where every host has at least 64 GiB of memory; it {}",
        quote(size),
        takes_sizes(&sizes_on(WINDOWS))
    )
}

/// `unsupported_size`'s message for `size` with no GPU asked, on each Linux platform and on one that is
/// not supported (driver.md, What it supports; lease-api.md, Fields; D131).
fn unsupported_size(size: &str) -> String {
    format!(
        "Size '{}' is not supported; v0 supports sizes s, m, l, xl, 2xl and 4xl, and xs on linux/arm64 and linux/amd64.",
        quote(size)
    )
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::sizes::{GPUS, SIZES};

    fn codes(r: &[Reason]) -> Vec<&'static str> {
        r.iter().map(|r| r.code).collect()
    }

    /// `windows/amd64`'s `unsupported_size` message, written out here rather than taken from the code
    /// (D206 G4b).
    fn windows_size(size: &str) -> (&'static str, String) {
        (
            "unsupported_size",
            format!(
                "Size '{size}' is not supported on windows/amd64, where every host has at least 64 GiB of memory; it takes sizes xl, 2xl and 4xl. Ask for one with --size xl, or a larger size."
            ),
        )
    }

    /// `unsupported_size`'s message, written out here rather than taken from the code.
    const XS_ON_LINUX: &str =
        "v0 supports sizes s, m, l, xl, 2xl and 4xl, and xs on linux/arm64 and linux/amd64.";

    #[test]
    fn each_platform_with_its_own_profile_has_no_reason_at_a_size_it_takes() {
        for (platform, profile, sizes) in [
            (
                "linux/arm64",
                "agent-linux",
                &["s", "m", "l", "xl", "2xl", "4xl"][..],
            ),
            (
                "linux/amd64",
                "agent-linux",
                &["s", "m", "l", "xl", "2xl", "4xl"],
            ),
            // Every Windows host has at least 64 GiB of memory (D206 G4b).
            ("windows/amd64", "agent-windows", &["xl", "2xl", "4xl"]),
        ] {
            for size in sizes {
                assert!(
                    reasons(platform, profile, size, None, None).is_empty(),
                    "{platform} {profile} {size}"
                );
            }
        }
    }

    #[test]
    fn xs_on_each_linux_platform_has_no_reason() {
        for platform in ["linux/arm64", "linux/amd64"] {
            assert!(
                reasons(platform, "agent-linux", "xs", None, None).is_empty(),
                "{platform}"
            );
        }
    }

    #[test]
    fn a_size_under_xl_on_windows_amd64_is_unsupported_size_with_its_own_message() {
        // D206 G4b: windows/amd64 takes xl, 2xl and 4xl alone, and an unknown size gives the same message.
        for size in ["xs", "s", "m", "l", "xxl", "XL", "3xl", "4XL", ""] {
            assert_eq!(
                told(reasons("windows/amd64", "agent-windows", size, None, None)),
                [windows_size(size)],
                "{size:?}"
            );
        }
        // Written out whole, once.
        assert_eq!(
            reasons("windows/amd64", "agent-windows", "m", None, None)[0].message,
            "Size 'm' is not supported on windows/amd64, where every host has at least 64 GiB of memory; it takes sizes xl, 2xl and 4xl. Ask for one with --size xl, or a larger size."
        );
        // After the profile's reason, and with a control character escaped.
        assert_eq!(
            codes(&reasons("windows/amd64", "agent-linux", "m", None, None)),
            ["unsupported_profile", "unsupported_size"]
        );
        assert_eq!(
            told(reasons(
                "windows/amd64",
                "agent-windows",
                "a\nb",
                None,
                None
            )),
            [windows_size("a\\u000ab")]
        );
    }

    /// The sizes `windows/amd64`'s message lists are its column's, which are the GPU table's too.
    #[test]
    fn the_sizes_windows_amd64s_message_lists_are_its_columns() {
        for size in SIZES {
            let unmet = !reasons("windows/amd64", "agent-windows", size, None, None).is_empty();
            assert_eq!(
                unmet,
                instance_type_on("windows/amd64", size).is_none(),
                "{size}"
            );
        }
        let takes = sizes_on("windows/amd64");
        let (last, rest) = takes.split_last().unwrap();
        let listed = format!("takes sizes {} and {last}. ", rest.join(", "));
        let message = unsupported_size_on("windows/amd64", "m");
        assert!(message.contains(&listed), "{message}: {listed}");
        // One size, and none, list as themselves.
        assert_eq!(
            takes_sizes(&["xl"]),
            "takes sizes xl. Ask for one with --size xl, or a larger size."
        );
        assert_eq!(
            takes_sizes(&["l", "xl", "2xl"]),
            "takes sizes l, xl and 2xl. Ask for one with --size l, or a larger size."
        );
        assert!(!takes_sizes(&[]).is_empty());
    }

    #[test]
    fn xs_on_an_unsupported_platform_lists_the_platform_alone() {
        // As for the profile: a size some supported platform takes is no reason of its own there.
        assert_eq!(
            codes(&reasons("windows/arm64", "agent-windows", "xs", None, None)),
            ["unsupported_platform"]
        );
    }

    #[test]
    fn every_unsupported_size_gives_the_one_message() {
        for size in ["xxl", "XS", "x", ""] {
            let r = reasons("linux/arm64", "agent-linux", size, None, None);
            assert_eq!(codes(&r), ["unsupported_size"], "{size:?}");
            assert_eq!(
                r[0].message,
                format!("Size '{size}' is not supported; {XS_ON_LINUX}"),
                "{size:?}"
            );
        }
    }

    #[test]
    fn a_profile_that_is_not_the_platforms_own_is_unsupported_profile_alone() {
        for (platform, profile) in [
            ("windows/amd64", "agent-linux"),
            ("linux/amd64", "agent-windows"),
            ("linux/arm64", "agent-windows"),
            ("linux/arm64", "other"),
            ("windows/amd64", "agent-windows@1"),
            ("linux/amd64", "agent-linux@1"),
        ] {
            assert_eq!(
                codes(&reasons(platform, profile, "xl", None, None)),
                ["unsupported_profile"],
                "{platform} {profile}"
            );
        }
    }

    #[test]
    fn windows_arm64_and_a_variant_are_unsupported_platforms() {
        // D98, pin P21: matching is exact, so none of these is a supported platform.
        for platform in [
            "windows/arm64",
            "linux/amd64/v3",
            "Linux/amd64",
            "linux/aarch64",
        ] {
            assert_eq!(
                codes(&reasons(platform, "agent-linux", "l", None, None)),
                ["unsupported_platform"],
                "{platform}"
            );
        }
    }

    #[test]
    fn on_an_unsupported_platform_a_profile_some_platform_supports_adds_no_reason() {
        // Pin P2: `windows/arm64` with `agent-linux` or `agent-windows` lists the platform alone.
        for profile in ["agent-linux", "agent-windows"] {
            assert_eq!(
                codes(&reasons("windows/arm64", profile, "m", None, None)),
                ["unsupported_platform"],
                "{profile}"
            );
        }
        assert_eq!(
            codes(&reasons("windows/arm64", "agent-linux@1", "m", None, None)),
            ["unsupported_platform", "unsupported_profile"]
        );
        assert_eq!(
            codes(&reasons("windows/arm64", "agent-linux", "xxl", None, None)),
            ["unsupported_platform", "unsupported_size"]
        );
    }

    #[test]
    fn every_combination_lists_each_code_once_in_lease_api_order() {
        let order = [
            "unsupported_platform",
            "unsupported_profile",
            "unsupported_size",
        ];
        for mask in 1..8u8 {
            let platform = if mask & 1 != 0 {
                "windows/arm64"
            } else {
                "windows/amd64"
            };
            let profile = if mask & 2 != 0 {
                "x@2"
            } else {
                "agent-windows"
            };
            let size = if mask & 4 != 0 { "xxl" } else { "xl" };
            let got = codes(&reasons(platform, profile, size, None, None));
            let want: Vec<&str> = order
                .iter()
                .enumerate()
                .filter(|(i, _)| mask & (1 << i) != 0)
                .map(|(_, c)| *c)
                .collect();
            assert_eq!(got, want, "mask {mask}");
        }
    }

    #[test]
    fn messages_are_driver_mds_byte_for_byte() {
        let r = reasons("windows/arm64", "agent-linux@1", "xxl", None, None);
        assert_eq!(
            r[0].message,
            "Platform 'windows/arm64' is not supported; agentspace supports linux/arm64, linux/amd64 and windows/amd64."
        );
        assert_eq!(
            r[1].message,
            "Profile 'agent-linux@1' is not supported on platform 'windows/arm64'; agentspace supports agent-linux on linux/arm64 and linux/amd64, and agent-windows on windows/amd64, each with no version only."
        );
        assert_eq!(
            r[2].message,
            "Size 'xxl' is not supported; v0 supports sizes s, m, l, xl, 2xl and 4xl, and xs on linux/arm64 and linux/amd64."
        );
        // The profile's message names the request's platform when it is supported too.
        let r = reasons("windows/amd64", "agent-linux", "xl", None, None);
        assert_eq!(
            r[0].message,
            "Profile 'agent-linux' is not supported on platform 'windows/amd64'; agentspace supports agent-linux on linux/arm64 and linux/amd64, and agent-windows on windows/amd64, each with no version only."
        );
    }

    #[test]
    fn a_control_character_in_a_value_is_escaped() {
        let r = reasons("linux/arm64", "agent-linux", "a\nb", None, None);
        assert_eq!(
            r[0].message,
            "Size 'a\\u000ab' is not supported; v0 supports sizes s, m, l, xl, 2xl and 4xl, and xs on linux/arm64 and linux/amd64."
        );
        let r = reasons("a\u{1}b", "agent-linux", "m", None, None);
        assert_eq!(
            r[0].message,
            "Platform 'a\\u0001b' is not supported; agentspace supports linux/arm64, linux/amd64 and windows/amd64."
        );
    }

    // A GPU asked (D206 G3). The messages are written out here, never taken from the code.

    fn gpu_platform(platform: &str, gpu: &str) -> (&'static str, String) {
        (
            "unsupported_platform",
            format!(
                "Platform '{platform}' has no GPU '{gpu}'; a GPU lease is for windows/amd64 alone. Ask for one with --platform windows/amd64."
            ),
        )
    }

    fn gpu_size(size: &str, gpu: &str) -> (&'static str, String) {
        (
            "unsupported_size",
            format!(
                "Size '{size}' has no GPU '{gpu}'; a GPU lease takes sizes xl, 2xl and 4xl. Ask for one with --size xl, or a larger size."
            ),
        )
    }

    fn told(r: Vec<Reason>) -> Vec<(&'static str, String)> {
        r.into_iter().map(|r| (r.code, r.message)).collect()
    }

    #[test]
    fn a_gpu_on_windows_amd64_at_xl_2xl_or_4xl_has_no_reason() {
        for gpu in ["l4", "l40s"] {
            for size in ["xl", "2xl", "4xl"] {
                assert_eq!(
                    told(reasons(
                        "windows/amd64",
                        "agent-windows",
                        size,
                        Some(gpu),
                        None
                    )),
                    [],
                    "{gpu} {size}"
                );
            }
        }
    }

    #[test]
    fn a_gpu_on_any_other_platform_is_unsupported_platform_with_the_gpus_message_alone() {
        for gpu in ["l4", "l40s"] {
            for platform in [
                "linux/arm64",
                "linux/amd64",
                "windows/arm64",
                "windows/amd64/v3",
                "Windows/amd64",
            ] {
                assert_eq!(
                    told(reasons(platform, "agent-linux", "xl", Some(gpu), None)),
                    [gpu_platform(platform, gpu)],
                    "{platform} {gpu}"
                );
            }
        }
        // Written out whole, once.
        assert_eq!(
            reasons("linux/arm64", "agent-linux", "xl", Some("l4"), None)[0].message,
            "Platform 'linux/arm64' has no GPU 'l4'; a GPU lease is for windows/amd64 alone. Ask for one with --platform windows/amd64."
        );
    }

    #[test]
    fn a_gpu_at_any_other_size_is_unsupported_size_with_the_gpus_message_alone() {
        for gpu in ["l4", "l40s"] {
            for size in ["xs", "s", "m", "l", "xxl", "XL", "3xl", "4XL", ""] {
                assert_eq!(
                    told(reasons(
                        "windows/amd64",
                        "agent-windows",
                        size,
                        Some(gpu),
                        None
                    )),
                    [gpu_size(size, gpu)],
                    "{size:?} {gpu}"
                );
            }
        }
        assert_eq!(
            reasons("windows/amd64", "agent-windows", "s", Some("l40s"), None)[0].message,
            "Size 's' has no GPU 'l40s'; a GPU lease takes sizes xl, 2xl and 4xl. Ask for one with --size xl, or a larger size."
        );
    }

    #[test]
    fn a_gpu_on_another_platform_at_another_size_lists_both_whatever_the_platform() {
        // `xs` to `l` are met on Linux without a GPU, and are still a reason of their own with one.
        for platform in ["linux/arm64", "linux/amd64", "windows/arm64"] {
            for size in ["xs", "s", "m", "l", "xxl"] {
                assert_eq!(
                    told(reasons(platform, "agent-linux", size, Some("l4"), None)),
                    [gpu_platform(platform, "l4"), gpu_size(size, "l4")],
                    "{platform} {size}"
                );
            }
        }
    }

    /// The GPU's sizes are the table's, for each model and on every platform asked for (D206 G3, G4), and
    /// the size's message lists just those.
    #[test]
    fn the_sizes_a_gpu_takes_and_the_message_that_lists_them_are_the_gpu_tables() {
        for gpu in GPUS {
            let mut takes = Vec::new();
            for size in SIZES {
                let has_type = gpu_type_on("windows/amd64", gpu, size).is_some();
                if has_type {
                    takes.push(size);
                }
                for platform in ["windows/amd64", "linux/arm64"] {
                    let unmet = codes(&reasons(platform, "agent-windows", size, Some(gpu), None))
                        .contains(&"unsupported_size");
                    assert_eq!(unmet, !has_type, "{platform} {gpu} {size}");
                }
            }
            let (last, rest) = takes.split_last().unwrap();
            let listed = format!("takes sizes {} and {last}. ", rest.join(", "));
            let message = no_gpu_at("s", gpu);
            assert!(message.contains(&listed), "{message}: {listed}");
        }
    }

    #[test]
    fn a_gpu_leaves_the_profiles_rule_and_message_as_they_are() {
        // Each platform and profile gives the same profile reason, or none, with a GPU as without.
        let profile_of = |r: Vec<Reason>| -> Vec<(&'static str, String)> {
            told(r)
                .into_iter()
                .filter(|(c, _)| *c == "unsupported_profile")
                .collect()
        };
        let mut unmet = 0;
        for platform in ["linux/arm64", "windows/amd64", "windows/arm64"] {
            for profile in ["agent-linux", "agent-windows", "agent-windows@1", "x"] {
                let with = profile_of(reasons(platform, profile, "xl", Some("l4"), None));
                assert_eq!(
                    with,
                    profile_of(reasons(platform, profile, "xl", None, None)),
                    "{platform} {profile}"
                );
                unmet += with.len();
            }
        }
        assert_eq!(unmet, 3 + 3 + 2);
        // Between the other two, in lease-api.md's order.
        assert_eq!(
            codes(&reasons("linux/arm64", "x", "s", Some("l4"), None)),
            [
                "unsupported_platform",
                "unsupported_profile",
                "unsupported_size"
            ]
        );
    }

    // A class asked (D206 G4c). The messages are written out here, never taken from the code.

    fn class_platform(platform: &str, class: &str) -> (&'static str, String) {
        (
            "unsupported_platform",
            format!(
                "Platform '{platform}' has no class '{class}'; a class is for windows/amd64 alone. Ask for one with --platform windows/amd64, or leave --class out."
            ),
        )
    }

    fn class_c_size(size: &str) -> (&'static str, String) {
        (
            "unsupported_size",
            format!(
                "Size '{size}' has no class 'c' on windows/amd64, where every host has at least 64 GiB of memory; class c takes sizes 2xl and 4xl. Ask for one with --size 2xl, or for --class m."
            ),
        )
    }

    fn class_r_size(size: &str) -> (&'static str, String) {
        (
            "unsupported_size",
            format!(
                "Size '{size}' has no class 'r' on windows/amd64, where every host has at least 64 GiB of memory; class r takes sizes xl, 2xl and 4xl. Ask for one with --size xl, or a larger size."
            ),
        )
    }

    #[test]
    fn a_class_on_windows_amd64_at_a_size_it_takes_has_no_reason() {
        for (class, size) in [
            ("c", "2xl"),
            ("c", "4xl"),
            ("m", "xl"),
            ("m", "2xl"),
            ("m", "4xl"),
            ("r", "xl"),
            ("r", "2xl"),
            ("r", "4xl"),
        ] {
            assert_eq!(
                told(reasons(
                    "windows/amd64",
                    "agent-windows",
                    size,
                    None,
                    Some(class)
                )),
                [],
                "{class} {size}"
            );
        }
    }

    #[test]
    fn a_class_on_any_other_platform_is_unsupported_platform_with_the_classs_message_alone() {
        for class in ["c", "m", "r"] {
            for platform in [
                "linux/arm64",
                "linux/amd64",
                "windows/arm64",
                "windows/amd64/v3",
                "Windows/amd64",
            ] {
                assert_eq!(
                    told(reasons(platform, "agent-linux", "2xl", None, Some(class))),
                    [class_platform(platform, class)],
                    "{platform} {class}"
                );
            }
        }
        // Written out whole, once.
        assert_eq!(
            reasons("linux/arm64", "agent-linux", "2xl", None, Some("c"))[0].message,
            "Platform 'linux/arm64' has no class 'c'; a class is for windows/amd64 alone. Ask for one with --platform windows/amd64, or leave --class out."
        );
    }

    #[test]
    fn class_c_at_any_other_size_is_unsupported_size_with_the_classs_message() {
        for size in ["xs", "s", "m", "l", "xl", "xxl", "2XL", "3xl", "4XL", ""] {
            assert_eq!(
                told(reasons(
                    "windows/amd64",
                    "agent-windows",
                    size,
                    None,
                    Some("c")
                )),
                [class_c_size(size)],
                "{size:?}"
            );
            // Whatever the platform, both rules are listed, as for a GPU.
            for platform in ["linux/arm64", "linux/amd64", "windows/arm64"] {
                assert_eq!(
                    told(reasons(platform, "agent-linux", size, None, Some("c"))),
                    [class_platform(platform, "c"), class_c_size(size)],
                    "{platform} {size:?}"
                );
            }
        }
        assert_eq!(
            reasons("windows/amd64", "agent-windows", "xl", None, Some("c"))[0].message,
            "Size 'xl' has no class 'c' on windows/amd64, where every host has at least 64 GiB of memory; class c takes sizes 2xl and 4xl. Ask for one with --size 2xl, or for --class m."
        );
        assert_eq!(
            codes(&reasons("linux/arm64", "x", "s", None, Some("c"))),
            [
                "unsupported_platform",
                "unsupported_profile",
                "unsupported_size"
            ]
        );
    }

    #[test]
    fn class_r_at_a_size_under_xl_is_unsupported_size_with_the_classs_message() {
        for size in ["xs", "s", "m", "l", "xxl", "2XL", "3xl", "4XL", ""] {
            assert_eq!(
                told(reasons(
                    "windows/amd64",
                    "agent-windows",
                    size,
                    None,
                    Some("r")
                )),
                [class_r_size(size)],
                "{size:?}"
            );
            // Whatever the platform, both rules are listed, as for class c.
            for platform in ["linux/arm64", "linux/amd64", "windows/arm64"] {
                assert_eq!(
                    told(reasons(platform, "agent-linux", size, None, Some("r"))),
                    [class_platform(platform, "r"), class_r_size(size)],
                    "{platform} {size:?}"
                );
            }
        }
        // Written out whole, once.
        assert_eq!(
            reasons("windows/amd64", "agent-windows", "l", None, Some("r"))[0].message,
            "Size 'l' has no class 'r' on windows/amd64, where every host has at least 64 GiB of memory; class r takes sizes xl, 2xl and 4xl. Ask for one with --size xl, or a larger size."
        );
    }

    #[test]
    fn class_m_at_a_size_its_platform_has_none_of_gives_that_platforms_own_message() {
        for size in ["xs", "s", "m", "l", "xxl", "3xl"] {
            assert_eq!(
                told(reasons(
                    "windows/amd64",
                    "agent-windows",
                    size,
                    None,
                    Some("m")
                )),
                [windows_size(size)],
                "{size}"
            );
        }
        // A Linux platform takes xs to 4xl, so the platform is the one reason there.
        for size in SIZES {
            assert_eq!(
                told(reasons("linux/amd64", "agent-linux", size, None, Some("m"))),
                [class_platform("linux/amd64", "m")],
                "{size}"
            );
        }
        for platform in ["linux/arm64", "windows/arm64"] {
            assert_eq!(
                told(reasons(platform, "agent-linux", "xxl", None, Some("m"))),
                [
                    class_platform(platform, "m"),
                    (
                        "unsupported_size",
                        format!("Size 'xxl' is not supported; {XS_ON_LINUX}")
                    )
                ],
                "{platform}"
            );
        }
    }

    /// The sizes class `c`'s message lists are its table's, one or several.
    #[test]
    fn the_sizes_the_classs_message_lists_are_its_tables() {
        let mut takes = Vec::new();
        for size in SIZES {
            let has_type = class_type_on("windows/amd64", "c", size).is_some();
            if has_type {
                takes.push(size);
            }
            let unmet =
                !reasons("windows/amd64", "agent-windows", size, None, Some("c")).is_empty();
            assert_eq!(unmet, !has_type, "{size}");
        }
        let message = no_class_at("s", "c");
        assert!(message.ends_with(&class_takes_sizes(&takes)), "{message}");
        assert_eq!(
            class_takes_sizes(&["2xl"]),
            "takes size 2xl. Ask for it with --size 2xl, or for --class m."
        );
        assert_eq!(
            class_takes_sizes(&["xl", "2xl"]),
            "takes sizes xl and 2xl. Ask for one with --size xl, or for --class m."
        );
        assert!(!class_takes_sizes(&[]).is_empty());
    }

    #[test]
    fn a_control_character_beside_a_class_is_escaped() {
        let r = reasons("a\u{1}b", "agent-linux", "c\nd", None, Some("c"));
        assert_eq!(
            told(r),
            [class_platform("a\\u0001b", "c"), class_c_size("c\\u000ad")]
        );
    }

    #[test]
    fn a_control_character_beside_a_gpu_is_escaped() {
        let r = reasons("a\u{1}b", "agent-linux", "c\nd", Some("l4"), None);
        assert_eq!(
            told(r),
            [gpu_platform("a\\u0001b", "l4"), gpu_size("c\\u000ad", "l4")]
        );
    }

    // Memory and disks asked, which this build serves none of (D218 G2, G9). The messages are written out
    // here, never taken from the code.

    const D: DiskAsked<'static> = DiskAsked {
        name: "D",
        gib: 128,
        iops: None,
        mbps: None,
    };

    fn named(name: &str) -> DiskAsked<'_> {
        DiskAsked { name, ..D }
    }

    fn asked<'a>(
        platform: &'a str,
        profile: &'a str,
        size: &'a str,
        memory_gib: Option<u32>,
        disks: &'a [DiskAsked<'a>],
    ) -> PlaceRequest<'a> {
        PlaceRequest {
            id: "3f2a9c1e-5b7d-4a60-8c11-0d2e4f6a8b90",
            project: "swim",
            platform,
            profile,
            size,
            ttl_seconds: 3600,
            gpu: None,
            class: None,
            memory_gib,
            disks,
        }
    }

    fn no_memory(gib: u32) -> (&'static str, String) {
        (
            "unsupported_memory",
            format!(
                "Memory of {gib} GiB cannot be served yet; this build of agentspace gives a lease its size's own memory alone. Leave --memory out."
            ),
        )
    }

    fn no_disks(which: &str) -> (&'static str, String) {
        (
            "unsupported_disk",
            format!(
                "{which} cannot be served yet; this build of agentspace adds no disk to a lease. Leave --disk out."
            ),
        )
    }

    #[test]
    fn memory_on_a_supported_request_is_unsupported_memory_alone() {
        for (platform, profile) in [
            ("linux/arm64", "agent-linux"),
            ("linux/amd64", "agent-linux"),
            ("windows/amd64", "agent-windows"),
        ] {
            // One the size has already is no exception yet.
            for gib in [1, 64, 65536] {
                let req = asked(platform, profile, "xl", Some(gib), &[]);
                assert_eq!(told(reasons_of(&req)), [no_memory(gib)], "{platform} {gib}");
            }
            assert!(reasons_of(&asked(platform, profile, "xl", None, &[])).is_empty());
        }
    }

    #[test]
    fn disks_on_a_supported_request_are_unsupported_disk_alone_each_named_in_order() {
        let four = [
            named("9876-scratch-storage"),
            named("agentspace-git-repo"),
            named("build-cache"),
            named("a-models"),
        ];
        for (disks, which) in [
            (&four[..1], "Disk '9876-scratch-storage'"),
            (
                &four[..2],
                "Disks '9876-scratch-storage' and 'agentspace-git-repo'",
            ),
            (
                &four[..3],
                "Disks '9876-scratch-storage', 'agentspace-git-repo' and 'build-cache'",
            ),
            (
                &four[..],
                "Disks '9876-scratch-storage', 'agentspace-git-repo', 'build-cache' and 'a-models'",
            ),
        ] {
            let req = asked("linux/arm64", "agent-linux", "m", None, disks);
            assert_eq!(told(reasons_of(&req)), [no_disks(which)]);
        }
        let req = asked("windows/amd64", "agent-windows", "xl", None, &[D]);
        assert_eq!(told(reasons_of(&req)), [no_disks("Disk 'D'")]);
    }

    #[test]
    fn memory_and_disks_come_last_beside_every_other_reason_that_applies() {
        let disks = [D, named("E")];
        let both = [no_memory(64), no_disks("Disks 'D' and 'E'")];
        let req = asked("windows/arm64", "x", "xxl", Some(64), &disks);
        let mut want = told(reasons("windows/arm64", "x", "xxl", None, None));
        assert_eq!(want.len(), 3);
        want.extend(both.clone());
        assert_eq!(told(reasons_of(&req)), want);
        // Beside a GPU that the platform and the size have not, and beside one they have.
        for (platform, size, others) in [("linux/arm64", "s", 2), ("windows/amd64", "xl", 0)] {
            let req = PlaceRequest {
                gpu: Some("l4"),
                ..asked(
                    platform,
                    supported(platform).unwrap().profile,
                    size,
                    Some(64),
                    &disks,
                )
            };
            let got = told(reasons_of(&req));
            assert_eq!(got[others..], both, "{platform}");
        }
        // And disks beside a class.
        let req = PlaceRequest {
            class: Some("c"),
            ..asked("windows/amd64", "agent-windows", "xl", None, &disks)
        };
        assert_eq!(
            told(reasons_of(&req)),
            [class_c_size("xl"), both[1].clone()]
        );
    }

    #[test]
    fn each_platform_has_its_login_user() {
        assert_eq!(login_user("linux/arm64"), "ubuntu");
        assert_eq!(login_user("linux/amd64"), "ubuntu");
        assert_eq!(login_user("windows/amd64"), "agent");
    }
}
