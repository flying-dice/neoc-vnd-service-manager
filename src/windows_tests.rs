//! Unit tests of `windows.rs`, kept out of it so that coverage measures the module, not its tests.

use super::*;

#[test]
fn a_name_is_escaped_for_a_wql_string() {
    assert_eq!(wql_literal("Spooler"), "Spooler");
    assert_eq!(wql_literal("Bob's [Service]"), "Bob\\'s [Service]");
    assert_eq!(
        wql_literal("a\\b' OR Name LIKE '%"),
        "a\\\\b\\' OR Name LIKE \\'%"
    );
}

#[test]
fn the_scripts_stop_at_an_error_and_choose_one_exact_service() {
    for script in [LIST, GET, RESTART] {
        assert!(
            script.starts_with("$ErrorActionPreference = 'Stop';"),
            "{script}"
        );
    }
    assert!(GET.contains("Where-Object { $_.Name -eq $env:NEOC_SERVICE }"));
    assert!(RESTART.contains("-InputObject $s") && !RESTART.contains("-Name"));
}

#[cfg(unix)]
#[test]
fn a_failed_query_is_an_error_and_not_an_empty_answer() {
    // `false` stands for a powershell that answers with a failure and nothing else
    let windows = Windows {
        powershell: PathBuf::from("false"),
        sc: PathBuf::from("false"),
    };
    assert!(matches!(
        windows.get("Bob's Service"),
        Err(Error::Failed { .. })
    ));
    assert!(matches!(windows.list(), Err(Error::Failed { .. })));
}

#[test]
fn one_service_and_several_are_both_read() {
    let one = r#"{"Name":"Spooler","Description":"Prints","State":"Running","StartMode":"Auto","PathName":"C:\\Windows\\spoolsv.exe","StartName":"LocalSystem","ExitCode":0}"#;
    let services = parse_cim(one).expect("one");
    assert_eq!(services.len(), 1);
    assert_eq!(services[0].state, State::Running);
    assert_eq!(services[0].autostart, Some(true));
    assert_eq!(
        services[0].command_line.as_deref(),
        Some("C:\\Windows\\spoolsv.exe")
    );
    let many = format!(
        "[{one},{{\"Name\":\"Bits\",\"State\":\"Stopped\",\"StartMode\":\"Disabled\",\"ExitCode\":1067}}]"
    );
    let services = parse_cim(&many).expect("many");
    assert_eq!(services[1].state, State::Failed);
    assert_eq!(services[1].autostart, Some(false));
    assert_eq!(services[1].state_detail.as_deref(), Some("exit code 1067"));
    assert!(parse_cim("").expect("none").is_empty());
}
