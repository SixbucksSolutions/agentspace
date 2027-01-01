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
//!   every size under `l` is on `windows/amd64` (D249 W1), where the message says what to ask for;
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
//!   that names the class; class `m` is judged by the platform's own size rule while it takes the
//!   platform's sizes. The profile's rule is unchanged.
//! - **The sizes that `windows/amd64`'s message, the GPU's and the class's list, and the memory that every
//!   Windows host has, MUST be the map's**, never typed again here (D206 G4b; D249).
//! - **A request that asks for more memory than its size can have MUST be `unsupported_memory`** (D217 M3;
//!   [`too_much_memory`]), judged at its size, by a GPU's own table when it asks for one, whatever the
//!   platform. **At a size that is a reason of its own, it MUST be one only when no size has that memory.**
//!   The message says the most the size has and the smallest size that has enough, or the most any size has.
//! - **A request for fast scratch MUST have a family on its platform** (D258 P6). Its reason
//!   follows the memory reason and names every eligible platform.
//! - **A data disk is no reason here**: a lease's disks are made by its host's run, which alone knows what disks
//!   the host has and answers `unsupported_disk` (`pending.rs`, `refuse_disks`; D219 N3).
//! - **A request that asks for no GPU, no class and no memory, on any platform but `windows/amd64`, MUST
//!   give the reasons and messages it gave before v1.15.**
//! - **A reason's message MUST quote the value that cannot be met, MUST name no backend, and MUST
//!   be driver.md's byte for byte.**

use agentspace_driver_api::{PlaceRequest, Reason};

use crate::sizes::{
    CLASS_PLATFORM, CLASSES, GPU_PLATFORM, SIZES, class_sizes_on, class_type_on, gpu_sizes_on,
    gpu_type_on, instance_type_on, least_memory_on, most_memory_on, sizes_on,
    supports_fast_scratch,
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

/// The platform with a smallest host of its own (D249 W1).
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
    if let Some(message) = req
        .memory_gib
        .and_then(|gib| too_much_memory(req.platform, req.size, req.gpu, gib))
    {
        out.push(Reason {
            code: "unsupported_memory",
            message,
        });
    }
    if req.fast_scratch {
        let platforms: Vec<_> = PLATFORMS
            .iter()
            .map(|p| p.name)
            .filter(|p| supports_fast_scratch(p))
            .collect();
        if let Some(reason) = unsupported_fast_scratch(req.platform, &platforms) {
            out.push(reason);
        }
    }
    out
}

/// A platform that failed D257 F1 has a reason of its own. For an unknown platform, a request
/// that some supported platform could meet gets only the ordinary platform reason (D93).
fn unsupported_fast_scratch(platform: &str, platforms: &[&str]) -> Option<Reason> {
    if platforms.contains(&platform) || supported(platform).is_none() {
        return None;
    }
    Some(Reason {
        code: "unsupported_fast_scratch",
        message: format!(
            "Platform '{}' has no fast scratch disk. Ask for --ephemeral-local-nvme on {}.",
            quote(platform),
            platforms.join(", ")
        ),
    })
}

