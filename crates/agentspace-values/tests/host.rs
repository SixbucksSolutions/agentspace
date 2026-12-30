//! D259 H3, #0723. State checks the spelling. A request also checks what the words mean.

use agentspace_values::{ValueCode, host, is_host_name_form};

#[track_caller]
fn refused(name: &str) {
    let error = host(name).expect_err(name);
    assert_eq!((error.code, error.field), (ValueCode::InvalidValue, "host"));
    assert!(
        error.message.contains("architect"),
        "No example for {name:?}"
    );
}

#[test]
fn a_host_has_three_to_thirty_characters_in_its_exact_spelling() {
    for name in [
        "api",
        "a-1",
        "architect",
        "0789-win-test-01",
        &"b".repeat(30),
    ] {
        assert_eq!(host(name).as_deref(), Ok(name));
    }
    for name in [
        "",
        "ab",
        &"b".repeat(31),
        "-api",
        "api-",
        "api--test",
        "api.box",
        "api_1",
        "1/2",
        "géneral",
        "GPU",
        " Dev",
        "dev ",
        "dev\n",
        "api\0test",
        "0660-TEST",
    ] {
        assert!(!is_host_name_form(name), "{name:?}");
        refused(name);
    }
}

#[test]
fn only_a_request_refuses_a_name_made_of_numbers_and_generic_words() {
    for word in [
        "host", "server", "machine", "box", "vm", "instance", "node", "computer", "new", "temp",
        "tmp", "linux", "windows", "win", "arm64", "amd64", "x64", "x86",
    ] {
        let name = format!("{word}-01");
        assert!(is_host_name_form(&name));
        refused(&name);
        let useful = format!("{word}-build-01");
        assert_eq!(host(&useful), Ok(useful));
    }
    for name in ["123", "0789", "host-001", "win-01", "new-linux-arm64-vm-3"] {
        refused(name);
    }
    assert_eq!(host("serverless").as_deref(), Ok("serverless"));
}

#[test]
fn a_ticket_is_four_to_six_digits_first_with_a_word_after_it() {
    for name in ["0789-win", "0660-win-11", "12345-host", "123456-x64-01"] {
        assert_eq!(host(name).as_deref(), Ok(name));
    }
    for name in [
        "789-win",
        "1234567-vm",
        "win-0789-host",
        "0789-01",
        "123456-01-2",
    ] {
        refused(name);
    }
}
