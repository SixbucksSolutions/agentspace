//! The map from a size to an instance type on each platform, and what follows from it
//! (docs/driver.md, "Sizes and instance types"; docs/decisions.md, D65, D67, D71, D94, D131, D193),
//! and from v1.15 the types a lease that asks for a GPU or for a class gets, and the sizes every
//! Windows host takes (D206 G4, G4b, G4c, G4d, G5).
//!
//! RFC 2119 keywords, and the capitals are load-bearing.
//!
//! - **The map MUST live in this module alone.** Every other part of agentspace that needs it MUST
//!   call [`SIZES`], [`instance_type_for`], [`meets`], [`resize_target`] or, from v0.12, their
//!   platform's forms, [`instance_type_on`], [`meets_on`] and [`resize_target_keyed`], never
//!   restate the table. A caller that needs the families a platform's types belong to calls
//!   [`latest_families_on`] or [`is_latest_family_on`] (D138, O2). One that needs a GPU type calls
//!   [`gpu_type_on`], [`gpu_ladder_on`] or [`gpu_of_type`], and one that needs a class's types
//!   [`class_type_on`] or [`class_ladder_on`]. One that asks whether a type is the map's at all calls
//!   [`is_mapped_on`], and one that lists every type of a platform [`types_on`]. The sizes a
//!   platform, a class or a GPU model takes are [`sizes_on`]'s, [`class_sizes_on`]'s and
//!   [`gpu_sizes_on`]'s. A host's GPU setup asks [`gpu_of_family_on`], since a host of a type the map
//!   does not hold still has its GPU.
//! - **The GPU types MUST be a table of their own, never a column** (D206 G4): no GPU family is a
//!   family of a plain host, no plain lease sets a GPU type, and a platform but `windows/amd64` has
//!   none, so a GPU type recorded for a Linux host is one the map does not hold.
//! - **The types of a class other than the platform's own MUST be a table of their own too, never a
//!   column** (D206 G4c): `windows/amd64` alone has one, class `c`'s, and class `m` is that platform's
//!   column itself. A type there has its size's vCPUs and its own memory, which is less than its
//!   size's floor.
//! - **A host MUST meet a lease that asks for no GPU only when it has at least the vCPUs and at least
//!   the memory of the type that lease asks for** (D206 G4c), never by its size alone: a `c8a.8xlarge`
//!   and an `m8a.8xlarge` are both `2xl`.
//! - **A judgment that has a lease's record or request MUST take its GPU and its class too**, by
//!   [`lease_type_on`] and [`meets_lease_on`]. [`instance_type_on`] and [`meets_on`] judge a lease
//!   that asks for neither.
//! - **A size, a platform and an instance type MUST be compared exactly, with their case**
//!   (driver.md, pins P17 and P33): the driver is only ever given normalized values, and a type
//!   comes only from the host registry.
//! - **A type MUST be judged only against its host's own platform's column** (pin P28): a type
//!   that only another column holds meets no size.
//! - **A column MAY have no type for a size** (D131). Such a size has no type on that platform, no
//!   type meets it there, and it never sets that host's type.
//! - **Every type on `windows/amd64`, a GPU one included, MUST have at least 16 vCPUs and 64 GiB of
//!   memory** (D206 E1, G4b), so that platform has no type for `xs`, `s`, `m` or `l`, with a GPU or without. A
//!   smaller type recorded for a Windows host is one the map does not hold.
//! - **Every type in a column MUST be the cheapest latest-generation C, M or R type that meets its
//!   size's floors, and MUST NOT be T class** (D131; AGENTS.md, "Sizing a host before it runs
//!   agents"). This module's tests prove it from a table of each candidate type's vCPUs, memory
//!   and price. **A GPU type MUST meet its size's floors too**, which they prove from a table of
//!   those types' vCPUs and memory, and a class's type MUST have what its row says.
//! - **The four items before v0.12 MUST keep their names and mean `linux/arm64`** (D101). `SIZES`
//!   is `[&str; 7]` from v1.15, `xs` first (D131) and `4xl` last (D206 G4d).
//! - **A function MUST NOT panic on any input.**

use agentspace_hosts::{HostKey, LINUX_ARM64};
use agentspace_state::{Record, parse_time};

use crate::NAME;

/// The sizes the driver supports, smallest first. A size's place is its index in it. `xs` is a
/// resident lease's size, on `linux/arm64` and `linux/amd64` only (D131). `4xl` is the largest on every
/// platform, and like `2xl` it is asked by name alone: no plan gives it (D206 G4d).
pub const SIZES: [&str; 7] = ["xs", "s", "m", "l", "xl", "2xl", "4xl"];

/// What each size asks for at the least, in [`SIZES`]'s order: vCPUs, then GiB of memory
/// (lease-api.md, Size). Every type of a column has just this, and a GPU type at least this.
const FLOORS: [(u32, u32); 7] = [
    (2, 4),
    (2, 8),
    (4, 16),
    (8, 32),
    (16, 64),
    (32, 128),
    (64, 256),
];

/// One platform's column: its type for each size, in [`SIZES`]'s order, or `None` where the
/// platform takes no lease of that size.
type Column = [Option<&'static str>; 7];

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
            Some("m9g.16xlarge"),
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
            Some("m8a.16xlarge"),
        ],
    ),
    (
        "windows/amd64",
        [
            None,
            None,
            None,
            None,
            Some("m8a.4xlarge"),
            Some("m8a.8xlarge"),
            Some("m8a.16xlarge"),
        ],
    ),
];

/// The one platform a lease that asks for a GPU is placed on (D206 G3).
pub(crate) const GPU_PLATFORM: &str = "windows/amd64";

/// The GPU models a lease can ask for, as its record holds them (D206 G1).
pub const GPUS: [&str; 2] = ["l4", "l40s"];

/// The GPU table: each model's type for each size on [`GPU_PLATFORM`], in [`GPUS`]'s order (D206
/// G4). The one place it is written. It MUST NOT become a column of [`COLUMNS`].
const GPU_TYPES: [(&str, Column); 2] = [
    (
        GPUS[0],
        [
            None,
            None,
            None,
            None,
            Some("g6.4xlarge"),
            Some("g6.8xlarge"),
            Some("g6.16xlarge"),
        ],
    ),
    (
        GPUS[1],
        [
            None,
            None,
            None,
            None,
            Some("g6e.4xlarge"),
            Some("g6e.8xlarge"),
            Some("g6e.16xlarge"),
        ],
    ),
];

/// The one platform a lease that asks for a class is placed on (D206 G4c).
pub(crate) const CLASS_PLATFORM: &str = "windows/amd64";

/// The classes a lease can ask for, as its record holds them (D206 G4c). `m` is the platform's column,
/// and every other one has its types in the class table.
pub const CLASSES: [&str; 2] = ["c", "m"];

/// One class's types: for each size, in [`SIZES`]'s order, its type and that type's GiB of memory, or
/// `None` where the class has none. The type's vCPUs are its size's.
type ClassTypes = [Option<(&'static str, u32)>; 7];

/// The class table: the types on [`CLASS_PLATFORM`] of each class but the platform's own (D206 G4c).
/// The one place it is written. It MUST NOT become a column of [`COLUMNS`]. Class `c` starts at `2xl`,
/// since a C type of a smaller size has under 64 GiB (D206 G4b).
const CLASS_TYPES: [(&str, ClassTypes); 1] = [(
    CLASSES[0],
    [
        None,
        None,
        None,
        None,
        None,
        Some(("c8a.8xlarge", 64)),
        Some(("c8a.16xlarge", 128)),
    ],
)];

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

/// The place of `instance_type` in `types`, compared exactly.
fn place_in(types: &Column, instance_type: &str) -> Option<usize> {
    types.iter().position(|t| *t == Some(instance_type))
}

/// The types of the model `gpu` on `platform`, both compared exactly, or `None` for a platform that
/// has no GPU type or a model that is not one of [`GPUS`].
fn gpu_types(platform: &str, gpu: &str) -> Option<&'static Column> {
    GPU_TYPES
        .iter()
        .find(|(model, _)| platform == GPU_PLATFORM && *model == gpu)
        .map(|(_, types)| types)
}

/// The types of `class` on `platform` in [`CLASS_TYPES`], both compared exactly, or `None` for a
/// platform but [`CLASS_PLATFORM`], for class `m` and for text that is not a class.
fn class_types(platform: &str, class: &str) -> Option<&'static ClassTypes> {
    CLASS_TYPES
        .iter()
        .find(|(c, _)| platform == CLASS_PLATFORM && *c == class)
        .map(|(_, types)| types)
}

