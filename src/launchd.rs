//! launchd (macOS): LaunchDaemons at the system level, the user's LaunchAgents at the user level.
//!
//! Each level has a launchd *domain* (`system`, or `gui/<uid>` for the user) and the directories whose property lists
//! define the jobs that load into it. Discovery reads those directories (the definitions) and asks the domain itself
//! (`launchctl print <domain>`) which jobs are loaded and running, including loaded jobs that have no property list;
//! when the domain cannot be asked the state is `unknown`, never a guess. Registering, removing, starting and stopping
//! go through the `service-manager` crate. A change rewrites only the keys it is about in the property list (staged
//! beside it and moved over it whole, with its mode and owner kept), and applies when the service is next loaded, which is what `restart` does.

use std::collections::BTreeMap;
use std::io::Write;
use std::path::{Path, PathBuf};

use plist::{Dictionary, Value};
use svc::ServiceManagerKind;

use super::backend::{Backend, checked, crate_install, crate_uninstall, io_error, run, said};
use crate::api::{Capabilities, Error, Level, Patch, Restart, Service, Spec, State};

/// Label to (process id, last exit status) of the jobs a domain has loaded.
type Loaded = BTreeMap<String, (Option<u32>, i32)>;

pub(super) struct Launchd {
    level: Level,
    /// Where this module writes the property lists it registers.
    dir: PathBuf,
    /// Every directory whose property lists define jobs of the domain (the first one that has a label wins).
    dirs: Vec<PathBuf>,
    /// `system`, or `gui/<uid>`.
    domain: String,
    launchctl: PathBuf,
}

impl Launchd {
    pub(super) fn native(level: Level) -> Result<Self, Error> {
        let (dir, dirs, domain) = match level {
            Level::System => (
                PathBuf::from("/Library/LaunchDaemons"),
                vec![
                    PathBuf::from("/Library/LaunchDaemons"),
                    PathBuf::from("/System/Library/LaunchDaemons"),
                ],
                "system".to_owned(),
            ),
            Level::User => {
                let home = std::env::var_os("HOME")
                    .filter(|h| !h.is_empty())
                    .ok_or_else(|| Error::Unavailable {
                        reason: "the user level needs HOME to find the LaunchAgents".to_owned(),
                    })?;
                let own = PathBuf::from(home).join("Library/LaunchAgents");
                let uid = checked("find the user", None, run(Path::new("id"), &["-u"])?)?;
                let uid = String::from_utf8_lossy(&uid.stdout).trim().to_owned();
                (
                    own.clone(),
                    vec![
                        own,
                        PathBuf::from("/Library/LaunchAgents"),
                        PathBuf::from("/System/Library/LaunchAgents"),
                    ],
                    format!("gui/{uid}"),
                )
            }
        };
        Ok(Self {
            level,
            dir,
            dirs,
            domain,
            launchctl: PathBuf::from("launchctl"),
        })
    }

    /// The jobs the domain has loaded, or `None` when it cannot be asked (no right to, an older `launchctl`).
    fn loaded(&self) -> Result<Option<Loaded>, Error> {
        let output = run(&self.launchctl, &["print", &self.domain])?;
        if !output.status.success() {
            return Ok(None);
        }
        Ok(Some(parse_print(&String::from_utf8_lossy(&output.stdout))))
    }

    /// Whether launchd keeps an override that disables (`Some(true)`) or enables (`Some(false)`) the job, as
    /// `launchctl enable` and `disable` leave it; `None` when it keeps none.
    fn disabled_override(&self, label: &str) -> Result<Option<bool>, Error> {
        let output = run(&self.launchctl, &["print-disabled", &self.domain])?;
        let output = checked("read what is disabled", None, output)?;
        Ok(parse_print_disabled(
            &String::from_utf8_lossy(&output.stdout),
            label,
        ))
    }

