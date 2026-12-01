//! The footprint, `size_for` and `most_agents` (lease-api.md, Plan, "The size picked"; D75, D131).
//!
//! RFC 2119 keywords here are the specs' own.

mod common;

use agentspace_plan::{
    BASE_MIB, BASE_MILLIVCPUS, MOST_AGENTS, PER_AGENT_MIB, PER_AGENT_MILLIVCPUS, most_agents,
    size_for,
};
use common::*;

#[test]
fn the_footprint_is_f1_a_quarter_vcpu_and_1_gib_an_agent() {
    // D131: 0.25 + 0.25n vCPUs and 4.0 + 1.0n GiB.
    let millivcpus: u32 = PER_AGENT_MILLIVCPUS;
    let mib: u32 = PER_AGENT_MIB;
    assert_eq!(millivcpus, 250);
    assert_eq!(mib, 1024);
}

#[test]
fn the_base_is_a_quarter_vcpu_and_4_gib() {
    let millivcpus: u32 = BASE_MILLIVCPUS;
    let mib: u32 = BASE_MIB;
    assert_eq!(millivcpus, 250);
    assert_eq!(mib, 4096);
}

#[test]
fn the_cap_is_32_agents() {
    let cap: u32 = MOST_AGENTS;
    assert_eq!(cap, 32);
}

#[test]
fn the_largest_size_holds_32_agents() {
    assert_eq!(most_agents(), 32);
    assert_eq!(size_for(most_agents()), Some("xl"));
    assert_eq!(size_for(most_agents() + 1), None);
}

#[test]
fn size_for_at_each_edge_of_the_table() {
    // lease-api.md, Plan: 2 is s, 3 to 12 is m, 13 to 28 is l, 29 to 32 is xl, more is none.
    let edges: [(u32, Option<&str>); 20] = [
        (2, Some("s")),
        (3, Some("m")),
        (4, Some("m")),
        (5, Some("m")),
        (9, Some("m")),
        (12, Some("m")),
        (13, Some("l")),
        (16, Some("l")),
        (17, Some("l")),
        (28, Some("l")),
        (29, Some("xl")),
        (31, Some("xl")),
        (32, Some("xl")),
        (33, None),
        (34, None),
        (60, None),
        (61, None),
        (64, None),
        (1025, None),
        (u32::MAX, None),
    ];
    for (agents, expected) in edges {
        assert_eq!(size_for(agents), expected, "size_for({agents})");
    }
}

#[test]
fn two_agents_at_once_get_s() {
    // D131: s stays for plans of 1 or 2 agents.
    assert_eq!(size_for(2), Some("s"));
}

#[test]
fn three_agents_at_once_get_m_not_s() {
    // D131: a plan of 3 or more agents at once MUST get at least m, though s holds 4 at F1.
    assert_eq!(size_for(3), Some("m"));
}

#[test]
fn four_agents_at_once_get_m() {
    assert_eq!(size_for(4), Some("m"));
}

#[test]
fn nine_agents_at_once_get_m() {
    // D73 gave l; F1's m holds 12.
    assert_eq!(size_for(9), Some("m"));
}

#[test]
fn thirty_three_agents_at_once_get_no_size() {
    // xl holds 60 at F1, but 32 is the cap (D131).
    assert_eq!(size_for(33), None);
}

#[test]
fn size_for_below_a_well_formed_plan_is_still_the_smallest_size() {
    // A well-formed plan has at least 2 agents, so 0 and 1 are not in the table. "The smallest of
    // s, m, l and xl" that holds them is s (N1 in the report); a plan is never sized xs.
    assert_eq!(size_for(0), Some("s"));
    assert_eq!(size_for(1), Some("s"));
}

#[test]
fn no_count_gets_xs() {
    for agents in 0u32..200 {
        assert_ne!(size_for(agents), Some("xs"), "size_for({agents})");
    }
}

