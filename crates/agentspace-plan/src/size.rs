//! agentspace's footprint, and the size a number of agents at once gets from it.
//!
//! The footprint is D131's fit F1, kept here as its one named place, outside the contract (D76): a
//! new figure changes which size a plan gets, never what a field means. A turn of `n` agents at
//! once needs a base plus `n` times a per-agent figure, of vCPUs and of memory. The base holds the
//! OS, the resident architect and one Rust build's working set (D131, settling D116). The sizes
//! and their vCPUs are the contract's (docs/lease-api.md, Size; D65). The sizes each footprint
//! gives are computed from it and the ladder, never written out. From v1.16 a plan's lease also asks for
//! the memory F1 gives it, by itself ([`memory_gib_for`]; D217 M4), since a size's own memory on a Linux
//! platform is less than its agents need. The TTL factor (D85) sits here too, beside
//! the footprint.
//!
//! RFC 2119 keywords, and the capitals are load-bearing.
//!
//! - **A plan MUST NOT be sized below `s`**, so the ladder MUST NOT hold `xs` (D131).
//! - **A plan of 3 or more agents at once MUST get at least `m`** (D131), as a floor in
//!   [`size_for`], never by changing the footprint, so the ladder above `m` stays F1's.
//! - **A plan's lease MUST ask for at least the memory its agents need at the footprint** (D217 M4), and at
//!   least [`FLOOR_MEMORY_GIB`] where the floor of `m`, and not F1, picks its size.
//! - **More than [`MOST_AGENTS`] agents at once MUST get no size**, whatever `xl` would hold
//!   (D75, D81, D131).

/// The vCPUs the base needs, in thousandths of a vCPU: a quarter of a vCPU (D131, F1).
pub const BASE_MILLIVCPUS: u32 = 250;

/// The vCPUs each agent at once is given, in thousandths of a vCPU: a quarter of a vCPU (D131,
/// F1).
pub const PER_AGENT_MILLIVCPUS: u32 = 250;

/// The memory the base needs, in MiB: 4 GiB, the OS and the resident architect's 1.25 measured
/// and one build's 2.75 (D131, F1).
pub const BASE_MIB: u32 = 4096;

/// The memory each agent at once is given, in MiB: 1 GiB (D131, F1).
pub const PER_AGENT_MIB: u32 = 1024;

/// agentspace's limit of agents at once for one turn: 32 (D75, D81), kept as an explicit cap
/// though `xl` holds more at F1 (D131).
pub const MOST_AGENTS: u32 = 32;

/// The fewest agents at once that get at least [`FLOOR_SIZE`] (D131).
const FLOOR_AGENTS: u32 = 3;

/// The smallest size a plan of [`FLOOR_AGENTS`] or more agents at once gets (D131).
const FLOOR_SIZE: &str = "m";

/// The memory, in GiB, that a plan lifted to [`FLOOR_SIZE`] by [`FLOOR_AGENTS`] asks for, 3 or 4 agents at
/// F1 (the architect's ruling of 2026-12-27 on D217 M4): what `m` had when D131 set that floor, since such
/// turns were slow for want of a larger host than F1 gave them.
const FLOOR_MEMORY_GIB: u32 = 16;

/// agentspace's TTL factor, in percent of a turn's budget: half again, 1.5 (D85). It sits beside the
/// footprint, outside the contract, as the footprint does (D76): a new factor changes which TTL a
/// plan gets, never what a field means.
pub const TTL_FACTOR_PERCENT: u32 = 150;

/// The TTL, in seconds, a plan lease gets from its turn's `budget_minutes`: the budget times the
/// TTL factor, rounded up to the whole minute, in seconds (docs/lease-api.md, TTL; D85). Computed
/// in 64 bits; a result past `u32::MAX` saturates there, and it never panics. Every budget a plan
/// can hold, 1 to 960, gives 120 to 86400 at today's factor.
pub fn ttl_seconds_for(budget_minutes: u32) -> u32 {
    let minutes = (u64::from(budget_minutes) * u64::from(TTL_FACTOR_PERCENT)).div_ceil(100);
    u32::try_from(minutes.saturating_mul(60)).unwrap_or(u32::MAX)
}