    fn definitions(&self) -> Result<Vec<(PathBuf, Dictionary)>, Error> {
        let mut found: Vec<(PathBuf, Dictionary)> = Vec::new();
        for dir in &self.dirs {
            let entries = match std::fs::read_dir(dir) {
                Ok(entries) => entries,
                Err(e) if e.kind() == std::io::ErrorKind::NotFound => continue,
                Err(e) => return Err(io_error("list services", &e)),
            };
            let mut paths: Vec<PathBuf> = entries.flatten().map(|e| e.path()).collect();
            paths.sort();
            for path in paths {
                if path.extension().and_then(|e| e.to_str()) != Some("plist") {
                    continue;
                }
                // a property list that cannot be read (binary of another kind, damaged) is left out, not fatal
                if let Ok(Value::Dictionary(dict)) = Value::from_file(&path)
                    && let Some(label) = dict.get("Label").and_then(Value::as_string)
                    && !found
                        .iter()
                        .any(|(_, d)| d.get("Label").and_then(Value::as_string) == Some(label))
                {
                    found.push((path, dict));
                }
            }
        }
        Ok(found)
    }

    fn definition(&self, label: &str) -> Result<Option<(PathBuf, Dictionary)>, Error> {
        Ok(self
            .definitions()?
            .into_iter()
            .find(|(_, d)| d.get("Label").and_then(Value::as_string) == Some(label)))
    }

    /// A job the domain has loaded that no property list in the directories defines.
    fn loaded_only(label: &str, loaded: Option<&Loaded>) -> Option<Service> {
        let (pid, status) = loaded?.get(label)?;
        Some(Service {
            label: label.to_owned(),
            description: None,
            state: if pid.is_some() {
                State::Running
            } else {
                State::Stopped
            },
            state_detail: exit_detail(*pid, *status),
            autostart: None,
            program: None,
            args: None,
            command_line: None,
            working_directory: None,
            environment: None,
            restart: None,
            restart_delay_secs: None,
            user: None,
            path: None,
        })
    }
}

fn exit_detail(pid: Option<u32>, status: i32) -> Option<String> {
    if pid.is_none() && status != 0 {
        Some(format!("last exit status {status}"))
    } else {
        None
    }
}

/// The `services = { ... }` block of `launchctl print <domain>`: one `pid status label` line a job (`-` for no pid).
fn parse_print(text: &str) -> Loaded {
    let mut jobs = Loaded::new();
    let mut inside = false;
    for line in text.lines() {
        let line = line.trim();
        if !inside {
            inside = line == "services = {";
            continue;
        }
        if line == "}" {
            break;
        }
        let mut cols = line.split_whitespace();
        let (Some(pid), Some(status)) = (cols.next(), cols.next()) else {
            continue;
        };
        let label = cols.collect::<Vec<_>>().join(" ");
        if label.is_empty() {
            continue;
        }
        jobs.insert(label, (pid.parse().ok(), status.parse().unwrap_or(0)));
    }
    jobs
}

fn service_from(
    path: &std::path::Path,
    dict: &Dictionary,
    loaded: Option<&Loaded>,
) -> Option<Service> {
    let label = dict.get("Label")?.as_string()?.to_owned();
    let arguments: Vec<String> = dict
        .get("ProgramArguments")
        .and_then(Value::as_array)
        .map(|a| {
            a.iter()
                .filter_map(|v| v.as_string().map(str::to_owned))
                .collect()
        })
        .unwrap_or_default();
    let program = dict
        .get("Program")
        .and_then(Value::as_string)
        .map(str::to_owned)
        .or_else(|| arguments.first().cloned());
    let args = if arguments.is_empty() {
        None
    } else {
        Some(arguments[1..].to_vec())
    };
    let (state, detail) = match loaded {
        // the domain could not be asked: what is known is the definition, not whether it runs
        None => (State::Unknown, None),
        Some(jobs) => match jobs.get(&label) {
            Some((pid, status)) => (
                if pid.is_some() {
                    State::Running
                } else {
                    State::Stopped
                },
                exit_detail(*pid, *status),
            ),
            None => (State::Stopped, None),
        },
    };
    let restart = match dict.get("KeepAlive") {
        Some(Value::Boolean(true)) => Some(Restart::Always),
        Some(Value::Boolean(false)) | None => Some(Restart::Never),
        Some(Value::Dictionary(d))
            if d.get("SuccessfulExit").and_then(Value::as_boolean) == Some(false) =>
        {
            Some(Restart::OnFailure)
        }
        Some(_) => None,
    };
    Some(Service {
        label,
        description: None,
        state,
        state_detail: detail,
        autostart: Some(
            dict.get("RunAtLoad")
                .and_then(Value::as_boolean)
                .unwrap_or(false),
        ),
        program,
        args,
        command_line: None,
        working_directory: dict
            .get("WorkingDirectory")
            .and_then(Value::as_string)
            .map(str::to_owned),
        environment: dict
            .get("EnvironmentVariables")
            .and_then(Value::as_dictionary)
            .map(|d| {
                d.iter()
                    .filter_map(|(k, v)| v.as_string().map(|v| (k.clone(), v.to_owned())))
                    .collect()
            }),
        restart,
        restart_delay_secs: dict
            .get("ThrottleInterval")
            .and_then(Value::as_unsigned_integer)
            .and_then(|n| u32::try_from(n).ok()),
        user: dict
            .get("UserName")
            .and_then(Value::as_string)
            .map(str::to_owned),
        path: Some(path.display().to_string()),
    })
}

