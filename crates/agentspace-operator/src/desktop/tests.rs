//! `desktop`'s own tests: its small rules, and its words. Its flow is `tests/desktop.rs`'s, which
//! runs the built program against stand-ins on every system. **No test here MAY start a program**: a
//! child holds this test program's open files for a moment, and another test's lock with them.

use super::*;

fn product(seconds: Option<&str>) -> Timing {
    let seconds = seconds.map(OsString::from);
    Timing::product(&|name| {
        (name == TEST_SECONDS_VAR)
            .then(|| seconds.clone())
            .flatten()
    })
}

#[test]
fn the_products_waits_are_operator_mds_and_the_tests_variable_changes_one() {
    let minutes = product(None);
    let seconds = Duration::from_secs;
    assert_eq!(
        minutes,
        Timing {
            ask: seconds(120),
            certificate: seconds(30),
            direct: seconds(15),
            first_answer: seconds(120),
            answer: seconds(60),
            stamp: seconds(300),
            port: seconds(10),
            last_answer: seconds(30),
            close: seconds(10),
            short_viewer: seconds(5),
            install: seconds(900),
            join: seconds(600),
            approval: seconds(600),
            poll: seconds(5),
            start: seconds(60),
        }
    );
    for bad in ["", "0", "000", "12345", " 1", "-1", "+1", "1s"] {
        assert_eq!(product(Some(bad)), minutes, "{bad:?}");
    }
    for (value, stamp) in [("1", 1), ("0007", 7), ("9999", 9999)] {
        let want = Timing {
            stamp: seconds(stamp),
            install: seconds(3 * stamp),
            join: seconds(2 * stamp),
            approval: seconds(2 * stamp),
            ..minutes.clone()
        };
        assert_eq!(product(Some(value)), want, "{value}");
    }
}

#[test]
fn a_gpu_type_is_of_the_family_g6_or_g6e_exactly() {
    for good in ["g6.xlarge", "g6e.4xlarge", "g6.48xlarge"] {
        assert!(has_gpu(good), "{good}");
    }
    for bad in [
        "g6",
        "g6e",
        "",
        "g6f.large",
        "gr6.4xlarge",
        "g5.xlarge",
        "G6.xlarge",
        "m8a.xlarge",
        "xg6.large",
        ".g6",
    ] {
        assert!(!has_gpu(bad), "{bad}");
    }
}

#[test]
fn an_address_is_one_plain_line_in_tailscales_range() {
    for (good, want) in [
        ("100.64.0.0\n", [100, 64, 0, 0]),
        ("100.101.102.103\r\n", [100, 101, 102, 103]),
        ("100.127.255.255", [100, 127, 255, 255]),
    ] {
        assert_eq!(
            tailscale_address(good.as_bytes()),
            Some(Ipv4Addr::from(want)),
            "{good:?}"
        );
    }
    for bad in [
        "",
        "\n",
        "100.64.0.1\n\n",
        "100.64.0.1\n100.64.0.2\n",
        " 100.64.0.1\n",
        "100.64.0.1 \n",
        "100.064.0.1\n",
        "100.64.0.01\n",
        "100.64.0\n",
        "100.64.0.1/10\n",
        "100.64.0.1:8443\n",
        "fd7a:115c:a1e0::1\n",
        "host.example\n",
        "\u{feff}100.64.0.1\n",
    ] {
        assert_eq!(tailscale_address(bad.as_bytes()), None, "{bad:?}");
    }
    assert_eq!(tailscale_address(b"100.64.0.1\xff\n"), None);
}

/// The range check alone: each of these is an address in plain form.
#[test]
fn an_address_outside_tailscales_range_is_refused() {
    for bad in [
        "100.63.255.255",
        "100.128.0.0",
        "99.64.0.1",
        "101.64.0.1",
        "127.0.0.1",
        "10.0.0.1",
        "0.0.0.0",
        "203.0.113.7",
    ] {
        assert_eq!(tailscale_address(bad.as_bytes()), None, "{bad}");
    }
}

#[test]
fn a_link_is_the_last_line_and_tailscales_own() {
    let good = "https://login.tailscale.com/a/made-up";
    for text in [format!("{good}\n"), format!("Join here:\r\n{good}\r\n\r\n")] {
        assert_eq!(join_link(text.as_bytes()), Some(good));
    }
    for bad in [
        String::new(),
        format!("{good}\nDone.\n"),
        format!(" {good}\n"),
        format!("{good} x\n"),
        format!("{good}\u{1b}[0m\n"),
        format!("{good}\u{e9}\n"),
        "http://login.tailscale.com/a/x\n".to_string(),
        "https://login.tailscale.com.example/a/x\n".to_string(),
        "https://login.tailscale.com@example/a\n".to_string(),
        "https://example.com/https://login.tailscale.com/\n".to_string(),
    ] {
        assert_eq!(join_link(bad.as_bytes()), None, "{bad:?}");
    }
}