/// The ladder a plan is sized on: a size of lease-api.md's table, its vCPUs, and the most memory in GiB a
/// plan sized at it needs at the footprint, smallest first. **That memory is not the size's own**: on a
/// Linux platform a size has half of it from v1.16 (D217 M1), and the plan's lease asks for what it needs
/// ([`memory_gib_for`]), which every size can have. The ladder starts at `s` and never holds `xs` (D131), and
/// ends at `xl`: `2xl` and `4xl` are asked by name alone (D193, D206 G4d).
const SIZES: [(&str, u32, u32); 4] = [("s", 2, 8), ("m", 4, 16), ("l", 8, 32), ("xl", 16, 64)];

/// How many agents at once a rung of the ladder holds at the footprint: the fewer of what its vCPUs hold
/// and what its memory holds once the base is taken, in 64 bits, with the subtraction saturating at
/// 0 and the division rounding down. A per-agent figure of 0 holds any number.
fn holds(vcpus: u32, memory_gib: u32) -> u32 {
    let by_cpu = (u64::from(vcpus) * 1000)
        .saturating_sub(u64::from(BASE_MILLIVCPUS))
        .checked_div(u64::from(PER_AGENT_MILLIVCPUS))
        .unwrap_or(u64::MAX);
    let by_memory = (u64::from(memory_gib) * 1024)
        .saturating_sub(u64::from(BASE_MIB))
        .checked_div(u64::from(PER_AGENT_MIB))
        .unwrap_or(u64::MAX);
    u32::try_from(by_cpu.min(by_memory)).unwrap_or(u32::MAX)
}

/// The smallest of `s`, `m`, `l` and `xl` whose vCPUs and memory on the ladder both hold `agents` at the
/// footprint, and never below `m` for 3 or more, or `None` for more than [`MOST_AGENTS`] or when no
/// size holds them (docs/lease-api.md, Plan; D75, D131).
pub fn size_for(agents: u32) -> Option<&'static str> {
    if agents > MOST_AGENTS {
        return None;
    }
    let floor = place_of(FLOOR_SIZE).filter(|_| agents >= FLOOR_AGENTS);
    let place = by_footprint(agents)?.max(floor.unwrap_or(0));
    Some(SIZES[place].0)
}

/// The place on the ladder of the smallest size that holds `agents` at the footprint, no floor applied.
fn by_footprint(agents: u32) -> Option<usize> {
    SIZES
        .iter()
        .position(|(_, vcpus, memory_gib)| agents <= holds(*vcpus, *memory_gib))
}

/// The place of the size `name` on the ladder.
fn place_of(name: &str) -> Option<usize> {
    SIZES.iter().position(|(n, _, _)| *n == name)
}

/// The memory a plan's lease of `agents` at once asks for, in GiB, or `None` where [`size_for`] gives no
/// size (docs/lease-api.md, Plan; D217 M4): the base and each agent's memory at the footprint, rounded up
/// to a whole GiB, and at least [`FLOOR_MEMORY_GIB`] where the floor of `m`, and not the footprint, picks
/// the size.
pub fn memory_gib_for(agents: u32) -> Option<u32> {
    let size = size_for(agents)?;
    let needed = whole_gib(u64::from(BASE_MIB) + u64::from(agents) * u64::from(PER_AGENT_MIB));
    let lifted = place_of(size) > by_footprint(agents);
    Some(if lifted {
        needed.max(FLOOR_MEMORY_GIB)
    } else {
        needed
    })
}

/// `mib` in GiB, rounded up to a whole one.
fn whole_gib(mib: u64) -> u32 {
    u32::try_from(mib.div_ceil(1024)).unwrap_or(u32::MAX)
}

