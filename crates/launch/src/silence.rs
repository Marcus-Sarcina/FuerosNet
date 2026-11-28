//! **Why a launched machine's node is not answering** [author,
//! 2026-11-02].
//!
//! ## The defect this is written against
//!
//! Two nodes were launched from a phone and neither served. What the
//! client said was *"the surface at 104.248.71.30:7449 did not answer
//! within eight minutes; the machine is running and can be enrolled by
//! hand or destroyed"* — which was true, named no cause, and offered a
//! hand enrolment that cannot work when there is no node to enrol. The
//! operator was left with a rented machine, no node, and nothing to read.
//!
//! **The cause was two levels away from anything the client said.**
//! `cloud-init` had failed at `podman pull`, because the registry's token
//! endpoint was behind a challenge no container engine can pass, so no
//! container was ever created. Finding that took an ssh session, and an
//! expired root password was blocking even that — **so for the operator
//! this path exists for, whose only window is the app, it was not findable
//! at all.**
//!
//! ## What a client can honestly establish, and what it cannot
//!
//! It cannot read the machine's log: that wants a shell, and the app has
//! none. What it *can* do is open two sockets and look at a clock, which
//! is enough to separate the cases that call for different actions:
//!
//! | ssh | surface | after the window | what it means |
//! |---|---|---|---|
//! | no | no | no | still coming: a first boot installs an engine and pulls the image |
//! | no | no | yes | the machine is not answering at all — the provider's, not ours |
//! | yes | no | — | **the machine is up and its node did not start** |
//! | — | yes | — | it is serving; there was no silence |
//!
//! **The third row is the one that was silent**, and it is the one with a
//! short list of causes. So this says them, in the order they happen, and
//! says the one place the truth is — which the operator can reach, because
//! the key for it is derived from their own seed and their client already
//! shows it (`light-client-requirements.md` §10).
//!
//! **It names what is likely and does not claim to know.** A client that
//! said "the image could not be pulled" would be asserting something it
//! did not look at. What it knows is that the node did not start and what
//! the three reasons are; which one it was is on the machine.
//!
//! ## And then the client could look [author, 2026-11-28]
//!
//! Every client that holds the seed now opens the machine's ssh itself
//! (`rhtn_reach`), so the one place the truth is has become a place it can
//! read. The machine keeps one line saying how its first boot stands
//! (`packaging/first-boot.sh`, [`crate::BOOT_STATUS`]), the client reads
//! it ([`BOOT_STATUS_COMMAND`]), and [`boot`] turns it into what its
//! person is told: what the machine is doing while it is still coming,
//! and, where a step failed for good, **which step and what it said**,
//! with trying again ([`BOOT_RETRY_COMMAND`]) or destroying the machine
//! as the two things to do about it. Nobody is handed a command.

/// What the client reached at the machine, and how long it waited.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Probed {
    /// Whether the machine's ssh port answered.
    pub ssh: bool,
    /// Whether the node's administration surface answered.
    pub surface: bool,
    /// How long the client has been waiting, in seconds.
    pub waited_secs: u64,
    /// Whether the window the client was willing to wait has run out.
    pub gave_up: bool,
}

/// **How long a first boot may reasonably take** before the client stops
/// calling it progress: an engine installed from the distribution's
/// mirrors and an image of some hundreds of megabytes pulled.
///
/// A number for the words rather than for a decision — the waiting is the
/// caller's, and this is what the caller says it is waiting for.
pub const FIRST_BOOT_SECS: u64 = 240;

/// What the silence was.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Silence {
    /// Nothing is wrong yet: too early to say.
    StillComing,
    /// The machine itself is not answering.
    MachineSilent,
    /// **The machine is up and its node did not start.**
    NodeDidNotStart,
    /// There was no silence.
    Serving,
}

/// **The command that prints a machine's first-boot record**, run over
/// its ssh by the operator's client.
pub const BOOT_STATUS_COMMAND: &str = "cat /var/lib/rhtn-boot/status";

/// **The command that runs a machine's first boot again**, for the image
/// its first run named: what a client asks for when its person says to
/// try again. **Started and left**: a boot takes minutes, and the client
/// reads its record as it did the first time rather than holding a
/// session open for it.
pub const BOOT_RETRY_COMMAND: &str =
    "nohup /usr/local/bin/rhtn-first-boot > /dev/null 2>&1 < /dev/null &";

