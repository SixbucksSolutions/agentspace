//! The map from a size to an instance type on each platform, and what follows from it
//! (docs/driver.md, "Sizes and instance types"; docs/decisions.md, D65, D67, D71, D94, D131, D193),
//! from v1.15 the types a lease that asks for a GPU or for a class gets, and the sizes every
//! Windows host takes (D206 G4, G4b, G4c, G4d, G4f, G5), and from v1.16 the types a lease that asks for
//! memory gets, and a Linux size's own memory, which is a C type's (D217 M1 to M3). The smallest Windows
//! host, the smallest size of a lease and what a request is read as are D249's (W1 to W3, W5).
//!
//! RFC 2119 keywords, and the capitals are load-bearing.
//!
//! - **The map MUST live in this module alone.** Every other part of agentspace that needs it MUST
//!   call [`SIZES`], [`instance_type_for`], [`meets`], [`resize_target`] or, from v0.12, their
//!   platform's forms, [`instance_type_on`], [`meets_on`] and [`resize_target_keyed`], never
//!   restate the table. A caller that needs the families a platform's types belong to calls
//!   [`latest_families_on`] or [`is_latest_family_on`] (D138, O2). One that needs a GPU type calls
//!   [`gpu_type_on`], [`gpu_ladder_on`] or [`gpu_of_type`], one that needs a class's types
//!   [`class_type_on`], and one that needs the types with more memory than a plain size's
//!   [`memory_ladder_on`]. One that asks whether a type is the map's at all calls
//!   [`is_mapped_on`], and one that lists every type of a platform [`types_on`]. The sizes a
//!   platform, a class or a GPU model takes are [`sizes_on`]'s, [`class_sizes_on`]'s and
//!   [`gpu_sizes_on`]'s. The size of a lease that names none is [`smallest_size_on`]'s, a plan's
//!   [`plan_size_on`]'s, and the vCPUs and memory a request is read as [`read_as`]'s (D249 W3, W5). A host's
//!   GPU setup asks [`gpu_of_family_on`], since a host of a type the map
//!   does not hold still has its GPU.
//! - **The GPU types MUST be a table of their own, never a column** (D206 G4): no GPU family is a
//!   family of a plain host, no plain lease sets a GPU type, and a platform but `windows/amd64` has
//!   none, so a GPU type recorded for a Linux host is one the map does not hold.
//! - **A size is a minimum of vCPUs and memory, and a class or a memory asked asks for more memory**
//!   (D206 G4f; D217 M2). A lease with neither asks for its size's floors, one with a class for its own
//!   type's vCPUs and memory, and one with a memory for its size's vCPUs and the larger of that memory
//!   and its size's own.
//! - **A memory asked MUST NOT give more vCPUs than the size's** (D217 M3): the lease's type is its size's
//!   own when that has the memory, else the first of the C, M and R types with the size's vCPUs that has
//!   it, else none. With a GPU it is that model's type at the size, or none.
//! - **The M and R types of both Linux platforms MUST be a table of their own, never a column** (D217
//!   M2): the column is the C types. A host of an M or an R type meets every lease it has the vCPUs and the
//!   memory for, so one made before v1.16 still meets its leases.
//! - **The types of the classes MUST be a table of their own too, never a column** (D206 G4c, G4f):
//!   `windows/amd64` alone has one, with a row for each of `c`, `m` and `r`. A type there has its size's
//!   vCPUs and its own memory, which is its size's floor or more. The column holds some of them.
//! - **A host MUST meet a lease that asks for no GPU only when it has at least the vCPUs and at least
//!   the memory that lease asks for** (D206 G4c; D217 M2), each type with its own memory, never by its
//!   size alone: a `c8a.8xlarge`, an `m8a.8xlarge` and an `r8a.8xlarge` are all `2xl`.
//! - **A judgment that has a lease's record or request MUST take all that it asks for, as one [`Asks`]
//!   made from it**, by [`lease_type_on`] and [`meets_lease_on`]: its size, its GPU, its class and its
//!   memory and whether it asks for fast scratch (D257 F3, F4). [`instance_type_on`] and [`meets_on`] judge a lease that asks for its size alone.
//! - **"Smaller" MUST be judged by vCPUs, never by a place in [`SIZES`]** ([`is_smaller_on`]): `xs` and
//!   `s` are one machine on a Linux platform (D217 M1).
//! - **A size, a platform and an instance type MUST be compared exactly, with their case**
//!   (driver.md, pins P17 and P33): the driver is only ever given normalized values, and a type
//!   comes only from the host registry.
//! - **A type MUST be judged only against its host's own platform's column** (pin P28): a type
//!   that only another column holds meets no size.
//! - **A column MAY have no type for a size** (D131). Such a size has no type on that platform, no
//!   type meets it there, and it never sets that host's type.
//! - **Every type on `windows/amd64` MUST have at least 8 vCPUs and [`WINDOWS_LEAST_GIB`] GiB of memory**
//!   (D249 W1), so that platform has no type for `xs`, `s` or `m`. **One with a GPU MUST have at least 16
//!   vCPUs and 64 GiB** (D206 G4b; D249 W2), so a GPU has none for `l` either. A smaller type recorded for a
//!   Windows host is one the map does not hold.
//! - **Every type in a column MUST be the cheapest latest-generation C, M or R type that meets its
//!   size's floors, and MUST NOT be T class** (D131; AGENTS.md, "Sizing a host before it runs
//!   agents"). This module's tests prove it from a table of each candidate type's vCPUs, memory
//!   and price. **A GPU type MUST meet its size's floors too**, which they prove from a table of
//!   those types' vCPUs and memory, and each class type and GPU type MUST have what its row says.
//! - **The four items before v0.12 MUST keep their names and mean `linux/arm64`** (D101). `SIZES`
//!   is `[&str; 7]` from v1.15, `xs` first (D131) and `4xl` last (D206 G4d).
//! - **A function MUST NOT panic on any input.**

use agentspace_driver_api::PlaceRequest;
use agentspace_hosts::{HostKey, LINUX_ARM64};
use agentspace_state::{Record, parse_time};

use crate::NAME;

/// The sizes the driver supports, smallest first. A size's place is its index in it. `xs` is a
/// resident lease's size, on `linux/arm64` and `linux/amd64` only (D131). `4xl` is the largest on every
/// platform, and like `2xl` it is asked by name alone: no plan gives it (D206 G4d).
pub const SIZES: [&str; 7] = ["xs", "s", "m", "l", "xl", "2xl", "4xl"];

/// What each size asks for at the least on both Linux platforms, in [`SIZES`]'s order: vCPUs, then GiB of
/// memory (lease-api.md, Size), 2 GiB for each vCPU (D217 M1), so `xs` and `s` ask for one machine. A
/// size's vCPUs are the same on every platform. Every type of a column has just its platform's floors
/// ([`floors`]), and every other type of the map at least those.
const FLOORS: [(u32, u32); 7] = [
    (2, 4),
    (2, 4),
    (4, 8),
    (8, 16),
    (16, 32),
    (32, 64),
    (64, 128),
];

/// The GiB of memory the smallest Windows host has at the least, an `l` with no GPU (D249 W1, W4).
/// **It is written here alone:** `l`'s floor and its types on `windows/amd64`, and with them each message
/// and the size a lease that names none gets, follow from it.
const WINDOWS_LEAST_GIB: u32 = 32;

/// What each size asks for at the least on `windows/amd64` (D206 G4f), in [`SIZES`]'s order, or `None` for
/// a size that platform does not take. Its `l` asks for [`WINDOWS_LEAST_GIB`] (D249 W1), its `xl` for twice
/// the memory it does on Linux (D206 G4b), and its `2xl` and `4xl` for the same.
const WINDOWS_FLOORS: [Option<(u32, u32)>; 7] = [
    None,
    None,
    None,
    Some((8, WINDOWS_LEAST_GIB)),
    Some((16, 64)),
    Some((32, 64)),
    Some((64, 128)),
];