/// The dictionary with the patch's keys changed and every other key as it was.
fn patched(mut dict: Dictionary, patch: &Patch) -> Result<Dictionary, Error> {
    if let Some(v) = patch.autostart {
        dict.insert("RunAtLoad".to_owned(), Value::Boolean(v));
    }
    if patch.program.is_some() || patch.args.is_some() {
        // `Program` is the executable when it is there and `ProgramArguments[0]` is then only argv[0] (the name the
        // program is told it has); without `Program` the first of `ProgramArguments` is the executable. Both keep
        // their own meaning.
        let current: Vec<String> = dict
            .get("ProgramArguments")
            .and_then(Value::as_array)
            .map(|a| {
                a.iter()
                    .filter_map(|v| v.as_string().map(str::to_owned))
                    .collect()
            })
            .unwrap_or_default();
        let separate = dict
            .get("Program")
            .and_then(Value::as_string)
            .map(str::to_owned);
        let no_program = || Error::InvalidInput {
            reason: "the service has no program: give `program` too".to_owned(),
        };
        let all = if let Some(separate) = separate {
            if let Some(program) = &patch.program {
                dict.insert("Program".to_owned(), Value::String(program.clone()));
            }
            patch.args.as_ref().map(|args| {
                let argv0 = current.first().cloned().unwrap_or(separate);
                std::iter::once(argv0)
                    .chain(args.iter().cloned())
                    .collect::<Vec<_>>()
            })
        } else {
            let program = patch
                .program
                .clone()
                .or_else(|| current.first().cloned())
                .ok_or_else(no_program)?;
            let args = patch
                .args
                .clone()
                .unwrap_or_else(|| current.iter().skip(1).cloned().collect());
            Some(std::iter::once(program).chain(args).collect::<Vec<_>>())
        };
        if let Some(all) = all {
            dict.insert(
                "ProgramArguments".to_owned(),
                Value::Array(all.into_iter().map(Value::String).collect()),
            );
        }
    }
    if let Some(v) = &patch.working_directory {
        dict.insert("WorkingDirectory".to_owned(), Value::String(v.clone()));
    }
    if let Some(env) = &patch.environment {
        let mut vars = Dictionary::new();
        for (k, v) in env {
            vars.insert(k.clone(), Value::String(v.clone()));
        }
        dict.insert("EnvironmentVariables".to_owned(), Value::Dictionary(vars));
    }
    if let Some(restart) = patch.restart {
        let keep = match restart {
            Restart::Never => Value::Boolean(false),
            Restart::Always => Value::Boolean(true),
            Restart::OnFailure => {
                let mut d = Dictionary::new();
                d.insert("SuccessfulExit".to_owned(), Value::Boolean(false));
                Value::Dictionary(d)
            }
        };
        dict.insert("KeepAlive".to_owned(), keep);
    }
    if let Some(delay) = patch.restart_delay_secs {
        dict.insert(
            "ThrottleInterval".to_owned(),
            Value::Integer(i64::from(delay).into()),
        );
    }
    Ok(dict)
}

impl Backend for Launchd {
    fn capabilities(&self) -> Capabilities {
        let names = |list: &[&str]| list.iter().map(|s| (*s).to_owned()).collect::<Vec<_>>();
        Capabilities {
            kind: "launchd".to_owned(),
            level: self.level,
            install_options: names(&[
                "args",
                "working_directory",
                "environment",
                "autostart",
                "restart",
                "restart_delay_secs",
                "user",
            ]),
            configurable: names(&[
                "autostart",
                "program",
                "args",
                "working_directory",
                "environment",
                "restart",
                "restart_delay_secs",
            ]),
            reported: names(&[
                "state",
                "state_detail",
                "autostart",
                "program",
                "args",
                "working_directory",
                "environment",
                "restart",
                "restart_delay_secs",
                "user",
                "path",
            ]),
        }
    }

