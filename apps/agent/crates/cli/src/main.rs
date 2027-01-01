mod client;
mod devices;
mod face;
mod install;
mod metrics;
mod release;
mod report;
mod service;
mod setup;
mod telemetry;
#[cfg(windows)]
mod unraised;
mod update;
mod why;

use std::error::Error;
use std::io::{IsTerminal, stdout};
use std::process::ExitCode;

use clap::{CommandFactory, Parser, Subcommand, ValueEnum};
use pocketop_core::protocol::{Permissions, Request};

use devices::Change;

type Result<T = ()> = std::result::Result<T, Box<dyn Error>>;

/// System monitor for this machine. Run it without arguments to open the terminal interface.
#[derive(Parser)]
#[command(version, args_conflicts_with_subcommands = true)]
struct Cli {
    /// Open this face instead of the one in the config file. `default` is the built-in one
    #[arg(long, value_name = "NAME")]
    face: Option<String>,
    #[command(subcommand)]
    command: Option<Command>,
}

#[derive(Subcommand)]
enum Command {
    /// Install the agent as a service of this machine, or upgrade it
    Install {
        /// Also install the helper that lets paired devices end processes and restart services
        #[arg(long)]
        helper: bool,
        /// Who may use the agent, by name or number, instead of whoever runs this. For scripts and
        /// root shells
        #[arg(long, value_name = "USER")]
        #[cfg_attr(windows, arg(hide = true))]
        owner: Option<String>,
    },
    /// Ask the questions of the first start again: containers, look, alerts and phone
    Setup {
        /// Only give the agent access to Docker, which amounts to full control of the machine. Does
        /// not ask
        #[arg(long)]
        docker: bool,
    },
    /// Remove the agent. Config and history stay
    Uninstall {
        /// Also delete config, history and paired devices. Asks first
        #[arg(long)]
        purge: bool,
    },
    /// Get the newest release, and install it the way this one is installed
    Update {
        /// Only say whether there is a newer one
        #[arg(long)]
        check: bool,
        /// Let the system do this every night, or stop that. Needs an administrator
        #[arg(long, value_name = "ON OR OFF", conflicts_with = "check")]
        automatic: Option<Switch>,
    },
    /// Start the agent
    Start,
    /// Stop the agent until the next start of the machine
    Stop,
    /// Show whether the agent runs, what it uses and what is missing
    Status {
        #[arg(long)]
        json: bool,
    },
    /// Say what is out of the ordinary now and which programs cause it, or what happened around a
    /// moment in the past
    Why {
        /// A moment in the past, such as 15:37, 15:37:12 or "2026-12-29 15:37"
        #[arg(long, value_name = "TIME")]
        at: Option<String>,
    },
    /// Write a file for a bug report, with status, config and log. Without names, addresses and
    /// passwords, and nothing is sent
    Report,
    /// Pair an Android device, or the page of `pocketop web` on another computer: asks how it
    /// connects and what it may do, and shows a code that works once, for five minutes
    Pair {
        /// Connect through Tailscale. Does not ask
        #[arg(long)]
        tailscale: bool,
        /// Connect through the local network. Does not ask
        #[arg(long)]
        lan: bool,
        /// Connect through the network of this interface, such as wg0. Can be named more than once,
        /// and together with the two above
        #[arg(long, value_name = "INTERFACE")]
        network: Vec<String>,
        /// Let the device end processes. Only an administrator can permit this
        #[arg(long)]
        allow_kill: bool,
        /// Let the device restart services. Only an administrator can permit this
        #[arg(long)]
        allow_services: bool,
        /// Let the device change alert rules, receivers and quiet hours. Only an administrator can
        /// permit this
        #[arg(long)]
        allow_alerts: bool,
        /// Let the device read the log of the system, which can hold passwords. Only an
        /// administrator can permit this
        #[arg(long, alias = "logs")]
        allow_logs: bool,
        /// Let the device change what is recorded and for how long, which can delete history. Only
        /// an administrator can permit this
        #[arg(long, alias = "settings")]
        allow_settings: bool,
        /// Let the device show this machine to your other devices, with at most its own rights, and
        /// remove them. Only an administrator can permit this
        #[arg(long)]
        allow_invite: bool,
        /// If access for devices is off in the config file, turn it on. Only an administrator can
        /// do this
        #[arg(long)]
        enable: bool,
    },
    /// Paired devices: pick one to change what it may do, or to remove it
    Devices {
        #[command(subcommand)]
        command: Option<Devices>,
    },
    /// Programs that take the place of the terminal interface
    #[command(subcommand)]
    Face(Faces),
    /// All data and actions for your own programs: one JSON text per line, on stdin and stdout
    #[command(after_help = pocketop_tui::api::HELP)]
    Api,
    /// Open Pocketop in the browser: a page on this computer only, which shows it and your paired
    /// machines live. Runs until Ctrl-C, or with `--always on` from your login on.
    /// `--tailscale on` lets your other devices reach it
    Web {
        /// Listen on this port of 127.0.0.1. Without it `port` in [web] of the config file, or else
        /// 7678. `pocketop web` alone first takes the port of the page that `--always on` started
        #[arg(long)]
        port: Option<u16>,
        /// Only print the address or the link, and open no browser, as `open = false` in [web] of
        /// the config file does
        #[arg(long)]
        no_open: bool,
        /// Also give a link that signs one browser in, for one that Pocketop cannot recognise as
        /// yours. It works once, for 5 minutes, and whoever opens it can do all that the page can
        #[arg(long)]
        link: bool,
        /// Let the page start with your login and start it now (on), or stop it and remove that
        /// (off)
        #[arg(long, value_name = "ON OR OFF")]
        always: Option<Switch>,
        /// Let your other devices reach the page through Tailscale, which also does what
        /// `--always on` does (on), or stop passing it on (off). Your devices that are signed in to
        /// Tailscale as you then need no sign-in. Tailscale takes the port of the page and the one
        /// after it, or `tailscale_port` in [web] of the config file
        #[arg(long, value_name = "ON OR OFF", conflicts_with_all = ["always", "service"])]
        tailscale: Option<Switch>,
        /// What the system starts after `--always on`
        #[arg(long, hide = true, conflicts_with = "always")]
        service: bool,
        /// For `uninstall`: `--always off` says nothing when there was nothing to remove
        #[arg(long, hide = true)]
        quiet: bool,
    },
    /// Print the current readings once, in the text format of Prometheus
    Metrics,
    /// The config file
    #[command(subcommand)]
    Config(Config),
    /// Alert rules and receivers
    #[command(subcommand)]
    Alerts(Alerts),
    /// Usage data and crash reports for the makers of Pocketop: what is sent, and whether
    Telemetry {
        #[command(subcommand)]
        command: Option<Telemetry>,
    },
    /// Print the completions for a shell
    Completions { shell: clap_complete::Shell },
    /// Run the agent in the foreground, until Ctrl-C or SIGTERM
    #[command(hide = true)]
    Agent,
    /// Run the privileged helper
    #[command(hide = true)]
    Helper,
}