/// The step of a first boot that failed for good.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Step {
    /// The container engine could not be installed.
    Engine,
    /// The node's image could not be downloaded.
    Pull,
    /// The engine would not start the node.
    Start,
    /// The node started and exited, which is a node refusing its
    /// configuration.
    Exited,
}

/// **How a machine's first boot stands**, as its own record says
/// (`packaging/first-boot.sh`).
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Boot {
    /// The container engine is being installed.
    Installing,
    /// The node's image is being downloaded.
    Pulling,
    /// The node is being started.
    Starting,
    /// The node was started and stayed up.
    Started,
    /// A step failed after every attempt, and the last line it printed.
    Failed {
        /// Which step.
        step: Step,
        /// What it said, as the machine recorded it.
        line: String,
    },
}

impl Boot {
    /// Whether the boot has failed for good: nothing further is coming
    /// unless it is run again.
    #[must_use]
    pub fn failed(&self) -> bool {
        matches!(self, Boot::Failed { .. })
    }
}

/// **Read a machine's first-boot record.** Nothing where it is not one: a
/// machine launched before the record existed prints an error, and what
/// that says is nothing about its boot.
///
/// **The line it carries is the machine's and is shown as text**: held to
/// what prints and to a length, since a machine is a party a seized node
/// could speak for.
#[must_use]
pub fn boot(record: &str) -> Option<Boot> {
    let line = record.lines().next()?.trim();
    Some(match line {
        "installing-engine" => Boot::Installing,
        "pulling-image" => Boot::Pulling,
        "starting-node" => Boot::Starting,
        "started" => Boot::Started,
        _ => {
            let rest = line.strip_prefix("failed:")?;
            let (step, said) = rest.split_once(' ').unwrap_or((rest, ""));
            let step = match step {
                "engine" => Step::Engine,
                "pull" => Step::Pull,
                "start" => Step::Start,
                "exited" => Step::Exited,
                _ => return None,
            };
            Boot::Failed {
                step,
                line: said
                    .chars()
                    .filter(|c| !c.is_control())
                    .take(200)
                    .collect::<String>()
                    .trim()
                    .to_string(),
            }
        }
    })
}

/// **What to tell the operator of a machine whose first-boot record was
/// read**: one line while it is still coming, and where it failed for
/// good, which step, what it said, and the two things to do about it.
#[must_use]
pub fn said_of_boot(b: &Boot, host: &str, provider: &str, id: &str) -> Vec<String> {
    let host = host.rsplit_once(':').map_or(host, |(h, _)| h);
    match b {
        Boot::Installing => vec![format!(
            "waiting for {host}: it is installing its container engine"
        )],
        Boot::Pulling => vec![format!("waiting for {host}: it is downloading the node")],
        Boot::Starting | Boot::Started => {
            vec![format!("waiting for {host}: its node is starting")]
        }
        Boot::Failed { step, line } => {
            let what = match step {
                Step::Engine => "its container engine could not be installed",
                Step::Pull => "the node could not be downloaded",
                Step::Start => "the node could not be started",
                Step::Exited => "the node started and stopped",
            };
            let said = if line.is_empty() {
                String::new()
            } else {
                format!(": {line}")
            };
            vec![
                format!("The node on {host} is not running: {what}{said}."),
                format!(
                    "Nothing is enrolled. Try again, or destroy machine {id} at {provider} \
                     and launch another."
                ),
            ]
        }
    }
}

/// The label an instance whose first boot failed is remembered under.
#[must_use]
pub fn label_of_boot(b: &Boot) -> &'static str {
    match b {
        Boot::Failed { .. } => "launched, its node did not start",
        _ => "launching",
    }
}

/// Read the probe.
pub fn why(p: &Probed) -> Silence {
    if p.surface {
        return Silence::Serving;
    }
    if p.ssh {
        // **ssh answering settles it, whatever the clock says**: the
        // machine has booted and is running sshd, so what is missing is
        // the node and not the machine. Saying so early is the whole
        // point — the operator stops waiting for something that is not
        // coming.
        return Silence::NodeDidNotStart;
    }
    if p.gave_up {
        Silence::MachineSilent
    } else {
        Silence::StillComing
    }
}