    fn probe(&self) -> Result<(), Error> {
        run(&self.launchctl, &["version"]).map(|_| ())
    }

    fn list(&self) -> Result<Vec<Service>, Error> {
        let loaded = self.loaded()?;
        let mut services: Vec<Service> = self
            .definitions()?
            .iter()
            .filter_map(|(path, dict)| service_from(path, dict, loaded.as_ref()))
            .collect();
        if let Some(jobs) = &loaded {
            for label in jobs.keys() {
                if !services.iter().any(|s| &s.label == label)
                    && let Some(job) = Self::loaded_only(label, loaded.as_ref())
                {
                    services.push(job);
                }
            }
        }
        Ok(services)
    }

    fn get(&self, label: &str) -> Result<Option<Service>, Error> {
        let loaded = self.loaded()?;
        Ok(match self.definition(label)? {
            Some((path, dict)) => service_from(&path, &dict, loaded.as_ref()),
            None => Self::loaded_only(label, loaded.as_ref()),
        })
    }

    fn install(&self, spec: &Spec) -> Result<(), Error> {
        crate_install(ServiceManagerKind::Launchd, self.level, spec)?;
        // launchd refuses to load a property list that anyone but its owner can write (`Bootstrap failed: 5`), and
        // the file is created with the caller's umask: set the mode it must have, and for a daemon the owner
        #[cfg(unix)]
        {
            let path = self.dir.join(format!("{}.plist", spec.label));
            {
                use std::os::unix::fs::PermissionsExt;
                std::fs::set_permissions(&path, std::fs::Permissions::from_mode(0o644))
                    .map_err(|e| io_error("set the mode of the property list", &e))?;
            }
            if self.level == Level::System {
                std::os::unix::fs::chown(&path, Some(0), Some(0))
                    .map_err(|e| io_error("set the owner of the property list", &e))?;
            }
        }
        Ok(())
    }

    fn uninstall(&self, label: &str) -> Result<(), Error> {
        let service = self.get(label)?.ok_or_else(|| Error::NotFound {
            label: label.to_owned(),
        })?;
        let own = service
            .path
            .as_deref()
            .is_some_and(|p| Path::new(p).parent() == Some(self.dir.as_path()));
        if !own {
            return Err(Error::Unsupported {
                option: None,
                reason: format!(
                    "{label:?} ({}) is not a property list in {}, where services are registered: it can be stopped, not removed",
                    service
                        .path
                        .as_deref()
                        .unwrap_or("loaded without a property list"),
                    self.dir.display()
                ),
            });
        }
        crate_uninstall(ServiceManagerKind::Launchd, self.level, label)
    }

    /// Load the job into its domain if it is not there (the property list is read now, so a change made since is
    /// applied) and make sure it runs. Whether the job starts at boot is not touched: a job that is disabled is
    /// enabled only for as long as it takes to load it, then disabled again as it was.
    fn start(&self, label: &str) -> Result<(), Error> {
        let (path, dict) = self.definition(label)?.ok_or_else(|| Error::NotFound {
            label: label.to_owned(),
        })?;
        let target = format!("{}/{label}", self.domain);
        let is_loaded =
            |loaded: Option<Loaded>| loaded.is_some_and(|jobs| jobs.contains_key(label));
        let load = || -> Result<(), Error> {
            let output = run(
                &self.launchctl,
                &["bootstrap", &self.domain, &path.display().to_string()],
            )?;
            // another caller may have loaded it between the question and the request
            if !output.status.success() && !is_loaded(self.loaded()?) {
                return Err(super::backend::classify(
                    "start",
                    Some(label),
                    &said(&output),
                ));
            }
            Ok(())
        };
        let run_job = || -> Result<(), Error> {
            for _ in 0..20 {
                if self
                    .loaded()?
                    .is_some_and(|jobs| jobs.get(label).is_some_and(|(pid, _)| pid.is_some()))
                {
                    return Ok(());
                }
                std::thread::sleep(std::time::Duration::from_millis(100));
            }
            // loaded and not running (it does not start at load): ask for it
            checked(
                "start",
                Some(label),
                run(&self.launchctl, &["kickstart", &target])?,
            )
            .map(|_| ())
        };
        if is_loaded(self.loaded()?) {
            return run_job();
        }
        // a property list registered without autostart says `Disabled`, which launchd refuses to load
        // (`Bootstrap failed: 5`); the override launchd keeps for the job, when there is one, says it instead
        let disabled = match self.disabled_override(label)? {
            Some(disabled) => disabled,
            None => dict
                .get("Disabled")
                .and_then(Value::as_boolean)
                .unwrap_or(false),
        };
        if !disabled {
            load()?;
            return run_job();
        }
        checked(
            "start",
            Some(label),
            run(&self.launchctl, &["enable", &target])?,
        )?;
        let started = load().and_then(|()| run_job());
        // back to how it was, whatever happened: the ask was to start the job, not to change what boot does
        let restored = checked(
            "start",
            Some(label),
            run(&self.launchctl, &["disable", &target])?,
        );
        started?;
        restored.map(|_| ())
    }

