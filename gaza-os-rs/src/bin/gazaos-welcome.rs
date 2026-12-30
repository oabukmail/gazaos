//! GazaOS 26.04 LTS Welcome App (100% native Rust binary).

use std::collections::BTreeMap;
use std::env;
use std::fs;
use std::io::{Read, Write};
use std::net::{TcpListener, TcpStream};
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::thread;

use gaza_ai::config::GazaAIConfig;
use gaza_ai::json::{self, Value};
use gaza_ai::os_controller::OSController;

fn marker_file() -> PathBuf {
    PathBuf::from(env::var("HOME").unwrap_or_else(|_| "/tmp".into()))
        .join(".config")
        .join("gazaos")
        .join("welcome-autostart-disabled")
}

fn is_live_session() -> bool {
    Path::new("/cdrom/casper/filesystem.squashfs").exists() || Path::new("/usr/bin/calamares").exists()
}

fn read_os_pretty_name() -> String {
    if let Ok(txt) = fs::read_to_string("/etc/os-release") {
        for line in txt.lines() {
            if let Some(rest) = line.strip_prefix("PRETTY_NAME=") {
                return rest.trim().trim_matches('"').to_string();
            }
        }
    }
    "GazaOS 26.04 LTS (Olive)".into()
}

const WELCOME_HTML: &str = r##"<!doctype html>
<html lang="en">
<head>
<meta charset="utf-8" />
<title>Welcome to GazaOS 26.04 LTS</title>
<style>
  :root { --bg:#09161d; --card:#10232d; --border:#1f3d4a; --accent:#10b981; --accent2:#34d399; --text:#f8fafc; --muted:#94a3b8; }
  * { box-sizing:border-box; font-family:Inter, Ubuntu, system-ui, sans-serif; }
  body { margin:0; background:linear-gradient(155deg,#09161d,#0e2c25); color:var(--text); min-height:100vh; padding:32px 16px; }
  .wrap { max-width:680px; margin:0 auto; display:flex; flex-direction:column; gap:18px; }
  .hero { text-align:center; padding:8px 0; }
  h1 { margin:0 0 8px; font-size:28px; }
  .sub { margin:0; color:var(--muted); font-size:14px; }
  .card { background:var(--card); border:1px solid var(--border); border-radius:14px; padding:18px 20px; display:flex; flex-direction:column; gap:12px; }
  .row { display:flex; justify-content:space-between; align-items:center; gap:14px; padding:6px 0; border-bottom:1px solid rgba(255,255,255,0.06); }
  .row:last-child { border-bottom:none; }
  .row small { display:block; color:var(--muted); margin-top:2px; }
  button { border:none; border-radius:8px; padding:9px 15px; font-weight:600; font-size:13px; cursor:pointer; background:#1e3a46; color:var(--text); }
  button.primary { background:var(--accent); color:#042019; }
  .btns { display:flex; gap:8px; }
  #msg { color:var(--accent2); font-size:13px; text-align:center; min-height:18px; }
</style>
</head>
<body>
<div class="wrap">
  <div class="hero">
    <h1 id="os_title">Welcome to GazaOS 26.04 LTS (Olive)</h1>
    <p class="sub">Ubuntu 26.04 LTS • Linux 7.0 • GNOME 50 Wayland • Rust-powered "Hey Gaza" Voice AI • Zero Snap Bloat</p>
  </div>
  <div id="live_card" class="card" style="display:none">
    <div class="row">
      <div><b>Install GazaOS 26.04 LTS to Disk</b><small>Launch Calamares to install GazaOS alongside or replacing your OS.</small></div>
      <button class="primary" onclick="act('install')">Install Now</button>
    </div>
  </div>
  <div class="card">
    <div class="row">
      <div><b>Gaza AI Voice Assistant ("Hey Gaza")</b><small>Control the OS by voice with Claude, local Ollama, or Gemini; customize wake word &amp; popups.</small></div>
      <button class="primary" onclick="act('gaza_ai')">Open Gaza AI</button>
    </div>
    <div class="row">
      <div><b>Desktop Appearance</b><small>Switch between sunlit Mediterranean Day and Midnight Night themes.</small></div>
      <div class="btns">
        <button onclick="act('theme_light')">Day (Light)</button>
        <button onclick="act('theme_dark')">Night (Dark)</button>
      </div>
    </div>
    <div class="row">
      <div><b>Software Center (Flathub Enabled)</b><small>Install verified Flatpak &amp; native apps with zero Snap clutter.</small></div>
      <button onclick="act('software')">Open Software</button>
    </div>
    <div class="row">
      <div><b>System Settings &amp; GNOME Tweaks</b><small>Configure Wi-Fi, displays, extensions, and keyboard shortcuts.</small></div>
      <div class="btns">
        <button onclick="act('settings')">Settings</button>
        <button onclick="act('tweaks')">Tweaks</button>
      </div>
    </div>
    <div class="row">
      <div><b>Show Welcome at Startup</b><small>Uncheck to hide this window on future logins.</small></div>
      <input id="autostart" type="checkbox" onchange="act(this.checked?'autostart_on':'autostart_off')" />
    </div>
  </div>
  <div id="msg"></div>
</div>
<script>
async function init(){
  const info = await (await fetch('/api/info')).json();
  document.getElementById('os_title').textContent = 'Welcome to ' + info.pretty_name;
  if (info.is_live) document.getElementById('live_card').style.display = 'flex';
  document.getElementById('autostart').checked = info.autostart;
}
async function act(name){
  const r = await (await fetch('/api/action/' + name, {method:'POST'})).json();
  document.getElementById('msg').textContent = r.message || '';
}
init();
</script>
</body>
</html>
"##;

fn write_http(stream: &mut TcpStream, status: &str, ctype: &str, body: &str) {
    let resp = format!(
        "HTTP/1.1 {status}\r\nContent-Type: {ctype}\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{body}",
        body.len()
    );
    let _ = stream.write_all(resp.as_bytes());
}

fn spawn_detached(bin: &str) {
    let _ = Command::new(bin)
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .spawn();
}

fn handle(mut stream: TcpStream) {
    let mut buf = [0u8; 8192];
    let Ok(n) = stream.read(&mut buf) else { return };
    if n == 0 {
        return;
    }
    let req = String::from_utf8_lossy(&buf[..n]);
    let first = req.lines().next().unwrap_or("");
    let parts: Vec<&str> = first.split_whitespace().collect();
    if parts.len() < 2 {
        return;
    }
    match (parts[0], parts[1]) {
        ("GET", "/") => write_http(&mut stream, "200 OK", "text/html; charset=utf-8", WELCOME_HTML),
        ("GET", "/api/info") => {
            let info = json::obj(vec![
                ("pretty_name", Value::String(read_os_pretty_name())),
                ("is_live", Value::Bool(is_live_session())),
                ("autostart", Value::Bool(!marker_file().exists())),
            ]);
            write_http(&mut stream, "200 OK", "application/json", &info.to_json_string());
        }
        ("POST", path) if path.starts_with("/api/action/") => {
            let name = &path["/api/action/".len()..];
            let msg = match name {
                "install" => { spawn_detached("/usr/local/bin/gazaos-install"); "Launching Calamares installer..." }
                "gaza_ai" => { spawn_detached("/usr/local/bin/gaza-ai-settings"); "Opening Gaza AI Control Center..." }
                "software" => { spawn_detached("gnome-software"); "Opening Software Center..." }
                "settings" => { spawn_detached("gnome-control-center"); "Opening System Settings..." }
                "tweaks" => { spawn_detached("gnome-tweaks"); "Opening GNOME Tweaks..." }
                "theme_dark" => {
                    let mut ctrl = OSController::new(GazaAIConfig::load(None), None, None, false);
                    let mut p = BTreeMap::new();
                    p.insert("mode".into(), Value::String("dark".into()));
                    ctrl.execute("set_theme", &p, true);
                    "Switched to Night (Dark) mode."
                }
                "theme_light" => {
                    let mut ctrl = OSController::new(GazaAIConfig::load(None), None, None, false);
                    let mut p = BTreeMap::new();
                    p.insert("mode".into(), Value::String("light".into()));
                    ctrl.execute("set_theme", &p, true);
                    "Switched to Day (Light) mode."
                }
                "autostart_on" => { let _ = fs::remove_file(marker_file()); "Welcome enabled at startup." }
                "autostart_off" => {
                    let m = marker_file();
                    if let Some(par) = m.parent() { let _ = fs::create_dir_all(par); }
                    let _ = fs::write(m, "disabled\n");
                    "Welcome disabled at startup."
                }
                _ => "Unknown action.",
            };
            let out = json::obj(vec![("message", Value::String(msg.into()))]);
            write_http(&mut stream, "200 OK", "application/json", &out.to_json_string());
        }
        _ => write_http(&mut stream, "404 Not Found", "text/plain", "Not Found"),
    }
}

fn main() {
    let args: Vec<String> = env::args().collect();
    if args.iter().any(|a| a == "--autostart") && marker_file().exists() {
        return;
    }
    let listener = TcpListener::bind("127.0.0.1:0").expect("Failed to bind GazaOS Welcome port");
    let addr = listener.local_addr().expect("Failed to read bound address");
    let url = format!("http://{addr}/");
    println!("GazaOS Welcome running at {url}");
    let _ = Command::new("xdg-open")
        .arg(&url)
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .spawn();

    for stream in listener.incoming().flatten() {
        thread::spawn(move || handle(stream));
    }
}