/// One platform's column: its type for each size, in [`SIZES`]'s order, or `None` where the
/// platform takes no lease of that size.
type Column = [Option<&'static str>; 7];

/// The table: each platform's column (driver.md, "Sizes and instance types", a column per platform
/// from v0.12; D65, D94, D131). The one place the map is written. **A Linux platform's column is the C
/// types** (D217 M1).
const COLUMNS: [(&str, Column); 3] = [
    (
        LINUX_ARM64,
        [
            Some("c9g.large"),
            Some("c9g.large"),
            Some("c9g.xlarge"),
            Some("c9g.2xlarge"),
            Some("c9g.4xlarge"),
            Some("c9g.8xlarge"),
            Some("c9g.16xlarge"),
        ],
    ),
    (
        "linux/amd64",
        [
            Some("c8a.large"),
            Some("c8a.large"),
            Some("c8a.xlarge"),
            Some("c8a.2xlarge"),
            Some("c8a.4xlarge"),
            Some("c8a.8xlarge"),
            Some("c8a.16xlarge"),
        ],
    ),
    (
        "windows/amd64",
        [
            None,
            None,
            None,
            Some(match WINDOWS_L_M {
                Some((m_type, _)) => m_type,
                None => WINDOWS_L_R.0,
            }),
            Some("m8a.4xlarge"),
            Some("c8a.8xlarge"),
            Some("c8a.16xlarge"),
        ],
    ),
];

/// The types of a class, of a GPU model or of a Linux platform's M or R types: for each size, in
/// [`SIZES`]'s order, its type and that type's GiB of memory, or `None` where there is none. The type's
/// vCPUs are its size's.
type OwnTypes = [Option<(&'static str, u32)>; 7];

/// The one platform a lease that asks for a GPU is placed on (D206 G3).
pub(crate) const GPU_PLATFORM: &str = "windows/amd64";

/// The GPU models a lease can ask for, as its record holds them (D206 G1).
pub const GPUS: [&str; 2] = ["l4", "l40s"];

/// The GPU table: each model's type for each size on [`GPU_PLATFORM`], in [`GPUS`]'s order (D206
/// G4). The one place it is written. It MUST NOT become a column of [`COLUMNS`].
const GPU_TYPES: [(&str, OwnTypes); 2] = [
    (
        GPUS[0],
        [
            None,
            None,
            None,
            None,
            Some(("g6.4xlarge", 64)),
            Some(("g6.8xlarge", 128)),
            Some(("g6.16xlarge", 256)),
        ],
    ),
    (
        GPUS[1],
        [
            None,
            None,
            None,
            None,
            Some(("g6e.4xlarge", 128)),
            Some(("g6e.8xlarge", 256)),
            Some(("g6e.16xlarge", 512)),
        ],
    ),
];

/// The one platform a lease that asks for a class is placed on (D206 G4c).
pub(crate) const CLASS_PLATFORM: &str = "windows/amd64";

/// The classes a lease can ask for, as its record holds them (D206 G4c, G4f), the least memory first.
pub const CLASSES: [&str; 3] = ["c", "m", "r"];

/// The class whose types a Linux column gives a record that names it, as before D206 G4f
/// ([`class_type_on`]). No request makes such a record's lease `pending`.
const COLUMN_CLASS: &str = CLASSES[1];

/// Class `m`'s `l` on [`CLASS_PLATFORM`], the plain `l` too, or `None` when it has less memory than the
/// smallest Windows host MUST have ([`WINDOWS_LEAST_GIB`]).
const WINDOWS_L_M: Option<(&str, u32)> = match ("m8a.2xlarge", 32) {
    (m_type, gib) if gib >= WINDOWS_LEAST_GIB => Some((m_type, gib)),
    _ => None,
};

/// Class `r`'s `l` on [`CLASS_PLATFORM`], and the plain `l` where [`WINDOWS_L_M`] is none.
const WINDOWS_L_R: (&str, u32) = ("r8a.2xlarge", 64);

/// The class table: each class's types on [`CLASS_PLATFORM`], in [`CLASSES`]'s order (D206 G4c, G4f). The
/// one place it is written. It MUST NOT become a column of [`COLUMNS`]. Class `c` starts at `2xl` (D206 G4c),
/// though its `xl` has 32 GiB.
const CLASS_TYPES: [(&str, OwnTypes); 3] = [
    (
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
    ),
    (
        CLASSES[1],
        [
            None,
            None,
            None,
            WINDOWS_L_M,
            Some(("m8a.4xlarge", 64)),
            Some(("m8a.8xlarge", 128)),
            Some(("m8a.16xlarge", 256)),
        ],
    ),
    (
        CLASSES[2],
        [
            None,
            None,
            None,
            Some(WINDOWS_L_R),
            Some(("r8a.4xlarge", 128)),
            Some(("r8a.8xlarge", 256)),
            Some(("r8a.16xlarge", 512)),
        ],
    ),
];

/// The types of each Linux platform with more memory than its column's (D217 M2): its M types, then its R
/// types. With the column they are the 2, 4 and 8 GiB for each vCPU a lease there can have. The one place
/// they are written. They MUST NOT become a column of [`COLUMNS`].
const MEMORY_TYPES: [(&str, [OwnTypes; 2]); 2] = [
    (
        LINUX_ARM64,
        [
            [
                Some(("m9g.large", 8)),
                Some(("m9g.large", 8)),
                Some(("m9g.xlarge", 16)),
                Some(("m9g.2xlarge", 32)),
                Some(("m9g.4xlarge", 64)),
                Some(("m9g.8xlarge", 128)),
                Some(("m9g.16xlarge", 256)),
            ],
            [
                Some(("r9g.large", 16)),
                Some(("r9g.large", 16)),
                Some(("r9g.xlarge", 32)),
                Some(("r9g.2xlarge", 64)),
                Some(("r9g.4xlarge", 128)),
                Some(("r9g.8xlarge", 256)),
                Some(("r9g.16xlarge", 512)),
            ],
        ],
    ),
    (
        "linux/amd64",
        [
            [
                Some(("m8a.large", 8)),
                Some(("m8a.large", 8)),
                Some(("m8a.xlarge", 16)),
                Some(("m8a.2xlarge", 32)),
                Some(("m8a.4xlarge", 64)),
                Some(("m8a.8xlarge", 128)),
                Some(("m8a.16xlarge", 256)),
            ],
            [
                Some(("r8a.large", 16)),
                Some(("r8a.large", 16)),
                Some(("r8a.xlarge", 32)),
                Some(("r8a.2xlarge", 64)),
                Some(("r8a.4xlarge", 128)),
                Some(("r8a.8xlarge", 256)),
                Some(("r8a.16xlarge", 512)),
            ],
        ],
    ),
];

/// D257 F3. A change of family keeps the suffix. Both spellings are static, since a run takes
/// its target by reference. Only suffixes the platform already maps are eligible.
struct Family {
    ordinary: &'static str,
    scratch: &'static str,
    types: [(&'static str, &'static str); 6],
}

macro_rules! twin {
    ($ordinary:literal, $scratch:literal) => {
        Family {
            ordinary: $ordinary,
            scratch: $scratch,
            types: [
                (concat!($ordinary, ".large"), concat!($scratch, ".large")),
                (concat!($ordinary, ".xlarge"), concat!($scratch, ".xlarge")),
                (
                    concat!($ordinary, ".2xlarge"),
                    concat!($scratch, ".2xlarge"),
                ),
                (
                    concat!($ordinary, ".4xlarge"),
                    concat!($scratch, ".4xlarge"),
                ),
                (
                    concat!($ordinary, ".8xlarge"),
                    concat!($scratch, ".8xlarge"),
                ),
                (
                    concat!($ordinary, ".16xlarge"),
                    concat!($scratch, ".16xlarge"),
                ),
            ],
        }
    };
}

/// The platforms that passed D257 F1, with their families. Each GPU type already has NVMe.
fn twins(platform: &str) -> &'static [Family] {
    match platform {
        LINUX_ARM64 => &[
            twin!("c9g", "c9gd"),
            twin!("m9g", "m9gd"),
            twin!("r9g", "r9gd"),
        ],
        "linux/amd64" | "windows/amd64" => &[
            twin!("c8a", "c8id"),
            twin!("m8a", "m8id"),
            twin!("r8a", "r8id"),
        ],
        _ => &[],
    }
}

pub(crate) fn supports_fast_scratch(platform: &str) -> bool {
    !twins(platform).is_empty()
}

/// The NVMe twin of a type already selected from this platform's map, including a GPU's own type.
fn with_scratch(platform: &str, ty: &'static str) -> Option<&'static str> {
    let (family, _) = ty.split_once('.')?;
    if let Some(row) = twins(platform).iter().find(|row| row.ordinary == family) {
        return row
            .types
            .iter()
            .find(|(plain, _)| *plain == ty)
            .map(|(_, fast)| *fast);
    }
    (supports_fast_scratch(platform) && gpu_of_type(platform, ty).is_some()).then_some(ty)
}

/// Look up a twin's resources in the original table. An unknown type stays unknown, including a
/// suffix that the platform lacks (for example a small Windows type).
fn without_scratch<'a>(platform: &str, ty: &'a str) -> &'a str {
    let Some((family, _)) = ty.split_once('.') else {
        return ty;
    };
    twins(platform)
        .iter()
        .find(|row| row.scratch == family)
        .and_then(|row| row.types.iter().find(|(_, fast)| *fast == ty))
        .map_or(ty, |(plain, _)| *plain)
}

/// Whether an update MUST check the existing host's zone before deploying this type (D257 F4).
/// A manual Linux deploy accepts a whole family, even sizes outside the lease table (D138 O2).
pub fn needs_zone_check(platform: &str, instance_type: &str) -> bool {
    if platform == GPU_PLATFORM {
        return has_fast_scratch_on(platform, instance_type);
    }
    instance_type
        .split_once('.')
        .is_some_and(|(family, _)| twins(platform).iter().any(|row| row.scratch == family))
}

/// Whether a mapped type has local NVMe, including either GPU model on Windows. A run also
/// checks that its host's zone offers such a type before changing it (D206 G6, D257 F4).
pub fn has_fast_scratch_on(platform: &str, instance_type: &str) -> bool {
    let plain = without_scratch(platform, instance_type);
    if plain == instance_type {
        return gpu_of_type(platform, instance_type).is_some();
    }
    is_mapped_on(platform, plain)
}

/// What a lease asks for of its host: whether it needs fast scratch, its size, GPU, class and GiB of memory, the last three
/// `None` for none (D206 G1, G4c; D217 M2). [`lease_type_on`] and [`meets_lease_on`] take it whole, so that
/// no caller can leave one out: a caller with a lease's record or request MUST make it from that.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Asks<'a> {
    pub size: &'a str,
    pub gpu: Option<&'a str>,
    pub class: Option<&'a str>,
    pub memory_gib: Option<u32>,
    pub fast_scratch: bool,
}

impl<'a> Asks<'a> {
    /// A lease of `size` that asks for nothing more.
    pub const fn plain(size: &'a str) -> Asks<'a> {
        Asks {
            size,
            gpu: None,
            class: None,
            memory_gib: None,
            fast_scratch: false,
        }
    }
}

impl<'a> From<&'a Record> for Asks<'a> {
    fn from(r: &'a Record) -> Asks<'a> {
        Asks {
            size: &r.size,
            gpu: r.gpu.as_deref(),
            class: r.class.as_deref(),
            memory_gib: r.memory_gib,
            fast_scratch: r.fast_scratch,
        }
    }
}

impl<'a> From<&'a PlaceRequest<'_>> for Asks<'a> {
    fn from(req: &'a PlaceRequest<'_>) -> Asks<'a> {
        Asks {
            size: req.size,
            gpu: req.gpu,
            class: req.class,
            memory_gib: req.memory_gib,
            fast_scratch: req.fast_scratch,
        }
    }
}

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

/// The vCPUs and the GiB of memory the size at `place` asks for at the least on `platform`, or `None`
/// where that platform does not take the size (D206 G4f).
fn floors(platform: &str, place: usize) -> Option<(u32, u32)> {
    if platform == CLASS_PLATFORM {
        return *WINDOWS_FLOORS.get(place)?;
    }
    FLOORS.get(place).copied()
}

/// The place of `instance_type` in `types`, compared exactly, and its GiB.
fn place_in(types: &OwnTypes, instance_type: &str) -> Option<(usize, u32)> {
    types.iter().enumerate().find_map(|(place, held)| {
        held.filter(|(t, _)| *t == instance_type)
            .map(|(_, gib)| (place, gib))
    })
}

/// The place of `instance_type` in `platform`'s column, both compared exactly.
fn column_place(platform: &str, instance_type: &str) -> Option<usize> {
    column(platform)?
        .iter()
        .position(|t| *t == Some(instance_type))
}

/// The types of the model `gpu` on `platform`, both compared exactly, or `None` for a platform that
/// has no GPU type or a model that is not one of [`GPUS`].
fn gpu_types(platform: &str, gpu: &str) -> Option<&'static OwnTypes> {
    GPU_TYPES
        .iter()
        .find(|(model, _)| platform == GPU_PLATFORM && *model == gpu)
        .map(|(_, types)| types)
}

/// The types of `class` on `platform` in [`CLASS_TYPES`], both compared exactly, or `None` for a
/// platform but [`CLASS_PLATFORM`] and for text that is not a class.
fn class_types(platform: &str, class: &str) -> Option<&'static OwnTypes> {
    CLASS_TYPES
        .iter()
        .find(|(c, _)| platform == CLASS_PLATFORM && *c == class)
        .map(|(_, types)| types)
}

/// The rows of types with no GPU that `platform` has beside its column, compared exactly, those with the
/// least memory first: a Linux platform's M and R types, and on [`CLASS_PLATFORM`] each class's.
fn memory_rows(platform: &str) -> Vec<&'static OwnTypes> {
    let linux = MEMORY_TYPES.iter().filter(|(p, _)| *p == platform);
    let classes = CLASSES.iter().filter_map(|c| class_types(platform, c));
    linux.flat_map(|(_, rows)| rows).chain(classes).collect()
}

/// The place of `instance_type` on `platform` in its [`memory_rows`] or in either model's types,
/// compared exactly: the place of its size, the first of two that share it, and its GiB.
fn own_place(platform: &str, instance_type: &str) -> Option<(usize, u32)> {
    let gpus = GPUS.iter().filter_map(|gpu| gpu_types(platform, gpu));
    memory_rows(platform)
        .into_iter()
        .chain(gpus)
        .find_map(|types| place_in(types, instance_type))
}

/// The place of `instance_type` on `platform`, compared exactly, in its column, in its [`memory_rows`]
/// or in either model's types there: the place of its size, the first of two that share it.
fn type_place(platform: &str, instance_type: &str) -> Option<usize> {
    let instance_type = without_scratch(platform, instance_type);
    column_place(platform, instance_type)
        .or_else(|| own_place(platform, instance_type).map(|(place, _)| place))
}

/// The vCPUs and the GiB of memory a host of `instance_type` on `platform` has, or `None` for a type the
/// map does not hold there. A column's type has its size's floors there, and every other its size's vCPUs
/// and its own memory.
fn holds(platform: &str, instance_type: &str) -> Option<(u32, u32)> {
    let instance_type = without_scratch(platform, instance_type);
    if let Some(place) = column_place(platform, instance_type) {
        return floors(platform, place);
    }
    let (place, gib) = own_place(platform, instance_type)?;
    let (vcpus, _) = floors(platform, place)?;
    Some((vcpus, gib))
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
/// "xl")` is `None`, and `instance_type_on("windows/amd64", "m")` is `None` (D249 W1).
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

/// The size a lease of `platform` that names none gets, the smallest its request can have there (D249 W3):
/// with a GPU that model's smallest, and for class `c` that class's, whatever the platform; for another
/// class on `windows/amd64` that class's; and for every other lease the platform's. It is the first of [`SIZES`] on a platform the table has no column for, and for a model or a
/// class that is none of ours.
pub fn smallest_size_on(platform: &str, gpu: Option<&str>, class: Option<&str>) -> &'static str {
    let sizes = match (gpu, class) {
        (Some(gpu), _) => gpu_sizes_on(GPU_PLATFORM, gpu),
        (None, Some(class)) if platform == CLASS_PLATFORM || class == CLASSES[0] => {
            class_sizes_on(CLASS_PLATFORM, class)
        }
        _ => sizes_on(platform),
    };
    sizes.first().copied().unwrap_or(SIZES[0])
}