    /// Unload the job from its domain: its process ends and `KeepAlive` cannot bring it back (`launchctl stop` only
    /// ends the process, which a job that is to be kept alive replaces at once). A job that is not loaded is stopped.
    /// A job loaded without a property list is refused: it could not be loaded again.
    fn stop(&self, label: &str) -> Result<(), Error> {
        if self.definition(label)?.is_none() {
            // loaded without a property list: unloading it would remove a job that cannot be loaded again
            return match self.loaded()? {
                Some(jobs) if jobs.contains_key(label) => Err(Error::Unsupported {
                    option: None,
                    reason: format!(
                        "{label:?} is loaded without a property list: stopping it would unload it for good, so it can be restarted but not stopped"
                    ),
                }),
                _ => Err(Error::NotFound {
                    label: label.to_owned(),
                }),
            };
        }
        let target = format!("{}/{label}", self.domain);
        let output = run(&self.launchctl, &["bootout", &target])?;
        if output.status.success() {
            return Ok(());
        }
        let text = said(&output);
        let lower = text.to_lowercase();
        if lower.contains("no such process")
            || lower.contains("could not find")
            || lower.contains("not found")
        {
            return Ok(());
        }
        Err(super::backend::classify("stop", Some(label), &text))
    }

    fn restart(&self, label: &str) -> Result<(), Error> {
        if self.definition(label)?.is_none() {
            // loaded without a property list: once unloaded it could not be loaded again, so it is restarted where
            // it is, and a job that is not even loaded is not there
            return match self.loaded()? {
                Some(jobs) if jobs.contains_key(label) => {
                    let target = format!("{}/{label}", self.domain);
                    checked(
                        "restart",
                        Some(label),
                        run(&self.launchctl, &["kickstart", "-k", &target])?,
                    )
                    .map(|_| ())
                }
                _ => Err(Error::NotFound {
                    label: label.to_owned(),
                }),
            };
        }
        self.stop(label)?;
        self.start(label)
    }

    fn configure(&self, label: &str, patch: &Patch) -> Result<(), Error> {
        let (path, dict) = self.definition(label)?.ok_or_else(|| {
            // loaded without a property list, there is nothing to change
            Error::NotFound {
                label: label.to_owned(),
            }
        })?;
        if path.starts_with("/System") {
            return Err(Error::Unsupported {
                option: None,
                reason: format!(
                    "{label:?} ({}) is part of the system: its definition is not changed",
                    path.display()
                ),
            });
        }
        let dict = patched(dict, patch)?;
        let mut bytes = Vec::new();
        plist::to_writer_xml(&mut bytes, &Value::Dictionary(dict)).map_err(|e| Error::Failed {
            operation: "configure".to_owned(),
            reason: e.to_string(),
        })?;
        rewrite(&path, &bytes)
    }
}

/// Replace the contents of a property list and nothing else about it. The complete new file is staged beside the old
/// one, given the old one's mode, owner and group, and only then moved over it in one step: until that step the old
/// file is untouched, and a failure at any point leaves it byte for byte as it was. What cannot be given to the new
/// file (an owner this process may not hand out, an ACL or extended attributes) refuses the change before anything
/// is written.
fn rewrite(path: &Path, bytes: &[u8]) -> Result<(), Error> {
    replace(path, bytes, |staged, target| {
        staged.persist(target).map(|_| ()).map_err(|e| e.error)
    })
}

