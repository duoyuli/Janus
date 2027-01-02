//! Starting Janus: the `janus` program's commands (`cli`, `migrate`, `--version`, `--help`), and
//! the service itself: Janus home and its lock, the data upgrade, `App` built from the settings,
//! the periodic jobs, the
//! listener the app reaches it on, and the one other devices open the Artifact pages on.

use crate::app::{App, Configs};
use anyhow::Result;
use janus_kernel::Config;
use std::net::{IpAddr, Ipv4Addr, Ipv6Addr, SocketAddr};
use std::path::PathBuf;
use std::sync::Arc;
use std::time::Duration;

/// Janus home (~/.janus): every user-level thing Janus keeps. Owner-only,
/// since it holds credentials.
fn janus_home(settings: &janus_base::config::Settings) -> Result<PathBuf> {
    let dir = settings.home.clone();
    if dir.as_os_str().is_empty() {
        anyhow::bail!("找不到用户目录：请设置 HOME 或 JANUS_HOME");
    }
    std::fs::create_dir_all(&dir)?;
    janus_base::sys::owner_only(&dir)?;
    Ok(dir)
}

/// One Janus per home: a second one would mark the first one's running runs as interrupted on
/// startup (`recover`) and drive the same database. The lock (`sys::lock`) is on
/// `<home>/janus.pid`, taken atomically, and goes when this process ends, however it ends. On macOS it
/// also goes when the process closes any descriptor of the file, so nothing else here opens
/// `janus.pid`. The file names the owner's pid, which the app reads to find a
/// running Janus. Keep the returned file for as long as the process runs.
// @project-doc docs/operations/20261031-deployment.md#single_instance
fn lock_home(layout: &janus_base::layout::Layout) -> Result<std::fs::File> {
    use std::io::Write;
    let pid = layout.pid_file();
    let mut file = std::fs::OpenOptions::new().create(true).truncate(false).read(true).write(true).open(&pid)?;
    if !janus_base::sys::lock(&file)? {
        let owner = std::fs::read_to_string(&pid).unwrap_or_default();
        anyhow::bail!(held_elsewhere(
            owner.trim(),
            &layout.home().display().to_string(),
            janus_base::config::packaged()
        ));
    }
    file.set_len(0)?;
    write!(file, "{}", std::process::id())?;
    Ok(file)
}

/// Why a second Janus does not start. Only a build from source names developer commands: an
/// installed Janus's person never runs `just`, and the app offers to stop the other one.
fn held_elsewhere(owner: &str, home: &str, packaged: bool) -> String {
    if packaged {
        format!("另一个 Janus（pid {owner}）正在使用 {home}，先退出它")
    } else {
        format!(
            "另一个 Janus（pid {owner}）正在使用 {home}。先停止它（以服务方式运行时执行 just stop），或用另一个 JANUS_HOME 启动"
        )
    }
}

/// What a package is built with; nothing in a build from source.
pub struct Build {
    pub version: Option<&'static str>,
    /// `StewardConfig::github_secret`.
    pub github_secret: &'static str,
}