#[derive(Clone, Copy, PartialEq, ValueEnum)]
enum Switch {
    On,
    Off,
}

#[derive(Subcommand)]
enum Devices {
    /// List paired devices
    List {
        #[arg(long)]
        json: bool,
    },
    /// Forget a device. It cannot connect any more
    Revoke {
        /// Its name or ID. Asks without one
        device: Option<String>,
    },
    /// Let a device do more. Shows a list to choose from when no right is named. Only an
    /// administrator can do this
    Allow {
        /// Its name or ID. Not needed when there is only one
        device: Option<String>,
        #[command(flatten)]
        rights: Rights,
        /// Take away all rights that are not named here. Without any, it may only look
        #[arg(long)]
        only: bool,
    },
    /// Take rights from a device. Shows a list to choose from when no right is named
    Deny {
        /// Its name or ID. Not needed when there is only one
        device: Option<String>,
        #[command(flatten)]
        rights: Rights,
    },
    /// Let all devices of your Tailscale account look at this machine without pairing. Only an
    /// administrator can do this
    Trust,
}

#[derive(clap::Args)]
struct Rights {
    /// End processes
    #[arg(long)]
    kill: bool,
    /// Restart services
    #[arg(long)]
    services: bool,
    /// Change alert rules, receivers and quiet hours
    #[arg(long)]
    alerts: bool,
    /// Read the log of the system. It can hold passwords
    #[arg(long)]
    logs: bool,
    /// Change what is recorded and for how long. This can delete history
    #[arg(long)]
    settings: bool,
    /// Show this machine to your other devices, with at most its own rights, and remove them
    #[arg(long)]
    invite: bool,
}

impl From<Rights> for Permissions {
    fn from(rights: Rights) -> Self {
        Self {
            kill: rights.kill,
            services: rights.services,
            alerts: rights.alerts,
            logs: rights.logs,
            settings: rights.settings,
            invite: rights.invite,
        }
    }
}