/// `unsupported_memory`'s message for a lease of `size` that asks for `gib` GiB, or `None` when that size can
/// have it (D217 M3). With `gpu` the GPU's table decides, whatever the platform; with none, the platform's
/// own types do, and on a platform that is not supported every supported one's, as for the size. A size
/// that takes no such lease has a reason of its own, so there this is one only when no size has the memory.
/// Every figure and every size in it is the map's ([`most_memory_on`]).
fn too_much_memory(platform: &str, size: &str, gpu: Option<&str>, gib: u32) -> Option<String> {
    let on: Vec<&str> = match (gpu, supported(platform)) {
        (Some(_), _) => vec![GPU_PLATFORM],
        (None, Some(p)) => vec![p.name],
        (None, None) => PLATFORMS.iter().map(|p| p.name).collect(),
    };
    let most_at = |size: &str| on.iter().filter_map(|p| most_memory_on(p, gpu, size)).max();
    // Each size that such a lease takes, smallest first, with the most it can have.
    let sizes: Vec<(&str, u32)> = SIZES
        .into_iter()
        .filter_map(|s| most_at(s).map(|most| (s, most)))
        .collect();
    let enough = sizes.iter().find(|(_, most)| *most >= gib);
    let max = sizes.iter().map(|(_, most)| *most).max()?;
    let (largest, _) = sizes.iter().find(|(_, most)| *most == max)?;
    let with = gpu.map_or(String::new(), |gpu| format!(" with GPU '{}'", quote(gpu)));
    let Some(most) = most_at(size) else {
        return enough.is_none().then(|| {
            format!(
                "Memory of {gib} GiB is more than any size has{with}: the most is {max} GiB, at size {largest}."
            )
        });
    };
    if most >= gib {
        return None;
    }
    let that = if gpu.is_some() { " with that GPU" } else { "" };
    let ask = match enough {
        Some((enough, _)) => format!(
            "The smallest size{that} that has it is {enough}: ask for that size, or for less memory."
        ),
        None => format!("No size{that} has it: the most is {max} GiB, at size {largest}."),
    };
    Some(format!(
        "Memory of {gib} GiB is more than size '{}' has{with}, which is {most} GiB at most. {ask}",
        quote(size)
    ))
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
    // A size is met on a supported platform when that platform's column has a type for it, so `m`
    // on `windows/amd64` is `unsupported_size` (D249 W1). On a platform that is not supported, as
    // for the profile, the size is `unsupported_size` only when no supported platform takes it. With
    // a GPU asked, the GPU's sizes alone decide, whatever the platform (D206 G3), and so do class `c`'s
    // and class `r`'s with one of them asked (D206 G4c, G4f). Class `m` has no size rule of its own while it
    // takes the platform's own sizes.
    let own_sizes = class.filter(|class| {
        *class != CLASSES[1] || class_sizes_on(CLASS_PLATFORM, class) != sizes_on(CLASS_PLATFORM)
    });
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

/// The sizes a message says to ask for, smallest first, as `takes sizes l, xl, 2xl and 4xl. Ask for one with
/// --size l, or a larger size.`
fn takes_sizes(sizes: &[&str]) -> String {
    format!(
        "takes sizes {}. Ask for one with --size {}, or a larger size.",
        listed(sizes),
        sizes.first().unwrap_or(&"")
    )
}

/// The sizes the class message says to ask for, smallest first, as `takes sizes 2xl and 4xl. Ask for one
/// with --size 2xl, or for --class m.`, and with one alone as `takes size 2xl. Ask for it with --size
/// 2xl, or for --class m.` The class it names is the first that takes the platform's smallest size.
fn class_takes_sizes(sizes: &[&str]) -> String {
    let (sizes_word, it) = match sizes {
        [_] => ("size", "it"),
        _ => ("sizes", "one"),
    };
    let smallest = sizes_on(CLASS_PLATFORM).first().copied();
    let other = CLASSES
        .into_iter()
        .find(|class| class_sizes_on(CLASS_PLATFORM, class).first().copied() == smallest)
        .unwrap_or(CLASSES[1]);
    format!(
        "takes {sizes_word} {}. Ask for {it} with --size {}, or for --class {other}.",
        listed(sizes),
        sizes.first().unwrap_or(&"")
    )
}

/// `unsupported_size`'s message for a class asked at a size it has no type for (D206 G4c, G4f). A class
/// that starts above the platform's smallest size names a class that takes that one; one that starts there
/// says what a lease with no class is told.
fn no_class_at(size: &str, class: &str) -> String {
    let sizes = class_sizes_on(CLASS_PLATFORM, class);
    let takes = if sizes.first() == sizes_on(CLASS_PLATFORM).first() {
        takes_sizes(&sizes)
    } else {
        class_takes_sizes(&sizes)
    };
    format!(
        "Size '{}' has no class '{}' on {CLASS_PLATFORM}, where every host has at least {} GiB of memory; class {} {}",
        quote(size),
        quote(class),
        least_memory_on(CLASS_PLATFORM).unwrap_or(0),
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
/// `windows/amd64`'s own, which gives the reason and what to ask for (D206 G4b; D249 W1), and
/// [`unsupported_size`]'s on every other.
fn unsupported_size_on(platform: &str, size: &str) -> String {
    if platform != WINDOWS {
        return unsupported_size(size);
    }
    format!(
        "Size '{}' is not supported on {WINDOWS}, where every host has at least {} GiB of memory; it {}",
        quote(size),
        least_memory_on(WINDOWS).unwrap_or(0),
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
    use crate::sizes::{GPUS, lease_type_on};
    use agentspace_driver_api::DiskAsked;

    fn codes(r: &[Reason]) -> Vec<&'static str> {
        r.iter().map(|r| r.code).collect()
    }

    /// `windows/amd64`'s `unsupported_size` message, written out here rather than taken from the code
    /// (D206 G4b; D249 W1).
    fn windows_size(size: &str) -> (&'static str, String) {
        (
            "unsupported_size",
            format!(
                "Size '{size}' is not supported on windows/amd64, where every host has at least 32 GiB of memory; it takes sizes l, xl, 2xl and 4xl. Ask for one with --size l, or a larger size."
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
            // The smallest Windows host is an l (D249 W1).
            ("windows/amd64", "agent-windows", &["l", "xl", "2xl", "4xl"]),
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
    fn a_size_under_l_on_windows_amd64_is_unsupported_size_with_its_own_message() {
        // D249 W1: windows/amd64 takes l, xl, 2xl and 4xl alone, and an unknown size gives the same message.
        for size in ["xs", "s", "m", "xxl", "XL", "3xl", "4XL", ""] {
            assert_eq!(
                told(reasons("windows/amd64", "agent-windows", size, None, None)),
                [windows_size(size)],
                "{size:?}"
            );
        }
        // Written out whole, once.
        assert_eq!(
            reasons("windows/amd64", "agent-windows", "m", None, None)[0].message,
            "Size 'm' is not supported on windows/amd64, where every host has at least 32 GiB of memory; it takes sizes l, xl, 2xl and 4xl. Ask for one with --size l, or a larger size."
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

    /// The sizes `windows/amd64`'s message lists are its column's.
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
                "Size '{size}' has no class 'c' on windows/amd64, where every host has at least 32 GiB of memory; class c takes sizes 2xl and 4xl. Ask for one with --size 2xl, or for --class m."
            ),
        )
    }

    fn class_r_size(size: &str) -> (&'static str, String) {
        (
            "unsupported_size",
            format!(
                "Size '{size}' has no class 'r' on windows/amd64, where every host has at least 32 GiB of memory; class r takes sizes l, xl, 2xl and 4xl. Ask for one with --size l, or a larger size."
            ),
        )
    }

    #[test]
    fn a_class_on_windows_amd64_at_a_size_it_takes_has_no_reason() {
        for (class, size) in [
            ("c", "2xl"),
            ("c", "4xl"),
            ("m", "l"),
            ("m", "xl"),
            ("m", "2xl"),
            ("m", "4xl"),
            ("r", "l"),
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
            "Size 'xl' has no class 'c' on windows/amd64, where every host has at least 32 GiB of memory; class c takes sizes 2xl and 4xl. Ask for one with --size 2xl, or for --class m."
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
    fn class_r_at_a_size_under_l_is_unsupported_size_with_the_classs_message() {
        for size in ["xs", "s", "m", "xxl", "2XL", "3xl", "4XL", ""] {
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
            reasons("windows/amd64", "agent-windows", "m", None, Some("r"))[0].message,
            "Size 'm' has no class 'r' on windows/amd64, where every host has at least 32 GiB of memory; class r takes sizes l, xl, 2xl and 4xl. Ask for one with --size l, or a larger size."
        );
    }

    #[test]
    fn class_m_at_a_size_its_platform_has_none_of_gives_that_platforms_own_message() {
        for size in ["xs", "s", "m", "xxl", "3xl"] {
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

    // Memory asked (D217 M3), and disks, which are no reason here. The messages are written out here, never
    // taken from the code.

    const D: DiskAsked<'static> = DiskAsked {
        name: "D",
        from: None,
        gib: 128,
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
            host: None,
            profile,
            size,
            ttl_seconds: 3600,
            gpu: None,
            class: None,
            memory_gib,
            disks,
            fast_scratch: false,
        }
    }

    #[test]
    fn a_platform_without_a_twin_names_the_ones_that_have_one() {
        let platforms = ["linux/amd64", "windows/amd64"];
        let reason = unsupported_fast_scratch("linux/arm64", &platforms).unwrap();
        assert_eq!(reason.code, "unsupported_fast_scratch");
        assert_eq!(
            reason.message,
            "Platform 'linux/arm64' has no fast scratch disk. Ask for --ephemeral-local-nvme on linux/amd64, windows/amd64."
        );
        for platform in PLATFORMS {
            let req = PlaceRequest {
                fast_scratch: true,
                ..asked(platform.name, platform.profile, "xl", None, &[])
            };
            assert!(reasons_of(&req).is_empty());
        }
        let req = PlaceRequest {
            fast_scratch: true,
            ..asked("windows/arm64", "agent-windows", "xl", None, &[])
        };
        assert_eq!(codes(&reasons_of(&req)), ["unsupported_platform"]);
    }

    /// A request with its platform's own profile, for `gpu` and `memory_gib`.
    fn with_memory<'a>(
        platform: &'a str,
        size: &'a str,
        gpu: Option<&'a str>,
        memory_gib: u32,
    ) -> PlaceRequest<'a> {
        let profile = supported(platform).map_or("agent-linux", |p| p.profile);
        PlaceRequest {
            gpu,
            ..asked(platform, profile, size, Some(memory_gib), &[])
        }
    }

    /// Every platform, size and GPU with each memory at the edges of what its types have, with its type or
    /// its reason: `<GiB> <type>`, or `<GiB> ><most> <enough>` for a memory past the most that size can have,
    /// with the smallest size that has it, `-` for none (D217 M2, M3). Every cell is a literal.
    #[test]
    fn each_size_and_memory_gives_the_type_or_the_reason_written_out() {
        let rows: &[(&str, Option<&str>, &str, &str)] = &[
            (
                "linux/arm64",
                None,
                "xs",
                "1 c9g.large, 4 c9g.large, 5 m9g.large, 8 m9g.large, 9 r9g.large, 16 r9g.large, 17 >16 m, 65536 >16 -",
            ),
            (
                "linux/arm64",
                None,
                "s",
                "1 c9g.large, 4 c9g.large, 5 m9g.large, 8 m9g.large, 9 r9g.large, 16 r9g.large, 17 >16 m, 65536 >16 -",
            ),
            (
                "linux/arm64",
                None,
                "m",
                "1 c9g.xlarge, 8 c9g.xlarge, 9 m9g.xlarge, 16 m9g.xlarge, 17 r9g.xlarge, 32 r9g.xlarge, 33 >32 l, 65536 >32 -",
            ),
            (
                "linux/arm64",
                None,
                "l",
                "1 c9g.2xlarge, 16 c9g.2xlarge, 17 m9g.2xlarge, 32 m9g.2xlarge, 33 r9g.2xlarge, 64 r9g.2xlarge, 65 >64 xl, 65536 >64 -",
            ),
            (
                "linux/arm64",
                None,
                "xl",
                "1 c9g.4xlarge, 32 c9g.4xlarge, 33 m9g.4xlarge, 64 m9g.4xlarge, 65 r9g.4xlarge, 128 r9g.4xlarge, 129 >128 2xl, 65536 >128 -",
            ),
            (
                "linux/arm64",
                None,
                "2xl",
                "1 c9g.8xlarge, 64 c9g.8xlarge, 65 m9g.8xlarge, 128 m9g.8xlarge, 129 r9g.8xlarge, 256 r9g.8xlarge, 257 >256 4xl, 65536 >256 -",
            ),
            (
                "linux/arm64",
                None,
                "4xl",
                "1 c9g.16xlarge, 128 c9g.16xlarge, 129 m9g.16xlarge, 256 m9g.16xlarge, 257 r9g.16xlarge, 512 r9g.16xlarge, 513 >512 -, 65536 >512 -",
            ),
            (
                "linux/amd64",
                None,
                "xs",
                "1 c8a.large, 4 c8a.large, 5 m8a.large, 8 m8a.large, 9 r8a.large, 16 r8a.large, 17 >16 m, 65536 >16 -",
            ),
            (
                "linux/amd64",
                None,
                "s",
                "1 c8a.large, 4 c8a.large, 5 m8a.large, 8 m8a.large, 9 r8a.large, 16 r8a.large, 17 >16 m, 65536 >16 -",
            ),
            (
                "linux/amd64",
                None,
                "m",
                "1 c8a.xlarge, 8 c8a.xlarge, 9 m8a.xlarge, 16 m8a.xlarge, 17 r8a.xlarge, 32 r8a.xlarge, 33 >32 l, 65536 >32 -",
            ),
            (
                "linux/amd64",
                None,
                "l",
                "1 c8a.2xlarge, 16 c8a.2xlarge, 17 m8a.2xlarge, 32 m8a.2xlarge, 33 r8a.2xlarge, 64 r8a.2xlarge, 65 >64 xl, 65536 >64 -",
            ),
            (
                "linux/amd64",
                None,
                "xl",
                "1 c8a.4xlarge, 32 c8a.4xlarge, 33 m8a.4xlarge, 64 m8a.4xlarge, 65 r8a.4xlarge, 128 r8a.4xlarge, 129 >128 2xl, 65536 >128 -",
            ),
            (
                "linux/amd64",
                None,
                "2xl",
                "1 c8a.8xlarge, 64 c8a.8xlarge, 65 m8a.8xlarge, 128 m8a.8xlarge, 129 r8a.8xlarge, 256 r8a.8xlarge, 257 >256 4xl, 65536 >256 -",
            ),
            (
                "linux/amd64",
                None,
                "4xl",
                "1 c8a.16xlarge, 128 c8a.16xlarge, 129 m8a.16xlarge, 256 m8a.16xlarge, 257 r8a.16xlarge, 512 r8a.16xlarge, 513 >512 -, 65536 >512 -",
            ),
            (
                "windows/amd64",
                None,
                "l",
                "1 m8a.2xlarge, 32 m8a.2xlarge, 33 r8a.2xlarge, 64 r8a.2xlarge, 65 >64 xl, 65536 >64 -",
            ),
            (
                "windows/amd64",
                None,
                "xl",
                "1 m8a.4xlarge, 64 m8a.4xlarge, 65 r8a.4xlarge, 128 r8a.4xlarge, 129 >128 2xl, 65536 >128 -",
            ),
            (
                "windows/amd64",
                None,
                "2xl",
                "1 c8a.8xlarge, 64 c8a.8xlarge, 65 m8a.8xlarge, 128 m8a.8xlarge, 129 r8a.8xlarge, 256 r8a.8xlarge, 257 >256 4xl, 65536 >256 -",
            ),
            (
                "windows/amd64",
                None,
                "4xl",
                "1 c8a.16xlarge, 128 c8a.16xlarge, 129 m8a.16xlarge, 256 m8a.16xlarge, 257 r8a.16xlarge, 512 r8a.16xlarge, 513 >512 -, 65536 >512 -",
            ),
            (
                "windows/amd64",
                Some("l4"),
                "xl",
                "1 g6.4xlarge, 64 g6.4xlarge, 65 >64 2xl, 65536 >64 -",
            ),
            (
                "windows/amd64",
                Some("l4"),
                "2xl",
                "1 g6.8xlarge, 128 g6.8xlarge, 129 >128 4xl, 65536 >128 -",
            ),
            (
                "windows/amd64",
                Some("l4"),
                "4xl",
                "1 g6.16xlarge, 256 g6.16xlarge, 257 >256 -, 65536 >256 -",
            ),
            (
                "windows/amd64",
                Some("l40s"),
                "xl",
                "1 g6e.4xlarge, 128 g6e.4xlarge, 129 >128 2xl, 65536 >128 -",
            ),
            (
                "windows/amd64",
                Some("l40s"),
                "2xl",
                "1 g6e.8xlarge, 256 g6e.8xlarge, 257 >256 4xl, 65536 >256 -",
            ),
            (
                "windows/amd64",
                Some("l40s"),
                "4xl",
                "1 g6e.16xlarge, 512 g6e.16xlarge, 513 >512 -, 65536 >512 -",
            ),
        ];
        let (mut types, mut reasons) = (0, 0);
        for (platform, gpu, size, cells) in rows {
            for cell in cells.split(", ") {
                let words: Vec<&str> = cell.split(' ').collect();
                let gib: u32 = words[0].parse().unwrap();
                let req = with_memory(platform, size, *gpu, gib);
                let got = told(reasons_of(&req));
                let what = format!("{platform} {gpu:?} {size}: {cell}");
                let ty = lease_type_on(platform, (&req).into());
                let Some(most) = words[1].strip_prefix('>') else {
                    assert_eq!((ty, got), (Some(words[1]), vec![]), "{what}");
                    types += 1;
                    continue;
                };
                let (with, that) = match gpu {
                    Some(gpu) => (format!(" with GPU '{gpu}'"), " with that GPU"),
                    None => (String::new(), ""),
                };
                let max = if *gpu == Some("l4") { 256 } else { 512 };
                let ask = match words[2] {
                    "-" => format!("No size{that} has it: the most is {max} GiB, at size 4xl."),
                    enough => format!(
                        "The smallest size{that} that has it is {enough}: ask for that size, or for less memory."
                    ),
                };
                let message = format!(
                    "Memory of {gib} GiB is more than size '{size}' has{with}, which is {most} GiB at most. {ask}"
                );
                assert_eq!(ty, None, "{what}");
                assert_eq!(got, [("unsupported_memory", message)], "{what}");
                reasons += 1;
            }
        }
        assert_eq!((types, reasons), (116, 48));
    }

    /// Each form of the message, whole.
    #[test]
    fn the_memory_messages_are_the_ones_written_out() {
        for (platform, size, gpu, gib, want) in [
            (
                "linux/arm64",
                "m",
                None,
                64,
                "Memory of 64 GiB is more than size 'm' has, which is 32 GiB at most. The smallest size that has it is l: ask for that size, or for less memory.",
            ),
            // The smallest that has it, not the next: l has 64.
            (
                "linux/arm64",
                "m",
                None,
                65,
                "Memory of 65 GiB is more than size 'm' has, which is 32 GiB at most. The smallest size that has it is xl: ask for that size, or for less memory.",
            ),
            (
                "linux/amd64",
                "xl",
                None,
                513,
                "Memory of 513 GiB is more than size 'xl' has, which is 128 GiB at most. No size has it: the most is 512 GiB, at size 4xl.",
            ),
            (
                "windows/amd64",
                "xl",
                Some("l4"),
                65,
                "Memory of 65 GiB is more than size 'xl' has with GPU 'l4', which is 64 GiB at most. The smallest size with that GPU that has it is 2xl: ask for that size, or for less memory.",
            ),
            (
                "windows/amd64",
                "4xl",
                Some("l4"),
                257,
                "Memory of 257 GiB is more than size '4xl' has with GPU 'l4', which is 256 GiB at most. No size with that GPU has it: the most is 256 GiB, at size 4xl.",
            ),
        ] {
            let req = with_memory(platform, size, gpu, gib);
            let want = ("unsupported_memory", want.to_string());
            assert_eq!(told(reasons_of(&req)), [want]);
        }
    }

    /// At a size that is a reason of its own, the memory is one too only when no size has it.
    #[test]
    fn at_a_size_not_taken_the_memory_is_a_reason_only_when_no_size_has_it() {
        for (platform, size, gpu, most) in [
            ("linux/arm64", "xxl", None, 512),
            ("windows/amd64", "m", None, 512),
            ("windows/amd64", "m", Some("l4"), 256),
            ("windows/amd64", "l", Some("l40s"), 512),
        ] {
            let ask = |gib| told(reasons_of(&with_memory(platform, size, gpu, gib)));
            let size_alone = ask(1);
            assert_eq!(size_alone.len(), 1, "{platform} {size}");
            assert_eq!(size_alone[0].0, "unsupported_size", "{platform} {size}");
            assert_eq!(ask(most), size_alone, "{platform} {size}");
            let with = gpu.map_or(String::new(), |gpu| format!(" with GPU '{gpu}'"));
            let message = format!(
                "Memory of {} GiB is more than any size has{with}: the most is {most} GiB, at size 4xl.",
                most + 1
            );
            let want = [size_alone[0].clone(), ("unsupported_memory", message)];
            assert_eq!(ask(most + 1), want, "{platform} {size}");
        }
        assert_eq!(
            reasons_of(&with_memory("windows/amd64", "m", Some("l4"), 300))[1].message,
            "Memory of 300 GiB is more than any size has with GPU 'l4': the most is 256 GiB, at size 4xl."
        );
    }

    /// On a platform that is not supported the memory is judged as on a supported one, and with a GPU by the
    /// GPU's table whatever the platform.
    #[test]
    fn on_another_platform_the_memory_is_judged_as_the_size_is() {
        let platform_alone = |platform, size, gpu, gib| {
            let got = told(reasons_of(&with_memory(platform, size, gpu, gib)));
            assert_eq!(got[0].0, "unsupported_platform", "{platform} {size} {gib}");
            got.into_iter().skip(1).collect::<Vec<_>>()
        };
        assert_eq!(platform_alone("windows/arm64", "m", None, 32), []);
        assert_eq!(
            platform_alone("windows/arm64", "m", None, 33),
            [(
                "unsupported_memory",
                "Memory of 33 GiB is more than size 'm' has, which is 32 GiB at most. The smallest size that has it is l: ask for that size, or for less memory.".to_string()
            )]
        );
        // Linux has 128 GiB at xl, and an l4 has 64.
        assert_eq!(platform_alone("linux/arm64", "xl", Some("l4"), 64), []);
        assert_eq!(
            platform_alone("linux/arm64", "xl", Some("l4"), 128),
            [(
                "unsupported_memory",
                "Memory of 128 GiB is more than size 'xl' has with GPU 'l4', which is 64 GiB at most. The smallest size with that GPU that has it is 2xl: ask for that size, or for less memory.".to_string()
            )]
        );
    }

    /// D217 K3, D219 N3: a disk is no reason on any platform, alone, beside a GPU or a class, or beside a
    /// request's other reasons, which are what they are without it.
    #[test]
    fn a_disk_is_never_a_reason_here() {
        let four = [
            "9876-scratch-storage",
            "agentspace-git-repo",
            "build-cache",
            "a-models",
        ]
        .map(named);
        let letters = ["D", "E", "F", "G"].map(named);
        for (platform, profile, size, disks) in [
            ("linux/arm64", "agent-linux", "m", &four),
            ("linux/amd64", "agent-linux", "xs", &four),
            ("windows/amd64", "agent-windows", "xl", &letters),
        ] {
            for count in 0..=disks.len() {
                let req = asked(platform, profile, size, None, &disks[..count]);
                assert!(reasons_of(&req).is_empty(), "{platform} {count}");
            }
        }
        for (gpu, class) in [(Some("l4"), None), (None, Some("r"))] {
            let base = asked("windows/amd64", "agent-windows", "xl", None, &letters);
            assert!(reasons_of(&PlaceRequest { gpu, class, ..base }).is_empty());
        }
        let bad = asked("windows/arm64", "x", "xxl", None, &letters);
        let want = told(reasons("windows/arm64", "x", "xxl", None, None));
        assert_eq!(want.len(), 3);
        assert_eq!(told(reasons_of(&bad)), want);
    }

    #[test]
    fn memory_comes_last_beside_every_other_reason_that_applies() {
        let disks = [D, named("E")];
        let past = |with: &str, most: u32| {
            (
                "unsupported_memory",
                format!(
                    "Memory of 513 GiB is more than any size has{with}: the most is {most} GiB, at size 4xl."
                ),
            )
        };
        let req = asked("windows/arm64", "x", "xxl", Some(513), &disks);
        let mut want = told(reasons("windows/arm64", "x", "xxl", None, None));
        assert_eq!(want.len(), 3);
        want.push(past("", 512));
        assert_eq!(told(reasons_of(&req)), want);
        // Beside a GPU that the platform and the size have not.
        let req = PlaceRequest {
            gpu: Some("l4"),
            ..asked("linux/arm64", "agent-linux", "s", Some(513), &disks)
        };
        let got = told(reasons_of(&req));
        assert_eq!(got.len(), 3);
        assert_eq!(got[2..], [past(" with GPU 'l4'", 256)]);
        // A lease with both has no reason here when its memory can be served.
        for (platform, size, gpu) in [
            ("linux/arm64", "l", None),
            ("windows/amd64", "xl", None),
            ("windows/amd64", "xl", Some("l4")),
        ] {
            let req = PlaceRequest {
                disks: &disks,
                ..with_memory(platform, size, gpu, 64)
            };
            assert!(reasons_of(&req).is_empty(), "{platform}");
        }
        // And disks beside a class.
        let req = PlaceRequest {
            class: Some("c"),
            ..asked("windows/amd64", "agent-windows", "xl", None, &disks)
        };
        assert_eq!(told(reasons_of(&req)), [class_c_size("xl")]);
    }

    #[test]
    fn each_platform_has_its_login_user() {
        assert_eq!(login_user("linux/arm64"), "ubuntu");
        assert_eq!(login_user("linux/amd64"), "ubuntu");
        assert_eq!(login_user("windows/amd64"), "agent");
    }
}
