//! Unit tests of `launchd.rs`, kept out of it so that coverage measures the module, not its tests.

use super::*;

fn dict(xml: &str) -> Dictionary {
    Value::from_reader_xml(xml.as_bytes())
        .expect("a plist")
        .into_dictionary()
        .expect("a dictionary")
}

const PLIST: &str = r#"<?xml version="1.0" encoding="UTF-8"?>
<plist version="1.0"><dict>
<key>Label</key><string>org.example.app</string>
<key>ProgramArguments</key><array><string>/usr/local/bin/app</string><string>--serve</string></array>
<key>RunAtLoad</key><true/>
<key>KeepAlive</key><dict><key>SuccessfulExit</key><false/></dict>
<key>StandardOutPath</key><string>/var/log/app.log</string>
<key>ThrottleInterval</key><integer>7</integer>
</dict></plist>"#;

const PRINT: &str = "system = {\n\ttype = system\n\tservices = {\n\t\t   123      0 org.example.app\n\t\t     -     78 org.example.other\n\t\t     -      0 com.apple.loaded.without.plist\n\t}\n\n\tunrelated = {\n\t\t1 2 x\n\t}\n}\n";

#[test]
fn the_domain_is_asked_for_its_jobs_and_a_job_without_a_property_list_is_listed() {
    let loaded = parse_print(PRINT);
    assert_eq!(loaded.len(), 3, "only the services block is read");
    assert_eq!(loaded["org.example.app"], (Some(123), 0));
    assert_eq!(loaded["org.example.other"], (None, 78));
    let bare = Launchd::loaded_only("org.example.other", Some(&loaded)).expect("a job");
    assert_eq!(bare.state, State::Stopped);
    assert_eq!(bare.state_detail.as_deref(), Some("last exit status 78"));
    assert_eq!(bare.path, None);
    assert!(Launchd::loaded_only("org.example.nothing", Some(&loaded)).is_none());
    // a domain that cannot be asked says nothing about running
    let unknown =
        service_from(std::path::Path::new("/a.plist"), &dict(PLIST), None).expect("a service");
    assert_eq!(unknown.state, State::Unknown);
}

#[test]
fn a_program_and_its_argv0_keep_their_own_meaning() {
    let xml = r#"<?xml version="1.0" encoding="UTF-8"?>
<plist version="1.0"><dict>
<key>Label</key><string>org.example.named</string>
<key>Program</key><string>/usr/bin/example</string>
<key>ProgramArguments</key><array><string>custom-name</string><string>--old</string></array>
</dict></plist>"#;
    let only_args = Patch {
        args: Some(vec!["--new".to_owned()]),
        ..Patch::default()
    };
    let changed = patched(dict(xml), &only_args).expect("patched");
    assert_eq!(
        changed.get("Program").and_then(Value::as_string),
        Some("/usr/bin/example")
    );
    let all: Vec<&str> = changed
        .get("ProgramArguments")
        .and_then(Value::as_array)
        .expect("array")
        .iter()
        .filter_map(Value::as_string)
        .collect();
    assert_eq!(
        all,
        ["custom-name", "--new"],
        "argv[0] is not the executable"
    );
    let only_program = Patch {
        program: Some("/usr/bin/other".to_owned()),
        ..Patch::default()
    };
    let changed = patched(dict(xml), &only_program).expect("patched");
    assert_eq!(
        changed.get("Program").and_then(Value::as_string),
        Some("/usr/bin/other")
    );
    assert_eq!(
        changed
            .get("ProgramArguments")
            .and_then(Value::as_array)
            .map(Vec::len),
        Some(2),
        "the arguments are untouched"
    );
}

#[cfg(unix)]
#[test]
fn a_change_keeps_the_mode_and_the_owner_of_the_property_list() {
    use std::os::unix::fs::{MetadataExt, PermissionsExt};
    let dir = tempfile::tempdir().expect("tempdir");
    let path = dir.path().join("org.example.app.plist");
    std::fs::write(&path, PLIST).expect("write");
    std::fs::set_permissions(&path, std::fs::Permissions::from_mode(0o600)).expect("chmod");
    let before = std::fs::metadata(&path).expect("meta");
    let launchd = Launchd {
        level: Level::User,
        dir: dir.path().to_path_buf(),
        dirs: vec![dir.path().to_path_buf()],
        domain: "gui/501".to_owned(),
        launchctl: PathBuf::from("/nowhere/launchctl"),
    };
    let patch = Patch {
        autostart: Some(false),
        ..Patch::default()
    };
    launchd
        .configure("org.example.app", &patch)
        .expect("configure");
    let after = std::fs::metadata(&path).expect("meta");
    assert_eq!(
        after.permissions().mode() & 0o777,
        0o600,
        "a restrictive mode stays restrictive"
    );
    assert_eq!(
        (after.uid(), after.gid()),
        (before.uid(), before.gid()),
        "the owner stays"
    );
    let (_, changed) = launchd
        .definition("org.example.app")
        .expect("read")
        .expect("found");
    assert_eq!(
        changed.get("RunAtLoad").and_then(Value::as_boolean),
        Some(false)
    );
    assert_eq!(
        changed.get("StandardOutPath").and_then(Value::as_string),
        Some("/var/log/app.log")
    );
}