#[test]
fn the_fingerprint_is_shown_as_the_viewer_shows_it() {
    let one = "3bbc081fa0532ec23e1815466757096b82500515";
    let want = [
        "3B-BC-08-1F-A0-53-2E-C2-3E-18-".to_string(),
        "15-46-67-57-09-6B-82-50-05-15".to_string(),
    ];
    for text in [format!("{one}\n"), format!("{one}\r\n"), one.to_string()] {
        assert_eq!(fingerprint(text.as_bytes()), Some(want.clone()), "{text:?}");
    }
    for bad in [
        String::new(),
        format!("{one}\n{one}\n"),
        format!("{one}0\n"),
        format!("{}\n", &one[1..]),
        format!("g{}\n", &one[1..]),
        format!("\u{e9}{}\n", &one[2..]),
        format!(" {}\n", &one[1..]),
    ] {
        assert_eq!(fingerprint(bad.as_bytes()), None, "{bad:?}");
    }
}

/// The tunnel's port is never a fixed one: two that are found together differ, and neither is DCV's.
/// Each is let go. Another program MAY take one at once, and not five in a row.
#[test]
fn a_tunnels_port_is_the_systems_and_is_let_go() {
    let first = free_port(&[]).unwrap();
    let second = free_port(&[first]).unwrap();
    assert!(first != second && first != DCV_PORT && second != DCV_PORT);
    let is_let_go = (0..5).any(|_| {
        let port = free_port(&[]).unwrap();
        TcpListener::bind((Ipv4Addr::LOCALHOST, port)).is_ok()
    });
    assert!(is_let_go);
}

/// A port that was tried is not given again, though the system gives it again, and what the system
/// gave is held until another came.
#[test]
fn a_port_that_was_tried_is_passed_over() {
    let held = std::rc::Rc::new(());
    let mut systems = [5, 6, 5, 7].into_iter();
    let port = untried(&[5, 6], || {
        let given = 4 - systems.len();
        assert_eq!(std::rc::Rc::strong_count(&held), 1 + given);
        systems.next().map(|port| (port, held.clone()))
    });
    assert_eq!(port, Some(7));
    assert_eq!(std::rc::Rc::strong_count(&held), 1, "all are let go");
    assert_eq!(untried(&[5], || None::<(u16, ())>), None);
}

/// Over Tailscale the picture does not go through the connection that is lost, and only there is it
/// said that it may stay.
#[test]
fn the_words_of_the_way_and_of_its_loss() {
    let address = Ipv4Addr::new(100, 64, 0, 9);
    let tunnel = "through the ssh tunnel, which is slower:";
    for (way, words, is_tunnel) in [
        (
            Way::Tailscale(address),
            "over Tailscale.".to_string(),
            false,
        ),
        (
            Way::Relayed(address),
            "over Tailscale, relayed for now, which is slower: no direct connection came in time."
                .to_string(),
            false,
        ),
        (
            Way::NotJoined,
            format!(
                "{tunnel} this host has not joined Tailscale. To let it join, run agentspace-operator desktop -Host gpu -Join."
            ),
            true,
        ),
        (
            Way::NotInstalled,
            format!(
                "{tunnel} Tailscale is not installed on this host. To install it and let the host join, run agentspace-operator desktop -Host gpu -Join."
            ),
            true,
        ),
        (
            Way::NoScript,
            format!(
                "{tunnel} this host does not have agentspace's Tailscale script yet. To add it, run agentspace-operator sync -Host gpu -Platform windows/amd64."
            ),
            true,
        ),
        (
            Way::Unsaid,
            format!("{tunnel} this host could not say whether it is on Tailscale."),
            true,
        ),
        (
            Way::NotHere,
            format!("{tunnel} Tailscale is not installed on this laptop."),
            true,
        ),
        (
            Way::NoAnswer,
            format!("{tunnel} this laptop got no answer from the host over Tailscale."),
            true,
        ),
    ] {
        assert_eq!(
            opening("h", &HostKey::new("gpu", "windows/amd64"), way),
            format!("Opening the desktop of h {words}")
        );
        let picture = if is_tunnel {
            ""
        } else {
            " The picture may stay until then."
        };
        assert_eq!(
            way.lost(&HostKey::new("gpu", "windows/amd64")),
            format!(
                "agentspace: The connection to the host has ended, so nothing keeps the host up; it may stop within the hour.{picture} Run agentspace-operator desktop -Host gpu again."
            )
        );
    }
}

