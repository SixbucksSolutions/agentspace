//! Copy admission before any snapshot is made (D261 G7, D262 P5).
use agentspace_driver_ec2::limits::check_copy;
use std::fs;

#[test]
fn most_copies_counts_the_requested_copy_and_only_the_named_project() {
    let dir = tempfile::tempdir().unwrap();
    let home = dir.path();
    let state = home.join(".agentspace");
    fs::create_dir(&state).unwrap();
    fs::write(
        state.join("projects.json"),
        r#"{"version":0,"projects":[
            {"name":"demo","approved":"2026-12-20","most_copies":2},
            {"name":"other","approved":"2026-12-19"}
        ]}"#,
    )
    .unwrap();
    let _registry = agentspace_hosts::lock(home).unwrap();
    for (project, limit) in [("demo", 2), ("other", 10)] {
        assert!(check_copy(home, &state, project, limit).unwrap().is_none());
        let ask = limit + 1;
        let message = check_copy(home, &state, project, ask).unwrap();
        assert_eq!(
            message.unwrap(),
            format!(
                "Project '{project}' exceeds most_copies. Asked for {ask}, limit {limit}. The keeper will ask Terry."
            )
        );
    }
}