#[test]
fn a_failed_commit_leaves_the_original_byte_for_byte_and_nothing_beside_it() {
    let dir = tempfile::tempdir().expect("tempdir");
    let path = dir.path().join("org.example.app.plist");
    std::fs::write(&path, PLIST).expect("write");
    let before = std::fs::read(&path).expect("read");
    let failed = replace(
        &path,
        b"<plist>a whole new file</plist>",
        |_staged, _target| Err(std::io::Error::other("the disk is full")),
    );
    assert!(matches!(failed, Err(Error::Failed { .. })), "{failed:?}");
    assert_eq!(
        std::fs::read(&path).expect("read"),
        before,
        "the original is intact"
    );
    let left: Vec<_> = std::fs::read_dir(dir.path())
        .expect("dir")
        .flatten()
        .collect();
    assert_eq!(left.len(), 1, "the staged file is gone: {left:?}");
    // and the real commit replaces it whole
    replace(&path, b"new", |staged, target| {
        staged.persist(target).map(|_| ()).map_err(|e| e.error)
    })
    .expect("replace");
    assert_eq!(std::fs::read(&path).expect("read"), b"new");
}

#[test]
fn an_acl_or_an_extended_attribute_is_seen_in_the_listing() {
    assert!(!has_extended_metadata(
        "-rw-r--r--  1 root  wheel  - 1 Jan  1 00:00 /a.plist\n"
    ));
    assert!(has_extended_metadata(
        "-rw-r--r--+ 1 root  wheel  - 1 Jan  1 00:00 /a.plist\n 0: user:x allow read\n"
    ));
    assert!(has_extended_metadata(
        "-rw-r--r--@ 1 root  wheel  - 1 Jan  1 00:00 /a.plist\n\tcom.apple.quarantine\t 20\n"
    ));
}

#[test]
fn what_is_disabled_is_read_from_print_disabled() {
    let text = "disabled services = {\n\t\"org.a\" => disabled\n\t\"org.b\" => enabled\n\t\"org.c\" => true\n\t\"org.d\" => false\n}\n";
    assert_eq!(parse_print_disabled(text, "org.a"), Some(true));
    assert_eq!(parse_print_disabled(text, "org.b"), Some(false));
    assert_eq!(parse_print_disabled(text, "org.c"), Some(true));
    assert_eq!(parse_print_disabled(text, "org.d"), Some(false));
    assert_eq!(
        parse_print_disabled(text, "org"),
        None,
        "a label is matched whole"
    );
    assert_eq!(parse_print_disabled(text, "org.e"), None);
}

#[cfg(unix)]
#[test]
fn a_listing_that_failed_is_not_an_empty_one() {
    use std::os::unix::process::ExitStatusExt;
    let failed = std::process::Output {
        status: std::process::ExitStatus::from_raw(1 << 8),
        stdout: Vec::new(),
        stderr: b"ls: Operation not permitted".to_vec(),
    };
    let err = refuse_unless_plain(Path::new("/a.plist"), &failed).unwrap_err();
    assert!(matches!(err, Error::Failed { .. }), "{err:?}");
    let plain = std::process::Output {
        status: std::process::ExitStatus::from_raw(0),
        stdout: b"-rw-r--r--  1 root  wheel  - 1 Jan  1 00:00 /a.plist\n".to_vec(),
        stderr: Vec::new(),
    };
    refuse_unless_plain(Path::new("/a.plist"), &plain).expect("a plain file");
}