/// The most agents at once a plan's turn may have: the fewer of [`MOST_AGENTS`] and what the
/// largest size a plan takes holds at the footprint, 32 at D131's figure. A plan whose busiest turn
/// has more is answered `plan_too_large`.
pub fn most_agents() -> u32 {
    SIZES
        .iter()
        .map(|(_, vcpus, memory_gib)| holds(*vcpus, *memory_gib))
        .max()
        .unwrap_or(0)
        .min(MOST_AGENTS)
}

#[cfg(test)]
mod tests {
    use super::*;

    /// lease-api.md's table of what each size holds at today's footprint, with the floor of `m`
    /// for 3 or more and the cap of 32 (Plan; D131).
    fn expected(agents: u32) -> Option<&'static str> {
        match agents {
            0..=2 => Some("s"),
            3..=12 => Some("m"),
            13..=28 => Some("l"),
            29..=32 => Some("xl"),
            _ => None,
        }
    }

    #[test]
    fn each_count_gets_the_size_lease_api_gives_at_d131s_figure() {
        for agents in 0..=200 {
            assert_eq!(size_for(agents), expected(agents), "agents {agents}");
        }
    }

    #[test]
    fn the_footprint_is_f1() {
        assert_eq!(
            (
                BASE_MILLIVCPUS,
                PER_AGENT_MILLIVCPUS,
                BASE_MIB,
                PER_AGENT_MIB
            ),
            (250, 250, 4096, 1024)
        );
    }

    #[test]
    fn each_size_holds_what_f1_gives() {
        // vCPUs: (v * 1000 - 250) / 250; memory: (g * 1024 - 4096) / 1024; the fewer.
        assert_eq!(holds(2, 8), 4);
        assert_eq!(holds(4, 16), 12);
        assert_eq!(holds(8, 32), 28);
        assert_eq!(holds(16, 64), 60);
    }

    #[test]
    fn the_ladder_is_s_to_xl_and_holds_no_size_asked_by_name() {
        assert_eq!(SIZES.map(|(name, _, _)| name), ["s", "m", "l", "xl"]);
    }

    #[test]
    fn no_count_is_sized_xs_or_outside_the_ladder() {
        for agents in 0..200 {
            let size = size_for(agents);
            assert!(
                matches!(size, Some("s" | "m" | "l" | "xl") | None),
                "agents {agents}: {size:?}"
            );
        }
    }

    #[test]
    fn no_agents_at_all_is_still_s() {
        assert_eq!(size_for(0), Some("s"));
    }

    #[test]
    fn the_cap_is_32_though_xl_holds_60() {
        assert_eq!(MOST_AGENTS, 32);
        assert_eq!(most_agents(), 32);
    }

    #[test]
    fn the_largest_size_holds_32_agents_and_33_find_none() {
        assert_eq!(size_for(32), Some("xl"));
        assert_eq!(size_for(33), None);
    }

    #[test]
    fn the_largest_counts_neither_overflow_nor_find_a_size() {
        assert_eq!(size_for(u32::MAX), None);
        assert_eq!(size_for(u32::MAX - 1), None);
    }

    #[test]
    fn two_agents_get_s() {
        assert_eq!(size_for(2), Some("s"));
    }

    #[test]
    fn three_agents_get_m_by_the_floor() {
        // s holds 4 at F1; the floor lifts 3 to m (D131).
        assert_eq!(size_for(3), Some("m"));
    }

    #[test]
    fn four_agents_get_m_by_the_floor() {
        assert_eq!(size_for(4), Some("m"));
    }

    #[test]
    fn twelve_agents_get_m_and_thirteen_l() {
        assert_eq!(size_for(12), Some("m"));
        assert_eq!(size_for(13), Some("l"));
    }

    #[test]
    fn twenty_eight_agents_get_l_and_twenty_nine_xl() {
        assert_eq!(size_for(28), Some("l"));
        assert_eq!(size_for(29), Some("xl"));
    }

    /// Written out by hand (D217 M4, with the architect's ruling of 2026-12-27 on 3 and 4 agents).
    #[test]
    fn each_count_asks_for_f1s_memory_and_16_gib_where_the_floor_of_m_picks_the_size() {
        for (agents, gib) in [
            (0, 4),
            (1, 5),
            (2, 6),
            (3, 16),
            (4, 16),
            (5, 9),
            (6, 10),
            (11, 15),
            (12, 16),
            (13, 17),
            (27, 31),
            (28, 32),
            (29, 33),
            (32, 36),
        ] {
            assert_eq!(memory_gib_for(agents), Some(gib), "agents {agents}");
        }
        for agents in [33, 64, 200, u32::MAX] {
            assert_eq!(memory_gib_for(agents), None, "agents {agents}");
        }
    }

    #[test]
    fn a_plans_memory_is_never_under_f1s_nor_over_its_rung_of_the_ladder() {
        for agents in 0..=200 {
            let (Some(gib), Some(size)) = (memory_gib_for(agents), size_for(agents)) else {
                assert_eq!((memory_gib_for(agents), size_for(agents)), (None, None));
                assert!(agents > 32, "agents {agents}");
                continue;
            };
            assert!(gib >= 4 + agents, "agents {agents}: {gib}");
            let (_, _, most) = SIZES.iter().find(|(n, ..)| *n == size).unwrap();
            assert!(gib <= *most, "agents {agents}: {gib} at {size}");
        }
    }

    #[test]
    fn a_part_of_a_gib_is_rounded_up() {
        for (mib, gib) in [(0, 0), (1, 1), (1024, 1), (1025, 2), (4096, 4), (4097, 5)] {
            assert_eq!(whole_gib(mib), gib, "{mib} MiB");
        }
        assert_eq!(whole_gib(u64::MAX), u32::MAX);
    }

    #[test]
    fn the_ttl_factor_is_half_again() {
        assert_eq!(TTL_FACTOR_PERCENT, 150);
    }

    #[test]
    fn ttl_seconds_for_gives_lease_apis_table_rounded_up_to_the_minute() {
        // lease-api.md, TTL, pin P10's table, and the card's figures.
        for (budget, seconds) in [
            (1, 120),
            (2, 180),
            (3, 300),
            (45, 4080),
            (120, 10800),
            (179, 16140),
            (180, 16200),
            (210, 18900),
            (960, 86400),
        ] {
            assert_eq!(ttl_seconds_for(budget), seconds, "budget {budget}");
        }
    }

    #[test]
    fn ttl_seconds_for_saturates_and_never_panics() {
        // u32::MAX * 1.5 minutes in seconds is far past u32::MAX.
        assert_eq!(ttl_seconds_for(u32::MAX), u32::MAX);
        assert_eq!(ttl_seconds_for(0), 0);
        // The largest budget whose TTL still fits: ceil(b * 1.5) * 60 <= u32::MAX.
        assert_eq!(ttl_seconds_for(47_721_858), 4_294_967_220);
        assert_eq!(ttl_seconds_for(47_721_859), u32::MAX);
    }

    #[test]
    fn a_size_holds_the_fewer_of_what_its_cpu_and_its_memory_hold() {
        // 2 vCPUs hold 7 agents after the base; 8 GiB holds 4.
        assert_eq!(holds(2, 8), 4);
        // 1 vCPU holds 3; 64 GiB holds 60.
        assert_eq!(holds(1, 64), 3);
    }

    #[test]
    fn a_floor_below_the_base_holds_none_and_never_underflows() {
        // 4 GiB is all base, and 0 vCPUs saturate at 0.
        assert_eq!(holds(2, 4), 0);
        assert_eq!(holds(0, 64), 0);
    }
}
