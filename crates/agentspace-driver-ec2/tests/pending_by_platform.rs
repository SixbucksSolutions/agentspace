//! `place_pending` and `check_pending` by project and platform: a provisioning run places only the
//! pending leases of its own host, the project's on one platform, with that platform's user, and
//! meets and answers sizes in that platform's column alone; a `get` of a pending lease starts the
//! run for the lease's own platform (docs/driver.md, place_pending, check_pending and Starting a
//! provisioning run, and the v0.12 conformance case M11; docs/decisions.md, D91, D94, D95;
//! E0.12-T03-S01, #0254).
//!
//! RFC 2119 keywords in these comments, and the capitals are load-bearing. `place_pending` never
//! writes the host registry, starts nothing and makes no call to AWS. Every start of a run is a fake
//! `Detach`'s, and every file is in a throwaway folder.
#![cfg(windows)]

mod common;
#[path = "common/pending.rs"]
mod pending;

use agentspace_driver_api::{Driver, Failure, LeaseRef, PendingCheck};
use agentspace_driver_ec2::{PendingPlaced, Unplaced, place_pending, place_pending_keyed};
use agentspace_hosts::HostKey;
use common::*;
use pending::*;
use serde_json::{Value, json};

const PROJECT: &str = "agentspace";
const ARM: &str = "linux/arm64";
const AMD: &str = "linux/amd64";
const WIN: &str = "windows/amd64";
const PLATFORMS: [&str; 3] = [ARM, AMD, WIN];
const A: &str = "aaaaaaaa-1111-4111-8111-111111111111";
const B: &str = "bbbbbbbb-2222-4222-8222-222222222222";
const C: &str = "cccccccc-3333-4333-8333-333333333333";
const D: &str = "dddddddd-4444-4444-8444-444444444444";
const R: &str = "ffffffff-6666-4666-8666-666666666666";

/// The type that is `m` on `platform`: the host of that platform at its default size.
fn type_m(platform: &str) -> &'static str {
    if platform == ARM { DEFAULT_TYPE } else { C_M }
}

/// A home with a CA, a state folder that is not the default, and one `ready` host of the project
/// on each platform, each at its platform's default size.
fn world() -> Fx {
    let mut fx = Fx::with_ca();
    fx.state_elsewhere();
    fx.write_hosts(&[
        H::ready(PROJECT),
        H::ready(PROJECT).on(AMD).typed(C_M),
        H::ready(PROJECT).on(WIN).typed(U_XL),
    ]);
    fx
}

fn as_written(l: &L) -> Value {
    serde_json::from_str(&l.json()).expect("A record is JSON")
}

