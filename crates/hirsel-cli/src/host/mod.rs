#[cfg(target_os = "linux")]
#[path = "linux/dev_watch.rs"]
pub(crate) mod dev_watch;
#[cfg(target_os = "macos")]
#[path = "darwin/dev_watch.rs"]
pub(crate) mod dev_watch;
#[cfg(all(test, target_os = "linux"))]
#[path = "linux/mapped_rss.rs"]
pub(crate) mod mapped_rss;
#[cfg(all(test, target_os = "macos"))]
#[path = "darwin/mapped_rss.rs"]
pub(crate) mod mapped_rss;
#[cfg(all(test, target_os = "linux"))]
#[path = "linux/spawner_death.rs"]
pub(crate) mod spawner_death;
#[cfg(all(test, target_os = "macos"))]
#[path = "darwin/spawner_death.rs"]
pub(crate) mod spawner_death;
#[cfg(all(test, target_os = "linux"))]
#[path = "linux/zombie.rs"]
pub(crate) mod zombie;
#[cfg(all(test, target_os = "macos"))]
#[path = "darwin/zombie.rs"]
pub(crate) mod zombie;
pub(crate) use hirsel_cli_launcher::host::with_socket_path;
pub(crate) mod wsl_storage;