/// The place of `instance_type` on `platform` in the class table, compared exactly, and its GiB.
fn class_place(platform: &str, instance_type: &str) -> Option<(usize, u32)> {
    CLASSES
        .iter()
        .filter_map(|class| class_types(platform, class))
        .find_map(|types| {
            types.iter().enumerate().find_map(|(place, held)| {
                held.filter(|(t, _)| *t == instance_type)
                    .map(|(_, gib)| (place, gib))
            })
        })
}

/// The place of `instance_type` on `platform`, compared exactly, in its column, in the class table or
/// in either model's types there: the place of its size.
fn type_place(platform: &str, instance_type: &str) -> Option<usize> {
    let gpus = GPUS.iter().filter_map(|gpu| gpu_types(platform, gpu));
    column(platform)
        .into_iter()
        .chain(gpus)
        .find_map(|types| place_in(types, instance_type))
        .or_else(|| class_place(platform, instance_type).map(|(place, _)| place))
}

/// The vCPUs and the GiB of memory a host of `instance_type` on `platform` has at the least, or `None`
/// for a type the map does not hold there: its size's floors, with a class type's own memory. A `g6e`
/// has more memory than this, and never enough to meet a lease its vCPUs do not.
fn holds(platform: &str, instance_type: &str) -> Option<(u32, u32)> {
    let (vcpus, gib) = *FLOORS.get(type_place(platform, instance_type)?)?;
    let own = class_place(platform, instance_type).map(|(_, gib)| gib);
    Some((vcpus, own.unwrap_or(gib)))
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
/// `instance_type_on("windows/amd64", "xl")` is `m8a.4xlarge`, `instance_type_on("windows/arm64",
/// "xl")` is `None`, and `instance_type_on("windows/amd64", "l")` is `None` (D206 G4b).
pub fn instance_type_on(platform: &str, size: &str) -> Option<&'static str> {
    column(platform)?[size_place(size)?]
}

/// The sizes a lease that asks for no GPU takes on `platform`, compared exactly, smallest first: those
/// [`instance_type_on`] has a type for. None on a platform the table has no column for.
pub fn sizes_on(platform: &str) -> Vec<&'static str> {
    SIZES
        .into_iter()
        .filter(|size| instance_type_on(platform, size).is_some())
        .collect()
}

/// Whether a `linux/arm64` host of `instance_type` meets a lease of `size`: it is
/// [`meets_on`]`("linux/arm64", instance_type, size)`. A type the map does not hold in that column,
/// the empty text among them, meets no size, and no type meets a size outside [`SIZES`].
pub fn meets(instance_type: &str, size: &str) -> bool {
    meets_on(LINUX_ARM64, instance_type, size)
}

/// The model of the GPU a host of `instance_type` on `platform` has, `l4` or `l40s`, compared
/// exactly, or `None` for a type that is not in the GPU table there: every plain type, and every type
/// on a platform but `windows/amd64` (D206 G4).
pub fn gpu_of_type(platform: &str, instance_type: &str) -> Option<&'static str> {
    GPUS.into_iter().find(|gpu| {
        gpu_types(platform, gpu).is_some_and(|types| place_in(types, instance_type).is_some())
    })
}

/// The model of the GPU that a host of `instance_type` on `platform` has by its type's family, the part
/// before the dot compared exactly: `l4` for `g6` and `l40s` for `g6e`, of any size, one the map does
/// not hold included, and `None` for every other type and platform. **It is for a host's GPU setup
/// alone** (D206 G4b; #0573): what a host MAY meet is [`gpu_of_type`]'s and [`meets_lease_on`]'s, which
/// go by the map.
pub fn gpu_of_family_on(platform: &str, instance_type: &str) -> Option<&'static str> {
    let (family, _) = instance_type.split_once('.')?;
    GPUS.into_iter().find(|gpu| {
        gpu_ladder_on(platform, gpu)
            .iter()
            .any(|held| held.split_once('.').is_some_and(|(of, _)| of == family))
    })
}

/// The instance type of a lease of `size` that asks for the GPU `gpu` on `platform`, each compared
/// exactly (D206 G4, G4b), or `None` where there is none: on a platform but `windows/amd64`, at any
/// size under `xl`, for a size outside [`SIZES`] and for a model outside [`GPUS`].
pub fn gpu_type_on(platform: &str, gpu: &str, size: &str) -> Option<&'static str> {
    gpu_types(platform, gpu)?[size_place(size)?]
}

/// The sizes a lease that asks for the GPU `gpu` takes on `platform`, both compared exactly, smallest
/// first: those [`gpu_type_on`] has a type for.
pub fn gpu_sizes_on(platform: &str, gpu: &str) -> Vec<&'static str> {
    SIZES
        .into_iter()
        .filter(|size| gpu_type_on(platform, gpu, size).is_some())
        .collect()
}

/// The types of the model `gpu` on `platform`, smallest first; none where [`gpu_type_on`] has none.
pub fn gpu_ladder_on(platform: &str, gpu: &str) -> Vec<&'static str> {
    gpu_types(platform, gpu)
        .into_iter()
        .flatten()
        .copied()
        .flatten()
        .collect()
}

/// The instance type of a lease of `size` that asks for `class` on `platform`, each compared exactly
/// (D206 G4c), or `None` where there is none. Class `m`'s is [`instance_type_on`]'s, and any other's is
/// the class table's, which has none on a platform but `windows/amd64`.
pub fn class_type_on(platform: &str, class: &str, size: &str) -> Option<&'static str> {
    if class == CLASSES[1] {
        return instance_type_on(platform, size);
    }
    class_types(platform, class)?[size_place(size)?].map(|(instance_type, _)| instance_type)
}

/// The sizes a lease that asks for `class` takes on `platform`, both compared exactly, smallest first:
/// those [`class_type_on`] has a type for.
pub fn class_sizes_on(platform: &str, class: &str) -> Vec<&'static str> {
    SIZES
        .into_iter()
        .filter(|size| class_type_on(platform, class, size).is_some())
        .collect()
}

/// The types of the class table on `platform`, in [`CLASSES`]'s order and then smallest first; none on
/// a platform but `windows/amd64`. The types of class `m` are the column's, and are not among them.
pub fn class_ladder_on(platform: &str) -> Vec<&'static str> {
    CLASSES
        .iter()
        .filter_map(|class| class_types(platform, class))
        .flatten()
        .flatten()
        .map(|(instance_type, _)| *instance_type)
        .collect()
}

/// The instance type a lease of `size` asks for on `platform`: [`gpu_type_on`]'s when it asks for
/// the GPU `gpu`, else [`class_type_on`]'s when it asks for `class`, else [`instance_type_on`]'s.
/// `None` for a lease that no run could place.
pub fn lease_type_on(
    platform: &str,
    size: &str,
    gpu: Option<&str>,
    class: Option<&str>,
) -> Option<&'static str> {
    match (gpu, class) {
        (Some(gpu), _) => gpu_type_on(platform, gpu, size),
        (None, Some(class)) => class_type_on(platform, class, size),
        (None, None) => instance_type_on(platform, size),
    }
}

/// The size whose type on `platform` is `instance_type`, a plain one, a class's or a GPU one, compared
/// exactly; `None` for a type the map does not hold there. So on `windows/amd64` `g6.4xlarge` is `xl`,
/// and `c8a.8xlarge` is `2xl`.
pub(crate) fn size_of_type(platform: &str, instance_type: &str) -> Option<&'static str> {
    type_place(platform, instance_type).map(|place| SIZES[place])
}

/// Whether a host of `instance_type` on `platform`, one the map holds there, is of a smaller size than
/// `size`, both compared exactly. Such a host has fewer vCPUs than `size` asks, or on Linux, for `xs`
/// beside `s`, less memory. False when either has no place.
pub(crate) fn is_smaller_on(platform: &str, instance_type: &str, size: &str) -> bool {
    matches!(
        (type_place(platform, instance_type), size_place(size)),
        (Some(have), Some(want)) if have < want
    )
}