/// What `janus` does with its arguments: a command, or with none, the service until it stops.
// @project-doc docs/architecture/20261116-modules.md#startup
pub async fn main(build: Build) -> Result<()> {
    if let Some(version) = build.version {
        janus_base::config::release_is(version);
    }
    let mut args = std::env::args().skip(1);
    match args.next().as_deref() {
        // Setting Janus up from a terminal: a client of the running service (`cli`).
        Some(command) if crate::cli::COMMANDS.contains(&command) => {
            std::process::exit(crate::cli::main(std::env::args().skip(1).collect()).await)
        }
        Some("--version" | "-V") => {
            println!("janus {}", janus_base::config::version());
            return Ok(());
        }
        Some("migrate") => {
            match args.next().as_deref() {
                Some("--dry-run") => {
                    let home = janus_home(&janus_base::config::read())?;
                    print!(
                        "{}",
                        janus_migrations::dry_run(
                            &janus_migrations::current_db(&janus_base::layout::Layout::new(home)),
                            &crate::app::ASSETS.employees,
                            crate::app::data_shape::problems,
                        )?
                    )
                }
                Some("--shape") => {
                    println!("{}", serde_json::to_string_pretty(&crate::app::data_shape::snapshot()?)?)
                }
                Some("--schema") => print!("{}", janus_migrations::schema(&crate::app::ASSETS.employees)?),
                _ => anyhow::bail!(
                    "janus migrate --dry-run 预览这份数据升级到数据版本 {} 会改什么（不修改数据）；janus migrate --shape 输出当前的数据结构快照，janus migrate --schema 输出新数据库的建表语句。升级本身在服务启动时自动执行。",
                    janus_migrations::latest()
                ),
            }
            return Ok(());
        }
        Some("--help" | "-h") => {
            println!(
                "janus {}: local multi-agent workspace. Run without arguments to start the server.\n`janus migrate --dry-run` previews the data upgrade without changing anything.\n`janus guide` tells an agent how to set Janus up from a terminal (`janus status`, `janus agent`, `janus employee`, `janus steward`), on the running Janus.\n\nSettings (environment, else ~/.janus/config.toml): JANUS_HOME, JANUS_ADDR (addr), JANUS_NODE (node), JANUS_MAX_CONCURRENT_ATTEMPTS (max_concurrent_attempts), JANUS_MAX_RUNNING_RUNS (max_running_runs), JANUS_MAX_AGENT_SESSIONS (max_agent_sessions), JANUS_MAX_OPEN_CHATS (max_open_chats), JANUS_RUN_TOKEN_REFERENCE (run_token_reference), JANUS_HOST_HOME.\nFor tests only: JANUS_WECHAT_URL (wechat_url), JANUS_TELEGRAM_URL (telegram_url), JANUS_FEISHU_URL (feishu_url), JANUS_CONNECTORS_URL (connectors_url), JANUS_MAIL_URL (mail_url), JANUS_COMPUTER_USE_URL (computer_use_url), JANUS_APPLE_HELPER (apple_helper), JANUS_TRASH_DIR (trash_dir), JANUS_LOCAL_REMOTES (local_remotes), JANUS_OTHER_DEVICES_HOST (other_devices_host) and the JANUS_*_MS waits.\nSee docs/interfaces/20261031-configuration.md.",
                janus_base::config::version()
            );
            return Ok(());
        }
        Some(other) => anyhow::bail!("unknown argument {other}; see janus --help"),
        None => {}
    }
    let settings = janus_base::config::read();
    let layout = janus_base::layout::Layout::new(janus_home(&settings)?);
    let _home_lock = lock_home(&layout)?;
    janus_base::config::log_into(layout.janus_log());
    // Nothing runs yet that could be using the scratch of the last run.
    let _ = janus_base::sys::remove_dir_all(layout.tmp());
    janus_migrations::adopt_db(&layout)?;
    let (db, upgrade) = janus_migrations::open(&layout, &crate::app::ASSETS.employees)?;
    // A data upgrade may rename a setting in `config.toml` (version 95): read them again after one.
    let settings = if upgrade.applied.is_empty() { settings } else { janus_base::config::read() };
    if !upgrade.applied.is_empty() {
        let backup = upgrade.backup.as_ref().map(|b| format!("，升级前的备份：{}", b.display())).unwrap_or_default();
        janus_base::config::log(format!("数据从版本 {} 升级到 {}{backup}", upgrade.from, upgrade.to));
        for (version, name, changed) in &upgrade.applied {
            janus_base::config::log(format!("  {version}「{name}」：改动 {changed} 处"));
        }
    }
    let foreign = layout.foreign();
    if !foreign.is_empty() {
        janus_base::config::log(format!(
            "Janus home 中这些不是 Janus 的：{}（Janus 不读也不删它们）",
            foreign.join("、")
        ));
    }
    let devices_host = devices_host(&settings.other_devices_host)?;
    let mut cfg = Configs {
        shared: Config {
            layout,
            addr: settings.addr.clone(),
            node: settings.node.clone(),
            host_home: settings.host_home.clone(),
            local_remotes: settings.local_remotes,
            features: janus_base::sys::Features::HERE,
        },
        sessions: janus_session::SessionsConfig {
            stall_after: janus_session::config::STALL_AFTER,
            wait_notice_after: janus_session::watch::WAIT_NOTICE_AFTER,
            goal_settle: janus_model::session::goal_settle::SETTLE,
            steer_timeout: janus_session::STEER_TIMEOUT,
            startup_timeout: janus_session::config::STARTUP_TIMEOUT,
            idle_after: janus_session::config::IDLE_AFTER,
            max_agent_sessions: settings.max_agent_sessions,
            max_open_chats: settings.max_open_chats,
            code_mode: std::env::current_exe()?.with_file_name(janus_code_mode::file_name()),
        },
        runs: janus_runs::RunsConfig {
            retry_after: janus_runs::orchestrator::RETRY_AFTER,
            max_concurrent_attempts: settings.max_concurrent_attempts,
            max_running_runs: settings.max_running_runs,
            run_token_reference: settings.run_token_reference,
        },
        agents: janus_agents::AgentsConfig {
            runtime_check_after: janus_agents::runtimes::FIRST_CHECK_AFTER,
            computer_use: janus_agents::computer_use::Source::at(match settings.computer_use_url.as_str() {
                "" => janus_agents::computer_use::feed::OFFICIAL.to_string(),
                url => url.to_string(),
            }),
            security: "security".into(),
        },
        steward: janus_steward::StewardConfig {
            tick: janus_steward::agent::work::TICK,
            fold_after: janus_steward::agent::work::FOLD_AFTER,
            wechat_url: settings.wechat_url.clone(),
            telegram_url: settings.telegram_url.clone(),
            feishu_url: settings.feishu_url.clone(),
            connectors_url: settings.connectors_url.clone(),
            mail_url: settings.mail_url.clone(),
            apple_helper: settings.apple_helper.clone(),
            github_secret: build.github_secret,
            trash_dir: settings.trash_dir.clone(),
            file_text: std::env::current_exe()?.with_file_name(janus_file_text::file_name()),
        },
        other_devices: janus_access::other_devices::OtherDevicesConfig {
            port: settings.addr.rsplit(':').next().and_then(|p| p.parse().ok()).unwrap_or_default(),
            host: devices_host,
        },
    };
    cfg.shorten(&settings.timers);
    let app = App::new(db, cfg);
    app.k.write_home_readme();
    app.recover()?;
    app.library.sync_seeds()?;
    app.library.give_faces()?;
    app.library.settle_clones()?;
    app.sessions.reset_stale_checks()?;
    janus_base::config::logged(app.agents.clear_leftovers(), "what agents kept of past sessions not cleared");
    app.sessions.check_outdated_agents()?;
    // Library sources: ask their remotes for news shortly after start, then every few hours.
    periodic(
        &app,
        "library sources not checked",
        Duration::from_secs(30),
        janus_library::CHECK_EVERY,
        |app| async move { app.library.check_sources().await.map(drop) },
    );
    // ACP runtimes: ask their sources for newer versions shortly after start, then every few hours, and
    // install what it finds without asking; a version the person pinned stays.
    periodic(
        &app,
        "runtime update check stopped",
        app.agents.cfg.runtime_check_after,
        janus_agents::runtimes::CHECK_EVERY,
        |app| async move {
            Ok(tokio::task::spawn_blocking(move || {
                app.agents.check_runtime_updates();
                // And the program that lets Codex operate this computer, which has no runtime of its own.
                app.agents.check_computer_use();
            })
            .await?)
        },
    );
    // The steward: whether the daily brief is due, every minute; collecting its notifications,
    // every minute, and its other sources, every quarter hour. The three by the minute start one
    // after another, a quarter of a minute apart.
    let minute = app.steward.cfg.tick;
    periodic(&app, "steward brief not written", minute.mul_f32(1.5), minute, |app| async move {
        app.steward.steward_tick().await
    });
    // The wiki and the person's Git repository, when they gave one: what changed here pushed
    // within the minute, what changed there fetched every few minutes.
    periodic(
        &app,
        "wiki not synced",
        minute.mul_f32(1.4),
        minute,
        |app| async move { app.steward.wiki_sync(false).await },
    );
    periodic(&app, "steward notifications not collected", minute, minute, |app| async move {
        app.steward.steward_collect_tick(janus_steward::agent::work::NOTIFICATION_SOURCES).await
    });
    periodic(&app, "steward connectors not collected", minute.mul_f32(1.1), minute, |app| async move {
        app.steward.steward_collect_tick(janus_steward::agent::work::CONNECTOR_SOURCES).await
    });
    periodic(
        &app,
        "steward sources not collected",
        Duration::from_secs(120),
        janus_steward::agent::work::COLLECT_EVERY,
        |app| async move { app.steward.steward_collect_tick(janus_steward::agent::work::OTHER_SOURCES).await },
    );
    // Apart from collecting: the first read, of every session there is, takes long.
    periodic(
        &app,
        "agent sessions not kept",
        Duration::from_secs(150),
        janus_steward::agent::work::COLLECT_EVERY,
        |app| async move {
            app.steward.read_sessions().await;
            Ok(())
        },
    );
    // Goal runs that have waited long on the queue: looked over every minute (more often when a
    // test shortens the wait), each told once.
    let queue_every = Duration::from_secs(60).min(app.sessions.cfg.wait_notice_after);
    periodic(&app, "dispatch queue not looked over", queue_every, queue_every, |app| async move {
        tokio::task::spawn_blocking(move || app.runs.watch_queue()).await?
    });
    // Results that wait for a run to leave the person's folder are merged as it does; what tells
    // nobody (`Runs::merge_waiting`) is found here.
    let minute = Duration::from_secs(60);
    periodic(&app, "waiting results not merged", minute, minute, |app| async move {
        app.runs.merge_waiting().await;
        Ok(())
    });
    // What the runs the steward dispatched ask and deliver, into its conversation.
    app.steward.watch_team_messages();
    // The inbox's marks of entries that are gone: forgotten as runs move on, never while reading.
    app.holding.watch_inbox_marks();
    // Model prices: check every hour, download models.dev's list again once a day.
    periodic(
        &app,
        "model prices not synced",
        Duration::from_secs(60),
        janus_agents::usage::prices::CHECK_EVERY,
        |app| async move { app.agents.sync_prices(false).await.map(drop) },
    );

    // The Mac waking from sleep opens Janus again: what was missed is made up for then.
    periodic(
        &app,
        "sleep not noticed",
        janus_kernel::when::LOOK_EVERY,
        janus_kernel::when::LOOK_EVERY,
        |app| async move {
            app.k.watch_sleep();
            Ok(())
        },
    );

    let addr = app.k.cfg.addr.clone();
    let listener = tokio::net::TcpListener::bind(&addr).await?;
    // Where the `janus` command finds this Janus (`cli::Janus::find`).
    let bound = listener.local_addr()?;
    let twin = if devices_host == Some(Ipv6Addr::LOCALHOST.into()) { None } else { twin(bound).await };
    janus_base::config::logged(
        janus_base::util::write_whole(&app.k.cfg.layout.addr_file(), bound.to_string().as_bytes()),
        "address not written down",
    );
    // The steward's chat channels: receive again in those connected; and what the person wrote that had
    // no answer yet is asked again. Not before the address is this Janus's: one that cannot start
    // asks nothing.
    janus_base::config::logged(app.steward.conversation_resume(), "the steward's conversation not resumed");
    // A project whose deletion was cut short goes on being deleted before anything in it could go on.
    janus_base::config::logged(app.holding.finish_deletions().await, "finishing the deletion of projects");
    periodic(
        &app,
        "deletion of projects not finished",
        janus_holding::projects::RETRY,
        janus_holding::projects::RETRY,
        |app| async move { app.holding.finish_deletions().await },
    );
    // Only once nothing can stop the start: goals the restart broke off go on by themselves, and
    // runs queued before the restart start when slots are free, as they did before it.
    app.runs.continue_after_restart();
    app.runs.pump();
    // Each Loop wakes when it last said; one that missed its time while Janus was down wakes once now.
    app.solos.start_loops()?;
    // What ended of the work chats dispatched while Janus was down is told them now.
    app.solos.follow_dispatched();
    // What was due while Janus was down, or in line when it stopped; a git project with no memories
    // yet gets its first consolidation from its commits.
    app.solos.consolidations_due();
    janus_base::config::log(format!(
        "{} · http://{addr}  ·  home {}",
        janus_base::config::version(),
        app.k.cfg.layout.home().display()
    ));
    crate::api::other_devices::listen(&app).await;
    let service = crate::api::router(app).into_make_service_with_connect_info::<SocketAddr>();
    if let Some(twin) = twin {
        let service = service.clone();
        tokio::spawn(async move {
            janus_base::config::logged(axum::serve(twin, service).await.map_err(Into::into), "the listener on ::1");
        });
    }
    axum::serve(listener, service).await?;
    Ok(())
}

