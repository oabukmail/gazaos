//! Gaza AI Background Voice & Behavior Daemon (native Rust binary).

use gaza_ai::daemon::GazaAIDaemon;

fn main() {
    let mut daemon = GazaAIDaemon::new(None, None, false);
    daemon.run_forever();
}