/// Whether a host of `instance_type` on `platform` meets a lease of `size` that asks for `gpu`, for
/// `class`, or for neither (D206 G4c, G5).
///
/// - **A lease that asks for no GPU** is met by a type the map holds there that has at least the vCPUs
///   and at least the memory of the type the lease asks for ([`lease_type_on`]), a GPU type included.
///   So a `c8a.8xlarge` meets an `xl` and not a plain `2xl`, and a `c8a.16xlarge` a plain `2xl` and
///   not a plain `4xl`.
/// - **A lease that asks for a GPU** is met only by a type of its own model whose size is at or after
///   its own.
pub fn meets_lease_on(
    platform: &str,
    instance_type: &str,
    size: &str,
    gpu: Option<&str>,
    class: Option<&str>,
) -> bool {
    let Some(gpu) = gpu else {
        let want = lease_type_on(platform, size, None, class).and_then(|t| holds(platform, t));
        return match (holds(platform, instance_type), want) {
            (Some((vcpus, gib)), Some((want_vcpus, want_gib))) => {
                vcpus >= want_vcpus && gib >= want_gib
            }
            _ => false,
        };
    };
    let want = gpu_type_on(platform, gpu, size).and(size_place(size));
    let have = gpu_types(platform, gpu).and_then(|types| place_in(types, instance_type));
    matches!((have, want), (Some(have), Some(want)) if have >= want)
}

/// driver.md's `meets_on(<platform>, <instance type>, <size>)`: [`meets_lease_on`] for a lease that
/// asks for no GPU and no class. True only when the platform has a column, the type is one the map
/// holds there, the size is in [`SIZES`] with a type in that column, and the type has at least that
/// type's vCPUs and memory, which on a Linux platform is the same as its size being at or after the
/// size asked. **On `windows/amd64` a GPU type meets a plain lease up to its own size** (D206 G5). A
/// type that only another platform holds meets no size, and no type meets a size under `xl` on
/// `windows/amd64` (D206 G4b), so a Windows host of a smaller type meets no lease.
pub fn meets_on(platform: &str, instance_type: &str, size: &str) -> bool {
    meets_lease_on(platform, instance_type, size, None, None)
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

/// Whether the map holds `instance_type` for a host on `platform`, in its column or, from v1.15 on
/// `windows/amd64`, in the class table or the GPU table (D206 G4, G4c): a type it does not hold meets
/// no size (D67; pins P14 and P28).
pub fn is_mapped_on(platform: &str, instance_type: &str) -> bool {
    type_place(platform, instance_type).is_some()
}

/// Every type the map holds for a host on `platform`, each once: its column's, smallest first, then
/// the class table's ([`class_ladder_on`]), then each GPU model's there, in [`GPUS`]'s order. They are the
/// types [`is_mapped_on`] answers for, and
/// none on a platform the table has no column for.
pub fn types_on(platform: &str) -> Vec<&'static str> {
    let plain = column(platform).into_iter().flatten().copied().flatten();
    let gpus = GPUS
        .into_iter()
        .flat_map(|gpu| gpu_ladder_on(platform, gpu));
    let mut types = Vec::new();
    for instance_type in plain.chain(class_ladder_on(platform)).chain(gpus) {
        if !types.contains(&instance_type) {
            types.push(instance_type);
        }
    }
    types
}

/// The instance type a resizing run gives `project`'s `linux/arm64` host: it is
/// [`resize_target_keyed`] of `HostKey::linux_arm64(project)`, so from v0.12 it also passes over a
/// record whose `platform` is not `linux/arm64`. `None` when there is no such record.
pub fn resize_target(leases: &[Record], project: &str) -> Option<&'static str> {
    resize_target_keyed(leases, &HostKey::linux_arm64(project))
}

/// driver.md's `resize_target_on(<leases>, <project>, <platform>)`, for the host `key`: the type a
/// run gives it, from the records stored `pending`, whose `project` and `platform` equal the key's,
/// compared exactly, placed by this driver, and that have a type there ([`lease_type_on`]); `None`
/// when there is none. **It counts the project's leases on that platform alone** (D91).
///
/// - **When none of them asks for a GPU**, it is a type of the largest size among them, so a GPU host
///   becomes a plain one: the type a class lease of that size asks for, when that type meets every one
///   of them ([`meets_lease_on`]), and otherwise the one in the platform's column (D206 G4c). So class
///   `c` at `2xl` beside a plain `2xl` gives the column's, class `c` at `4xl` beside one gives the
///   class's, and plain leases alone never give a class's.
/// - **When one does** (D206 G5), it is the type of the oldest GPU lease's model, by `created_at`
///   and then the file's order, at the largest size among the leases with no GPU, a class or none, and
///   those of that model. A lease of the other model sets no size.
///
/// It reads no member of a record but `state`, `project`, `platform`, `driver`, `size`, `gpu`,
/// `class` and, of a GPU lease, `created_at`.
pub fn resize_target_keyed(leases: &[Record], key: &HostKey) -> Option<&'static str> {
    let platform = key.platform.as_str();
    let waiting = || {
        leases.iter().filter(|r| {
            is_runs(r, key)
                && lease_type_on(platform, &r.size, r.gpu.as_deref(), r.class.as_deref()).is_some()
        })
    };
    // `min_by_key` keeps the first of equals, so a tie goes to the file's order.
    let model = waiting()
        .filter(|r| r.gpu.is_some())
        .min_by_key(|r| age_key(r))
        .and_then(|r| r.gpu.as_deref());
    let largest = waiting()
        .filter(|r| r.gpu.is_none() || r.gpu.as_deref() == model)
        .filter_map(|r| size_place(&r.size))
        .max()?;
    let size = SIZES[largest];
    if model.is_some() {
        return lease_type_on(platform, size, model, None);
    }
    // The smaller type of a class only when no waiting lease would be left without a host by it.
    waiting()
        .filter(|r| r.size == size)
        .filter_map(|r| class_type_on(platform, r.class.as_deref()?, size))
        .find(|t| waiting().all(|r| meets_lease_on(platform, t, &r.size, None, r.class.as_deref())))
        .or_else(|| instance_type_on(platform, size))
}

/// What orders records oldest first: `created_at` as a time, and one that is not a time last.
fn age_key(record: &Record) -> (bool, i64) {
    match parse_time(&record.created_at) {
        Some(at) => (false, at),
        None => (true, 0),
    }
}