/// The one address the listener for other devices is kept to, none for every address.
fn devices_host(written: &str) -> Result<Option<IpAddr>> {
    match written {
        "" => Ok(None),
        ip => Ok(Some(ip.parse().map_err(|_| {
            anyhow::anyhow!("JANUS_OTHER_DEVICES_HOST（other_devices_host）要写 IP 地址，现在是「{ip}」")
        })?)),
    }
}

/// `::1` at the port of `bound`, when that is `127.0.0.1`, for Janus itself too: `localhost` is
/// first `::1`, and a connection there would otherwise go to the listener for other devices, which
/// takes every address no other one does. Janus goes on without it.
async fn twin(bound: SocketAddr) -> Option<tokio::net::TcpListener> {
    if bound.ip() != Ipv4Addr::LOCALHOST {
        return None;
    }
    let at = (Ipv6Addr::LOCALHOST, bound.port());
    janus_base::config::logged(tokio::net::TcpListener::bind(at).await.map_err(Into::into), "not listening on ::1")
}

/// Run `job` once `first` has passed, then every `every`, for as long as Janus runs. A round that
/// fails is logged (`what` says what did not happen) and the next one runs anyway; so does a round
/// that panics, which would otherwise end the job for good without a word.
fn periodic<F, Fut>(app: &Arc<App>, what: &'static str, first: Duration, every: Duration, job: F)
where
    F: Fn(Arc<App>) -> Fut + Send + 'static,
    Fut: Future<Output = Result<()>> + Send + 'static,
{
    let app = app.clone();
    tokio::spawn(async move {
        tokio::time::sleep(first).await;
        loop {
            round(what, job(app.clone())).await;
            tokio::time::sleep(every).await;
        }
    });
}

/// One round of a periodic job, on a task of its own so a panic in it is caught and logged.
async fn round(what: &'static str, job: impl Future<Output = Result<()>> + Send + 'static) {
    let r = match tokio::spawn(job).await {
        Ok(r) => r,
        Err(e) => Err(anyhow::anyhow!("panicked: {e}")),
    };
    janus_base::config::logged(r, what);
}

#[cfg(test)]
mod listening_tests {
    use super::{devices_host, twin};

    /// `localhost` on this Mac is Janus itself, at either loopback address.
    #[tokio::test]
    async fn localhost_is_janus_itself() {
        let own = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
        let bound = own.local_addr().unwrap();
        let twin = twin(bound).await.unwrap();
        assert_eq!(twin.local_addr().unwrap(), format!("[::1]:{}", bound.port()).parse().unwrap());
        assert!(super::twin("127.0.0.2:7878".parse().unwrap()).await.is_none(), "for 127.0.0.1 alone");
    }

    /// What is no address is refused: taken as none, it would mean every address of this Mac.
    #[test]
    fn a_mistyped_address_does_not_open_every_one() {
        assert_eq!(devices_host("").unwrap(), None);
        assert_eq!(devices_host("::1").unwrap(), Some("::1".parse().unwrap()));
        for typo in ["localhost", "[::1]", "127.0.0"] {
            assert!(devices_host(typo).unwrap_err().to_string().contains(typo));
        }
    }
}

#[cfg(test)]
mod periodic_tests {
    /// A round that panics is logged and the next one runs.
    #[tokio::test]
    async fn a_round_that_panics_does_not_stop_the_job() {
        let rounds = std::sync::Arc::new(std::sync::atomic::AtomicUsize::new(0));
        for _ in 0..2 {
            let n = rounds.clone();
            super::round("test round", async move {
                if n.fetch_add(1, std::sync::atomic::Ordering::SeqCst) == 0 {
                    panic!("the first round breaks");
                }
                Ok(())
            })
            .await;
        }
        assert_eq!(rounds.load(std::sync::atomic::Ordering::SeqCst), 2);
    }
}

#[cfg(test)]
mod lock_tests {
    use janus_base::process::Start;
    use std::io::{BufRead, Read};
    use std::path::Path;
    use std::process::{Child, Command, Stdio};

    /// The home `hold_the_lock` locks, when a test starts it in a process of its own.
    const HOLD: &str = "JANUS_TEST_HOLD_HOME";

    /// A Janus in a process of its own, for `one_janus_per_home`: it locks the home `HOLD` names and
    /// starts a process that keeps a copy of the lock's descriptor, as each process Janus starts has
    /// one until its `exec` closes it; then it says both pids and waits to be ended. The copy is
    /// inherited, not duplicated here: closing a duplicate would let go of the lock at once.
    #[test]
    #[ignore = "a process one_janus_per_home starts"]
    fn hold_the_lock() {
        let Some(home) = std::env::var_os(HOLD) else { return };
        let lock = super::lock_home(&janus_base::layout::Layout::new(home)).unwrap();
        janus_base::testkit::system::hand_down(&lock);
        let mut copy = Command::new("python3").args(["-c", "import time; time.sleep(30)"]).start().unwrap();
        println!("held {} {}", std::process::id(), copy.id());
        copy.wait().unwrap();
    }

    /// `hold_the_lock` on `home`, once it holds the lock: the holder, and the pid of the process
    /// with the copy of its descriptor.
    fn holder(home: &Path) -> (Child, u32) {
        let mut holder = Command::new(std::env::current_exe().unwrap())
            .args(["--exact", "start::lock_tests::hold_the_lock", "--ignored", "--nocapture"])
            .env(HOLD, home)
            .stdout(Stdio::piped())
            .start()
            .unwrap();
        let mut out = std::io::BufReader::new(holder.stdout.take().unwrap());
        let line = out
            .by_ref()
            .lines()
            .map_while(Result::ok)
            .find(|l| l.starts_with("held "))
            .expect("the holder locked the home");
        // Kept open: a holder that wrote to a closed pipe would end before the test ends it.
        holder.stdout = Some(out.into_inner());
        let copy = line.split(' ').nth(2).and_then(|p| p.parse().ok()).unwrap();
        (holder, copy)
    }

    /// A second Janus on one home is refused while the first lives and leaves the file naming the
    /// first. The lock goes the moment its holder ends, however it ends, even while a process it
    /// started still has the lock's descriptor: the next Janus starts at once.
    #[test]
    fn one_janus_per_home() {
        let home = janus_base::layout::Layout::new(janus_base::testkit::scratch::dir("lock"));
        let (mut holder, copy) = holder(home.home());
        let err = super::lock_home(&home).unwrap_err().to_string();
        assert!(err.contains("另一个 Janus") && err.contains(&holder.id().to_string()), "{err}");
        assert_eq!(
            std::fs::read_to_string(home.pid_file()).unwrap(),
            holder.id().to_string(),
            "the refused one does not overwrite the owner"
        );
        holder.kill().unwrap();
        holder.wait().unwrap();
        let again = super::lock_home(&home);
        janus_base::testkit::system::end(copy);
        let again = again.expect("the lock went with its holder, not with what it started");
        assert_eq!(std::fs::read_to_string(home.pid_file()).unwrap(), std::process::id().to_string());
        drop(again);
        let installed = super::held_elsewhere("1", "/h", true);
        assert!(
            !installed.contains("just ") && !installed.contains("JANUS_"),
            "an installed Janus names no developer commands: {installed}"
        );
        assert!(super::held_elsewhere("1", "/h", false).contains("just stop"));
        let _ = std::fs::remove_dir_all(home.home());
    }
}
