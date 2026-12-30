#[test]
fn named_host_retire_retry_names_only_the_host_being_retired() {
    let key = HostKey::named("demo", "linux/arm64", "build");
    assert_eq!(
        rerun_line(&key),
        "agentspace-operator retire -Host demo.build -Platform linux/arm64 -Confirm demo.linux-arm64.build"
    );
}