/// A `launchctl` that lists `org.example.bare` (loaded, with no property list) and records what else it is asked.
#[cfg(unix)]
fn recording_launchctl(dir: &Path) -> (PathBuf, PathBuf) {
    use std::os::unix::fs::PermissionsExt;
    let log = dir.join("calls");
    let script = dir.join("launchctl");
    let body = format!(
        "#!/bin/sh\nif [ \"$1\" = print ]; then printf 'system = {{\\n\\tservices = {{\\n\\t\\t     -      0 org.example.bare\\n\\t}}\\n}}\\n'; exit 0; fi\necho \"$@\" >> '{}'\n",
        log.display()
    );
    std::fs::write(&script, body).expect("write");
    std::fs::set_permissions(&script, std::fs::Permissions::from_mode(0o755)).expect("chmod");
    // a program that was just written can be refused while another thread's fork still holds the file open
    for _ in 0..100 {
        match std::process::Command::new(&script).arg("warm-up").output() {
            Err(e) if e.raw_os_error() == Some(26) => {
                std::thread::sleep(std::time::Duration::from_millis(20))
            }
            _ => break,
        }
    }
    std::fs::write(&log, "").expect("reset");
    (script, log)
}

#[cfg(unix)]
#[test]
fn a_loaded_job_without_a_property_list_is_restarted_where_it_is_not_unloaded() {
    let dir = tempfile::tempdir().expect("dir");
    let (launchctl, log) = recording_launchctl(dir.path());
    let launchd = Launchd {
        level: Level::System,
        dir: dir.path().join("none"),
        dirs: vec![dir.path().join("none")],
        domain: "system".to_owned(),
        launchctl,
    };
    launchd.restart("org.example.bare").expect("restart");
    let calls = std::fs::read_to_string(&log).expect("log");
    assert_eq!(
        calls.trim(),
        "kickstart -k system/org.example.bare",
        "restarted in place, never unloaded"
    );
    // a job that is not loaded and has no property list is not there, and nothing is asked of launchd
    std::fs::write(&log, "").expect("reset");
    assert!(matches!(
        launchd.restart("org.example.ghost"),
        Err(Error::NotFound { .. })
    ));
    assert_eq!(std::fs::read_to_string(&log).expect("log"), "");
    // and it is not stopped either: that would unload a job that cannot be loaded again
    let refused = launchd.stop("org.example.bare").unwrap_err();
    assert!(matches!(refused, Error::Unsupported { .. }), "{refused:?}");
    assert!(matches!(
        launchd.stop("org.example.ghost"),
        Err(Error::NotFound { .. })
    ));
    assert_eq!(
        std::fs::read_to_string(&log).expect("log"),
        "",
        "launchd was not asked to unload anything"
    );
}

#[test]
fn a_job_of_the_system_is_not_changed() {
    let launchd = Launchd {
        level: Level::System,
        dir: PathBuf::from("/nowhere"),
        dirs: vec![],
        domain: "system".to_owned(),
        launchctl: PathBuf::from("/nowhere/launchctl"),
    };
    // no definition found: not found rather than a guess
    let patch = Patch {
        autostart: Some(true),
        ..Patch::default()
    };
    assert!(matches!(
        launchd.configure("ghost", &patch),
        Err(Error::NotFound { .. })
    ));
}

#[test]
fn a_service_is_read_from_its_property_list_and_launchctl() {
    let loaded = parse_print(PRINT);
    let service = service_from(
        std::path::Path::new("/Library/LaunchDaemons/a.plist"),
        &dict(PLIST),
        Some(&loaded),
    )
    .expect("a service");
    assert_eq!(service.label, "org.example.app");
    assert_eq!(service.state, State::Running);
    assert_eq!(service.program.as_deref(), Some("/usr/local/bin/app"));
    assert_eq!(service.args, Some(vec!["--serve".to_owned()]));
    assert_eq!(service.autostart, Some(true));
    assert_eq!(service.restart, Some(Restart::OnFailure));
    assert_eq!(service.restart_delay_secs, Some(7));
    assert_eq!(service.description, None, "launchd has no description");
}

#[test]
fn a_change_keeps_every_other_key_of_the_property_list() {
    let patch = Patch {
        autostart: Some(false),
        args: Some(vec!["--other".to_owned()]),
        ..Patch::default()
    };
    let changed = patched(dict(PLIST), &patch).expect("patched");
    assert_eq!(
        changed.get("RunAtLoad").and_then(Value::as_boolean),
        Some(false)
    );
    let all = changed
        .get("ProgramArguments")
        .and_then(Value::as_array)
        .expect("array");
    assert_eq!(all.len(), 2);
    assert_eq!(
        all[0].as_string(),
        Some("/usr/local/bin/app"),
        "the program stays when only the arguments change"
    );
    assert_eq!(
        changed.get("StandardOutPath").and_then(Value::as_string),
        Some("/var/log/app.log")
    );
    assert!(changed.get("KeepAlive").is_some());
    assert_eq!(
        changed
            .get("ThrottleInterval")
            .and_then(Value::as_unsigned_integer),
        Some(7)
    );
}