/// Whether `record` is a `pending` lease a run for the host `key` would place, its size, its GPU and its
/// class aside: stored `pending`, of the key's project and platform, compared exactly, placed by this driver
/// (driver.md, "On a `ready` host", the fourth bullet; pins P2, P18 and P20; D91).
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
    const FLOORS: [(&str, u32, u32); 7] = [
        ("xs", 2, 4),
        ("s", 2, 8),
        ("m", 4, 16),
        ("l", 8, 32),
        ("xl", 16, 64),
        ("2xl", 32, 128),
        ("4xl", 64, 256),
    ];

    /// The spec table: every latest-generation C, M and R type from `large` to `8xlarge`, and each
    /// family's `16xlarge` (a `12xlarge` has 48 vCPUs and is never the cheapest of a size), the
    /// candidates for a size's floors, with its vCPUs, its GiB and its us-east-2 on-demand price in
    /// hundred-thousandths of a dollar an hour, on Linux and on Windows (none for an arm64 type).
    /// The latest generations in us-east-2 are Graviton's 9th and AMD's 8th (the keeper's Pricing
    /// API read of 2026-12-01). Prices read: `m9g` (D65), `m8a` (D92, Q20), `c9g.large`,
    /// `c8a.large`, `r8a.large` to `r8a.2xlarge` and `r9g.2xlarge` (the keeper's read, D131), and
    /// every family's `8xlarge`: on Linux all six, on Windows `m8a`'s alone (the keeper's read of
    /// 2026-12-24, on demand, shared tenancy; D193). Every other price is derived from its family's
    /// read one by AWS's in-family rule, each step up twice the price, and is marked so.
    /// So every `16xlarge` price here is twice its `8xlarge`'s, and not one that AWS gave.
    const SPECS: [(&str, u32, u32, u32, Option<u32>); 36] = [
        // Graviton, 9th generation: c 2 GiB a vCPU, m 4, r 8.
        ("c9g.large", 2, 4, 8_660, None),
        ("c9g.xlarge", 4, 8, 17_320, None),    // Derived.
        ("c9g.2xlarge", 8, 16, 34_640, None),  // Derived.
        ("c9g.4xlarge", 16, 32, 69_280, None), // Derived.
        ("c9g.8xlarge", 32, 64, 138_624, None),
        ("c9g.16xlarge", 64, 128, 277_248, None), // Derived.
        ("m9g.large", 2, 8, 9_780, None),
        ("m9g.xlarge", 4, 16, 19_570, None),
        ("m9g.2xlarge", 8, 32, 39_140, None),
        ("m9g.4xlarge", 16, 64, 78_270, None),
        ("m9g.8xlarge", 32, 128, 156_544, None),
        ("m9g.16xlarge", 64, 256, 313_088, None), // Derived.
        ("r9g.large", 2, 16, 12_842, None),       // Derived.
        ("r9g.xlarge", 4, 32, 25_684, None),      // Derived.
        ("r9g.2xlarge", 8, 64, 51_368, None),
        ("r9g.4xlarge", 16, 128, 102_736, None), // Derived.
        ("r9g.8xlarge", 32, 256, 205_472, None),
        ("r9g.16xlarge", 64, 512, 410_944, None), // Derived.
        // AMD, 8th generation.
        ("c8a.large", 2, 4, 10_777, Some(19_977)),
        ("c8a.xlarge", 4, 8, 21_554, Some(39_954)), // Derived.
        ("c8a.2xlarge", 8, 16, 43_108, Some(79_908)), // Derived.
        ("c8a.4xlarge", 16, 32, 86_216, Some(159_816)), // Derived.
        ("c8a.8xlarge", 32, 64, 172_432, Some(319_632)), // Windows derived.
        ("c8a.16xlarge", 64, 128, 344_864, Some(639_264)), // Derived.
        ("m8a.large", 2, 8, 12_170, Some(21_370)),
        ("m8a.xlarge", 4, 16, 24_340, Some(42_740)),
        ("m8a.2xlarge", 8, 32, 48_690, Some(85_490)),
        ("m8a.4xlarge", 16, 64, 97_380, Some(170_980)),
        ("m8a.8xlarge", 32, 128, 194_752, Some(341_952)),
        ("m8a.16xlarge", 64, 256, 389_504, Some(683_904)), // Derived.
        ("r8a.large", 2, 16, 15_976, Some(25_176)),
        ("r8a.xlarge", 4, 32, 31_952, Some(50_352)),
        ("r8a.2xlarge", 8, 64, 63_904, Some(100_704)),
        ("r8a.4xlarge", 16, 128, 127_808, Some(201_408)), // Derived.
        ("r8a.8xlarge", 32, 256, 255_616, Some(402_816)), // Windows derived.
        ("r8a.16xlarge", 64, 512, 511_232, Some(805_632)), // Derived.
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
            class: None,
            label: None,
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
        assert_eq!(SIZES, ["xs", "s", "m", "l", "xl", "2xl", "4xl"]);
        assert_eq!(instance_type_for("xs"), Some("c9g.large"));
        assert_eq!(instance_type_for("s"), Some("m9g.large"));
        assert_eq!(instance_type_for("m"), Some("m9g.xlarge"));
        assert_eq!(instance_type_for("l"), Some("m9g.2xlarge"));
        assert_eq!(instance_type_for("xl"), Some("m9g.4xlarge"));
        assert_eq!(instance_type_for("2xl"), Some("m9g.8xlarge"));
        assert_eq!(instance_type_for("4xl"), Some("m9g.16xlarge"));
        for odd in [
            "XL", " m", "xxl", "", "XS", " xs", "3xl", "8xl", "4XL", " 4xl",
        ] {
            assert_eq!(instance_type_for(odd), None, "{odd:?}");
        }
    }

    #[test]
    fn the_sizes_are_xs_first_then_the_floors_order() {
        let names: Vec<&str> = FLOORS.iter().map(|(n, ..)| *n).collect();
        assert_eq!(names, SIZES);
        assert_eq!(super::FLOORS, FLOORS.map(|(_, vcpus, gib)| (vcpus, gib)));
    }

    #[test]
    fn linux_amd64_takes_the_m8a_ladder_from_s_and_windows_amd64_its_end_from_xl() {
        let ladder = |platform: &str| SIZES.map(|s| instance_type_on(platform, s));
        assert_eq!(
            ladder("linux/amd64"),
            [
                Some("c8a.large"),
                Some("m8a.large"),
                Some("m8a.xlarge"),
                Some("m8a.2xlarge"),
                Some("m8a.4xlarge"),
                Some("m8a.8xlarge"),
                Some("m8a.16xlarge")
            ]
        );
        assert_eq!(
            ladder("windows/amd64"),
            [
                None,
                None,
                None,
                None,
                Some("m8a.4xlarge"),
                Some("m8a.8xlarge"),
                Some("m8a.16xlarge")
            ]
        );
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

    /// The sizes `windows/amd64` takes no lease of, with a GPU or without (D206 G4b).
    const UNDER_XL: [&str; 4] = ["xs", "s", "m", "l"];

    /// Types with under 64 GiB of memory, or left out so that one rule holds for every Windows host
    /// (`g6e.2xlarge`, which has 64), which a Windows host made before D206 G4b can still have.
    const NO_LONGER_MAPPED: [&str; 7] = [
        "m8a.large",
        "m8a.xlarge",
        "m8a.2xlarge",
        "g6.xlarge",
        "g6.2xlarge",
        "g6e.xlarge",
        "g6e.2xlarge",
    ];

    #[test]
    fn no_size_under_xl_has_a_type_on_windows_amd64_and_no_type_meets_one() {
        for size in UNDER_XL {
            assert_eq!(instance_type_on("windows/amd64", size), None, "{size}");
            for gpu in GPUS {
                assert_eq!(gpu_type_on("windows/amd64", gpu, size), None, "{size}");
            }
            for ty in types_on("windows/amd64")
                .into_iter()
                .chain(NO_LONGER_MAPPED)
                .chain(["c8a.large"])
            {
                for gpu in [None, Some("l4"), Some("l40s")] {
                    assert!(
                        !meets_lease_on("windows/amd64", ty, size, gpu, None),
                        "{ty} {size} {gpu:?}"
                    );
                }
            }
        }
    }

    #[test]
    fn a_pending_lease_under_xl_on_windows_amd64_sets_no_type() {
        // One stored before D206 G4b, or by a hand edit: it never sets the host's type, and one at a
        // size the platform takes still does.
        let key = HostKey::new("p", "windows/amd64");
        for size in UNDER_XL {
            let small = on("windows/amd64", "pending", "p", Some(NAME), size);
            assert_eq!(
                resize_target_keyed(std::slice::from_ref(&small), &key),
                None,
                "{size}"
            );
            let both = [small, on("windows/amd64", "pending", "p", Some(NAME), "xl")];
            assert_eq!(
                resize_target_keyed(&both, &key),
                Some("m8a.4xlarge"),
                "{size}"
            );
        }
    }

    #[test]
    fn a_windows_host_of_a_type_no_longer_mapped_meets_no_lease_and_has_no_size_or_gpu() {
        for ty in NO_LONGER_MAPPED {
            assert!(!is_mapped_on("windows/amd64", ty), "{ty}");
            assert_eq!(size_of_type("windows/amd64", ty), None, "{ty}");
            assert_eq!(gpu_of_type("windows/amd64", ty), None, "{ty}");
            for size in SIZES {
                for gpu in [None, Some("l4"), Some("l40s")] {
                    assert!(
                        !meets_lease_on("windows/amd64", ty, size, gpu, None),
                        "{ty} {size} {gpu:?}"
                    );
                }
            }
        }
        // The same types are linux/amd64's as before.
        for ty in &NO_LONGER_MAPPED[..3] {
            assert!(is_mapped_on("linux/amd64", ty), "{ty}");
        }
    }

    /// The least a Windows host has (D206 E1, G4b; #0573, #0593). Every shortfall is named, before the
    /// list of the types is compared. (plants ws1-win-column-keeps-l, wd3-win-size-8-vcpus)
    #[test]
    fn every_type_on_windows_amd64_has_at_least_16_vcpus_and_64_gib_of_memory() {
        let types = types_on("windows/amd64");
        let mut short = Vec::new();
        for ty in &types {
            let (vcpus, gib) = match GPU_SPECS.iter().find(|(t, ..)| t == ty) {
                Some((_, _, _, vcpus, gib)) => (*vcpus, *gib),
                None => spec(ty),
            };
            if vcpus < 16 {
                short.push(format!("{ty} has {vcpus} vCPUs, under 16"));
            }
            if gib < 64 {
                short.push(format!("{ty} has {gib} GiB, under 64"));
            }
        }
        assert!(short.is_empty(), "{short:?}");
        assert_eq!(
            types,
            [
                "m8a.4xlarge",
                "m8a.8xlarge",
                "m8a.16xlarge",
                "c8a.8xlarge",
                "c8a.16xlarge",
                "g6.4xlarge",
                "g6.8xlarge",
                "g6.16xlarge",
                "g6e.4xlarge",
                "g6e.8xlarge",
                "g6e.16xlarge"
            ]
        );
    }

    #[test]
    fn the_sizes_and_the_types_of_a_platform_are_the_tables() {
        assert_eq!(sizes_on("linux/arm64"), SIZES);
        assert_eq!(sizes_on("linux/amd64"), SIZES);
        assert_eq!(sizes_on("windows/amd64"), ["xl", "2xl", "4xl"]);
        for gpu in GPUS {
            assert_eq!(
                gpu_sizes_on("windows/amd64", gpu),
                ["xl", "2xl", "4xl"],
                "{gpu}"
            );
            assert!(gpu_sizes_on("linux/amd64", gpu).is_empty(), "{gpu}");
        }
        assert!(gpu_sizes_on("windows/amd64", "a10g").is_empty());
        assert_eq!(types_on("linux/arm64").len(), 7);
        assert_eq!(types_on("linux/amd64").len(), 7);
        for platform in ["windows/arm64", "Windows/amd64", ""] {
            assert!(sizes_on(platform).is_empty(), "{platform:?}");
            assert!(types_on(platform).is_empty(), "{platform:?}");
        }
        for platform in ["linux/arm64", "linux/amd64", "windows/amd64"] {
            for ty in types_on(platform) {
                assert!(is_mapped_on(platform, ty), "{platform} {ty}");
            }
        }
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
        for size in ["s", "m", "l", "xl", "2xl", "4xl"] {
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
        assert!(!meets("m9g.24xlarge", "s"));
        assert!(!meets("", "s"));
        assert!(!meets("M9G.xlarge", "m"));
        assert!(!meets("m9g.4xlarge", "xxl"));
    }

    #[test]
    fn an_8xlarge_host_meets_every_smaller_size_and_a_4xlarge_one_does_not_meet_2xl() {
        for (platform, have_8x, have_4x, smaller) in [
            ("linux/arm64", "m9g.8xlarge", "m9g.4xlarge", &SIZES[..5]),
            ("linux/amd64", "m8a.8xlarge", "m8a.4xlarge", &SIZES[..5]),
            // windows/amd64 takes no size under xl (D206 G4b).
            ("windows/amd64", "m8a.8xlarge", "m8a.4xlarge", &SIZES[4..5]),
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

    /// `4xl` is each platform's largest size: its type meets every size the platform takes, no other
    /// type of the column meets it, and it is compared exactly as every size is (D206 G4d).
    #[test]
    fn a_16xlarge_host_meets_every_size_and_an_8xlarge_one_does_not_meet_4xl() {
        for (platform, have_16x, have_8x, sizes) in [
            ("linux/arm64", "m9g.16xlarge", "m9g.8xlarge", &SIZES[..]),
            ("linux/amd64", "m8a.16xlarge", "m8a.8xlarge", &SIZES[..]),
            ("windows/amd64", "m8a.16xlarge", "m8a.8xlarge", &SIZES[4..]),
        ] {
            assert_eq!(instance_type_on(platform, "4xl"), Some(have_16x));
            assert_eq!(size_of_type(platform, have_16x), Some("4xl"));
            assert_eq!(sizes_on(platform).last(), Some(&"4xl"), "{platform}");
            for size in sizes {
                assert!(meets_on(platform, have_16x, size), "{platform} {size}");
            }
            assert!(meets_on(platform, have_8x, "2xl"), "{platform}");
            assert!(!meets_on(platform, have_8x, "4xl"), "{platform}");
            for odd in ["4XL", " 4xl", "4 xl", "3xl", "8xl"] {
                assert_eq!(instance_type_on(platform, odd), None, "{platform} {odd:?}");
                assert!(!meets_on(platform, have_16x, odd), "{platform} {odd:?}");
            }
        }
    }

    #[test]
    fn a_pending_4xl_lease_sets_the_16xlarge_type_of_its_platforms_column() {
        for (platform, ty) in [
            ("linux/arm64", "m9g.16xlarge"),
            ("linux/amd64", "m8a.16xlarge"),
            ("windows/amd64", "m8a.16xlarge"),
        ] {
            let key = HostKey::new("p", platform);
            let lease = |size: &str| on(platform, "pending", "p", Some(NAME), size);
            for leases in [
                vec![lease("4xl")],
                vec![lease("2xl"), lease("4xl"), lease("xl")],
                vec![lease("4xl"), lease("2xl")],
            ] {
                assert_eq!(resize_target_keyed(&leases, &key), Some(ty), "{platform}");
            }
        }
    }

    #[test]
    fn meets_on_reads_only_the_host_platforms_column() {
        assert!(meets_on("linux/amd64", "m8a.2xlarge", "m"));
        assert!(!meets_on("linux/amd64", "m9g.2xlarge", "m"));
        assert!(!meets_on("windows/amd64", "m8a.4xlarge", "2xl"));
        assert!(meets_on("linux/amd64", "m8a.2xlarge", "l"));
        assert!(!meets_on("windows/amd64", "m8a.2xlarge", "l"));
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
            "m9g.16xlarge",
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

    // ---- v1.15: the GPU types (D206 G4, G5) ---------------------------------------------------

    const WIN: &str = "windows/amd64";

    /// Each GPU type's model, size, vCPUs and GiB, as driver.md's "Sizes and instance types" gives
    /// them from AWS's specifications (docs/decisions.md, D206).
    const GPU_SPECS: [(&str, &str, &str, u32, u32); 6] = [
        ("g6.4xlarge", "l4", "xl", 16, 64),
        ("g6.8xlarge", "l4", "2xl", 32, 128),
        ("g6.16xlarge", "l4", "4xl", 64, 256),
        ("g6e.4xlarge", "l40s", "xl", 16, 128),
        ("g6e.8xlarge", "l40s", "2xl", 32, 256),
        ("g6e.16xlarge", "l40s", "4xl", 64, 512),
    ];

    /// A `pending` `windows/amd64` lease of `p`, asking for `gpu`, made at `created_at`.
    fn asks(size: &str, gpu: Option<&str>, created_at: &str) -> Record {
        Record {
            gpu: gpu.map(str::to_string),
            created_at: created_at.to_string(),
            ..on(WIN, "pending", "p", Some(NAME), size)
        }
    }

    fn target(leases: &[Record]) -> Option<&'static str> {
        resize_target_keyed(leases, &HostKey::new("p", WIN))
    }

    #[test]
    fn the_gpu_table_is_the_specs_types_and_each_meets_its_sizes_floors() {
        assert_eq!(GPUS, ["l4", "l40s"]);
        assert_eq!(GPU_TYPES.map(|(model, _)| model), GPUS);
        let mut held = Vec::new();
        for (model, types) in GPU_TYPES {
            for ((size, want_vcpus, want_gib), ty) in FLOORS.iter().zip(types) {
                let Some(ty) = ty else {
                    assert!(UNDER_XL.contains(size), "{model} {size}");
                    continue;
                };
                let (_, _, _, vcpus, gib) = GPU_SPECS
                    .iter()
                    .find(|(t, m, s, ..)| *t == ty && *m == model && s == size)
                    .unwrap_or_else(|| panic!("{ty} is not {model}'s {size}"));
                assert!(vcpus >= want_vcpus && gib >= want_gib, "{ty}");
                assert_eq!(gpu_type_on(WIN, model, size), Some(ty));
                held.push(ty);
            }
        }
        assert_eq!(held, GPU_SPECS.map(|(t, ..)| t));
        assert_eq!(
            gpu_ladder_on(WIN, "l4"),
            ["g6.4xlarge", "g6.8xlarge", "g6.16xlarge"]
        );
        assert_eq!(
            gpu_ladder_on(WIN, "l40s"),
            ["g6e.4xlarge", "g6e.8xlarge", "g6e.16xlarge"]
        );
    }

    #[test]
    fn each_gpu_type_names_its_model_and_its_size_on_windows_alone() {
        for (ty, model, size, ..) in GPU_SPECS {
            assert_eq!(gpu_of_type(WIN, ty), Some(model), "{ty}");
            assert_eq!(size_of_type(WIN, ty), Some(size), "{ty}");
            assert!(is_mapped_on(WIN, ty), "{ty}");
            for other in ["linux/arm64", "linux/amd64", "windows/arm64", ""] {
                assert_eq!(gpu_of_type(other, ty), None, "{other} {ty}");
                assert!(!is_mapped_on(other, ty), "{other} {ty}");
                assert_eq!(gpu_type_on(other, model, size), None, "{other} {ty}");
                assert!(gpu_ladder_on(other, model).is_empty(), "{other}");
                for s in SIZES {
                    assert!(!meets_on(other, ty, s), "{other} {ty} {s}");
                }
            }
        }
        for not in [
            "m8a.4xlarge",
            "g6.large",
            "g6.12xlarge",
            "g5.4xlarge",
            "G6.4xlarge",
            "g6",
            "",
        ] {
            assert_eq!(gpu_of_type(WIN, not), None, "{not:?}");
        }
        // By its family a type of any size has its GPU, the map's or not (D206 G4b; W16).
        for (family, model) in [("g6", "l4"), ("g6e", "l40s")] {
            for size in ["xlarge", "2xlarge", "4xlarge", "8xlarge", "12xlarge"] {
                let ty = format!("{family}.{size}");
                assert_eq!(gpu_of_family_on(WIN, &ty), Some(model), "{ty}");
                for other in ["linux/arm64", "linux/amd64", "windows/arm64", ""] {
                    assert_eq!(gpu_of_family_on(other, &ty), None, "{other} {ty}");
                }
            }
        }
        for not in [
            "m8a.4xlarge",
            "g5.4xlarge",
            "g6f.xlarge",
            "gr6.4xlarge",
            "G6.4xlarge",
            "g6",
            "",
        ] {
            assert_eq!(gpu_of_family_on(WIN, not), None, "{not:?}");
        }
        for model in ["L4", "l40", "a10g", ""] {
            assert_eq!(gpu_type_on(WIN, model, "xl"), None, "{model:?}");
            assert_eq!(
                lease_type_on(WIN, "xl", Some(model), None),
                None,
                "{model:?}"
            );
        }
        for size in ["xs", "s", "m", "l", "xxl", "XL", "3xl", "8xl"] {
            assert_eq!(gpu_type_on(WIN, "l4", size), None, "{size}");
        }
        assert_eq!(lease_type_on(WIN, "xl", None, None), Some("m8a.4xlarge"));
        assert_eq!(lease_type_on(WIN, "m", None, None), None);
        assert_eq!(size_of_type(WIN, "m8a.4xlarge"), Some("xl"));
    }

    #[test]
    fn no_gpu_family_is_a_family_of_a_plain_host() {
        for platform in ["linux/arm64", "linux/amd64", WIN] {
            for family in ["g6", "c6", "m6", "r6", "g6e", "c6e", "m6e", "r6e"] {
                assert!(
                    !is_latest_family_on(platform, family),
                    "{platform} {family}"
                );
            }
            for size in SIZES {
                let plain = instance_type_on(platform, size).unwrap_or("");
                assert!(!plain.starts_with('g'), "{platform} {size}");
            }
        }
    }

    #[test]
    fn a_gpu_type_meets_a_plain_lease_up_to_its_size_and_a_gpu_lease_of_its_model_alone() {
        let place = |size: &str| SIZES.iter().position(|s| *s == size).unwrap();
        for (ty, model, have, ..) in GPU_SPECS {
            for want in SIZES {
                // windows/amd64 takes no size under xl, with a GPU or without (D206 G4b).
                let plain = !UNDER_XL.contains(&want) && place(have) >= place(want);
                assert_eq!(meets_on(WIN, ty, want), plain, "{ty} {want}");
                assert_eq!(
                    meets_lease_on(WIN, ty, want, None, None),
                    plain,
                    "{ty} {want}"
                );
                for gpu in GPUS {
                    let met = gpu == model && plain;
                    assert_eq!(
                        meets_lease_on(WIN, ty, want, Some(gpu), None),
                        met,
                        "{ty} {want} {gpu}"
                    );
                    // No plain host meets a lease that asks for a GPU, and no Linux host does.
                    assert!(!meets_lease_on(WIN, "m8a.8xlarge", want, Some(gpu), None));
                    assert!(!meets_lease_on(WIN, "m8a.16xlarge", want, Some(gpu), None));
                    assert!(!meets_lease_on("linux/amd64", ty, want, Some(gpu), None));
                }
            }
        }
        assert!(!meets_lease_on(WIN, "g6.8xlarge", "xl", Some("a10g"), None));
        assert!(!meets_lease_on(WIN, "", "xl", Some("l4"), None));
    }

    #[test]
    fn a_waiting_gpu_lease_sets_its_models_type_at_the_largest_size_it_shares_the_host_with() {
        const T1: &str = "2026-12-26T10:00:00Z";
        const T2: &str = "2026-12-26T11:00:00Z";
        for (leases, want) in [
            // Alone, and beside another of its model.
            (vec![asks("xl", Some("l4"), T1)], "g6.4xlarge"),
            (vec![asks("2xl", Some("l40s"), T1)], "g6e.8xlarge"),
            (
                vec![asks("xl", Some("l4"), T1), asks("2xl", Some("l4"), T2)],
                "g6.8xlarge",
            ),
            // A plain lease sets the size and never takes the GPU off, whichever is older.
            (
                vec![asks("2xl", None, T1), asks("xl", Some("l4"), T2)],
                "g6.8xlarge",
            ),
            (
                vec![asks("xl", None, T1), asks("2xl", Some("l40s"), T2)],
                "g6e.8xlarge",
            ),
            (
                vec![asks("xl", None, T1), asks("xl", Some("l40s"), T2)],
                "g6e.4xlarge",
            ),
            // The oldest one's model, whatever the file's order, and the other's size counts for
            // nothing.
            (
                vec![asks("2xl", Some("l40s"), T2), asks("xl", Some("l4"), T1)],
                "g6.4xlarge",
            ),
            (
                vec![asks("xl", Some("l40s"), T1), asks("2xl", Some("l4"), T2)],
                "g6e.4xlarge",
            ),
            // At `4xl`, asked by the GPU lease or by a plain one beside it (D206 G4d).
            (vec![asks("4xl", Some("l4"), T1)], "g6.16xlarge"),
            (vec![asks("4xl", Some("l40s"), T1)], "g6e.16xlarge"),
            (
                vec![asks("4xl", None, T1), asks("xl", Some("l4"), T2)],
                "g6.16xlarge",
            ),
            (
                vec![asks("2xl", Some("l40s"), T1), asks("4xl", Some("l4"), T2)],
                "g6e.8xlarge",
            ),
            // No GPU asked: a plain type, so a GPU host becomes a plain one.
            (vec![asks("2xl", None, T1)], "m8a.8xlarge"),
        ] {
            assert_eq!(target(&leases), Some(want), "{leases:?}");
        }
    }

    #[test]
    fn the_oldest_is_by_time_then_the_files_order_and_a_time_that_is_none_is_last() {
        let first =
            |a: &str, b: &str| target(&[asks("xl", Some("l4"), a), asks("xl", Some("l40s"), b)]);
        let (l4, l40s) = (Some("g6.4xlarge"), Some("g6e.4xlarge"));
        assert_eq!(first("2026-12-26T10:00:00Z", "2026-12-26T10:00:00Z"), l4);
        assert_eq!(first("2026-12-26T10:00:01Z", "2026-12-26T10:00:00Z"), l40s);
        // Not a time: last, though it sorts first as text; two of them keep the file's order.
        assert_eq!(first("0", "2026-12-26T10:00:00Z"), l40s);
        assert_eq!(first("2026-12-26T10:00:00Z", "0"), l4);
        assert_eq!(first("z", "a"), l4);
        // A plain lease older than both chooses no model.
        assert_eq!(
            target(&[
                asks("xl", None, "2026-12-26T01:00:00Z"),
                asks("xl", Some("l40s"), "2026-12-26T02:00:00Z"),
                asks("xl", Some("l4"), "2026-12-26T03:00:00Z"),
            ]),
            l40s
        );
    }

    #[test]
    fn a_gpu_lease_no_run_could_place_sets_no_type_and_no_model() {
        const T1: &str = "2026-12-26T10:00:00Z";
        const T2: &str = "2026-12-26T11:00:00Z";
        for odd in [
            asks("xs", Some("l4"), T1),
            asks("s", Some("l4"), T1),
            asks("m", Some("l4"), T1),
            asks("l", Some("l4"), T1),
            asks("xl", Some("a10g"), T1),
            asks("xxl", Some("l4"), T1),
            Record {
                driver: Some("other".to_string()),
                ..asks("xl", Some("l4"), T1)
            },
            Record {
                state: "ready".to_string(),
                ..asks("xl", Some("l4"), T1)
            },
        ] {
            assert_eq!(target(std::slice::from_ref(&odd)), None, "{odd:?}");
            let beside = [odd.clone(), asks("xl", Some("l40s"), T2)];
            assert_eq!(target(&beside), Some("g6e.4xlarge"), "{odd:?}");
            let plain = [odd.clone(), asks("xl", None, T2)];
            assert_eq!(target(&plain), Some("m8a.4xlarge"), "{odd:?}");
        }
        // On a Linux platform a GPU lease sets nothing, and a plain one beside it its own type.
        for (platform, m) in [("linux/arm64", "m9g.xlarge"), ("linux/amd64", "m8a.xlarge")] {
            let gpu = Record {
                gpu: Some("l4".to_string()),
                ..on(platform, "pending", "p", Some(NAME), "xl")
            };
            let key = HostKey::new("p", platform);
            assert_eq!(resize_target_keyed(std::slice::from_ref(&gpu), &key), None);
            let both = [gpu, on(platform, "pending", "p", Some(NAME), "m")];
            assert_eq!(resize_target_keyed(&both, &key), Some(m), "{platform}");
        }
    }
    // ---- v1.15: the class types (D206 G4c) ----------------------------------------------------

    /// A `pending` `windows/amd64` lease of `p` asking for `class`.
    fn of_class(size: &str, class: Option<&str>) -> Record {
        Record {
            class: class.map(str::to_string),
            ..asks(size, None, "2026-12-26T10:00:00Z")
        }
    }

    #[test]
    fn the_class_table_is_class_c_at_2xl_and_4xl_on_windows_amd64_and_class_m_is_the_column() {
        assert_eq!(CLASSES, ["c", "m"]);
        for (class, want) in [
            (
                "c",
                [
                    None,
                    None,
                    None,
                    None,
                    None,
                    Some("c8a.8xlarge"),
                    Some("c8a.16xlarge"),
                ],
            ),
            (
                "m",
                [
                    None,
                    None,
                    None,
                    None,
                    Some("m8a.4xlarge"),
                    Some("m8a.8xlarge"),
                    Some("m8a.16xlarge"),
                ],
            ),
        ] {
            assert_eq!(SIZES.map(|s| class_type_on(WIN, class, s)), want, "{class}");
            assert_eq!(
                SIZES.map(|s| lease_type_on(WIN, s, None, Some(class))),
                want,
                "{class}"
            );
        }
        assert_eq!(class_sizes_on(WIN, "c"), ["2xl", "4xl"]);
        assert_eq!(class_sizes_on(WIN, "m"), ["xl", "2xl", "4xl"]);
        assert_eq!(class_ladder_on(WIN), ["c8a.8xlarge", "c8a.16xlarge"]);
        for (ty, size) in [("c8a.8xlarge", "2xl"), ("c8a.16xlarge", "4xl")] {
            assert!(is_mapped_on(WIN, ty), "{ty}");
            assert_eq!(size_of_type(WIN, ty), Some(size), "{ty}");
            assert_eq!(gpu_of_type(WIN, ty), None, "{ty}");
            assert_eq!(gpu_of_family_on(WIN, ty), None, "{ty}");
        }
        for not in ["C", "r", "cm", ""] {
            assert_eq!(class_type_on(WIN, not, "2xl"), None, "{not:?}");
            assert!(class_sizes_on(WIN, not).is_empty(), "{not:?}");
        }
        // A C type of a smaller size has under 64 GiB, so no Windows host is one (D206 G4b).
        for ty in [
            "c8a.large",
            "c8a.2xlarge",
            "c8a.4xlarge",
            "c8a.12xlarge",
            "c8a.24xlarge",
            "C8a.8xlarge",
        ] {
            assert!(!is_mapped_on(WIN, ty), "{ty}");
        }
    }

    #[test]
    fn no_platform_but_windows_amd64_has_a_class_type() {
        for platform in ["linux/arm64", "linux/amd64", "windows/arm64", ""] {
            assert!(class_ladder_on(platform).is_empty(), "{platform:?}");
            for ty in ["c8a.8xlarge", "c8a.16xlarge"] {
                assert!(!is_mapped_on(platform, ty), "{platform:?} {ty}");
                for size in SIZES {
                    assert!(!meets_on(platform, ty, size), "{platform:?} {ty}");
                }
            }
            for size in SIZES {
                assert_eq!(class_type_on(platform, "c", size), None, "{platform:?}");
                assert_eq!(
                    lease_type_on(platform, size, None, Some("m")),
                    instance_type_on(platform, size),
                    "{platform:?}"
                );
            }
        }
    }

    /// Each class type has its size's vCPUs and the memory its row says, which is under its size's floor,
    /// and is of its class's family there; and the platform's column has a type at each of its sizes, which
    /// [`resize_target_keyed`] falls back to.
    #[test]
    fn every_class_type_has_its_sizes_vcpus_and_the_memory_its_row_says() {
        let mut rows = 0;
        for (class, types) in CLASS_TYPES {
            for ((size, vcpus, floor), row) in FLOORS.iter().zip(types) {
                let Some((ty, gib)) = row else { continue };
                assert_eq!(spec(ty), (*vcpus, gib), "{class} {size}: {ty}");
                assert!(gib < *floor && gib >= 64, "{class} {size}: {ty}");
                assert!(family(ty).starts_with(class), "{class} {size}: {ty}");
                assert!(is_latest_family_on(WIN, family(ty)), "{ty}");
                assert!(instance_type_on(WIN, size).is_some(), "{class} {size}");
                rows += 1;
            }
        }
        assert_eq!(rows, 2);
    }

    /// A `windows/amd64` type, then the sizes at which it meets a lease that asks for no GPU and no
    /// class or for class `m`, for class `c`, for `l4` and for `l40s`.
    type Meets = (
        &'static str,
        &'static [&'static str],
        &'static [&'static str],
        &'static [&'static str],
        &'static [&'static str],
    );

    /// Which leases each `windows/amd64` type meets, written out by hand (D206 G4c, G4d, G5). A plain
    /// `xl` asks for 16 vCPUs and 64 GiB, `2xl` for 32 and 128 and `4xl` for 64 and 256; class `c`'s
    /// `2xl` for 32 and 64, and its `4xl` for 64 and 128.
    const TRUTH: [Meets; 11] = [
        ("m8a.4xlarge", &["xl"], &[], &[], &[]),
        ("m8a.8xlarge", &["xl", "2xl"], &["2xl"], &[], &[]),
        (
            "m8a.16xlarge",
            &["xl", "2xl", "4xl"],
            &["2xl", "4xl"],
            &[],
            &[],
        ),
        ("c8a.8xlarge", &["xl"], &["2xl"], &[], &[]),
        ("c8a.16xlarge", &["xl", "2xl"], &["2xl", "4xl"], &[], &[]),
        ("g6.4xlarge", &["xl"], &[], &["xl"], &[]),
        ("g6.8xlarge", &["xl", "2xl"], &["2xl"], &["xl", "2xl"], &[]),
        (
            "g6.16xlarge",
            &["xl", "2xl", "4xl"],
            &["2xl", "4xl"],
            &["xl", "2xl", "4xl"],
            &[],
        ),
        ("g6e.4xlarge", &["xl"], &[], &[], &["xl"]),
        ("g6e.8xlarge", &["xl", "2xl"], &["2xl"], &[], &["xl", "2xl"]),
        (
            "g6e.16xlarge",
            &["xl", "2xl", "4xl"],
            &["2xl", "4xl"],
            &[],
            &["xl", "2xl", "4xl"],
        ),
    ];

    #[test]
    fn a_windows_host_meets_a_lease_by_its_vcpus_its_memory_and_its_gpu() {
        assert_eq!(
            TRUTH.map(|(ty, ..)| ty).to_vec(),
            types_on(WIN),
            "The table has a row for every type"
        );
        // A size no table has, among them, is met by nothing.
        let sizes = SIZES.into_iter().chain(["xxl", "3xl", "8xl", "2XL", "4XL"]);
        for size in sizes {
            for (ty, plain, c, l4, l40s) in TRUTH {
                for (gpu, class, met) in [
                    (None, None, plain),
                    (None, Some("m"), plain),
                    (None, Some("c"), c),
                    (Some("l4"), None, l4),
                    (Some("l40s"), None, l40s),
                    (None, Some("r"), &[][..]),
                ] {
                    assert_eq!(
                        meets_lease_on(WIN, ty, size, gpu, class),
                        met.contains(&size),
                        "{ty} {size} {gpu:?} {class:?}"
                    );
                }
            }
        }
    }

    /// The table's answers are those of AWS's own figures for each type, a `g6e`'s larger memory
    /// included, so taking its size's floor for it changes none.
    #[test]
    fn what_a_type_meets_is_what_its_real_vcpus_and_memory_meet() {
        let real = |ty: &str| match GPU_SPECS.iter().find(|(t, ..)| *t == ty) {
            Some((_, _, _, vcpus, gib)) => (*vcpus, *gib),
            None => spec(ty),
        };
        for platform in ["linux/arm64", "linux/amd64", WIN] {
            for have in types_on(platform) {
                for size in SIZES {
                    for class in [None, Some("m"), Some("c")] {
                        let want = lease_type_on(platform, size, None, class).is_some_and(|t| {
                            let ((v, g), (want_v, want_g)) = (real(have), real(t));
                            v >= want_v && g >= want_g
                        });
                        assert_eq!(
                            meets_lease_on(platform, have, size, None, class),
                            want,
                            "{platform} {have} {size} {class:?}"
                        );
                    }
                }
            }
        }
    }

    /// On each Linux platform a host meets a lease when its size is at or after the lease's, as before.
    #[test]
    fn a_linux_host_meets_every_size_up_to_its_own() {
        for (platform, types) in &COLUMNS[..2] {
            for (have, ty) in types.iter().enumerate() {
                for (want, size) in SIZES.iter().enumerate() {
                    assert_eq!(
                        meets_on(platform, ty.unwrap(), size),
                        have >= want,
                        "{platform} {ty:?} {size}"
                    );
                }
            }
        }
    }

    #[test]
    fn a_type_is_smaller_than_a_size_by_its_own_size_alone() {
        for (platform, ty, size, want) in [
            (WIN, "m8a.4xlarge", "2xl", true),
            (WIN, "g6.4xlarge", "2xl", true),
            // Of the size asked, with less memory.
            (WIN, "c8a.8xlarge", "2xl", false),
            (WIN, "m8a.8xlarge", "xl", false),
            (WIN, "m8a.8xlarge", "4xl", true),
            (WIN, "c8a.8xlarge", "4xl", true),
            (WIN, "c8a.16xlarge", "4xl", false),
            ("linux/arm64", "m9g.8xlarge", "4xl", true),
            ("linux/arm64", "m9g.16xlarge", "4xl", false),
            // The same vCPUs and another size.
            ("linux/arm64", "c9g.large", "s", true),
            ("linux/arm64", "m9g.large", "xs", false),
            (WIN, "m8a.xlarge", "2xl", false),
            (WIN, "m8a.4xlarge", "xxl", false),
        ] {
            assert_eq!(is_smaller_on(platform, ty, size), want, "{ty} {size}");
        }
    }

    /// The type the waiting leases set, with none that asks for a GPU, whichever stands first in the
    /// file (D206 G4c).
    #[test]
    fn a_waiting_class_c_lease_sets_its_type_only_when_every_waiting_lease_fits_it() {
        let c = || of_class("2xl", Some("c"));
        let c4 = || of_class("4xl", Some("c"));
        let m = |size: &str| of_class(size, Some("m"));
        let plain = |size: &str| of_class(size, None);
        for (leases, want) in [
            (vec![c()], "c8a.8xlarge"),
            (vec![c(), c()], "c8a.8xlarge"),
            (vec![c(), plain("xl")], "c8a.8xlarge"),
            (vec![c(), m("xl")], "c8a.8xlarge"),
            (vec![c(), plain("xl"), m("xl")], "c8a.8xlarge"),
            (vec![c(), plain("2xl")], "m8a.8xlarge"),
            (vec![c(), m("2xl")], "m8a.8xlarge"),
            (vec![c(), plain("xl"), plain("2xl")], "m8a.8xlarge"),
            // At `4xl` (D206 G4d): the larger class type meets a plain 2xl, and never a plain 4xl.
            (vec![c4()], "c8a.16xlarge"),
            (vec![c4(), c()], "c8a.16xlarge"),
            (vec![c4(), plain("xl")], "c8a.16xlarge"),
            (vec![c4(), plain("2xl")], "c8a.16xlarge"),
            (vec![c4(), m("2xl")], "c8a.16xlarge"),
            (vec![c4(), c(), plain("2xl"), m("xl")], "c8a.16xlarge"),
            (vec![c4(), plain("4xl")], "m8a.16xlarge"),
            (vec![c4(), m("4xl")], "m8a.16xlarge"),
            (vec![c4(), plain("2xl"), plain("4xl")], "m8a.16xlarge"),
            (vec![c(), plain("4xl")], "m8a.16xlarge"),
            (vec![c(), m("4xl")], "m8a.16xlarge"),
            (vec![plain("4xl"), plain("xl")], "m8a.16xlarge"),
            // With no lease of class c, never its type.
            (vec![plain("xl"), plain("2xl")], "m8a.8xlarge"),
            (vec![m("2xl")], "m8a.8xlarge"),
            (vec![m("xl"), plain("xl")], "m8a.4xlarge"),
            // One at a size its class has no type for, as a hand edit could store, sets nothing.
            (vec![of_class("xl", Some("c")), plain("xl")], "m8a.4xlarge"),
        ] {
            assert_eq!(target(&leases), Some(want), "{leases:?}");
            let reversed: Vec<Record> = leases.iter().rev().cloned().collect();
            assert_eq!(target(&reversed), Some(want), "{reversed:?}");
        }
        assert_eq!(target(&[of_class("xl", Some("c"))]), None);
        // A lease that no longer waits, or waits elsewhere, counts for nothing.
        let ready = Record {
            state: "ready".to_string(),
            ..plain("2xl")
        };
        let other = Record {
            project: "q".to_string(),
            ..plain("2xl")
        };
        assert_eq!(target(&[ready, c(), other]), Some("c8a.8xlarge"));
    }

    /// With a GPU lease waiting, its model's type, and a class lease counts by its size as a plain one
    /// does (D206 G5), whichever stands first.
    #[test]
    fn a_class_lease_beside_a_gpu_lease_sets_its_size_and_never_takes_the_gpu_off() {
        let gpu = |size: &str, model: &str| asks(size, Some(model), "2026-12-26T11:00:00Z");
        for (leases, want) in [
            ([of_class("2xl", Some("c")), gpu("xl", "l4")], "g6.8xlarge"),
            (
                [of_class("2xl", Some("c")), gpu("xl", "l40s")],
                "g6e.8xlarge",
            ),
            ([of_class("2xl", Some("c")), gpu("2xl", "l4")], "g6.8xlarge"),
            ([of_class("4xl", Some("c")), gpu("xl", "l4")], "g6.16xlarge"),
            (
                [of_class("2xl", Some("c")), gpu("4xl", "l40s")],
                "g6e.16xlarge",
            ),
            ([of_class("2xl", Some("m")), gpu("xl", "l4")], "g6.8xlarge"),
            ([of_class("xl", Some("m")), gpu("xl", "l4")], "g6.4xlarge"),
        ] {
            assert_eq!(target(&leases), Some(want), "{leases:?}");
            let [a, b] = leases;
            assert_eq!(target(&[b, a]), Some(want));
        }
    }
}