/// [`rewrite`] with the final step given, so a failure of it can be tried.
fn replace(
    path: &Path,
    bytes: &[u8],
    commit: impl FnOnce(tempfile::NamedTempFile, &Path) -> std::io::Result<()>,
) -> Result<(), Error> {
    let dir = path.parent().ok_or_else(|| Error::Other {
        reason: "a property list has a directory".to_owned(),
    })?;
    let original = std::fs::metadata(path).map_err(|e| io_error("configure", &e))?;
    refuse_extended_metadata(path)?;
    let mut staged = tempfile::NamedTempFile::new_in(dir).map_err(|e| io_error("configure", &e))?;
    staged
        .write_all(bytes)
        .map_err(|e| io_error("configure", &e))?;
    staged.flush().map_err(|e| io_error("configure", &e))?;
    #[cfg(unix)]
    {
        use std::os::unix::fs::MetadataExt;
        std::os::unix::fs::chown(staged.path(), Some(original.uid()), Some(original.gid()))
            .map_err(|e| Error::Unsupported {
                option: None,
                reason: format!(
                    "the owner of {} cannot be kept on a rewritten file ({e})",
                    path.display()
                ),
            })?;
    }
    staged
        .as_file()
        .set_permissions(original.permissions())
        .map_err(|e| io_error("configure", &e))?;
    staged
        .as_file()
        .sync_all()
        .map_err(|e| io_error("configure", &e))?;
    // the staged file is removed by its own drop when this fails: nothing is left beside the original
    commit(staged, path).map_err(|e| io_error("configure", &e))
}

/// What `launchctl print-disabled` says of a job: `"label" => disabled` (or `true`) and `"label" => enabled` (or
/// `false`), one per job that has an override.
fn parse_print_disabled(text: &str, label: &str) -> Option<bool> {
    let quoted = format!("\"{label}\"");
    text.lines().find_map(|line| {
        let (name, value) = line.split_once("=>")?;
        if name.trim() != quoted {
            return None;
        }
        match value.trim().trim_end_matches(';') {
            "disabled" | "true" => Some(true),
            "enabled" | "false" => Some(false),
            _ => None,
        }
    })
}

/// An ACL or an extended attribute lives beside the contents and a new file would not have it: say so, do not drop it.
#[cfg(target_os = "macos")]
fn refuse_extended_metadata(path: &Path) -> Result<(), Error> {
    let output = run(Path::new("ls"), &["-ldeO@", &path.display().to_string()])?;
    refuse_unless_plain(path, &output)
}

/// What `ls` said of a file, as a verdict: a listing that could not be made says nothing about the file, so it is
/// not read as the file having nothing.
#[cfg_attr(not(target_os = "macos"), allow(dead_code))]
fn refuse_unless_plain(path: &Path, output: &std::process::Output) -> Result<(), Error> {
    if !output.status.success() {
        return Err(Error::Failed {
            operation: "configure".to_owned(),
            reason: format!(
                "could not tell whether {} has an ACL or extended attributes ({}): it is not changed",
                path.display(),
                said(output)
            ),
        });
    }
    if has_extended_metadata(&String::from_utf8_lossy(&output.stdout)) {
        return Err(Error::Unsupported {
            option: None,
            reason: format!(
                "{} has an ACL or extended attributes that a rewritten file would lose: it is not changed",
                path.display()
            ),
        });
    }
    Ok(())
}

#[cfg(not(target_os = "macos"))]
fn refuse_extended_metadata(_path: &Path) -> Result<(), Error> {
    Ok(())
}

/// Whether `ls -ldeO@` printed anything after the file's own line: an ACL entry (` 0: user:...`) or an attribute
/// (a tab, its name and size). The `@` after the mode is a hint that there is something, not the evidence.
#[cfg_attr(not(target_os = "macos"), allow(dead_code))]
fn has_extended_metadata(listing: &str) -> bool {
    listing
        .lines()
        .filter(|line| !line.trim().is_empty())
        .count()
        > 1
}

#[cfg(all(test, not(feature = "module")))]
#[path = "launchd_tests.rs"]
mod tests;