/// What a call for this host did: how many it placed, and what became of each lease it did not.
#[track_caller]
fn call(fx: &Fx, platform: &str) -> (usize, Vec<(&'static str, String)>) {
    let got: Result<PendingPlaced, Failure> =
        place_pending_keyed(&fx.ctx, &HostKey::new(PROJECT, platform));
    let got = match got {
        Ok(got) => got,
        Err(f) => panic!("The call failed as a whole: {}", f.message),
    };
    let kinds = got
        .unplaced
        .iter()
        .map(|u| {
            let kind = match u {
                Unplaced::Failed(_) => "failed",
                Unplaced::Refused { .. } => "refused",
                Unplaced::Left { .. } => "left",
            };
            (kind, u.lease_id().to_string())
        })
        .collect();
    (got.placed, kinds)
}

/// A lease placed on its platform's host: `ready`, with that platform's user in `ssh`, in the
/// certificate's principal and in the alias, and every other member as it was.
#[track_caller]
fn assert_placed(fx: &Fx, before: &L) {
    let got = fx.lease_value(&before.id);
    let user = login_user_of(&before.platform);
    let mut want = as_written(before);
    {
        let o = want.as_object_mut().unwrap();
        o.insert("state".into(), json!("ready"));
        o.insert("expires_at".into(), got["expires_at"].clone());
        o.insert(
            "ssh".into(),
            json!({"host_alias": alias_for(&before.project, &before.id), "user": user}),
        );
    }
    assert_eq!(
        got, want,
        "Only state, expires_at and ssh change: platform and profile stay"
    );
    let cert = cert_info(&fx.lease_dir(&before.id).join("id_ed25519-cert.pub"));
    assert_eq!(
        cert.principals,
        [user],
        "{}: the principal",
        before.platform
    );
    assert_eq!(cert.valid_to, expires_of(&got));
    assert_alias_bytes_on(fx, &before.id, &before.project, &before.platform);
}

/// A lease left as it was: its record, and no file of its own.
#[track_caller]
fn assert_untouched(fx: &Fx, before: &L) {
    assert_eq!(
        fx.lease_value(&before.id),
        as_written(before),
        "{}",
        before.id
    );
    assert!(
        !fx.has_files_of(&before.project, &before.id),
        "{}",
        before.id
    );
}

fn want(list: &[(&'static str, &str)]) -> Vec<(&'static str, String)> {
    list.iter().map(|(k, id)| (*k, id.to_string())).collect()
}

// ---- A run places its own platform's pending leases alone --------------------------------------------

#[test]
fn a_run_places_only_the_pending_leases_of_its_platform_with_that_platforms_user() {
    // For each platform in turn: with one pending lease of the project on each platform, the call
    // for that platform's host places that platform's lease alone.
    for platform in PLATFORMS {
        let fx = world();
        let leases: Vec<L> = [(A, ARM), (B, AMD), (C, WIN)]
            .into_iter()
            .map(|(id, p)| L::pending(id, PROJECT).on(p))
            .collect();
        fx.write_leases(&leases);
        let hosts_before = fx.hosts_bytes();
        assert_eq!(call(&fx, platform), (1, Vec::new()), "{platform}");
        for l in &leases {
            if l.platform == platform {
                assert_placed(&fx, l);
            } else {
                assert_untouched(&fx, l);
            }
        }
        assert_eq!(
            fx.hosts_bytes(),
            hosts_before,
            "The registry is never written"
        );
    }
}

#[test]
fn a_windows_lease_is_placed_with_agent_as_its_user_and_not_ubuntu() {
    // D95, pin P19: the one thing that differs in a placed lease. Fails if every lease gets ubuntu.
    let fx = world();
    let w = L::pending(A, PROJECT).on(WIN);
    fx.write_leases(std::slice::from_ref(&w));
    assert_eq!(call(&fx, WIN), (1, Vec::new()));
    let got = fx.lease_value(A);
    assert_eq!(got["ssh"]["user"], "agent");
    assert_eq!(got["profile"], "agent-windows");
    assert_eq!(
        cert_info(&fx.lease_dir(A).join("id_ed25519-cert.pub")).principals,
        ["agent"]
    );
    assert_placed(&fx, &w);
}

#[test]
fn a_placed_gpu_lease_keeps_the_gpu_it_asked_for() {
    // state.md, What a GPU lease adds: a run keeps `gpu` exactly as it read it, and adds none to a record
    // without it (D206 G2). The host's type is the GPU's, by its record alone (D206 G5).
    let fx = world();
    fx.write_hosts(&[H::ready(PROJECT).on(WIN).typed("g6.4xlarge")]);
    let g = L::pending(A, PROJECT).on(WIN).gpu("l4");
    let plain = L::pending(B, PROJECT).on(WIN);
    fx.write_leases(&[g.clone(), plain.clone()]);
    assert_eq!(call(&fx, WIN), (2, Vec::new()));
    assert_eq!(fx.lease_value(A)["gpu"], "l4");
    assert!(fx.lease_value(B).get("gpu").is_none());
    assert_placed(&fx, &g);
    assert_placed(&fx, &plain);
}

#[test]
fn a_placed_class_lease_keeps_the_class_it_asked_for() {
    // state.md, What a class lease adds: a run keeps `class` exactly as it read it, and adds none to a
    // record without it. A `c8a.8xlarge` host meets class c at 2xl and a plain xl (D206 G4c).
    let fx = world();
    fx.write_hosts(&[H::ready(PROJECT).on(WIN).typed("c8a.8xlarge")]);
    let c = L::pending(A, PROJECT).on(WIN).size("2xl").class("c");
    let plain = L::pending(B, PROJECT).on(WIN);
    fx.write_leases(&[c.clone(), plain.clone()]);
    assert_eq!(call(&fx, WIN), (2, Vec::new()));
    assert_eq!(fx.lease_value(A)["class"], "c");
    assert!(fx.lease_value(B).get("class").is_none());
    assert_placed(&fx, &c);
    assert_placed(&fx, &plain);
}

/// D217 M2 (#0608): a run places a lease on a host with the memory it asks for, whose record keeps
/// `memory_gib` exactly as it was read, and none is added to a record without it. One the host has too
/// little for is answered by the same call, since the others then hold the host.
#[test]
fn a_placed_lease_keeps_the_memory_it_asked_for_and_one_with_too_little_is_not_placed() {
    for (platform, instance_type, size, has, more) in [
        (ARM, "m9g.xlarge", "m", 16, 17),
        (AMD, "r8a.large", "s", 16, 16),
        (WIN, "r8a.4xlarge", "xl", 128, 128),
        (WIN, U_XL, "xl", 64, 65),
    ] {
        let fx = world();
        fx.write_hosts(&[H::ready(PROJECT).on(platform).typed(instance_type)]);
        let lease = |id| L::pending(id, PROJECT).on(platform).size(size);
        let (asks, plain) = (lease(A).memory(has), lease(B));
        let mut leases = vec![asks.clone(), plain.clone()];
        if more > has {
            leases.push(lease(C).memory(more));
        }
        fx.write_leases(&leases);
        let refused: &[(&str, &str)] = if more > has { &[("refused", C)] } else { &[] };
        assert_eq!(call(&fx, platform), (2, want(refused)), "{instance_type}");
        assert_eq!(fx.lease_value(A)["memory_gib"], has, "{instance_type}");
        assert!(fx.lease_value(B).get("memory_gib").is_none());
        assert_placed(&fx, &asks);
        assert_placed(&fx, &plain);
        if more > has {
            let got = fx.lease_value(C);
            assert_eq!(got["state"], "unsatisfiable", "{instance_type}");
            assert_eq!(
                got["reasons"][0]["message"],
                format!(
                    "No capacity can be found for project '{PROJECT}' at size '{size}' with {more} GiB of memory: its host is serving other leases with less memory. Release them, or ask for less memory."
                ),
            );
            assert!(!fx.has_files_of(PROJECT, C), "{instance_type}");
        }
    }
}

#[test]
fn a_placed_lease_keeps_whom_its_host_is_for() {
    // state.md, What `for` adds: a run keeps `for`, and a word behind a label's ticket, exactly as it read
    // them, and adds none to a record without them (D248).
    let fx = world();
    let both = L::pending(A, PROJECT)
        .for_project("agentspace")
        .label("#0660-win-11");
    let alone = L::pending(C, PROJECT).for_project("agentspace");
    let plain = L::pending(B, PROJECT);
    fx.write_leases(&[both.clone(), alone.clone(), plain.clone()]);
    assert_eq!(call(&fx, ARM), (3, Vec::new()));
    assert_eq!(fx.lease_value(A)["for"], "agentspace");
    assert_eq!(fx.lease_value(A)["label"], "#0660-win-11");
    assert_eq!(fx.lease_value(C)["for"], "agentspace");
    assert!(fx.lease_value(C).get("label").is_none());
    assert!(fx.lease_value(B).get("for").is_none());
    for lease in [&both, &alone, &plain] {
        assert_placed(&fx, lease);
    }
}

#[test]
fn a_placed_lease_keeps_its_label() {
    // state.md, What a label adds: a run keeps `label` exactly as it read it, and adds none to a record
    // without it (D210 Y9).
    let fx = world();
    let ticket = L::pending(A, PROJECT).label("#0553");
    let keyword = L::pending(C, PROJECT).label("Security_Test");
    let plain = L::pending(B, PROJECT);
    fx.write_leases(&[ticket.clone(), keyword.clone(), plain.clone()]);
    assert_eq!(call(&fx, ARM), (3, Vec::new()));
    assert_eq!(fx.lease_value(A)["label"], "#0553");
    assert_eq!(fx.lease_value(C)["label"], "Security_Test");
    assert!(fx.lease_value(B).get("label").is_none());
    for lease in [&ticket, &keyword, &plain] {
        assert_placed(&fx, lease);
    }
}

#[test]
fn place_pending_with_no_platform_means_linux_arm64() {
    // driver.md: a call that names no platform is the `linux/arm64` host's, and keeps its
    // signature (D101).
    let fx = world();
    let a = L::pending(A, PROJECT);
    let b = L::pending(B, PROJECT).on(AMD);
    let c = L::pending(C, PROJECT).on(WIN);
    fx.write_leases(&[a.clone(), b.clone(), c.clone()]);
    let got = place_pending(&fx.ctx, PROJECT).expect("The call succeeds");
    assert_eq!(got.placed, 1);
    assert_placed(&fx, &a);
    assert_untouched(&fx, &b);
    assert_untouched(&fx, &c);
}

#[test]
fn a_run_for_one_platform_leaves_another_projects_leases_on_it_alone() {
    let fx = world();
    let mine = L::pending(A, PROJECT).on(AMD);
    let other = L::pending(B, "someone-else").on(AMD);
    fx.write_leases(&[mine.clone(), other.clone()]);
    assert_eq!(call(&fx, AMD), (1, Vec::new()));
    assert_placed(&fx, &mine);
    assert_untouched(&fx, &other);
}

#[test]
fn a_run_places_nothing_when_its_platforms_host_is_not_ready_whatever_the_other_hosts_are() {
    // The arm64 and windows hosts are `ready`; the linux/amd64 record is `creating`. The call for
    // linux/amd64 places nothing and succeeds, and its pending lease stays as it was.
    let mut fx = Fx::with_ca();
    fx.state_elsewhere();
    fx.write_hosts(&[
        H::ready(PROJECT),
        H::creating(PROJECT).on(AMD),
        H::ready(PROJECT).on(WIN).typed(U_XL),
    ]);
    let a = L::pending(A, PROJECT).on(AMD);
    fx.write_leases(std::slice::from_ref(&a));
    assert_eq!(call(&fx, AMD), (0, Vec::new()));
    assert_untouched(&fx, &a);
    // And with no record on the platform at all.
    let mut fx2 = Fx::with_ca();
    fx2.state_elsewhere();
    fx2.write_hosts(&[H::ready(PROJECT)]);
    let w = L::pending(B, PROJECT).on(WIN);
    fx2.write_leases(std::slice::from_ref(&w));
    assert_eq!(call(&fx2, WIN), (0, Vec::new()));
    assert_untouched(&fx2, &w);
}

// ---- Sizes are met and answered in the platform's column ------------------------------------------------

#[test]
fn a_host_meets_a_lease_by_its_own_platforms_column() {
    // A linux/amd64 host with the vCPUs of `l`: leases of size s, m and l are placed, xl is not. A windows/amd64
    // host at its `l`: leases of size l are placed, and xl is not; one at its `xl`: l and xl are, and 2xl is
    // not (D249 W1).
    for (platform, host, met, unmet) in [
        (AMD, U_L, ["s", "m", "l"], "xl"),
        (WIN, U_L, ["l", "l", "l"], "xl"),
        (WIN, U_XL, ["l", "xl", "xl"], "2xl"),
    ] {
        let mut fx = Fx::with_ca();
        fx.state_elsewhere();
        fx.write_hosts(&[H::ready(PROJECT).on(platform).typed(host)]);
        let [a, b, c] = [(A, met[0]), (B, met[1]), (C, met[2])]
            .map(|(id, size)| L::pending(id, PROJECT).on(platform).size(size));
        let larger = L::pending(D, PROJECT).on(platform).size(unmet);
        fx.write_leases(&[a.clone(), b.clone(), c.clone(), larger.clone()]);
        // Step 3's rule, pin P41: the three just placed `ready` hold the host, so the lease the
        // host does not meet is answered at once, in the same call, `no_capacity`.
        assert_eq!(
            call(&fx, platform),
            (3, want(&[("refused", D)])),
            "{platform}"
        );
        for placed in [&a, &b, &c] {
            assert_placed(&fx, placed);
        }
        let got = fx.lease_value(&larger.id);
        assert_eq!(got["state"], "unsatisfiable", "{platform}");
        assert_eq!(
            got["reasons"][0]["message"],
            no_capacity_at_size(PROJECT, unmet),
            "{platform}"
        );
    }
}

/// D206 G5 (#0545): a run that made a GPU host places the GPU lease and the plain one that waited
/// beside it, whose records change in nothing else, and then answers what that host does not meet.
#[test]
fn a_gpu_host_places_its_own_models_lease_and_a_plain_one_and_refuses_the_other_model() {
    let mut fx = Fx::with_ca();
    fx.state_elsewhere();
    fx.write_hosts(&[H::ready(PROJECT).on(WIN).typed("g6.4xlarge")]);
    let l4 = L::pending(A, PROJECT).on(WIN).gpu("l4");
    let plain = L::pending(B, PROJECT).on(WIN).size("xl");
    let l40s = L::pending(C, PROJECT).on(WIN).gpu("l40s");
    fx.write_leases(&[l4.clone(), plain.clone(), l40s]);
    assert_eq!(call(&fx, WIN), (2, want(&[("refused", C)])));
    assert_placed(&fx, &l4);
    assert_placed(&fx, &plain);
    let got = fx.lease_value(C);
    assert_eq!(got["state"], "unsatisfiable");
    assert_eq!(
        got["reasons"],
        json!([{
            "code": "no_capacity",
            "message": format!(
                "No capacity can be found for project '{PROJECT}' at size 'xl' with GPU 'l40s': its host is serving other leases without that GPU. Release them first."
            ),
        }])
    );
}

#[test]
fn a_type_of_another_column_meets_no_size_so_nothing_is_placed_and_nothing_is_answered() {
    // Pin P40 and pin P28: a linux/amd64 record at `m9g.xlarge` holds a type the map does not hold
    // for it: no lease is placed, and none is refused, whatever holds the host.
    let mut fx = Fx::with_ca();
    fx.state_elsewhere();
    fx.write_hosts(&[H::ready(PROJECT).on(AMD).typed("m9g.xlarge")]);
    let a = L::pending(A, PROJECT).on(AMD);
    let holder = L::ready(R, PROJECT).on(AMD);
    fx.write_leases(&[a.clone(), holder.clone()]);
    assert_eq!(call(&fx, AMD), (0, want(&[("left", A)])));
    assert_untouched(&fx, &a);
}

/// D206 G4b: a Windows host of a type the map no longer holds meets no lease, so a run places none and
/// refuses none, whatever holds the host: each waits for the run that resizes it.
#[test]
fn a_windows_host_of_a_type_no_longer_mapped_places_nothing_and_refuses_nothing() {
    for have in [
        U_S,
        U_M,
        "g6.xlarge",
        "g6.2xlarge",
        "g6e.xlarge",
        "g6e.2xlarge",
    ] {
        let mut fx = Fx::with_ca();
        fx.state_elsewhere();
        fx.write_hosts(&[H::ready(PROJECT).on(WIN).typed(have)]);
        let plain = L::pending(A, PROJECT).on(WIN);
        let gpu = L::pending(B, PROJECT).on(WIN).gpu("l4");
        let holder = L::ready(R, PROJECT).on(WIN);
        fx.write_leases(&[plain.clone(), gpu.clone(), holder]);
        assert_eq!(
            call(&fx, WIN),
            (0, want(&[("left", A), ("left", B)])),
            "{have}"
        );
        assert_untouched(&fx, &plain);
        assert_untouched(&fx, &gpu);
    }
}

#[test]
fn an_unmet_lease_is_refused_only_while_a_live_ready_lease_on_its_own_platform_holds_the_host() {
    // D66, D68 and D91: the windows host at `xl`, a pending `2xl` lease on windows.
    // 1. A live `ready` lease of the project on linux/amd64 holds nothing here: left.
    let mut fx = Fx::with_ca();
    fx.state_elsewhere();
    fx.write_hosts(&[
        H::ready(PROJECT).on(WIN).typed(U_XL),
        H::ready(PROJECT).on(AMD).typed(U_M),
    ]);
    let larger = L::pending(A, PROJECT).on(WIN).size("2xl");
    let other_platform_holder = L::ready(R, PROJECT).on(AMD);
    fx.write_leases(&[larger.clone(), other_platform_holder.clone()]);
    assert_eq!(call(&fx, WIN), (0, want(&[("left", A)])));
    assert_untouched(&fx, &larger);

    // 2. A live `ready` lease of the project on windows/amd64 holds it: refused, with D66's message.
    let mut fx = Fx::with_ca();
    fx.state_elsewhere();
    fx.write_hosts(&[H::ready(PROJECT).on(WIN).typed(U_XL)]);
    let holder = L::ready(R, PROJECT).on(WIN);
    fx.write_leases(&[larger.clone(), holder]);
    assert_eq!(call(&fx, WIN), (0, want(&[("refused", A)])));
    let got = fx.lease_value(A);
    assert_eq!(got["state"], "unsatisfiable");
    assert_eq!(
        got["reasons"],
        json!([{
            "code": "no_capacity",
            "message": no_capacity_at_size(PROJECT, "2xl"),
        }])
    );
    assert_eq!(got["platform"], WIN);
    assert_eq!(got["profile"], "agent-windows");
}

#[test]
fn a_lease_the_platforms_host_meets_is_placed_beside_another_platforms_larger_pending_lease() {
    // The pending `2xl` lease on linux/arm64 neither blocks nor holds the windows host's `xl`.
    let fx = world();
    let big_arm = L::pending(A, PROJECT).size("2xl");
    let win = L::pending(B, PROJECT).on(WIN);
    fx.write_leases(&[big_arm.clone(), win.clone()]);
    assert_eq!(call(&fx, WIN), (1, Vec::new()));
    assert_placed(&fx, &win);
    assert_untouched(&fx, &big_arm);
}

// ---- check_pending starts the run for the lease's own platform ---------------------------------------------

#[test]
fn a_get_of_a_pending_windows_lease_starts_the_run_with_five_arguments_and_the_stored_platform() {
    // M11: the stand-in is started once, with `provision -Host <project> -Platform windows/amd64`;
    // that record's `last_attempt_at` is set and no other record's; the lease state file is byte
    // for byte as it was, with no lease folder or alias file made.
    let mut fx = Fx::with_ca();
    fx.install_operator();
    fx.write_hosts(&[
        H::ready(PROJECT),
        H::ready(PROJECT).on(AMD).typed(U_M),
        H::ready(PROJECT).on(WIN).typed(U_XL),
    ]);
    fx.write_leases(&[L::pending(A, PROJECT).on(WIN)]);
    let detach = FakeDetach::new();
    let leases_before = fx.leases_bytes();
    let d = fx.driver_with(&detach);
    let t0 = now();
    let checked = d.check_pending(
        &fx.ctx,
        &LeaseRef {
            id: A,
            project: PROJECT,
            platform: WIN,
            host: None,
        },
    );
    assert_eq!(checked, PendingCheck::Started);
    let t1 = now();
    assert_eq!(detach.only().args, run_args(PROJECT, WIN));
    let win = fx.host_on(PROJECT, WIN).expect("The windows record");
    let at = epoch_of(win.last_attempt_at.as_deref().expect("last_attempt_at"));
    assert!(t0 <= at && at <= t1);
    for other in [ARM, AMD] {
        let record = fx.host_on(PROJECT, other).expect("The other record");
        assert_eq!(
            record.last_attempt_at, None,
            "{other}: no other record is written"
        );
    }
    assert_eq!(
        fx.leases_bytes(),
        leases_before,
        "The lease state file is as it was"
    );
    assert!(!fx.has_files_of(PROJECT, A));
}

#[test]
fn a_get_of_a_pending_lease_on_each_platform_starts_that_platforms_run() {
    // The same, for each of the three: three arguments on linux/arm64, five on the others.
    for platform in PLATFORMS {
        let mut fx = Fx::with_ca();
        fx.install_operator();
        fx.write_hosts(&[
            H::ready(PROJECT).typed(type_m(ARM)),
            H::ready(PROJECT).on(AMD).typed(U_M),
            H::ready(PROJECT).on(WIN).typed(U_XL),
        ]);
        fx.write_leases(&[L::pending(A, PROJECT).on(platform)]);
        let detach = FakeDetach::new();
        let d = fx.driver_with(&detach);
        let checked = d.check_pending(
            &fx.ctx,
            &LeaseRef {
                id: A,
                project: PROJECT,
                platform,
                host: None,
            },
        );
        assert_eq!(checked, PendingCheck::Started);
        let start = detach.only();
        assert_eq!(start.args, run_args(PROJECT, platform), "{platform}");
        assert_eq!(
            start.args.len(),
            if platform == ARM { 3 } else { 5 },
            "{platform}"
        );
    }
}

#[test]
fn another_platforms_recent_attempt_does_not_hold_this_platforms_run() {
    // Each host has its own `last_attempt_at`: the arm64 host tried a minute ago, which is within
    // the 5-minute rule for it alone, and the pending lease on windows still starts its run.
    let mut fx = Fx::with_ca();
    fx.install_operator();
    fx.write_hosts(&[
        H::ready(PROJECT).attempted_ago(60),
        H::ready(PROJECT).on(WIN).typed(U_XL),
    ]);
    fx.write_leases(&[L::pending(A, PROJECT).on(WIN)]);
    let detach = FakeDetach::new();
    let d = fx.driver_with(&detach);
    let checked = d.check_pending(
        &fx.ctx,
        &LeaseRef {
            id: A,
            project: PROJECT,
            platform: WIN,
            host: None,
        },
    );
    assert_eq!(checked, PendingCheck::Started);
    assert_eq!(detach.only().args, run_args(PROJECT, WIN));
}

#[test]
fn this_platforms_recent_attempt_holds_its_own_run() {
    // The windows host tried a minute ago and has not succeeded since: no run is due.
    let mut fx = Fx::with_ca();
    fx.install_operator();
    fx.write_hosts(&[H::ready(PROJECT).on(WIN).typed(U_XL).attempted_ago(60)]);
    fx.write_leases(&[L::pending(A, PROJECT).on(WIN)]);
    let hosts_before = fx.hosts_bytes();
    let detach = FakeDetach::new();
    let d = fx.driver_with(&detach);
    let checked = d.check_pending(
        &fx.ctx,
        &LeaseRef {
            id: A,
            project: PROJECT,
            platform: WIN,
            host: None,
        },
    );
    assert_eq!(checked, PendingCheck::Nothing);
    assert_eq!(detach.count(), 0);
    assert_eq!(fx.hosts_bytes(), hosts_before);
}

#[test]
fn a_get_of_a_pending_lease_on_a_platform_with_no_record_and_no_approval_starts_nothing() {
    // From `check_pending` a project that is not on the list for the platform is nothing at all:
    // no run, no record.
    let mut fx = Fx::with_ca();
    fx.install_operator();
    fx.write_project_entries(&[PE::plain(PROJECT)]);
    fx.write_leases(&[L::pending(A, PROJECT).on(WIN)]);
    let detach = FakeDetach::new();
    let d = fx.driver_with(&detach);
    let checked = d.check_pending(
        &fx.ctx,
        &LeaseRef {
            id: A,
            project: PROJECT,
            platform: WIN,
            host: None,
        },
    );
    assert_eq!(checked, PendingCheck::NotApproved);
    assert_eq!(detach.count(), 0);
    assert!(
        fx.hosts_bytes().is_none(),
        "Nothing is written to the registry"
    );
}

#[test]
fn a_get_of_a_pending_lease_on_an_approved_platform_with_no_record_adds_its_record_and_starts_its_run()
 {
    let mut fx = Fx::with_ca();
    fx.install_operator();
    fx.write_project_entries(&[PE::approving(PROJECT, &[ARM, WIN])]);
    fx.write_leases(&[L::pending(A, PROJECT).on(WIN)]);
    let detach = FakeDetach::new();
    let d = fx.driver_with(&detach);
    let checked = d.check_pending(
        &fx.ctx,
        &LeaseRef {
            id: A,
            project: PROJECT,
            platform: WIN,
            host: None,
        },
    );
    assert_eq!(checked, PendingCheck::Started);
    assert_eq!(detach.only().args, run_args(PROJECT, WIN));
    let record = fx.host_on(PROJECT, WIN).expect("The record was added");
    assert_eq!(record.stack, "agentspace-windows-amd64-host-agentspace");
}