#[derive(Subcommand)]
enum Faces {
    /// List the faces. The one in use has a star
    List,
    /// Open this one from now on. `default` is the built-in one. Writes it into the config file
    Use { name: String },
    /// Get ready-made ones, or their newest version
    Install {
        #[arg(required = true, value_name = "NAME")]
        names: Vec<String>,
    },
    /// Delete one. Asks first when it is not a ready-made one
    Remove { name: String },
    /// Make your own: writes a small one that works, to start from
    New { name: String },
}

#[derive(Subcommand)]
enum Config {
    /// Look for mistakes in the config file
    Check,
    /// Print where the config file is
    Path,
}

#[derive(Subcommand)]
enum Telemetry {
    /// Print exactly what gets sent
    Show,
    /// Send usage data and crash reports, or only one of them
    On { what: Option<telemetry::What> },
    /// Send nothing, or not one of them
    Off { what: Option<telemetry::What> },
}

#[derive(Subcommand)]
enum Alerts {
    /// List the alert rules, with the ones that are firing
    List {
        #[arg(long)]
        json: bool,
    },
    /// Send a test message to a receiver
    Test { receiver: String },
}

fn main() -> ExitCode {
    // `ssh` starts this program to ask a question of `pocketop web`. Before the arguments are read,
    // because the only one is the question.
    if let Some(code) = pocketop_web::askpass() {
        return code;
    }
    match run(Cli::parse()) {
        Ok(()) => ExitCode::SUCCESS,
        Err(error) => {
            eprint!("pocketop: {error}");
            // Some errors only say what went wrong in their source.
            let mut source = error.source();
            while let Some(error) = source {
                eprint!(": {error}");
                source = error.source();
            }
            eprintln!();
            ExitCode::FAILURE
        }
    }
}

