#[test]
fn named_host_board_holders_use_distinct_leases_on_one_platform() {
    let (w, p) = (World::new(), Place::new());
    write_registry(
        &p,
        r#"{"version":0,"hosts":[
        {"project":"alpha","stack":"agentspace-host-alpha","state":"ready"},
        {"project":"alpha","host":"build","stack":"agentspace-host-alpha--build","state":"ready"}
    ]}"#,
    );
    let mut build: serde_json::Value =
        serde_json::from_str(&platform_lease(ID_B, "alpha", "linux/arm64", ALIAS_B)).unwrap();
    build["host"] = "build".into();
    write_leases(
        &p.state,
        &[
            build.to_string(),
            platform_lease(ID_A, "alpha", "linux/arm64", ALIAS_A),
        ],
    );
    assert_eq!(pass(&w, &p).exit_code, 0);
    assert!(starts(&w) == [format!("start {ID_A}"), format!("start {ID_B}")]);
    for name in ["alpha", "alpha.linux-arm64.build"] {
        assert!(p.state.join(format!("board-holder.{name}.json")).is_file());
    }
}

/// A pass on H5's host and a second host of its platform. Both use the
/// keeper's real record files in the throwaway state directory.
fn board_siblings(p: &Place, reverse: bool) -> [agentspace_hosts::HostKey; 2] {
    let keys = [
        agentspace_hosts::HostKey::linux_arm64("alpha"),
        agentspace_hosts::HostKey::named("alpha", "linux/arm64", "build"),
    ];
    let mut hosts = [
        serde_json::json!({"project":"alpha","stack":"agentspace-host-alpha","state":"ready"}),
        serde_json::json!({"project":"alpha","host":"build","stack":"agentspace-host-alpha--build","state":"ready"}),
    ];
    if reverse {
        hosts.reverse();
    }
    write_registry(
        p,
        &serde_json::json!({"version":0,"hosts":hosts}).to_string(),
    );
    keys
}

fn board_lease(key: &agentspace_hosts::HostKey, id: &str, alias: &str, expires: i64) -> String {
    let mut entry: serde_json::Value =
        serde_json::from_str(&project_lease(id, "alpha", alias)).unwrap();
    entry["host"] = key.host.clone().into();
    entry["expires_at"] = agentspace_state::format_time(expires).into();
    entry.to_string()
}

fn running_holder(w: &World, p: &Place, key: &agentspace_hosts::HostKey, record: &HolderRecord) {
    w.processes
        .borrow_mut()
        .insert(record.pid, running(STARTED_AT));
    assert!(crate::records::write_file(&p.state, key, record).is_ok());
}

/// The sibling's longer lease is an attractive wrong choice. Its holder
/// stays up and its file keeps exactly the same bytes.
#[test]
fn named_host_holder_start_both_orders() {
    for missing in [0, 1] {
        for reverse in [false, true] {
            let (w, p) = (World::new(), Place::new());
            let keys = board_siblings(&p, reverse);
            let kept = &keys[1 - missing];
            let target = &keys[missing];
            running_holder(&w, &p, kept, &holder(10, ID_A, ALIAS_A));
            let path = p
                .state
                .join(agentspace_keeper_files::holder_record_file_keyed(kept));
            let before = std::fs::read(&path).unwrap();
            let mut leases = [
                board_lease(kept, ID_A, ALIAS_A, NOW + 1800),
                board_lease(target, ID_B, ALIAS_B, NOW + 600),
            ];
            if reverse {
                leases.reverse();
            }
            write_leases(&p.state, &leases);
            let new_holder = holder(20, ID_B, ALIAS_B);
            *w.start.borrow_mut() = Started::Holder(new_holder.clone());
            assert_eq!(pass(&w, &p).exit_code, 0);
            assert!(starts(&w) == [format!("start {ID_B}")]);
            assert!(
                w.request
                    .borrow()
                    .as_ref()
                    .is_some_and(|req| req.4 == ALIAS_B)
            );
            assert!(!w.calls().iter().any(|c| c.starts_with("stop ")));
            assert!(crate::records::read_file(&p.state, target) == RecordRead::Valid(new_holder));
            assert!(std::fs::read(path).unwrap() == before);
        }
    }
}

/// A trusted record gets a turn even after its host loses its last lease.
/// Even a matching lease and alias on the sibling cannot keep that holder.
#[test]
fn named_host_holder_end_both_orders() {
    for ended in [0, 1] {
        for reverse in [false, true] {
            for on_sibling in [false, true] {
                let (w, p) = (World::new(), Place::new());
                let keys = board_siblings(&p, reverse);
                let kept = &keys[1 - ended];
                let target = &keys[ended];
                running_holder(&w, &p, kept, &holder(10, ID_A, ALIAS_A));
                running_holder(&w, &p, target, &holder(20, ID_B, ALIAS_B));
                let path = p
                    .state
                    .join(agentspace_keeper_files::holder_record_file_keyed(kept));
                let before = std::fs::read(&path).unwrap();
                let mut leases = vec![board_lease(kept, ID_A, ALIAS_A, NOW + 1800)];
                if on_sibling {
                    leases.push(board_lease(kept, ID_B, ALIAS_B, NOW + 600));
                }
                if reverse {
                    leases.reverse();
                }
                write_leases(&p.state, &leases);
                assert_eq!(pass(&w, &p).exit_code, 0);
                let stopped: Vec<_> = w
                    .calls()
                    .into_iter()
                    .filter(|c| c.starts_with("stop "))
                    .collect();
                assert!(stopped == ["stop 20"]);
                assert!(starts(&w).is_empty());
                assert!(crate::records::read_file(&p.state, target) == RecordRead::Missing);
                assert!(std::fs::read(path).unwrap() == before);
            }
        }
    }
}