/// **What to tell the operator**, as lines.
///
/// `host` is the machine's address and `id` the provider's own id for it,
/// because every one of these ends in something they may want to do to
/// that machine.
pub fn said(p: &Probed, host: &str, provider: &str, id: &str) -> Vec<String> {
    match why(p) {
        Silence::Serving => vec![format!("{host} is serving")],
        Silence::StillComing => vec![format!(
            "waiting for {host}: a first boot installs a container engine and pulls the \
             node's image, which takes a few minutes"
        )],
        Silence::MachineSilent => vec![
            format!(
                "{host} is not answering at all after {}s — neither its node nor its ssh port.",
                p.waited_secs
            ),
            format!(
                "That is the machine rather than the node: it may still be starting, or \
                 {provider} may have given it an address it is not reachable at. Machine {id} \
                 is running and is yours to destroy."
            ),
        ],
        Silence::NodeDidNotStart => vec![
            format!(
                "{host} answers ssh and its node has not opened a surface in {}s, so the \
                 machine is up and the node did not start.",
                p.waited_secs
            ),
            "Three things stop it, in the order they happen: the image could not be pulled; \
             the configuration was refused; the container started and exited."
                .into(),
            // **where the machine kept a record of its first boot, the
            // client has read it and says that instead** ([`said_of_boot`]);
            // this is what is said of a machine that kept none
            "This machine kept no record of which it was.".into(),
            format!(
                "Nothing is enrolled, so there is nothing to undo here. Machine {id} at \
                 {provider} is running and is yours to destroy."
            ),
        ],
    }
}