/// The proof script is a Windows host's alone: no Linux host has a desktop.
#[test]
fn only_a_windows_host_has_a_desktops_proof_script() {
    for (platform, has_one) in [
        ("linux/arm64", false),
        ("linux/amd64", false),
        ("windows/amd64", true),
    ] {
        let seam = agentspace_platforms::for_platform(platform).unwrap();
        assert_eq!(seam.desktop_proof_command().is_ok(), has_one, "{platform}");
        assert_eq!(
            seam.desktop_certificate_script(Ipv4Addr::LOCALHOST).is_ok(),
            has_one,
            "{platform}"
        );
    }
}

/// The connection file's lines, in the order and with the keys AWS's page of the file gives.
#[test]
fn a_connection_file_names_the_way_and_no_user() {
    let text = viewer::connection_text(Ipv4Addr::new(100, 64, 0, 9), 8443, false);
    assert_eq!(
        text,
        "[version]\nformat=1.0\n[connect]\nhost=100.64.0.9\nport=8443\nwebport=8443\n\
         quicport=8443\nproxytype=NONE\ntransport=auto\n\
         certificatevalidationpolicy=ask-user\n[options]\npromptreconnect=false\n"
    );
    let text = viewer::connection_text(Ipv4Addr::LOCALHOST, 50001, true);
    assert!(text.contains("\nhost=127.0.0.1\nport=50001\nwebport=50001\nquicport=50001\n"));
    assert!(text.contains("\ntransport=websocket\n") && !text.contains("transport=auto"));
}

#[test]
fn the_installed_viewer_is_looked_for_in_two_places_in_order() {
    let temp = crate::testing::TempHome::new("desktop-viewer");
    let folder = |name: &str| temp.path().join(name);
    let place = |name: &str| {
        let bin = folder(name).join("NICE").join("DCV").join("Client");
        bin.join("bin").join("dcvviewer.exe")
    };
    let find = || {
        let lookup = |name: &str| match name {
            "ProgramFiles" => Some(folder("first").into_os_string()),
            "ProgramFiles(x86)" => Some(folder("second").into_os_string()),
            _ => None,
        };
        viewer::find(&lookup).ok().map(|program| program.path)
    };
    assert_eq!(find(), None);
    for name in ["second", "first"] {
        std::fs::create_dir_all(place(name).parent().unwrap()).unwrap();
        std::fs::write(place(name), b"").unwrap();
        assert_eq!(find(), Some(place(name)), "{name}");
    }
    // A named one that cannot be run fails, whatever is installed.
    let named = |name: &str| (name == VIEWER_VAR).then(|| folder("nothing").into_os_string());
    let message = viewer::find(&named).unwrap_err().message;
    assert!(message.starts_with("agentspace: AGENTSPACE_DCVVIEWER_CMD names "));
    assert!(message.ends_with(", which cannot be run."));
    assert_eq!(
        viewer::find(&|_| Some(OsString::new()))
            .ok()
            .map(|p| p.path),
        None,
        "an empty value is unset"
    );
}

#[test]
fn a_connection_file_goes_when_dropped_and_old_ones_go_by_name_and_age() {
    let temp = crate::testing::TempHome::new("desktop-file");
    let folder = temp.path().join("host");
    let made = ConnectionFile::write(&folder, "text\n").unwrap();
    let path = made.path().to_path_buf();
    assert_eq!(std::fs::read(&path).unwrap(), b"text\n");
    let name = path.file_name().unwrap().to_str().unwrap();
    assert!(
        crate::retire::is_temporary(name, viewer::FILE_START, viewer::FILE_END),
        "retire knows the name too"
    );
    drop(made);
    assert!(!path.exists());

    for name in [
        "desktop-01af.dcv",
        "desktop-.dcv",
        "desktop-notes.dcv",
        "desktop-01af.dcv.txt",
        "id_ed25519-cert.pub",
    ] {
        std::fs::write(folder.join(name), b"x").unwrap();
    }
    std::fs::create_dir(folder.join("desktop-34.dcv")).unwrap();
    let count = || std::fs::read_dir(&folder).unwrap().count();
    let hour = Duration::from_secs(3600);
    let now = std::time::SystemTime::now();
    viewer::remove_left_behind(&folder, now + 23 * hour);
    assert_eq!(count(), 6, "none is older than a day");
    viewer::remove_left_behind(&folder, now + 25 * hour);
    assert!(!folder.join("desktop-01af.dcv").exists());
    assert_eq!(count(), 5, "only this command's own files go");
    viewer::remove_left_behind(&temp.path().join("missing"), now);
}

#[test]
fn named_host_desktop_retries_name_the_same_host() {
    let key = HostKey::named("gpu", "windows/amd64", "build");
    let target = "-Host gpu.build -Platform windows/amd64";
    assert!(joining(&key).ends_with(&format!("{target} -Join")));
    assert!(Way::NoScript.lost(&key).contains(target));
    assert!(why_a_tunnel(&key, Way::NoScript).contains(target));
}