/// The size a plan's lease gets on `platform` when `size` holds the plan's agents: `size` itself, or the
/// platform's smallest when that is larger (D249 W3), so an `m` is an `l` on `windows/amd64`.
pub fn plan_size_on(platform: &str, size: &'static str) -> &'static str {
    let smallest = smallest_size_on(platform, None, None);
    if size_place(size) < size_place(smallest) {
        smallest
    } else {
        size
    }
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
/// not hold included, and `None` for every other type and platform. **It is for a host's GPU setup, and for
/// whether a changed size keeps the host's GPU, alone** (D206 G4b; #0573; D244 B4): what a host MAY meet is [`gpu_of_type`]'s and [`meets_lease_on`]'s, which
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
    gpu_types(platform, gpu)?[size_place(size)?].map(|(instance_type, _)| instance_type)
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
        .flatten()
        .map(|(instance_type, _)| *instance_type)
        .collect()
}

/// The instance type of a lease of `size` that asks for `class` on `platform`, each compared exactly
/// (D206 G4c, G4f), or `None` where there is none. It is the class table's, which has none on a platform
/// but `windows/amd64`. On any other platform class `m`'s is [`instance_type_on`]'s, as it was before D206
/// G4f: a request for a class there is refused ([`crate::reasons::reasons_of`]), so only a record made by
/// hand asks.
pub fn class_type_on(platform: &str, class: &str, size: &str) -> Option<&'static str> {
    if class == COLUMN_CLASS && platform != CLASS_PLATFORM {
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

/// The types with no GPU on `platform` that have more memory than a plain size's, each once, those with the
/// least memory for each vCPU first and then smallest first (D206 G4f; D217 M2): the M types and then the R
/// types. On `windows/amd64` class `c`'s types and class `m`'s `l` and `xl` are the column's, and are not
/// among them. None on a platform the table has no column for.
pub fn memory_ladder_on(platform: &str) -> Vec<&'static str> {
    let rows = memory_rows(platform).into_iter().flatten().flatten();
    each_once(
        rows.map(|(instance_type, _)| *instance_type)
            .filter(|t| column_place(platform, t).is_none()),
    )
}

/// `types` in their order, each once.
fn each_once(types: impl Iterator<Item = &'static str>) -> Vec<&'static str> {
    let mut out = Vec::new();
    for t in types {
        if !out.contains(&t) {
            out.push(t);
        }
    }
    out
}

/// The instance type a lease of `asks` gets on `platform` for its size, its GPU and its class, its memory
/// aside: [`gpu_type_on`]'s when it asks for a GPU, else [`class_type_on`]'s when it asks for a class, else
/// [`instance_type_on`]'s.
fn own_type_on(platform: &str, asks: Asks<'_>) -> Option<&'static str> {
    match (asks.gpu, asks.class) {
        (Some(gpu), _) => gpu_type_on(platform, gpu, asks.size),
        (None, Some(class)) => class_type_on(platform, class, asks.size),
        (None, None) => instance_type_on(platform, asks.size),
    }
}

/// The instance type a lease of `asks` asks for on `platform` (D206 G4, G4f; D217 M2, M3): its size's own,
/// or its GPU's or its class's there, when it asks for no memory or for at most what that type has; else,
/// with no GPU asked, the first of the C, M and R types with the size's vCPUs that has the memory. `None`
/// for a lease that no run could place, one whose memory no such type has included: it is never given more
/// vCPUs for its memory.
pub fn lease_type_on(platform: &str, asks: Asks<'_>) -> Option<&'static str> {
    let ty = type_for_memory(platform, asks)?;
    if asks.fast_scratch {
        with_scratch(platform, ty)
    } else {
        Some(ty)
    }
}

/// Select the size, GPU, class and memory before applying D257 F3's change of family.
fn type_for_memory(platform: &str, asks: Asks<'_>) -> Option<&'static str> {
    let own = own_type_on(platform, asks)?;
    let has_it = |gib: u32| asks.memory_gib.is_none_or(|wanted| gib >= wanted);
    if holds(platform, own).is_some_and(|(_, gib)| has_it(gib)) {
        return Some(own);
    }
    if asks.gpu.is_some() {
        return None;
    }
    let place = size_place(asks.size)?;
    memory_rows(platform)
        .into_iter()
        .filter_map(|types| types[place])
        .find(|(_, gib)| has_it(*gib))
        .map(|(instance_type, _)| instance_type)
}

/// The vCPUs and the GiB of memory that `create` says a request for `asks` on `platform` is read as (D249 W5):
/// those of the smallest machine that meets it, [`lease_type_on`]'s. Where none does, they are what it asks
/// for at the least, its size's vCPUs and the larger of its size's memory and its own, by the Linux floors
/// for a size its platform does not take. `None` for text that is none of [`SIZES`].
pub fn read_as(platform: &str, asks: Asks<'_>) -> Option<(u32, u32)> {
    let machine = lease_type_on(platform, asks).and_then(|t| holds(platform, t));
    machine.or_else(|| {
        let place = size_place(asks.size)?;
        let (vcpus, gib) = floors(platform, place).or_else(|| FLOORS.get(place).copied())?;
        Some((vcpus, gib.max(asks.memory_gib.unwrap_or(0))))
    })
}

/// The GiB of memory every host on `platform` has at the least, its smallest size's; none on a platform the
/// table has no column for.
pub(crate) fn least_memory_on(platform: &str) -> Option<u32> {
    let smallest = sizes_on(platform).first().copied()?;
    floors(platform, size_place(smallest)?).map(|(_, gib)| gib)
}

/// Whether a lease of `asks` on `platform` asks for more memory than its size's own type has there, or its
/// GPU's or its class's (D217 M2). False for one with no such type.
pub(crate) fn asks_past_its_own_memory(platform: &str, asks: Asks<'_>) -> bool {
    let own = own_type_on(platform, asks).and_then(|t| holds(platform, t));
    matches!((asks.memory_gib, own), (Some(wanted), Some((_, gib))) if wanted > gib)
}

/// The most GiB of memory a lease of `size` can have on `platform` (D217 M3): that of the GPU `gpu`'s type
/// there when it asks for one, and else the largest of the C, M and R types with the size's vCPUs. `None`
/// where such a lease has no type.
pub(crate) fn most_memory_on(platform: &str, gpu: Option<&str>, size: &str) -> Option<u32> {
    let asks = Asks {
        gpu,
        ..Asks::plain(size)
    };
    let (_, own) = holds(platform, own_type_on(platform, asks)?)?;
    if gpu.is_some() {
        return Some(own);
    }
    let place = size_place(size)?;
    memory_rows(platform)
        .into_iter()
        .filter_map(|types| types[place])
        .map(|(_, gib)| gib)
        .chain([own])
        .max()
}

/// The size whose type on `platform` is `instance_type`, a plain one, a class's or a GPU one, compared
/// exactly, the smaller of two that share it; `None` for a type the map does not hold there. So on
/// `windows/amd64` `g6.4xlarge` is `xl`, and `c8a.8xlarge` is `2xl`.
pub fn size_of_type(platform: &str, instance_type: &str) -> Option<&'static str> {
    type_place(platform, instance_type).map(|place| SIZES[place])
}

/// Whether a host of `instance_type` on `platform`, one the map holds there, has fewer vCPUs than `size`
/// asks there, both compared exactly. It goes by vCPUs and never by a place in [`SIZES`], since `xs` and `s`
/// are one machine on a Linux platform (D217 M1). False when the platform has no such type or no such size.
pub(crate) fn is_smaller_on(platform: &str, instance_type: &str, size: &str) -> bool {
    let want = size_place(size).and_then(|place| floors(platform, place));
    matches!(
        (holds(platform, instance_type), want),
        (Some((have, _)), Some((want, _))) if have < want
    )
}

/// Whether a host of `instance_type` on `platform` meets a lease of `asks` (D206 G4c, G5; D217 M2).
///
/// - **A lease that asks for no GPU** is met by a type the map holds there that has at least the size's
///   vCPUs and at least the larger of the memory it asks for and that of its size's own type, or its
///   class's, a GPU type included, each type with its own memory. So a `c8a.8xlarge` meets a plain `2xl` and
///   not class `m`'s, and an `m9g.xlarge` meets an `m` with 16 GiB and not one with 17.
/// - **A lease that asks for a GPU** is met only by a type of its own model whose size is at or after
///   its own and which has at least the memory it asks for.
/// - **A lease with no type of its own** ([`lease_type_on`]) is met by nothing, one that asks for more memory
///   than its size can have included.
pub fn meets_lease_on(platform: &str, instance_type: &str, asks: Asks<'_>) -> bool {
    if lease_type_on(platform, asks).is_none() {
        return false;
    }
    if asks.fast_scratch && !has_fast_scratch_on(platform, instance_type) {
        return false;
    }
    if asks.gpu.is_some() && gpu_of_type(platform, instance_type) != asks.gpu {
        return false;
    }
    let own = own_type_on(platform, asks).and_then(|t| holds(platform, t));
    match (holds(platform, instance_type), own) {
        (Some((vcpus, gib)), Some((want_vcpus, own_gib))) => {
            vcpus >= want_vcpus && gib >= own_gib.max(asks.memory_gib.unwrap_or(0))
        }
        _ => false,
    }
}

/// driver.md's `meets_on(<platform>, <instance type>, <size>)`: [`meets_lease_on`] for a lease that
/// asks for its size alone. True only when the platform has a column, the type is one the map
/// holds there, the size is in [`SIZES`] with a type in that column, and the type has at least that
/// type's vCPUs and memory. **On `windows/amd64` a GPU type meets a plain lease up to its own size** (D206 G5), and so
/// does every class's type. A type that only another platform holds meets no size, and no type meets a
/// size under `l` on `windows/amd64` (D249 W1), so a Windows host of a smaller type meets no lease.
pub fn meets_on(platform: &str, instance_type: &str, size: &str) -> bool {
    meets_lease_on(platform, instance_type, Asks::plain(size))
}

/// The latest-generation C, M and R families of `platform`'s column (D138, O2; #0314): for each
/// type in the column, the part of its name before the dot with its class letter replaced by `c`,
/// `m` and `r`, each family once, in the order the column and its types give them: `c9g`, `m9g`
/// and `r9g` on `linux/arm64`; `c8a`, `m8a` and `r8a` on `linux/amd64` and `windows/amd64`.
/// Their NVMe families follow in the same order (D257 F3).
/// **The ordinary families are derived from [`COLUMNS`], never restated**, so a new generation in a column is a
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
    for row in twins(platform) {
        if families.iter().any(|f| f == row.ordinary) {
            families.push(row.scratch.to_string());
        }
    }
    families
}

/// Whether `family`, the part of an instance type before its dot, is one of
/// [`latest_families_on`]`(platform)`, compared exactly, with its case.
pub fn is_latest_family_on(platform: &str, family: &str) -> bool {
    latest_families_on(platform).iter().any(|f| f == family)
}

/// Whether the map holds `instance_type` for a host on `platform`: in its column, from v1.16 among a Linux
/// platform's M and R types (D217 M2), or from v1.15 on `windows/amd64` in the class table or the GPU
/// table (D206 G4, G4c). A type it does not hold meets no size (D67; pins P14 and P28).
pub fn is_mapped_on(platform: &str, instance_type: &str) -> bool {
    type_place(platform, instance_type).is_some()
}

/// Every type the map holds for a host on `platform`, each once: its column's, smallest first, then those
/// with more memory than a plain size's ([`memory_ladder_on`]), then each GPU model's there, in
/// [`GPUS`]'s order, then the non-GPU NVMe twins. They are the types [`is_mapped_on`] answers for, and none on a platform the table has
/// no column for.
pub fn types_on(platform: &str) -> Vec<&'static str> {
    let plain = column(platform).into_iter().flatten().copied().flatten();
    let gpus = GPUS
        .into_iter()
        .flat_map(|gpu| gpu_ladder_on(platform, gpu));
    let base = each_once(plain.chain(memory_ladder_on(platform)));
    let fast = base.iter().filter_map(|t| with_scratch(platform, t));
    base.iter().copied().chain(gpus).chain(fast).collect()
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
/// - **When none of them asks for a GPU**, it is the smallest type with no GPU on the platform, by vCPUs
///   and then by memory, that meets every one of them ([`meets_lease_on`]; D206 G4f, D217 M2), so a GPU host
///   becomes a plain one. It can be a type that none of them asks for by itself: an `m` with 32 GiB beside
///   a plain `l` gives `m9g.2xlarge` on `linux/arm64`, and a plain `2xl` beside class `r`'s `xl` gives
///   `m8a.8xlarge` on `windows/amd64`. An R type is given only while a lease of class `r`, or one that asks
///   for more memory than an M type has, waits.
/// - **When one does** (D206 G5, G4f), its model is the oldest GPU lease's, by `created_at` and then the
///   file's order, and it is the smallest type of that model that meets every one of them that asks for no
///   GPU or for that model, their memory included. Where none does, as for class `r`'s `4xl` beside an `l4`,
///   it is the model's type at the largest size among those leases. A lease of the other model counts for
///   nothing.
///
/// It reads no member of a record but `state`, `project`, `host`, `platform`, `driver`, `size`, `gpu`,
/// `class`, `memory_gib`, `fast_scratch` and, of a GPU lease, `created_at`.
pub fn resize_target_keyed(leases: &[Record], key: &HostKey) -> Option<&'static str> {
    let platform = key.platform.as_str();
    let waiting = || {
        leases
            .iter()
            .filter(|r| is_runs(r, key) && lease_type_on(platform, Asks::from(*r)).is_some())
    };
    // `min_by_key` keeps the first of equals, so a tie goes to the file's order.
    let model = waiting()
        .filter(|r| r.gpu.is_some())
        .min_by_key(|r| age_key(r))
        .and_then(|r| r.gpu.as_deref());
    // The leases that set the type: those with no GPU, and those of the model.
    let counted = || waiting().filter(|r| r.gpu.is_none() || r.gpu.as_deref() == model);
    let largest = counted().filter_map(|r| size_place(&r.size)).max()?;
    let meets_all = |t: &str| counted().all(|r| meets_lease_on(platform, t, r.into()));
    // A GPU always has its own disk. A non-GPU host gives it back when nobody asks.
    let scratch = model.is_some() || counted().any(|r| r.fast_scratch);
    let at_the_largest = Asks {
        gpu: model,
        fast_scratch: scratch,
        ..Asks::plain(SIZES[largest])
    };
    types_on(platform)
        .into_iter()
        .filter(|t| {
            gpu_of_type(platform, t) == model
                && has_fast_scratch_on(platform, t) == scratch
                && meets_all(t)
        })
        .min_by_key(|t| holds(platform, t))
        .or_else(|| lease_type_on(platform, at_the_largest))
}

/// What orders records oldest first: `created_at` as a time, and one that is not a time last.
fn age_key(record: &Record) -> (bool, i64) {
    match parse_time(&record.created_at) {
        Some(at) => (false, at),
        None => (true, 0),
    }
}

/// Whether `record` is a `pending` lease a run for the host `key` would place, what it asks for ([`Asks`])
/// aside: stored `pending`, of that host, compared exactly, placed by this driver
/// (driver.md, "On a `ready` host", the fourth bullet; pins P2, P18 and P20; D91).
pub(crate) fn is_runs(record: &Record, key: &HostKey) -> bool {
    record.state == "pending"
        && agentspace_hosts::lease_on_host(record, key)
        && record.driver.as_deref() == Some(NAME)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::reasons::PLATFORMS;

    /// Each size's floors on both Linux platforms, vCPUs and GiB, as lease-api.md's Size table gives them
    /// (D65, D217 M1).
    const FLOORS: [(&str, u32, u32); 7] = [
        ("xs", 2, 4),
        ("s", 2, 4),
        ("m", 4, 8),
        ("l", 8, 16),
        ("xl", 16, 32),
        ("2xl", 32, 64),
        ("4xl", 64, 128),
    ];

    /// The same on `windows/amd64`, which takes these four sizes alone (D206 G4f; D249 W1).
    const WIN_FLOORS: [(&str, u32, u32); 4] = [
        ("l", 8, 32),
        ("xl", 16, 64),
        ("2xl", 32, 64),
        ("4xl", 64, 128),
    ];

    /// The floors `platform` gives `size`, or `None` where it does not take it, from the two tables above.
    fn floor_of(platform: &str, size: &str) -> Option<(u32, u32)> {
        let rows = match platform {
            "windows/amd64" => &WIN_FLOORS[..],
            "linux/arm64" | "linux/amd64" => &FLOORS[..],
            _ => &[],
        };
        let (_, vcpus, gib) = rows.iter().find(|(s, ..)| *s == size)?;
        Some((*vcpus, *gib))
    }

    /// The independent NVMe figures (D257, AWS's answer of 2026-12-30). The same series
    /// of vCPU counts applies to each family, with 2, 4 or 8 GiB a vCPU.
    fn scratch_spec(ty: &str) -> Option<(u32, u32)> {
        let (family, suffix) = ty.split_once('.')?;
        let memory = match family {
            "c9gd" | "c8id" => 2,
            "m9gd" | "m8id" => 4,
            "r9gd" | "r8id" => 8,
            _ => return None,
        };
        let cpus = match suffix {
            "large" => 2,
            "xlarge" => 4,
            "2xlarge" => 8,
            "4xlarge" => 16,
            "8xlarge" => 32,
            "16xlarge" => 64,
            _ => return None,
        };
        Some((cpus, memory * cpus))
    }

    /// The vCPUs and GiB of any type the map holds, from the three spec tables alone.
    fn real(ty: &str) -> (u32, u32) {
        match GPU_SPECS.iter().find(|(t, ..)| *t == ty) {
            Some((_, _, _, vcpus, gib)) => (*vcpus, *gib),
            None => scratch_spec(ty).unwrap_or_else(|| spec(ty)),
        }
    }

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

    /// What a lease of `size` asks for, with `gpu` or `class`, and no memory.
    fn wants<'a>(size: &'a str, gpu: Option<&'a str>, class: Option<&'a str>) -> Asks<'a> {
        Asks {
            gpu,
            class,
            ..Asks::plain(size)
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
            id: "id".to_string(),
            project: project.to_string(),
            state: state.to_string(),
            platform: platform.to_string(),
            host: None,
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
        assert_eq!(instance_type_for("s"), Some("c9g.large"));
        assert_eq!(instance_type_for("m"), Some("c9g.xlarge"));
        assert_eq!(instance_type_for("l"), Some("c9g.2xlarge"));
        assert_eq!(instance_type_for("xl"), Some("c9g.4xlarge"));
        assert_eq!(instance_type_for("2xl"), Some("c9g.8xlarge"));
        assert_eq!(instance_type_for("4xl"), Some("c9g.16xlarge"));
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
        assert_eq!(WINDOWS_FLOORS, SIZES.map(|size| floor_of(WIN, size)));
        for platform in ["linux/arm64", "linux/amd64", WIN] {
            for (place, size) in SIZES.iter().enumerate() {
                assert_eq!(floors(platform, place), floor_of(platform, size));
                assert_eq!(floors(platform, place).is_some(), {
                    instance_type_on(platform, size).is_some()
                });
            }
            assert_eq!(floors(platform, SIZES.len()), None);
        }
    }

    #[test]
    fn linux_amd64_takes_the_c8a_ladder_and_windows_amd64_m8a_then_c8a_from_l() {
        let ladder = |platform: &str| SIZES.map(|s| instance_type_on(platform, s));
        assert_eq!(
            ladder("linux/amd64"),
            [
                Some("c8a.large"),
                Some("c8a.large"),
                Some("c8a.xlarge"),
                Some("c8a.2xlarge"),
                Some("c8a.4xlarge"),
                Some("c8a.8xlarge"),
                Some("c8a.16xlarge")
            ]
        );
        assert_eq!(
            ladder("windows/amd64"),
            [
                None,
                None,
                None,
                Some("m8a.2xlarge"),
                Some("m8a.4xlarge"),
                Some("c8a.8xlarge"),
                Some("c8a.16xlarge")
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
    fn xs_and_s_are_c9g_large_on_arm64_and_c8a_large_on_linux_amd64() {
        // One machine by two names (D217 M1).
        for size in ["xs", "s"] {
            assert_eq!(instance_type_on("linux/arm64", size), Some("c9g.large"));
            assert_eq!(instance_type_on("linux/amd64", size), Some("c8a.large"));
        }
    }

    /// The sizes `windows/amd64` takes no lease of, with a GPU or without (D249 W1).
    const UNDER_L: [&str; 3] = ["xs", "s", "m"];

    /// The sizes a GPU lease does not take (D206 G4b; D249 W2).
    const UNDER_XL: [&str; 4] = ["xs", "s", "m", "l"];

    /// Types with too little for any Windows host, or a GPU one under `xl` (`g6e.2xlarge`, which has 64
    /// GiB), which a Windows host made before D206 G4b can still have.
    const NO_LONGER_MAPPED: [&str; 6] = [
        "m8a.large",
        "m8a.xlarge",
        "g6.xlarge",
        "g6.2xlarge",
        "g6e.xlarge",
        "g6e.2xlarge",
    ];

    #[test]
    fn no_size_under_l_has_a_type_on_windows_amd64_none_under_xl_a_gpu_and_no_type_meets_one() {
        for size in UNDER_XL {
            let plain = !UNDER_L.contains(&size);
            assert_eq!(
                instance_type_on("windows/amd64", size).is_some(),
                plain,
                "{size}"
            );
            for gpu in GPUS {
                assert_eq!(gpu_type_on("windows/amd64", gpu, size), None, "{size}");
            }
            for ty in types_on("windows/amd64")
                .into_iter()
                .chain(NO_LONGER_MAPPED)
                .chain(["c8a.large"])
            {
                for gpu in [None, Some("l4"), Some("l40s")] {
                    if gpu.is_none() && plain {
                        continue;
                    }
                    assert!(
                        !meets_lease_on("windows/amd64", ty, wants(size, gpu, None)),
                        "{ty} {size} {gpu:?}"
                    );
                }
            }
        }
    }

    /// The smallest Windows host's type meets an `l` and nothing larger, and every type the map holds
    /// there, a GPU's included, meets a plain `l` (D249 W1).
    #[test]
    fn an_l_on_windows_amd64_is_met_by_every_type_the_map_holds_there() {
        for ty in types_on(WIN) {
            assert!(meets_on(WIN, ty, "l"), "{ty}");
        }
        for size in ["xl", "2xl", "4xl"] {
            assert!(!meets_on(WIN, "m8a.2xlarge", size), "{size}");
            assert!(!meets_on(WIN, "r8a.2xlarge", size), "{size}");
        }
        assert_eq!(size_of_type(WIN, "m8a.2xlarge"), Some("l"));
        assert_eq!(target(&[asks("l", None, "")]), Some("m8a.2xlarge"));
    }

    #[test]
    fn a_pending_lease_under_l_on_windows_amd64_sets_no_type() {
        // One stored before D206 G4b, or by a hand edit: it never sets the host's type, and one at a
        // size the platform takes still does.
        let key = HostKey::new("p", "windows/amd64");
        for size in UNDER_L {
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
                        !meets_lease_on("windows/amd64", ty, wants(size, gpu, None)),
                        "{ty} {size} {gpu:?}"
                    );
                }
            }
        }
        // The same types are linux/amd64's as before.
        for ty in &NO_LONGER_MAPPED[..2] {
            assert!(is_mapped_on("linux/amd64", ty), "{ty}");
        }
    }

    /// The least a Windows host has, and the least one with a GPU has (D249 W1, W2). Every shortfall is
    /// named, before the list of the types is compared.
    #[test]
    fn every_type_on_windows_amd64_has_at_least_8_vcpus_and_32_gib_and_a_gpus_16_and_64() {
        let types = types_on("windows/amd64");
        let mut short = Vec::new();
        for ty in &types {
            let (vcpus, gib) = real(ty);
            let (least_vcpus, least_gib) = if ty.starts_with('g') {
                (16, 64)
            } else {
                (8, 32)
            };
            if vcpus < least_vcpus {
                short.push(format!("{ty} has {vcpus} vCPUs, under {least_vcpus}"));
            }
            if gib < least_gib {
                short.push(format!("{ty} has {gib} GiB, under {least_gib}"));
            }
        }
        assert!(short.is_empty(), "{short:?}");
        assert_eq!(
            types,
            [
                "m8a.2xlarge",
                "m8a.4xlarge",
                "c8a.8xlarge",
                "c8a.16xlarge",
                "m8a.8xlarge",
                "m8a.16xlarge",
                "r8a.2xlarge",
                "r8a.4xlarge",
                "r8a.8xlarge",
                "r8a.16xlarge",
                "g6.4xlarge",
                "g6.8xlarge",
                "g6.16xlarge",
                "g6e.4xlarge",
                "g6e.8xlarge",
                "g6e.16xlarge",
                "m8id.2xlarge",
                "m8id.4xlarge",
                "c8id.8xlarge",
                "c8id.16xlarge",
                "m8id.8xlarge",
                "m8id.16xlarge",
                "r8id.2xlarge",
                "r8id.4xlarge",
                "r8id.8xlarge",
                "r8id.16xlarge",
            ]
        );
    }

    /// What the module says a type has is what AWS's figures say, on every platform (D206 G4f).
    #[test]
    fn every_mapped_type_holds_its_real_vcpus_and_memory() {
        let mut checked = 0;
        for platform in ["linux/arm64", "linux/amd64", WIN] {
            for ty in types_on(platform) {
                assert_eq!(holds(platform, ty), Some(real(ty)), "{platform} {ty}");
                checked += 1;
            }
            assert_eq!(holds(platform, "m8a.12xlarge"), None, "{platform}");
        }
        assert_eq!(checked, 36 + 36 + 26);
    }

    /// Every possible lease shape takes the twin of the type selected without the flag. This checks
    /// the family and size independently of the driver's table as well as D257's vCPU and GiB figures.
    #[test]
    fn fast_scratch_preserves_the_size_memory_and_gpu_for_every_mapped_type() {
        for platform in ["linux/arm64", "linux/amd64", WIN] {
            let mut checked = std::collections::BTreeSet::new();
            for size in SIZES {
                let memory = memories().into_iter().map(|gib| with(size, None, gib));
                let classes = CLASSES.map(|class| wants(size, None, Some(class)));
                let gpus = GPUS.map(|gpu| wants(size, Some(gpu), None));
                for ordinary in memory.chain(classes).chain(gpus) {
                    let fast = Asks {
                        fast_scratch: true,
                        ..ordinary
                    };
                    let got = lease_type_on(platform, fast);
                    let Some(plain) = lease_type_on(platform, ordinary) else {
                        assert_eq!(got, None, "{platform} {fast:?}");
                        continue;
                    };
                    let (family, suffix) = plain.split_once('.').unwrap();
                    let twin = match family {
                        "c9g" => "c9gd",
                        "m9g" => "m9gd",
                        "r9g" => "r9gd",
                        "c8a" => "c8id",
                        "m8a" => "m8id",
                        "r8a" => "r8id",
                        "g6" | "g6e" => family,
                        _ => panic!("Unexpected family {family}"),
                    };
                    let expected = format!("{twin}.{suffix}");
                    assert_eq!(got, Some(expected.as_str()), "{platform} {fast:?}");
                    assert_eq!(real(plain), real(&expected));
                    assert_eq!(read_as(platform, fast), Some(real(plain)));
                    assert!(meets_lease_on(platform, &expected, ordinary));
                    assert!(meets_lease_on(platform, &expected, fast));
                    assert_eq!(
                        meets_lease_on(platform, plain, fast),
                        ordinary.gpu.is_some()
                    );
                    checked.insert(plain);
                }
            }
            assert_eq!(checked.len(), if platform == WIN { 16 } else { 18 });
        }
    }

    #[test]
    fn a_twin_cannot_cross_platforms_or_override_the_windows_minimum() {
        for (platform, ty) in [
            ("linux/arm64", "c8id.xlarge"),
            ("linux/amd64", "r9gd.8xlarge"),
            ("linux/amd64", "g6.4xlarge"),
            ("linux/arm64", "m9gd.12xlarge"),
            (WIN, "m8id.xlarge"),
            (WIN, "c8id.4xlarge"),
            (WIN, "r9gd.8xlarge"),
            ("windows/arm64", "c9gd.xlarge"),
        ] {
            assert!(!has_fast_scratch_on(platform, ty), "{platform} {ty}");
            assert!(!is_mapped_on(platform, ty), "{platform} {ty}");
            assert_eq!(holds(platform, ty), None, "{platform} {ty}");
        }
    }

    /// The type each lease asks for, written out by hand: a column for no class, `c`, `m`, `r`, `l4` and
    /// `l40s` (D206 G4, G4f). `-` is none.
    #[test]
    fn the_type_asked_is_the_one_written_out_for_every_platform_size_class_and_gpu() {
        let rows = [
            ("l", "m8a.2xlarge - m8a.2xlarge r8a.2xlarge - -"),
            (
                "xl",
                "m8a.4xlarge - m8a.4xlarge r8a.4xlarge g6.4xlarge g6e.4xlarge",
            ),
            (
                "2xl",
                "c8a.8xlarge c8a.8xlarge m8a.8xlarge r8a.8xlarge g6.8xlarge g6e.8xlarge",
            ),
            (
                "4xl",
                "c8a.16xlarge c8a.16xlarge m8a.16xlarge r8a.16xlarge g6.16xlarge g6e.16xlarge",
            ),
        ];
        let asks = [
            (None, None),
            (None, Some("c")),
            (None, Some("m")),
            (None, Some("r")),
            (Some("l4"), None),
            (Some("l40s"), None),
        ];
        for size in SIZES.into_iter().chain(["xxl", "3xl", "8xl", "2XL"]) {
            let row = rows.iter().find(|(s, _)| *s == size);
            let row = row.map_or("- - - - - -", |(_, row)| row);
            for (cell, (gpu, class)) in row.split(' ').zip(asks) {
                let want = (cell != "-").then_some(cell);
                assert_eq!(
                    lease_type_on(WIN, wants(size, gpu, class)),
                    want,
                    "{size} {gpu:?} {class:?}"
                );
                // A Linux platform has no GPU type, and none of class c or r.
                for platform in ["linux/arm64", "linux/amd64", "windows/arm64"] {
                    if gpu.is_some() || matches!(class, Some("c" | "r")) {
                        assert_eq!(lease_type_on(platform, wants(size, gpu, class)), None);
                    }
                }
            }
        }
    }

    #[test]
    fn the_sizes_and_the_types_of_a_platform_are_the_tables() {
        assert_eq!(sizes_on("linux/arm64"), SIZES);
        assert_eq!(sizes_on("linux/amd64"), SIZES);
        assert_eq!(sizes_on("windows/amd64"), ["l", "xl", "2xl", "4xl"]);
        for gpu in GPUS {
            assert_eq!(
                gpu_sizes_on("windows/amd64", gpu),
                ["xl", "2xl", "4xl"],
                "{gpu}"
            );
            assert!(gpu_sizes_on("linux/amd64", gpu).is_empty(), "{gpu}");
        }
        assert!(gpu_sizes_on("windows/amd64", "a10g").is_empty());
        assert_eq!(types_on(WIN).len(), 26);
        assert_eq!(types_on("linux/arm64").len(), 36);
        assert_eq!(types_on("linux/amd64").len(), 36);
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
            for (size, ty) in SIZES.iter().zip(types) {
                let Some(ty) = ty else { continue };
                let (want_vcpus, want_gib) = floor_of(platform, size).unwrap();
                let (vcpus, gib) = spec(ty);
                assert!(
                    vcpus >= want_vcpus && gib >= want_gib,
                    "{platform} {size}: {ty} has {vcpus} vCPUs and {gib} GiB"
                );
            }
        }
    }

    #[test]
    fn every_mapped_type_is_the_cheapest_latest_generation_c_m_or_r_type_meeting_its_floors() {
        for (platform, types) in COLUMNS {
            let families = latest_families(platform);
            for (size, ty) in SIZES.iter().zip(types) {
                let Some(ty) = ty else { continue };
                let (want_vcpus, want_gib) = floor_of(platform, size).unwrap();
                let cheapest = SPECS
                    .iter()
                    .filter(|row| families.contains(&family(row.0)))
                    .filter(|row| row.1 >= want_vcpus && row.2 >= want_gib)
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
    fn a_c9g_large_host_meets_xs_and_s_and_no_larger_size() {
        assert!(meets("c9g.large", "xs"));
        assert!(meets("c9g.large", "s"));
        for size in ["m", "l", "xl", "2xl", "4xl"] {
            assert!(!meets("c9g.large", size), "{size}");
        }
        assert!(meets_on("linux/amd64", "c8a.large", "xs"));
        assert!(meets_on("linux/amd64", "c8a.large", "s"));
        assert!(!meets_on("linux/amd64", "c8a.large", "m"));
    }

    #[test]
    fn every_linux_type_meets_xs_and_s() {
        for (platform, _) in &COLUMNS[..2] {
            for ty in types_on(platform) {
                assert!(meets_on(platform, ty, "s"), "{platform} {ty}");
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
            ("linux/arm64", "c9g.8xlarge", "c9g.4xlarge", &SIZES[..5]),
            ("linux/amd64", "c8a.8xlarge", "c8a.4xlarge", &SIZES[..5]),
            // windows/amd64 takes no size under l (D249 W1), and its 2xl is c8a.8xlarge (D206 G4f).
            ("windows/amd64", "c8a.8xlarge", "m8a.4xlarge", &SIZES[3..5]),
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
            ("linux/arm64", "c9g.8xlarge"),
            ("linux/amd64", "c8a.8xlarge"),
            ("windows/amd64", "c8a.8xlarge"),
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
            ("linux/arm64", "c9g.16xlarge", "c9g.8xlarge", &SIZES[..]),
            ("linux/amd64", "c8a.16xlarge", "c8a.8xlarge", &SIZES[..]),
            ("windows/amd64", "c8a.16xlarge", "c8a.8xlarge", &SIZES[3..]),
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
            ("linux/arm64", "c9g.16xlarge"),
            ("linux/amd64", "c8a.16xlarge"),
            ("windows/amd64", "c8a.16xlarge"),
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
        assert!(meets_on("windows/amd64", "m8a.2xlarge", "l"));
        assert!(!meets_on("windows/amd64", "m8a.2xlarge", "xl"));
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
        assert_eq!(resize_target(&leases, "p"), Some("c9g.2xlarge"));
        assert_eq!(resize_target(&leases, "none"), None);
        assert_eq!(resize_target(&[], "p"), None);
    }

    #[test]
    fn the_latest_families_are_the_maps_c_m_and_r_families_and_never_t_class() {
        // D138, O2: derived from each platform's column, in its types' order.
        assert_eq!(
            latest_families_on("linux/arm64"),
            ["c9g", "m9g", "r9g", "c9gd", "m9gd", "r9gd"]
        );
        assert_eq!(
            latest_families_on("linux/amd64"),
            ["c8a", "m8a", "r8a", "c8id", "m8id", "r8id"]
        );
        assert_eq!(
            latest_families_on("windows/amd64"),
            ["c8a", "m8a", "r8a", "c8id", "m8id", "r8id"]
        );
        assert!(latest_families_on("windows/arm64").is_empty());
        assert!(latest_families_on("").is_empty());
        // Every type a platform's column holds is in one of that platform's families, and in none
        // of another architecture's.
        for (platform, column) in &COLUMNS {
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
        // The ordinary spec table's families still come first. Every mapped non-GPU
        // type, including its NVMe twin, has one of the allowed families.
        for platform in ["linux/arm64", "linux/amd64", "windows/amd64"] {
            let derived = latest_families_on(platform);
            for ty in types_on(platform) {
                assert_eq!(
                    is_latest_family_on(platform, family(ty)),
                    !ty.starts_with('g'),
                    "{platform} {ty}"
                );
            }
            assert_eq!(
                derived[..3],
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
    fn a_pending_s_lease_beside_an_xs_one_sets_c9g_large_too() {
        let leases = [
            record("pending", "p", Some(NAME), "xs"),
            record("pending", "p", Some(NAME), "s"),
        ];
        assert_eq!(resize_target(&leases, "p"), Some("c9g.large"));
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
            Some("c8a.2xlarge")
        );
        assert_eq!(
            resize_target_keyed(&leases, &HostKey::linux_arm64("p")),
            Some("c9g.4xlarge")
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
            for (size, row) in SIZES.iter().zip(types) {
                let Some((ty, own_gib)) = row else {
                    assert!(UNDER_XL.contains(size), "{model} {size}");
                    continue;
                };
                let (want_vcpus, want_gib) = floor_of(WIN, size).unwrap();
                let (_, _, _, vcpus, gib) = GPU_SPECS
                    .iter()
                    .find(|(t, m, s, ..)| *t == ty && *m == model && s == size)
                    .unwrap_or_else(|| panic!("{ty} is not {model}'s {size}"));
                assert!(*vcpus == want_vcpus && *gib >= want_gib, "{ty}");
                assert_eq!(*gib, own_gib, "{ty}");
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
                lease_type_on(WIN, wants("xl", Some(model), None)),
                None,
                "{model:?}"
            );
        }
        for size in ["xs", "s", "m", "l", "xxl", "XL", "3xl", "8xl"] {
            assert_eq!(gpu_type_on(WIN, "l4", size), None, "{size}");
        }
        assert_eq!(
            lease_type_on(WIN, wants("xl", None, None)),
            Some("m8a.4xlarge")
        );
        assert_eq!(lease_type_on(WIN, wants("m", None, None)), None);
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
                // windows/amd64 takes no size under l (D249 W1), and with a GPU none under xl (D206 G4b).
                let plain = !UNDER_L.contains(&want) && place(have) >= place(want);
                assert_eq!(meets_on(WIN, ty, want), plain, "{ty} {want}");
                assert_eq!(
                    meets_lease_on(WIN, ty, wants(want, None, None)),
                    plain,
                    "{ty} {want}"
                );
                for gpu in GPUS {
                    let met = gpu == model && plain && !UNDER_XL.contains(&want);
                    assert_eq!(
                        meets_lease_on(WIN, ty, wants(want, Some(gpu), None)),
                        met,
                        "{ty} {want} {gpu}"
                    );
                    // No plain host meets a lease that asks for a GPU, and no Linux host does.
                    assert!(!meets_lease_on(
                        WIN,
                        "m8a.8xlarge",
                        wants(want, Some(gpu), None)
                    ));
                    assert!(!meets_lease_on(
                        WIN,
                        "m8a.16xlarge",
                        wants(want, Some(gpu), None)
                    ));
                    assert!(!meets_lease_on(
                        "linux/amd64",
                        ty,
                        wants(want, Some(gpu), None)
                    ));
                }
            }
        }
        assert!(!meets_lease_on(
            WIN,
            "g6.8xlarge",
            wants("xl", Some("a10g"), None)
        ));
        assert!(!meets_lease_on(WIN, "", wants("xl", Some("l4"), None)));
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
            (vec![asks("2xl", None, T1)], "c8a.8xlarge"),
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
        // The same time, the other model first in the file: the file's order, never the models' (plant gp3).
        let t = "2026-12-26T10:00:00Z";
        let l40s_first = [asks("xl", Some("l40s"), t), asks("xl", Some("l4"), t)];
        assert_eq!(target(&l40s_first), l40s);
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
        for (platform, m) in [("linux/arm64", "c9g.xlarge"), ("linux/amd64", "c8a.xlarge")] {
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
    // ---- v1.15: the class types (D206 G4c, G4f) -----------------------------------------------

    /// A `pending` `windows/amd64` lease of `p` asking for `class`.
    fn of_class(size: &str, class: Option<&str>) -> Record {
        Record {
            class: class.map(str::to_string),
            ..asks(size, None, "2026-12-26T10:00:00Z")
        }
    }

    #[test]
    fn the_class_table_is_c_m_and_r_on_windows_amd64_and_c_has_no_l_or_xl() {
        assert_eq!(CLASSES, ["c", "m", "r"]);
        assert_eq!(CLASS_TYPES.map(|(class, _)| class), CLASSES);
        assert_eq!(class_sizes_on(WIN, "c"), ["2xl", "4xl"]);
        assert_eq!(class_sizes_on(WIN, "m"), ["l", "xl", "2xl", "4xl"]);
        assert_eq!(class_sizes_on(WIN, "r"), ["l", "xl", "2xl", "4xl"]);
        // The types that no plain size has, and no other.
        assert_eq!(
            memory_ladder_on(WIN),
            [
                "m8a.8xlarge",
                "m8a.16xlarge",
                "r8a.2xlarge",
                "r8a.4xlarge",
                "r8a.8xlarge",
                "r8a.16xlarge"
            ]
        );
        for (class, size) in CLASSES
            .iter()
            .flat_map(|c| class_sizes_on(WIN, c).into_iter().map(move |s| (*c, s)))
        {
            let ty = class_type_on(WIN, class, size).unwrap();
            assert!(is_mapped_on(WIN, ty), "{ty}");
            assert_eq!(size_of_type(WIN, ty), Some(size), "{ty}");
            assert_eq!(gpu_of_type(WIN, ty), None, "{ty}");
            assert_eq!(gpu_of_family_on(WIN, ty), None, "{ty}");
        }
        for not in ["C", "R", "x", "cm", ""] {
            assert_eq!(class_type_on(WIN, not, "2xl"), None, "{not:?}");
            assert!(class_sizes_on(WIN, not).is_empty(), "{not:?}");
        }
        // Class c starts at 2xl, and an M or an R type under 8 vCPUs is no Windows host's (D206 G4c;
        // D249 W1).
        for ty in [
            "c8a.large",
            "c8a.2xlarge",
            "c8a.4xlarge",
            "c8a.12xlarge",
            "c8a.24xlarge",
            "C8a.8xlarge",
            "m8a.xlarge",
            "r8a.xlarge",
            "r8a.12xlarge",
            "R8a.4xlarge",
        ] {
            assert!(!is_mapped_on(WIN, ty), "{ty}");
        }
    }

    #[test]
    fn no_platform_but_windows_amd64_has_a_class_type() {
        for platform in ["linux/arm64", "linux/amd64", "windows/arm64", ""] {
            for class in CLASSES {
                assert!(class_types(platform, class).is_none(), "{platform:?}");
            }
            // The types themselves are linux/amd64's too, by the memory asked (D217 M2).
            for ty in ["c8a.8xlarge", "c8a.16xlarge", "r8a.4xlarge", "r8a.8xlarge"] {
                let mapped = platform == "linux/amd64";
                assert_eq!(is_mapped_on(platform, ty), mapped, "{platform:?} {ty}");
                for size in SIZES {
                    let met = mapped && !matches!((ty, size), (_, "4xl") | ("r8a.4xlarge", "2xl"));
                    let met = met || (mapped && ty == "c8a.16xlarge");
                    assert_eq!(
                        meets_on(platform, ty, size),
                        met,
                        "{platform:?} {ty} {size}"
                    );
                }
            }
            for size in SIZES {
                assert_eq!(class_type_on(platform, "c", size), None, "{platform:?}");
                assert_eq!(class_type_on(platform, "r", size), None, "{platform:?}");
                assert_eq!(
                    lease_type_on(platform, wants(size, None, Some("m"))),
                    instance_type_on(platform, size),
                    "{platform:?}"
                );
            }
        }
    }

    /// Each class type has its size's vCPUs and the memory its row says, which is its size's floor or more,
    /// and is of its class's family there; and a class has more memory than the one before it.
    #[test]
    fn every_class_type_has_its_sizes_vcpus_and_the_memory_its_row_says() {
        let mut rows = 0;
        for (at, (class, types)) in CLASS_TYPES.iter().enumerate() {
            for (place, row) in types.iter().enumerate() {
                let size = SIZES[place];
                let Some((ty, gib)) = row else { continue };
                let (vcpus, floor) = floor_of(WIN, size).unwrap();
                assert_eq!(spec(ty), (vcpus, *gib), "{class} {size}: {ty}");
                assert!(*gib >= floor, "{class} {size}: {ty}");
                assert!(family(ty).starts_with(class), "{class} {size}: {ty}");
                assert!(is_latest_family_on(WIN, family(ty)), "{ty}");
                if let Some((_, less)) = at.checked_sub(1).and_then(|i| CLASS_TYPES[i].1[place]) {
                    assert!(*gib > less, "{class} {size}: {ty}");
                }
                rows += 1;
            }
        }
        assert_eq!(rows, 10);
    }

    /// Every lease on `windows/amd64`: its size, its GPU and its class, one that no run could place
    /// (class `c` at `l` and `xl`, a GPU at `l`) included.
    fn every_lease() -> Vec<(&'static str, Option<&'static str>, Option<&'static str>)> {
        let mut leases = Vec::new();
        for size in ["l", "xl", "2xl", "4xl"] {
            for class in [None, Some("c"), Some("m"), Some("r")] {
                leases.push((size, None, class));
            }
            for gpu in GPUS {
                leases.push((size, Some(gpu), None));
            }
        }
        leases
    }

    /// Whether a host of `have` meets the lease, by AWS's figures alone (D206 G4f, G5): a lease with no class
    /// asks its size's floors, one with a class the figures of its class's type, and a GPU lease its own
    /// model with its size's vCPUs or more.
    fn oracle(have: &str, size: &str, gpu: Option<&str>, class: Option<&str>) -> bool {
        let (vcpus, gib) = real(have);
        let (floor_vcpus, floor_gib) = floor_of(WIN, size).unwrap();
        let model = GPU_SPECS.iter().find(|(t, ..)| *t == have).map(|r| r.1);
        if gpu.is_some() {
            return model == gpu && vcpus >= floor_vcpus && size != "l";
        }
        let want_gib = match class {
            None => Some(floor_gib),
            // 2, 4 and 8 GiB for each vCPU of the size, and no C type under 64 GiB.
            Some("c") => Some(floor_vcpus * 2).filter(|gib| *gib >= 64),
            Some("m") => Some(floor_vcpus * 4),
            Some(_) => Some(floor_vcpus * 8),
        };
        vcpus >= floor_vcpus && want_gib.is_some_and(|want| gib >= want)
    }

    #[test]
    fn a_windows_host_meets_a_lease_by_its_own_vcpus_its_own_memory_and_its_gpu() {
        let mut met = 0;
        for have in types_on(WIN) {
            for (size, gpu, class) in every_lease() {
                let want = oracle(have, size, gpu, class);
                assert_eq!(
                    meets_lease_on(WIN, have, wants(size, gpu, class)),
                    want,
                    "{have} {size} {gpu:?} {class:?}"
                );
                met += usize::from(want);
            }
            // A size or a class no table has is met by nothing.
            for size in ["m", "xxl", "3xl", "8xl", "2XL", "4XL", ""] {
                for class in [None, Some("c"), Some("m"), Some("r")] {
                    assert!(
                        !meets_lease_on(WIN, have, wants(size, None, class)),
                        "{size}"
                    );
                }
            }
            for class in ["x", "R", ""] {
                assert!(!meets_lease_on(WIN, have, wants("xl", None, Some(class))));
            }
        }
        assert!(met > 0);
    }

    /// The contract's named examples, written out one by one (D206 G4f).
    #[test]
    fn the_named_hosts_meet_the_leases_written_out() {
        for (have, size, class, met) in [
            ("c8a.8xlarge", "2xl", None, true),
            ("c8a.8xlarge", "2xl", Some("c"), true),
            ("c8a.8xlarge", "2xl", Some("m"), false),
            ("m8a.8xlarge", "2xl", None, true),
            ("m8a.8xlarge", "2xl", Some("c"), true),
            ("m8a.8xlarge", "2xl", Some("m"), true),
            ("m8a.8xlarge", "xl", Some("r"), true),
            ("m8a.8xlarge", "2xl", Some("r"), false),
            ("m8a.4xlarge", "xl", Some("r"), false),
            ("m8a.16xlarge", "4xl", Some("r"), false),
            ("g6.8xlarge", "2xl", Some("m"), true),
            ("g6e.4xlarge", "xl", Some("r"), true),
            ("r8a.4xlarge", "xl", None, true),
            ("r8a.4xlarge", "xl", Some("m"), true),
            ("r8a.4xlarge", "xl", Some("r"), true),
            ("r8a.4xlarge", "2xl", None, false),
            ("r8a.4xlarge", "2xl", Some("c"), false),
            ("r8a.4xlarge", "2xl", Some("m"), false),
            ("r8a.4xlarge", "2xl", Some("r"), false),
        ] {
            assert_eq!(
                meets_lease_on(WIN, have, wants(size, None, class)),
                met,
                "{have} {size} {class:?}"
            );
        }
        // An R host has no GPU, whatever its memory.
        for gpu in GPUS {
            assert!(!meets_lease_on(
                WIN,
                "r8a.16xlarge",
                wants("xl", Some(gpu), None)
            ));
        }
    }

    #[test]
    fn a_type_is_smaller_than_a_size_by_its_vcpus_alone() {
        for (platform, ty, size, want) in [
            (WIN, "m8a.4xlarge", "2xl", true),
            (WIN, "g6.4xlarge", "2xl", true),
            (WIN, "r8a.4xlarge", "2xl", true),
            (WIN, "m8a.2xlarge", "xl", true),
            (WIN, "m8a.2xlarge", "l", false),
            // Of the size asked, with less memory than a class can ask.
            (WIN, "c8a.8xlarge", "2xl", false),
            (WIN, "m8a.8xlarge", "2xl", false),
            (WIN, "m8a.4xlarge", "xl", false),
            (WIN, "m8a.8xlarge", "xl", false),
            (WIN, "m8a.8xlarge", "4xl", true),
            (WIN, "c8a.8xlarge", "4xl", true),
            (WIN, "r8a.8xlarge", "4xl", true),
            (WIN, "c8a.16xlarge", "4xl", false),
            ("linux/arm64", "m9g.8xlarge", "4xl", true),
            ("linux/arm64", "m9g.16xlarge", "4xl", false),
            // The same vCPUs by another name, and one machine by two (D217 M1).
            ("linux/arm64", "c9g.large", "s", false),
            ("linux/arm64", "m9g.large", "xs", false),
            ("linux/arm64", "c9g.large", "m", true),
            // Of the size asked, with less memory than a lease can ask.
            ("linux/arm64", "c9g.xlarge", "m", false),
            ("linux/amd64", "r8a.large", "m", true),
            // No size there, so none it is smaller than.
            (WIN, "m8a.4xlarge", "s", false),
            (WIN, "m8a.xlarge", "2xl", false),
            (WIN, "m8a.4xlarge", "xxl", false),
        ] {
            assert_eq!(is_smaller_on(platform, ty, size), want, "{ty} {size}");
        }
    }

    /// The smallest type of `types`, by AWS's vCPUs and then GiB, that `meets`, or `None`.
    fn smallest(types: &[&'static str], meets: impl Fn(&str) -> bool) -> Option<&'static str> {
        types
            .iter()
            .copied()
            .filter(|t| meets(t))
            .min_by_key(|t| real(t))
    }

    /// The types of `windows/amd64` with no GPU.
    fn plain_types() -> Vec<&'static str> {
        let types = types_on(WIN);
        types.into_iter().filter(|t| !t.starts_with('g')).collect()
    }

    /// The type each lease with no GPU sets by itself, and each two of them together, in either order: the
    /// smallest that meets both, an R type only when one asks class `r` (D206 G4f).
    #[test]
    fn two_waiting_leases_with_no_gpu_set_the_smallest_type_that_meets_both() {
        let types = plain_types();
        assert_eq!(types.len(), 20);
        let leases: Vec<_> = every_lease()
            .into_iter()
            .filter(|(size, gpu, class)| {
                gpu.is_none() && !(["l", "xl"].contains(size) && *class == Some("c"))
            })
            .collect();
        assert_eq!(leases.len(), 14);
        for (size, _, class) in &leases {
            assert_eq!(
                target(&[of_class(size, *class)]),
                lease_type_on(WIN, wants(size, None, *class)),
                "{size} {class:?}"
            );
        }
        for (a_size, _, a_class) in &leases {
            for (b_size, _, b_class) in &leases {
                let what = format!("{a_size} {a_class:?} beside {b_size} {b_class:?}");
                let pair = [of_class(a_size, *a_class), of_class(b_size, *b_class)];
                let got = target(&pair).unwrap();
                let both = |t: &str| {
                    oracle(t, a_size, None, *a_class) && oracle(t, b_size, None, *b_class)
                };
                assert!(both(got), "{what}: {got}");
                assert_eq!(Some(got), smallest(&types, both), "{what}");
                for t in &types {
                    assert!(!both(t) || real(t) >= real(got), "{what}: {t} is smaller");
                }
                let asks_r = [a_class, b_class].contains(&&Some("r"));
                assert!(asks_r || !got.starts_with('r'), "{what}: {got}");
            }
        }
    }

    /// The type the waiting leases set, with none that asks for a GPU, written out, whichever stands first in
    /// the file (D206 G4f).
    #[test]
    fn the_waiting_leases_named_set_the_type_written_out() {
        let of = of_class;
        let (c, m, r) = (Some("c"), Some("m"), Some("r"));
        for (leases, want) in [
            // The contract's own three.
            (vec![of("2xl", None), of("xl", r)], "m8a.8xlarge"),
            (vec![of("2xl", c), of("xl", r)], "m8a.8xlarge"),
            (vec![of("2xl", r), of("4xl", None)], "m8a.16xlarge"),
            (vec![of("2xl", c), of("2xl", c)], "c8a.8xlarge"),
            (vec![of("2xl", c), of("xl", None)], "c8a.8xlarge"),
            (vec![of("2xl", c), of("2xl", None)], "c8a.8xlarge"),
            (vec![of("2xl", c), of("2xl", m)], "m8a.8xlarge"),
            (vec![of("2xl", None), of("2xl", m)], "m8a.8xlarge"),
            (vec![of("xl", None), of("2xl", None)], "c8a.8xlarge"),
            (vec![of("xl", m), of("xl", None)], "m8a.4xlarge"),
            (vec![of("xl", r), of("xl", None)], "r8a.4xlarge"),
            (vec![of("xl", r), of("xl", m)], "r8a.4xlarge"),
            (vec![of("2xl", r), of("2xl", m)], "r8a.8xlarge"),
            (vec![of("4xl", r), of("xl", None)], "r8a.16xlarge"),
            (vec![of("4xl", None), of("2xl", m)], "c8a.16xlarge"),
            (vec![of("4xl", None), of("xl", r)], "c8a.16xlarge"),
            (vec![of("4xl", c), of("4xl", m)], "m8a.16xlarge"),
            // Three, and one at a size its class has no type for, as a hand edit could store, which counts
            // for nothing.
            (
                vec![of("2xl", c), of("xl", r), of("4xl", None)],
                "c8a.16xlarge",
            ),
            (
                vec![of("xl", None), of("2xl", m), of("xl", r)],
                "m8a.8xlarge",
            ),
            (vec![of("xl", c), of("xl", None)], "m8a.4xlarge"),
            // The smallest Windows host (D249 W1).
            (vec![of("l", None), of("l", m)], "m8a.2xlarge"),
            (vec![of("l", None), of("l", r)], "r8a.2xlarge"),
            (vec![of("l", r), of("xl", None)], "m8a.4xlarge"),
        ] {
            assert_eq!(target(&leases), Some(want), "{leases:?}");
            let reversed: Vec<Record> = leases.iter().rev().cloned().collect();
            assert_eq!(target(&reversed), Some(want), "{reversed:?}");
        }
        assert_eq!(target(&[of("xl", c)]), None);
        // A lease that no longer waits, or waits elsewhere, counts for nothing.
        let ready = Record {
            state: "ready".to_string(),
            ..of("2xl", m)
        };
        let other = Record {
            project: "q".to_string(),
            ..of("2xl", r)
        };
        assert_eq!(target(&[ready, of("2xl", c), other]), Some("c8a.8xlarge"));
    }

    /// With a GPU lease waiting, every lease with none beside it: the smallest type of its model that meets
    /// both, and where none does, the model's type at the larger of the two sizes (D206 G4f, G5).
    #[test]
    fn a_gpu_lease_beside_one_with_none_sets_its_models_smallest_type_that_meets_both() {
        let place = |size: &str| SIZES.iter().position(|s| *s == size).unwrap();
        let larger = |a, b| if place(a) >= place(b) { a } else { b };
        let mut fell_back = Vec::new();
        let gpu_leases = every_lease().into_iter().filter(|l| l.1.is_some());
        for (gpu_size, gpu, _) in gpu_leases.filter(|l| l.0 != "l") {
            let model = gpu.unwrap();
            for (size, _, class) in every_lease().into_iter().filter(|l| l.1.is_none()) {
                if ["l", "xl"].contains(&size) && class == Some("c") {
                    continue;
                }
                let what = format!("{model} {gpu_size} beside {size} {class:?}");
                let types: Vec<&str> = GPU_SPECS
                    .iter()
                    .filter(|r| r.1 == model)
                    .map(|r| r.0)
                    .collect();
                let both = |t: &str| oracle(t, gpu_size, gpu, None) && oracle(t, size, None, class);
                let want = smallest(&types, both).unwrap_or_else(|| {
                    fell_back.push((model, size, class));
                    let largest = larger(gpu_size, size);
                    GPU_SPECS
                        .iter()
                        .find(|r| r.1 == model && r.2 == largest)
                        .unwrap()
                        .0
                });
                let lease = of_class(size, class);
                let waits = asks(gpu_size, gpu, "2026-12-26T11:00:00Z");
                assert_eq!(
                    target(&[lease.clone(), waits.clone()]),
                    Some(want),
                    "{what}"
                );
                assert_eq!(target(&[waits, lease]), Some(want), "{what}");
            }
        }
        // Only class r at 4xl has more memory than every g6: once for each size of the l4 lease.
        assert_eq!(fell_back, [("l4", "4xl", Some("r")); 3]);
        // The named ones, written out.
        let l4 = |size: &str| asks(size, Some("l4"), "2026-12-26T11:00:00Z");
        for (leases, want) in [
            ([l4("xl"), of_class("xl", Some("r"))], "g6.8xlarge"),
            ([l4("xl"), of_class("2xl", None)], "g6.8xlarge"),
            ([l4("xl"), of_class("2xl", Some("c"))], "g6.8xlarge"),
            ([l4("xl"), of_class("2xl", Some("r"))], "g6.16xlarge"),
            ([l4("xl"), of_class("4xl", Some("r"))], "g6.16xlarge"),
            ([l4("xl"), of_class("xl", Some("m"))], "g6.4xlarge"),
        ] {
            assert_eq!(target(&leases), Some(want), "{leases:?}");
        }
    }

    // ---- v1.16: the memory a lease asks for (D217 M1 to M3) -------------------------------------

    /// What a lease of `size` asks for, with `gpu` and `memory_gib`.
    fn with<'a>(size: &'a str, gpu: Option<&'a str>, memory_gib: Option<u32>) -> Asks<'a> {
        Asks {
            gpu,
            memory_gib,
            ..Asks::plain(size)
        }
    }

    /// Memories at and beside every type's, and the two ends of what a lease MAY ask.
    fn memories() -> Vec<Option<u32>> {
        let edges = [4, 8, 16, 32, 64, 128, 256, 512];
        let near = edges.into_iter().flat_map(|gib| [gib - 1, gib, gib + 1]);
        [None, Some(1), Some(65536)]
            .into_iter()
            .chain(near.map(Some))
            .collect()
    }

    /// The type a lease gets, by AWS's figures alone: with a GPU its model's of the size, and else the one
    /// with the least memory of those with just the size's vCPUs and at least the size's own memory, when it
    /// has the memory asked.
    fn type_by_the_specs(platform: &str, asks: Asks<'_>) -> Option<&'static str> {
        let (vcpus, own) = floor_of(platform, asks.size)?;
        let want = own.max(asks.memory_gib.unwrap_or(0));
        types_on(platform)
            .into_iter()
            .filter(|t| gpu_of_type(platform, t) == asks.gpu)
            .filter(|t| real(t).0 == vcpus && real(t).1 >= want)
            .min_by_key(|t| real(t).1)
    }

    /// Every size, GPU and memory on every platform: the type asked for, which never has more vCPUs than the
    /// size, and every type that meets the lease, by AWS's figures (D217 M2, M3).
    #[test]
    fn a_lease_gets_the_least_memory_that_has_what_it_asks_at_its_own_vcpus() {
        let (mut some, mut none, mut met) = (0, 0, 0);
        for platform in ["linux/arm64", "linux/amd64", WIN] {
            for size in SIZES {
                for gpu in [None, Some("l4"), Some("l40s")] {
                    for memory in memories() {
                        let asks = with(size, gpu, memory);
                        let what = format!("{platform} {asks:?}");
                        let got = lease_type_on(platform, asks);
                        assert_eq!(got, type_by_the_specs(platform, asks), "{what}");
                        *(if got.is_some() { &mut some } else { &mut none }) += 1;
                        for have in types_on(platform) {
                            let want = got.is_some_and(|_| {
                                let (vcpus, own) = floor_of(platform, size).unwrap();
                                let (has_vcpus, has) = real(have);
                                has_vcpus >= vcpus
                                    && has >= own.max(memory.unwrap_or(0))
                                    && (gpu.is_none() || gpu_of_type(platform, have) == gpu)
                            });
                            assert_eq!(
                                meets_lease_on(platform, have, asks),
                                want,
                                "{what}: {have}"
                            );
                            met += usize::from(want);
                        }
                    }
                }
            }
        }
        assert!(some > 0 && none > 0 && met > 0);
    }

    /// On a Linux platform the type a memory gets is the cheapest latest-generation C, M or R type with the
    /// size's vCPUs or more and that memory, as each size's own is (D131; D217 M2).
    #[test]
    fn a_linux_leases_type_is_the_cheapest_with_its_vcpus_and_its_memory() {
        let mut checked = 0;
        for platform in ["linux/arm64", "linux/amd64"] {
            for size in SIZES {
                for memory in memories() {
                    let Some(got) = lease_type_on(platform, with(size, None, memory)) else {
                        continue;
                    };
                    let (vcpus, own) = floor_of(platform, size).unwrap();
                    let want = own.max(memory.unwrap_or(0));
                    let cheapest = SPECS
                        .iter()
                        .filter(|row| latest_families(platform).contains(&family(row.0)))
                        .filter(|row| row.1 >= vcpus && row.2 >= want)
                        .min_by_key(|row| row.3)
                        .map(|row| row.0);
                    assert_eq!(Some(got), cheapest, "{platform} {size} {memory:?}");
                    checked += 1;
                }
            }
        }
        assert!(checked > 0);
    }

    /// No Windows lease gets less memory than its size's own, whatever memory is asked (D217 M1).
    #[test]
    fn a_memory_never_gives_a_windows_lease_under_its_sizes_own() {
        for size in SIZES {
            for memory in 1..=(if size == "l" { 32 } else { 64 }) {
                assert_eq!(
                    lease_type_on(WIN, with(size, None, Some(memory))),
                    instance_type_on(WIN, size),
                    "{size} {memory}"
                );
            }
        }
    }

    #[test]
    fn the_most_a_size_can_have_and_what_is_past_its_own_are_written_out() {
        for (platform, gpu, most) in [
            ("linux/arm64", None, "16 16 32 64 128 256 512"),
            ("linux/amd64", None, "16 16 32 64 128 256 512"),
            (WIN, None, "- - - 64 128 256 512"),
            (WIN, Some("l4"), "- - - - 64 128 256"),
            (WIN, Some("l40s"), "- - - - 128 256 512"),
            ("linux/arm64", Some("l4"), "- - - - - - -"),
            ("windows/arm64", None, "- - - - - - -"),
        ] {
            for (size, want) in SIZES.into_iter().zip(most.split(' ')) {
                let got = most_memory_on(platform, gpu, size);
                assert_eq!(got, want.parse().ok(), "{platform} {gpu:?} {size}");
            }
            assert_eq!(most_memory_on(platform, gpu, "xxl"), None);
        }
        for (platform, size, gpu, gib, past) in [
            ("linux/arm64", "m", None, 8, false),
            ("linux/arm64", "m", None, 9, true),
            ("linux/arm64", "m", None, 33, true),
            (WIN, "l", None, 32, false),
            (WIN, "l", None, 33, true),
            (WIN, "xl", None, 64, false),
            (WIN, "xl", None, 65, true),
            (WIN, "2xl", None, 65, true),
            (WIN, "xl", Some("l40s"), 128, false),
            (WIN, "m", None, 9, false),
        ] {
            let asks = with(size, gpu, Some(gib));
            assert_eq!(asks_past_its_own_memory(platform, asks), past, "{asks:?}");
        }
        assert!(!asks_past_its_own_memory("linux/arm64", Asks::plain("m")));
    }

    /// Nothing a lease asks for is left out of what is made from its record or its request.
    #[test]
    fn what_a_record_and_a_request_ask_for_is_taken_whole() {
        let want = Asks {
            size: "2xl",
            gpu: Some("l4"),
            class: Some("m"),
            memory_gib: Some(128),
            fast_scratch: true,
        };
        let r = Record {
            gpu: Some("l4".to_string()),
            class: Some("m".to_string()),
            memory_gib: Some(128),
            fast_scratch: true,
            ..record("pending", "p", Some(NAME), "2xl")
        };
        assert_eq!(Asks::from(&r), want);
        let req = PlaceRequest {
            id: "id",
            project: "p",
            platform: WIN,
            host: None,
            profile: "agent-windows",
            size: "2xl",
            ttl_seconds: 3600,
            gpu: Some("l4"),
            class: Some("m"),
            memory_gib: Some(128),
            disks: &[],
            fast_scratch: true,
        };
        assert_eq!(Asks::from(&req), want);
        let plain = record("pending", "p", Some(NAME), "m");
        assert_eq!(Asks::from(&plain), Asks::plain("m"));
    }

    /// A `pending` `windows/amd64` lease of `p` asking for `gpu` and `gib`.
    fn asks_memory(size: &str, gpu: Option<&str>, gib: u32) -> Record {
        Record {
            memory_gib: Some(gib),
            ..asks(size, gpu, "2026-12-27T10:00:00Z")
        }
    }

    /// A run's type on `windows/amd64`, with a GPU lease waiting and without, written out (D217 M2; D206
    /// G4f, G5). `tests/linux_sizes_from_v1_16.rs` has the Linux ones.
    #[test]
    fn the_memory_a_windows_lease_asks_for_counts_in_the_type_a_run_gives() {
        const T: &str = "2026-12-27T11:00:00Z";
        for (leases, want) in [
            (vec![asks_memory("l", None, 32)], Some("m8a.2xlarge")),
            (vec![asks_memory("l", None, 33)], Some("r8a.2xlarge")),
            (vec![asks_memory("l", None, 65)], None),
            (vec![asks_memory("xl", None, 128)], Some("r8a.4xlarge")),
            (vec![asks_memory("2xl", None, 65)], Some("m8a.8xlarge")),
            (vec![asks_memory("xl", None, 64)], Some("m8a.4xlarge")),
            (
                vec![asks_memory("xl", None, 128), asks("2xl", None, T)],
                Some("m8a.8xlarge"),
            ),
            // A plain lease's memory beside a GPU lease, and a GPU lease's own.
            (
                vec![asks("xl", Some("l4"), T), asks_memory("xl", None, 128)],
                Some("g6.8xlarge"),
            ),
            (
                vec![asks("xl", Some("l4"), T), asks_memory("2xl", None, 129)],
                Some("g6.16xlarge"),
            ),
            (
                vec![asks("xl", Some("l40s"), T), asks_memory("xl", None, 128)],
                Some("g6e.4xlarge"),
            ),
            (vec![asks_memory("xl", Some("l4"), 64)], Some("g6.4xlarge")),
            (
                vec![asks_memory("2xl", Some("l4"), 128)],
                Some("g6.8xlarge"),
            ),
            // No g6 has 512 GiB: the model's type at the largest size, as for class r's 4xl.
            (
                vec![asks("xl", Some("l4"), T), asks_memory("4xl", None, 512)],
                Some("g6.16xlarge"),
            ),
            // One with more than its size, or its GPU's type, can have sets nothing.
            (vec![asks_memory("xl", None, 129)], None),
            (vec![asks_memory("xl", Some("l4"), 65)], None),
            (
                vec![asks_memory("xl", Some("l4"), 65), asks("xl", None, T)],
                Some("m8a.4xlarge"),
            ),
        ] {
            assert_eq!(target(&leases), want, "{leases:?}");
            let reversed: Vec<Record> = leases.iter().rev().cloned().collect();
            assert_eq!(target(&reversed), want, "{reversed:?}");
        }
    }

    /// Every two waiting leases with no GPU, on every platform, of each size and at each memory a size of it
    /// can have: the smallest type that meets both, by AWS's figures, in either order.
    #[test]
    fn two_leases_with_a_memory_set_the_smallest_type_that_meets_both() {
        for platform in ["linux/arm64", "linux/amd64", WIN] {
            let key = HostKey::new("p", platform);
            let types: Vec<&'static str> = types_on(platform)
                .into_iter()
                .filter(|t| gpu_of_type(platform, t).is_none())
                .collect();
            let leases: Vec<Record> = sizes_on(platform)
                .into_iter()
                .flat_map(|size| {
                    [None, Some(16), Some(33), Some(128), Some(512)].map(|m| (size, m))
                })
                .filter(|(size, m)| lease_type_on(platform, with(size, None, *m)).is_some())
                .map(|(size, memory_gib)| Record {
                    memory_gib,
                    ..on(platform, "pending", "p", Some(NAME), size)
                })
                .collect();
            for a in &leases {
                for b in &leases {
                    let both = |t: &str| {
                        [a, b].into_iter().all(|r| {
                            let (vcpus, own) = floor_of(platform, &r.size).unwrap();
                            let want = own.max(r.memory_gib.unwrap_or(0));
                            real(t).0 >= vcpus && real(t).1 >= want
                        })
                    };
                    let pair = [a.clone(), b.clone()];
                    let got = resize_target_keyed(&pair, &key);
                    assert!(got.is_some());
                    assert_eq!(got, smallest(&types, both), "{platform} {pair:?}");
                }
            }
        }
    }

    // ---- v1.20: the smallest size, and what a request is read as (D249) ---------------------------

    /// The size of a lease that names none, written out (D249 W3).
    #[test]
    fn a_lease_that_names_no_size_gets_the_smallest_its_request_can_have() {
        for (platform, gpu, class, want) in [
            ("linux/arm64", None, None, "xs"),
            ("linux/amd64", None, None, "xs"),
            ("windows/arm64", None, None, "xs"),
            ("", None, None, "xs"),
            (WIN, None, None, "l"),
            (WIN, None, Some("m"), "l"),
            (WIN, None, Some("r"), "l"),
            (WIN, None, Some("c"), "2xl"),
            ("linux/arm64", None, Some("c"), "2xl"),
            ("linux/arm64", None, Some("m"), "xs"),
            ("linux/amd64", None, Some("r"), "xs"),
            (WIN, Some("l4"), None, "xl"),
            (WIN, Some("l40s"), None, "xl"),
            ("linux/arm64", Some("l4"), None, "xl"),
            ("windows/arm64", Some("l40s"), None, "xl"),
            // Not ours, which no command passes.
            (WIN, Some("a10g"), None, "xs"),
            (WIN, None, Some("x"), "xs"),
        ] {
            let got = smallest_size_on(platform, gpu, class);
            assert_eq!(got, want, "{platform} {gpu:?} {class:?}");
        }
    }

    /// A plan's size is its own, and `l` at the least on `windows/amd64` (D249 W3).
    #[test]
    fn a_plans_size_is_its_own_and_at_the_least_its_platforms_smallest() {
        for (size, on_windows) in [("s", "l"), ("m", "l"), ("l", "l"), ("xl", "xl")] {
            assert_eq!(plan_size_on(WIN, size), on_windows, "{size}");
            for platform in ["linux/arm64", "linux/amd64", "windows/arm64"] {
                assert_eq!(plan_size_on(platform, size), size, "{platform} {size}");
            }
        }
    }

    /// What a request is read as, written out: the machine that meets it, and with none, what it asks for at
    /// the least (D249 W5).
    #[test]
    fn a_request_is_read_as_the_smallest_machine_that_meets_it_or_as_what_it_asks() {
        let of = |platform, size, gpu, class, memory_gib| {
            let asks = Asks {
                size,
                gpu,
                class,
                memory_gib,
                fast_scratch: false,
            };
            read_as(platform, asks)
        };
        for (platform, size, gpu, class, memory, want) in [
            ("linux/arm64", "xs", None, None, None, (2, 4)),
            ("linux/arm64", "s", None, None, None, (2, 4)),
            ("linux/amd64", "4xl", None, None, None, (64, 128)),
            ("linux/arm64", "m", None, None, Some(1), (4, 8)),
            ("linux/arm64", "m", None, None, Some(9), (4, 16)),
            ("linux/arm64", "m", None, None, Some(17), (4, 32)),
            (WIN, "l", None, None, None, (8, 32)),
            (WIN, "l", None, Some("m"), None, (8, 32)),
            (WIN, "l", None, Some("r"), None, (8, 64)),
            (WIN, "l", None, None, Some(33), (8, 64)),
            (WIN, "xl", None, None, None, (16, 64)),
            (WIN, "xl", None, None, Some(100), (16, 128)),
            (WIN, "2xl", None, Some("c"), None, (32, 64)),
            (WIN, "2xl", None, Some("m"), None, (32, 128)),
            (WIN, "xl", Some("l4"), None, None, (16, 64)),
            (WIN, "xl", Some("l40s"), None, None, (16, 128)),
            // No machine: the size's own floors, the Linux ones where the platform does not take it, and
            // the memory asked when that is larger.
            ("linux/arm64", "m", None, None, Some(33), (4, 33)),
            (WIN, "l", None, None, Some(65), (8, 65)),
            (WIN, "m", None, None, None, (4, 8)),
            (WIN, "s", None, None, Some(100), (2, 100)),
            (WIN, "l", Some("l4"), None, None, (8, 32)),
            (WIN, "m", Some("l4"), None, None, (4, 8)),
            (WIN, "xl", None, Some("c"), None, (16, 64)),
            ("linux/arm64", "xl", Some("l4"), None, None, (16, 32)),
            ("windows/arm64", "l", None, None, None, (8, 16)),
            ("windows/arm64", "l", None, None, Some(5), (8, 16)),
        ] {
            assert_eq!(
                of(platform, size, gpu, class, memory),
                Some(want),
                "{platform} {size} {gpu:?} {class:?} {memory:?}"
            );
        }
        for odd in ["xxl", "XL", ""] {
            assert_eq!(of(WIN, odd, None, None, None), None, "{odd:?}");
            assert_eq!(of("linux/arm64", odd, None, None, Some(9)), None, "{odd:?}");
        }
    }

    /// The memory every host of a platform has is its smallest size's (D249 W1).
    #[test]
    fn the_least_memory_of_a_platform_is_its_smallest_sizes() {
        assert_eq!(least_memory_on(WIN), Some(32));
        assert_eq!(least_memory_on("linux/arm64"), Some(4));
        assert_eq!(least_memory_on("windows/arm64"), None);
    }

    include!("named_host_sizes.rs");
}
