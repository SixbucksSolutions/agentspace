// The complete stand-in source for every test that builds it.
concat!(
    include_str!("standin_src.rs"),
    "\n",
    include_str!("../../../agentspace-sync/tests/common/boot_lookup.rs")
)