#[test]
fn size_for_follows_the_floors_of_the_size_table_at_the_footprint() {
    // An oracle written from the Size table (2, 4, 8, 16 vCPUs; 8, 16, 32, 64 GiB), the footprint,
    // D131's floor of m for 3 or more and its cap of 32, with no reference to the crate's ladder.
    let sizes = [
        ("s", 2u64, 8u64),
        ("m", 4, 16),
        ("l", 8, 32),
        ("xl", 16, 64),
    ];
    for agents in 0u32..=80 {
        let n = u64::from(agents);
        let expected = sizes
            .iter()
            .filter(|(label, _, _)| agents < 3 || *label != "s")
            .find(|(_, vcpus, gib)| {
                u64::from(BASE_MILLIVCPUS) + n * u64::from(PER_AGENT_MILLIVCPUS) <= vcpus * 1000
                    && u64::from(BASE_MIB) + n * u64::from(PER_AGENT_MIB) <= gib * 1024
            })
            .map(|(label, _, _)| *label)
            .filter(|_| agents <= 32);
        assert_eq!(size_for(agents), expected, "size_for({agents})");
    }
}

#[test]
fn the_size_never_falls_as_the_agents_rise() {
    let rank = |size: Option<&str>| match size {
        Some("s") => 0,
        Some("m") => 1,
        Some("l") => 2,
        Some("xl") => 3,
        None => 4,
        other => panic!("a size outside s, m, l, xl: {other:?}"),
    };
    let mut last = 0;
    for agents in 0u32..=70 {
        let now = rank(size_for(agents));
        assert!(
            now >= last,
            "size_for({agents}) is smaller than size_for({})",
            agents - 1
        );
        last = now;
    }
}

#[test]
fn a_plan_at_each_edge_gets_the_size_the_table_gives() {
    // agents at once, as busiest reports them, then the size. Each plan is built so that its one
    // turn has exactly that many agents with its dev lead.
    let edges: [(u32, Option<&str>); 14] = [
        (2, Some("s")),
        (3, Some("m")),
        (4, Some("m")),
        (9, Some("m")),
        (12, Some("m")),
        (13, Some("l")),
        (28, Some("l")),
        (29, Some("xl")),
        (32, Some("xl")),
        (33, None),
        (34, None),
        (61, None),
        (100, None),
        (1025, None),
    ];
    for (agents, expected) in edges {
        let plan = ok(&plan(vec![turn_with_agents("T01", agents)]));
        let (name, at_once) = plan.busiest();
        assert_eq!(name, "T01");
        assert_eq!(
            at_once, agents,
            "agents at once of the plan built for {agents}"
        );
        assert_eq!(
            size_for(at_once),
            expected,
            "size of a plan of {agents} agents"
        );
    }
}

#[test]
fn the_edges_made_of_stories_not_of_one_wide_story() {
    // One story of one subagent, plus the dev lead, is 2; a second story is 3, which the floor
    // lifts to m; 12 is m's last and 13 is l.
    for (stories, expected_agents, expected_size) in [
        (1usize, 2u32, Some("s")),
        (2, 3, Some("m")),
        (3, 4, Some("m")),
        (11, 12, Some("m")),
        (12, 13, Some("l")),
    ] {
        let one_each: Vec<_> = (0..stories)
            .map(|i| story(&format!("S{i}"), vec![sub("x")]))
            .collect();
        let plan = ok(&plan(vec![turn("T", one_each)]));
        let (_, agents) = plan.busiest();
        assert_eq!(agents, expected_agents);
        assert_eq!(size_for(agents), expected_size);
    }
}

#[test]
fn model_and_effort_change_no_size() {
    let a = json_plan_with("Opus", "high");
    let b = json_plan_with("Haiku 9.9 +24h", "0.1_x-y");
    assert_eq!(ok(&a).busiest(), ok(&b).busiest());
}

fn json_plan_with(model: &str, effort: &str) -> serde_json::Value {
    serde_json::json!({"turns": [{"name": "T", "stories": [{"name": "S", "subagents": [
        {"name": "a", "model": model, "effort": effort},
        {"name": "b", "model": model, "effort": effort}
    ]}]}]})
}