fn run(cli: Cli) -> Result {
    // The agent keeps its own reports, and the helper only talks to the agent.
    if !matches!(cli.command, Some(Command::Agent | Command::Helper)) {
        telemetry::report_panics();
        telemetry::end_without_output();
    }
    let Some(command) = cli.command else {
        if !stdout().is_terminal() {
            return Err("the interface needs a terminal, but the output goes elsewhere".into());
        }
        if cli.face.is_none() {
            setup::first_run();
        }
        return face::open(cli.face);
    };
    // Such as `pocketop status | head -1`: ends quietly instead of with a panic. The agent must
    // not end when a client goes away, and nor must the server of the page.
    #[cfg(unix)]
    if !matches!(
        command,
        Command::Agent | Command::Helper | Command::Web { .. }
    ) {
        // SAFETY: no other thread runs yet.
        unsafe { libc::signal(libc::SIGPIPE, libc::SIG_DFL) };
    }
    match command {
        Command::Install { helper, owner } => {
            install::install(helper, owner.as_deref())?;
            client::run(telemetry::mention())
        }
        Command::Setup { docker } => setup::run(docker),
        Command::Uninstall { purge } => install::uninstall(purge),
        Command::Update {
            automatic: Some(switch),
            ..
        } => update::set_automatic(switch == Switch::On),
        Command::Update { check, .. } => update::update(check),
        Command::Start => install::start(),
        Command::Stop => install::stop(),
        Command::Status { json } => client::run(client::status(json)),
        Command::Why { at: None } => client::run(why::explain()),
        Command::Why { at: Some(at) } => client::run(why::around(&at)),
        Command::Report => client::run(report::write()),
        Command::Pair {
            tailscale,
            lan,
            mut network,
            allow_kill,
            allow_services,
            allow_alerts,
            allow_logs,
            allow_settings,
            allow_invite,
            enable,
        } => {
            network.extend(lan.then(|| "lan".into()));
            network.extend(tailscale.then(|| "tailscale".into()));
            let permissions = Permissions {
                kill: allow_kill,
                services: allow_services,
                alerts: allow_alerts,
                logs: allow_logs,
                settings: allow_settings,
                invite: allow_invite,
            };
            // With any of these, it is a command for a script or from this program itself.
            if network.is_empty() && permissions == Permissions::default() && !enable {
                setup::before_pairing();
            }
            client::run(devices::pair(network, permissions, enable))
        }
        Command::Devices { command } => client::run(async {
            match command {
                None => devices::menu().await,
                Some(Devices::List { json }) => devices::list(json).await,
                Some(Devices::Revoke { device }) => devices::revoke(device).await,
                Some(Devices::Allow {
                    device,
                    rights,
                    only,
                }) => {
                    let change = if only { Change::Set } else { Change::Give };
                    devices::change(device, rights.into(), change).await
                }
                Some(Devices::Deny { device, rights }) => {
                    devices::change(device, rights.into(), Change::Take).await
                }
                Some(Devices::Trust) => devices::trust().await,
            }
        }),
        Command::Face(Faces::List) => face::list(),
        Command::Face(Faces::Use { name }) => face::choose(&name),
        Command::Face(Faces::Install { names }) => face::install(&names),
        Command::Face(Faces::Remove { name }) => face::remove(&name),
        Command::Face(Faces::New { name }) => face::new(&name),
        Command::Api => Ok(pocketop_tui::api::run()?),
        Command::Web {
            port,
            no_open,
            link,
            always,
            tailscale,
            service,
            quiet,
        } => client::run(async move {
            let options = pocketop_web::Options {
                port,
                open: !no_open,
                link,
                service,
            };
            match (tailscale, always) {
                (Some(Switch::On), _) => {
                    // To scan, when there is one.
                    let link = pocketop_web::tailscale_on(options).await?;
                    if let Some(link) = link
                        && stdout().is_terminal()
                    {
                        devices::enable_colors();
                        println!("\nOr scan this code:\n\n{}", devices::qr_code(&link)?);
                    }
                }
                (Some(Switch::Off), _) => pocketop_web::tailscale_off(options.port)?,
                (None, None) => pocketop_web::run(options).await?,
                (None, Some(Switch::On)) => pocketop_web::turn_on(options).await?,
                (None, Some(Switch::Off)) => pocketop_web::turn_off(quiet)?,
            }
            Ok(())
        }),
        Command::Metrics => metrics::print(),
        Command::Config(Config::Check) => check_config(),
        Command::Config(Config::Path) => {
            println!("{}", pocketop_config::path().display());
            Ok(())
        }
        Command::Alerts(Alerts::List { json }) => client::run(client::alerts(json)),
        Command::Alerts(Alerts::Test { receiver }) => client::run(client::ask(
            Request::TestReceiver {
                name: receiver.clone(),
            },
            format!("Sent a test message to {receiver}."),
        )),
        Command::Telemetry { command } => client::run(
            match command {
                None => telemetry::Command::Status,
                Some(Telemetry::Show) => telemetry::Command::Show,
                Some(Telemetry::On { what }) => telemetry::Command::Set(what, true),
                Some(Telemetry::Off { what }) => telemetry::Command::Set(what, false),
            }
            .run(),
        ),
        Command::Completions { shell } => {
            // Not to the output at once, because that panics in its own way when it is full.
            let mut script = Vec::new();
            clap_complete::generate(shell, &mut Cli::command(), "pocketop", &mut script);
            print!("{}", String::from_utf8(script)?);
            Ok(())
        }
        Command::Agent => Ok(service::agent()?),
        Command::Helper => Ok(service::helper()?),
    }
}

fn check_config() -> Result {
    let path = pocketop_config::path();
    let config = match pocketop_config::Config::load(&path) {
        Err(pocketop_config::Error::Read(path, error))
            if error.kind() == std::io::ErrorKind::PermissionDenied =>
        {
            return Err(format!(
                "{} is only for administrators, because it can hold passwords. {}",
                path.display(),
                install::advice("config check")
            )
            .into());
        }
        Err(error) => return Err(format!("{}:\n{error}", path.display()).into()),
        Ok(config) => config,
    };
    let problems = pocketop_alerts::check(&config);
    if !problems.is_empty() {
        return Err(format!("{}:\n{}", path.display(), problems.join("\n")).into());
    }
    if path.exists() {
        println!("{} is fine.", path.display());
    } else {
        println!("There is no {}. The defaults are used.", path.display());
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn arguments_are_consistent() {
        Cli::command().debug_assert();
        assert!(Cli::try_parse_from(["pocketop", "pair", "--lan", "--network", "wg0"]).is_ok());
        let web = |more: &[&str]| Cli::try_parse_from([&["pocketop", "web"], more].concat());
        assert!(web(&["--always", "on", "--port", "9000", "--link"]).is_ok());
        assert!(web(&["--control"]).is_err());
        assert!(web(&["--always", "on", "--service"]).is_err());
        assert!(web(&["--tailscale", "on", "--port", "9000", "--link", "--no-open"]).is_ok());
        assert!(web(&["--tailscale", "off", "--port", "9000"]).is_ok());
        assert!(web(&["--tailscale", "on", "--always", "on"]).is_err());
        assert!(web(&["--tailscale", "on", "--service"]).is_err());
    }
}