/// **The label the instance is remembered under**, so the list says what
/// is wrong afterwards and not only while the operator is watching.
pub fn label(p: &Probed) -> &'static str {
    match why(p) {
        Silence::Serving => "serving",
        Silence::StillComing => "launching",
        Silence::MachineSilent => "launched, not answering",
        Silence::NodeDidNotStart => "launched, its node did not start",
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn probed(ssh: bool, surface: bool, waited_secs: u64, gave_up: bool) -> Probed {
        Probed {
            ssh,
            surface,
            waited_secs,
            gave_up,
        }
    }

    // acceptance: PRD-23
    #[test]
    fn a_machine_that_answers_ssh_without_a_node_is_said_to_be_exactly_that() {
        let p = probed(true, false, 300, true);
        assert_eq!(why(&p), Silence::NodeDidNotStart);
        let lines = said(&p, "203.0.113.9:7449", "digitalocean", "123");
        let whole = lines.join("\n");
        // it says what is up and what is not
        assert!(whole.contains("answers ssh"), "{whole}");
        assert!(whole.contains("the node did not start"), "{whole}");
        // **the three causes, in the order they happen**, since which one
        // it was is not this client's to know
        assert!(whole.contains("could not be pulled"), "{whole}");
        assert!(whole.contains("configuration was refused"), "{whole}");
        assert!(whole.contains("started and exited"), "{whole}");
        // **nobody is handed a command** [author, 2026-11-28]: a machine
        // that kept a record has it read ([`said_of_boot`]), and one that
        // kept none is said to have kept none
        assert!(!whole.contains("ssh root@"), "{whole}");
        assert!(!whole.contains("podman"), "{whole}");
        assert!(whole.contains("kept no record"), "{whole}");
        // the machine is named, since every one of these ends in a choice
        // about that machine
        assert!(
            whole.contains("123") && whole.contains("digitalocean"),
            "{whole}"
        );
        assert_eq!(label(&p), "launched, its node did not start");
    }

    // acceptance: PRD-23
    #[test]
    fn ssh_answering_settles_it_whatever_the_clock_says() {
        // **the operator stops waiting for something not coming**: the
        // machine has booted and runs sshd, so the engine and the pull
        // have had their chance whether the window elapsed or not
        for waited in [30, 120, FIRST_BOOT_SECS, 900] {
            for gave_up in [false, true] {
                assert_eq!(
                    why(&probed(true, false, waited, gave_up)),
                    Silence::NodeDidNotStart,
                    "waited {waited}, gave_up {gave_up}"
                );
            }
        }
    }

    // acceptance: PRD-23
    #[test]
    fn a_machine_still_coming_is_not_a_machine_that_failed() {
        let early = probed(false, false, 45, false);
        assert_eq!(why(&early), Silence::StillComing);
        let whole = said(&early, "203.0.113.9:7449", "digitalocean", "123").join("\n");
        // what it is waiting for, so a wait is not a blank screen
        assert!(whole.contains("installs a container engine"), "{whole}");
        assert!(whole.contains("pulls"), "{whole}");
        // nothing is called a failure yet
        assert!(!whole.to_lowercase().contains("did not start"), "{whole}");
        assert_eq!(label(&early), "launching");

        // and once the window is out with nothing answering at all, it is
        // the machine and not the node
        let out = probed(false, false, 600, true);
        assert_eq!(why(&out), Silence::MachineSilent);
        let whole = said(&out, "203.0.113.9:7449", "digitalocean", "123").join("\n");
        assert!(whole.contains("not answering at all"), "{whole}");
        assert!(
            whole.contains("the machine rather than the node"),
            "{whole}"
        );
        assert_eq!(label(&out), "launched, not answering");
    }

    // acceptance: PRD-23
    // functional: OPS-036
    #[test]
    fn a_first_boot_record_is_read_and_a_failure_is_said_with_its_step_and_its_line() {
        assert_eq!(boot("installing-engine\n"), Some(Boot::Installing));
        assert_eq!(boot("pulling-image"), Some(Boot::Pulling));
        assert_eq!(boot("starting-node\n"), Some(Boot::Starting));
        assert_eq!(boot("started\n"), Some(Boot::Started));
        // what is not a record says nothing of the boot: a machine
        // launched before one was kept, or a step this client has no
        // word for
        for not in [
            "",
            "cat: /var/lib/rhtn-boot/status: No such file or directory",
            "failed:other x",
            "failed",
        ] {
            assert_eq!(boot(not), None, "{not:?}");
        }
        let failed = boot("failed:pull Error: initializing source: 403 (Forbidden)\n").unwrap();
        assert_eq!(
            failed,
            Boot::Failed {
                step: Step::Pull,
                line: "Error: initializing source: 403 (Forbidden)".into()
            }
        );
        assert!(failed.failed() && !Boot::Pulling.failed());
        let whole = said_of_boot(&failed, "203.0.113.9:7449", "digitalocean", "123").join("\n");
        // which step, in a person's words, and what the machine said
        assert!(
            whole.contains("The node on 203.0.113.9 is not running: the node could not be downloaded: Error: initializing source: 403 (Forbidden)."),
            "{whole}"
        );
        // the two things to do about it, and no command to type
        assert!(
            whole.contains("Try again, or destroy machine 123 at digitalocean"),
            "{whole}"
        );
        assert!(
            !whole.contains("ssh ") && !whole.contains("podman"),
            "{whole}"
        );
        assert_eq!(label_of_boot(&failed), "launched, its node did not start");

        // a step with nothing to say still names the step
        let quiet = boot("failed:exited").unwrap();
        let whole = said_of_boot(&quiet, "203.0.113.9", "hetzner", "9").join("\n");
        assert!(whole.contains("the node started and stopped."), "{whole}");

        // **a line is shown as text and held to a length**: control
        // characters dropped, 200 characters kept
        let long = format!("failed:start \u{1b}[31m{}", "x".repeat(400));
        let Some(Boot::Failed { line, .. }) = boot(&long) else {
            panic!("a failure")
        };
        assert!(
            !line.contains('\u{1b}') && line.chars().count() == 200,
            "{line}"
        );

        // while it is still coming, what it is doing, and nothing called
        // a failure
        for (b, doing) in [
            (Boot::Installing, "installing its container engine"),
            (Boot::Pulling, "downloading the node"),
            (Boot::Starting, "its node is starting"),
            (Boot::Started, "its node is starting"),
        ] {
            let whole = said_of_boot(&b, "203.0.113.9", "digitalocean", "123").join("\n");
            assert!(whole.contains(doing), "{whole}");
            assert!(!whole.contains("not running"), "{whole}");
            assert_eq!(label_of_boot(&b), "launching");
        }
        // the commands a client runs name the record and the program the
        // launch installed
        assert_eq!(BOOT_STATUS_COMMAND, format!("cat {}", crate::BOOT_STATUS));
        assert!(
            BOOT_RETRY_COMMAND.starts_with(&format!("nohup {} ", crate::FIRST_BOOT_PATH))
                && BOOT_RETRY_COMMAND.ends_with('&'),
            "{BOOT_RETRY_COMMAND}"
        );
    }

    // acceptance: PRD-23
    #[test]
    fn a_surface_that_answers_is_no_silence_at_all() {
        for ssh in [false, true] {
            for gave_up in [false, true] {
                let p = probed(ssh, true, 90, gave_up);
                assert_eq!(why(&p), Silence::Serving);
                assert_eq!(label(&p), "serving");
            }
        }
    }
}
