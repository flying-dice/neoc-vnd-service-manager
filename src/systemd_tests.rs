//! Unit tests of `systemd.rs`, kept out of it so that coverage measures the module, not its tests.

use super::*;

const SHOW: &str = "Id=ssh.service\nDescription=OpenBSD Secure Shell server\nLoadState=loaded\nActiveState=active\nSubState=running\nUnitFileState=enabled\nFragmentPath=/usr/lib/systemd/system/ssh.service\nWorkingDirectory=\nEnvironment=\nRestart=on-failure\nRestartUSec=5s\nUser=\nExecStart={ path=/usr/sbin/sshd ; argv[]=/usr/sbin/sshd -D -e ; ignore_errors=no ; start_time=[n/a] ; stop_time=[n/a] ; pid=0 ; code=(null) ; status=0/0 }\nResult=success\n\nId=ghost.service\nLoadState=not-found\nActiveState=inactive\n\nId=job.service\nDescription=A job\nLoadState=loaded\nActiveState=failed\nSubState=failed\nUnitFileState=static\nRestart=no\nRestartUSec=1min 30s\nEnvironment=\"A=1 2\" B=3\nResult=exit-code\n";

#[test]
fn a_service_is_read_from_what_systemctl_shows() {
    let services: Vec<Service> = parse_show(SHOW)
        .iter()
        .filter_map(service_from_show)
        .collect();
    assert_eq!(
        services.len(),
        2,
        "a unit that is not found is not a service"
    );
    let ssh = &services[0];
    assert_eq!(ssh.label, "ssh");
    assert_eq!(ssh.state, State::Running);
    assert_eq!(ssh.autostart, Some(true));
    assert_eq!(ssh.program.as_deref(), Some("/usr/sbin/sshd"));
    assert_eq!(
        ssh.args.as_deref(),
        Some(&["-D".to_owned(), "-e".to_owned()][..])
    );
    assert_eq!(ssh.restart, Some(Restart::OnFailure));
    assert_eq!(ssh.restart_delay_secs, Some(5));
    assert_eq!(ssh.working_directory, None);
    let job = &services[1];
    assert_eq!(job.state, State::Failed);
    assert_eq!(job.state_detail.as_deref(), Some("exit-code"));
    assert_eq!(job.autostart, None, "a static unit has nothing to enable");
    assert_eq!(job.restart, Some(Restart::Never));
    assert_eq!(job.restart_delay_secs, Some(90));
    let env = job.environment.as_ref().expect("variables");
    assert_eq!(env.get("A").map(String::as_str), Some("1 2"));
    assert_eq!(env.get("B").map(String::as_str), Some("3"));
}

#[test]
fn unit_names_skip_templates_and_the_bullet() {
    let files = "ssh.service enabled enabled\ngetty@.service enabled enabled\nbackup@home.service disabled enabled\ncron.timer enabled enabled\n";
    assert_eq!(unit_names(files), ["ssh", "backup@home"]);
    let units = "● failed.service loaded failed failed A failed one\n  ok.service loaded active running Fine\n";
    assert_eq!(unit_names(units), ["failed", "ok"]);
}

#[test]
fn a_drop_in_is_rendered_quoted_and_read_back() {
    let dropin = DropIn {
        description: Some("Does 100% of it".to_owned()),
        program: Some("/opt/app/run".to_owned()),
        args: Some(vec!["--name".to_owned(), "a \"b\" $HOME".to_owned()]),
        working_directory: Some("/opt/app".to_owned()),
        environment: Some(BTreeMap::from([("K".to_owned(), "v 50%".to_owned())])),
        restart: Some(Restart::Always),
        restart_delay_secs: Some(3),
    };
    let text = dropin.render();
    assert!(text.contains("Description=Does 100%% of it\n"));
    assert!(
        text.contains("ExecStart=\nExecStart=\"/opt/app/run\" \"--name\" \"a \\\"b\\\" $$HOME\"\n")
    );
    assert!(text.contains("Environment=\nEnvironment=\"K=v 50%%\"\n"));
    assert!(text.contains("Restart=always\nRestartSec=3\n"));
    assert_eq!(DropIn::parse(&text), Some(dropin));
    assert_eq!(
        DropIn::parse("[Service]\nRestart=no\n"),
        None,
        "a file that is not ours is not read as ours"
    );
}

#[test]
fn durations_are_whole_seconds() {
    assert_eq!(seconds("100ms"), Some(1));
    assert_eq!(seconds("1min 30s"), Some(90));
    assert_eq!(seconds("0"), Some(0));
    assert_eq!(seconds("infinity"), None);
}
