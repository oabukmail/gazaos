//! Native Rust Full OS Controller for GazaOS 26.04 LTS (GNOME 50, PipeWire, NetworkManager, Shell).

use std::collections::BTreeMap;
use std::env;
use std::fs;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};

use crate::config::GazaAIConfig;
use crate::json::{self, Value};
use crate::memory::MemoryStore;
use crate::voice::command_exists;

#[derive(Debug, Clone)]
pub struct PendingAction {
    pub action: String,
    pub params: BTreeMap<String, Value>,
}

#[derive(Debug, Clone)]
pub struct ActionResult {
    pub ok: bool,
    pub message: String,
    pub action: String,
    pub needs_confirmation: bool,
    pub pending_action: Option<PendingAction>,
}

fn app_alias(name: &str) -> Option<(&'static str, &'static str)> {
    match name {
        "firefox" | "browser" | "web" => Some(("firefox.desktop", "firefox")),
        "files" | "file manager" | "nautilus" => Some(("org.gnome.Nautilus.desktop", "nautilus")),
        "terminal" | "ptyxis" | "console" => Some(("org.gnome.Ptyxis.desktop", "ptyxis")),
        "vs code" | "vscode" | "visual studio code" | "code" => Some(("code.desktop", "code")),
        "settings" | "system settings" => Some(("org.gnome.Settings.desktop", "gnome-control-center")),
        "software" | "app store" => Some(("org.gnome.Software.desktop", "gnome-software")),
        "libreoffice" => Some(("libreoffice-startcenter.desktop", "libreoffice")),
        "writer" => Some(("libreoffice-writer.desktop", "libreoffice --writer")),
        "calc" => Some(("libreoffice-calc.desktop", "libreoffice --calc")),
        "vlc" | "media player" => Some(("vlc.desktop", "vlc")),
        "gimp" => Some(("gimp.desktop", "gimp")),
        "calculator" => Some(("org.gnome.Calculator.desktop", "gnome-calculator")),
        "text editor" | "editor" => Some(("org.gnome.TextEditor.desktop", "gnome-text-editor")),
        "system monitor" => Some(("org.gnome.SystemMonitor.desktop", "gnome-system-monitor")),
        "tweaks" => Some(("org.gnome.tweaks.desktop", "gnome-tweaks")),
        "welcome" => Some(("gazaos-welcome.desktop", "/usr/local/bin/gazaos-welcome")),
        "gaza ai" | "ai settings" => Some(("gaza-ai-settings.desktop", "/usr/local/bin/gaza-ai-settings")),
        _ => None,
    }
}

pub fn is_dangerous_command(cmd: &str) -> bool {
    let low = cmd.to_lowercase();
    let needles = [
        "rm -rf",
        "rm -fr",
        "mkfs",
        "dd if=",
        "shutdown",
        "reboot",
        "poweroff",
        "halt",
        "sudo ",
        "pkexec ",
        ":(){",
    ];
    needles.iter().any(|n| low.contains(n))
}

fn url_encode(s: &str) -> String {
    let mut out = String::new();
    for b in s.as_bytes() {
        match b {
            b'A'..=b'Z' | b'a'..=b'z' | b'0'..=b'9' | b'-' | b'_' | b'.' | b'~' => out.push(*b as char),
            b' ' => out.push('+'),
            _ => out.push_str(&format!("%{b:02X}")),
        }
    }
    out
}

pub struct OSController {
    pub config: GazaAIConfig,
    pub memory: Option<MemoryStore>,
    pub config_dir: Option<PathBuf>,
    pub dry_run: bool,
}

impl OSController {
    pub fn new(
        config: GazaAIConfig,
        memory: Option<MemoryStore>,
        config_dir: Option<PathBuf>,
        dry_run: bool,
    ) -> Self {
        Self {
            config,
            memory,
            config_dir,
            dry_run,
        }
    }

    fn run_cmd(&self, program: &str, args: &[&str], detach: bool) -> (i32, String) {
        if self.dry_run {
            return (0, format!("[dry-run] {program} {}", args.join(" ")));
        }
        if detach {
            match Command::new(program)
                .args(args)
                .stdin(Stdio::null())
                .stdout(Stdio::null())
                .stderr(Stdio::null())
                .spawn()
            {
                Ok(_) => (0, String::new()),
                Err(e) => (1, e.to_string()),
            }
        } else {
            match Command::new(program).args(args).output() {
                Ok(out) => {
                    let code = out.status.code().unwrap_or(1);
                    let txt = if !out.stdout.is_empty() {
                        String::from_utf8_lossy(&out.stdout).trim().to_string()
                    } else {
                        String::from_utf8_lossy(&out.stderr).trim().to_string()
                    };
                    (code, txt)
                }
                Err(e) => (1, e.to_string()),
            }
        }
    }

    fn discover_desktop_app(&self, query: &str) -> Option<String> {
        let q = query.trim().to_lowercase();
        let home = PathBuf::from(env::var("HOME").unwrap_or_default());
        let dirs = [
            home.join(".local/share/applications"),
            PathBuf::from("/usr/share/applications"),
            PathBuf::from("/var/lib/flatpak/exports/share/applications"),
        ];
        for d in dirs {
            let Ok(entries) = fs::read_dir(d) else { continue };
            for entry in entries.flatten() {
                let path = entry.path();
                if path.extension().and_then(|s| s.to_str()) != Some("desktop") {
                    continue;
                }
                let fname = path.file_name().and_then(|s| s.to_str()).unwrap_or_default();
                if fname.to_lowercase().contains(&q) {
                    return Some(fname.to_string());
                }
                if let Ok(text) = fs::read_to_string(&path) {
                    for line in text.lines() {
                        if let Some(name) = line.strip_prefix("Name=") {
                            if name.to_lowercase().contains(&q) {
                                return Some(fname.to_string());
                            }
                        }
                    }
                }
            }
        }
        None
    }

    pub fn execute(
        &mut self,
        action: &str,
        params: &BTreeMap<String, Value>,
        confirmed: bool,
    ) -> ActionResult {
        let res = match action {
            "open_app" => {
                let r = self.act_open_app(params);
                if r.ok {
                    if let (Some(ref mem), Some(app)) = (&self.memory, params.get("app").and_then(Value::as_str)) {
                        mem.set_context("last_app", app);
                    }
                }
                r
            }
            "close_app" => self.act_close_app(params),
            "create_folder" => self.act_create_folder(params),
            "rename_path" => self.act_rename_path(params),
            "delete_path" => self.act_delete_path(params, confirmed),
            "set_volume" => self.act_set_volume(params),
            "media_control" => self.act_media_control(params),
            "set_brightness" => self.act_set_brightness(params),
            "set_theme" => self.act_set_theme(params),
            "set_wifi" => self.act_set_wifi(params),
            "set_bluetooth" => self.act_set_bluetooth(params),
            "lock_screen" => self.act_lock_screen(),
            "take_screenshot" => self.act_take_screenshot(),
            "web_search" => self.act_web_search(params),
            "open_url" => self.act_open_url(params),
            "find_file" => self.act_find_file(params),
            "system_status" => self.act_system_status(),
            "tell_time" => self.act_tell_time(),
            "power_action" => self.act_power_action(params, confirmed),
            "change_hotword" => self.act_change_hotword(params),
            "set_silence_timeout" => self.act_set_silence_timeout(params),
            "set_language" => self.act_set_language(params),
            "set_provider" => self.act_set_provider(params),
            "remember_fact" => self.act_remember_fact(params),
            "recall_facts" => self.act_recall_facts(params),
            "smart_mode" => {
                let mode = params.get("mode").and_then(Value::as_str).unwrap_or("normal");
                let msg = crate::features::activate_smart_mode(
                    mode,
                    &mut self.config,
                    self.config_dir.as_deref(),
                    self.memory.as_ref(),
                    self.dry_run,
                );
                ActionResult { ok: true, message: msg, action: "smart_mode".into(), needs_confirmation: false, pending_action: None }
            }
            "os_doctor" => {
                let heal = params.get("heal").and_then(Value::as_bool).unwrap_or(false);
                let msg = if heal {
                    crate::features::auto_heal_system(self.dry_run)
                } else {
                    crate::features::run_os_doctor().summary_text
                };
                ActionResult { ok: true, message: msg, action: "os_doctor".into(), needs_confirmation: false, pending_action: None }
            }
            "privacy_shield" => {
                let enable = params.get("enable").and_then(Value::as_bool).unwrap_or(!self.config.privacy_shield_active);
                let msg = crate::features::set_privacy_shield(
                    enable,
                    &mut self.config,
                    self.config_dir.as_deref(),
                    self.dry_run,
                );
                ActionResult { ok: true, message: msg, action: "privacy_shield".into(), needs_confirmation: false, pending_action: None }
            }
            "live_subtitles" => {
                let state = params.get("state").and_then(Value::as_str).unwrap_or("toggle");
                let lang = params.get("lang").and_then(Value::as_str);
                let msg = if self.dry_run {
                    format!("[dry-run] live_subtitles({state})")
                } else {
                    match state {
                        "start" | "on" => crate::features::start_live_subtitles(lang),
                        "stop" | "off" => crate::features::stop_live_subtitles(),
                        _ => crate::features::toggle_live_subtitles(lang),
                    }
                };
                ActionResult { ok: true, message: msg, action: "live_subtitles".into(), needs_confirmation: false, pending_action: None }
            }
            "translate_screen" => {
                let lang = params.get("lang").and_then(Value::as_str);
                let msg = if self.dry_run {
                    "[dry-run] translate_screen".into()
                } else {
                    crate::features::translate_screen_now(&self.config, lang)
                };
                ActionResult { ok: true, message: msg, action: "translate_screen".into(), needs_confirmation: false, pending_action: None }
            }
            "teach_skill" => {
                let mode = params.get("mode").and_then(Value::as_str).unwrap_or("start");
                let name = params.get("name").and_then(Value::as_str).unwrap_or("custom skill");
                let msg = if mode == "stop" {
                    let mem = self.memory.clone().unwrap_or_else(|| MemoryStore::new(None));
                    crate::features::stop_teach_skill(&mem)
                } else if self.dry_run {
                    format!("[dry-run] start_teach_skill({name})")
                } else {
                    crate::features::start_teach_skill(name)
                };
                ActionResult { ok: true, message: msg, action: "teach_skill".into(), needs_confirmation: false, pending_action: None }
            }
            "run_skill" => {
                let name = params.get("name").and_then(Value::as_str).unwrap_or("");
                let mem = self.memory.clone().unwrap_or_else(|| MemoryStore::new(None));
                let (ok, msg) = crate::features::run_learned_skill(name, &self.config, &mem, self.dry_run, |_| {});
                ActionResult { ok, message: msg, action: "run_skill".into(), needs_confirmation: false, pending_action: None }
            }
            "semantic_search" => {
                let q = params.get("query").and_then(Value::as_str).unwrap_or("");
                let mem = self.memory.clone().unwrap_or_else(|| MemoryStore::new(None));
                let hits = crate::features::search_files_semantic(q, None, &mem);
                let msg = if hits.is_empty() {
                    format!("No indexed local files matched '{q}'.")
                } else {
                    let lines: Vec<String> = hits
                        .iter()
                        .map(|f| format!("• [{}] {} ({})", f.category, f.filename, f.path))
                        .collect();
                    format!("Matching local files for '{q}':\n{}", lines.join("\n"))
                };
                ActionResult { ok: true, message: msg, action: "semantic_search".into(), needs_confirmation: false, pending_action: None }
            }
            "organize_downloads" => {
                let msg = crate::features::organize_downloads(None, self.dry_run);
                ActionResult { ok: true, message: msg, action: "organize_downloads".into(), needs_confirmation: false, pending_action: None }
            }
            "analyze_clipboard" => {
                let mem = self.memory.clone().unwrap_or_else(|| MemoryStore::new(None));
                let txt = params.get("text").and_then(Value::as_str);
                let msg = crate::features::analyze_clipboard(&self.config, &mem, txt);
                ActionResult { ok: true, message: msg, action: "analyze_clipboard".into(), needs_confirmation: false, pending_action: None }
            }
            "query_recall" => {
                let q = params.get("query").and_then(Value::as_str).unwrap_or("");
                let mem = self.memory.clone().unwrap_or_else(|| MemoryStore::new(None));
                let msg = crate::features::query_recall(q, &mem);
                ActionResult { ok: true, message: msg, action: "query_recall".into(), needs_confirmation: false, pending_action: None }
            }
            "run_command" => self.act_run_command(params, confirmed),
            "reply" => ActionResult {
                ok: true,
                message: params
                    .get("text")
                    .and_then(Value::as_str)
                    .unwrap_or("How can I help?")
                    .to_string(),
                action: "reply".into(),
                needs_confirmation: false,
                pending_action: None,
            },
            other => ActionResult {
                ok: false,
                message: format!("Unsupported action: {other}"),
                action: other.into(),
                needs_confirmation: false,
                pending_action: None,
            },
        };

        if res.ok && self.config.learning_enabled {
            if let Some(ref mem) = self.memory {
                let target = params
                    .get("app")
                    .or_else(|| params.get("mode"))
                    .or_else(|| params.get("command"))
                    .and_then(Value::as_str)
                    .unwrap_or(action);
                let meta = Value::Object(params.clone()).to_json_string();
                mem.record_event(&format!("action:{action}"), target, &meta);
            }
        }
        res
    }

    fn ok(&self, action: &str, msg: impl Into<String>) -> ActionResult {
        ActionResult {
            ok: true,
            message: msg.into(),
            action: action.into(),
            needs_confirmation: false,
            pending_action: None,
        }
    }

    fn err(&self, action: &str, msg: impl Into<String>) -> ActionResult {
        ActionResult {
            ok: false,
            message: msg.into(),
            action: action.into(),
            needs_confirmation: false,
            pending_action: None,
        }
    }

    fn desktop_file_exists(&self, desktop_id: &str) -> bool {
        let home = PathBuf::from(env::var("HOME").unwrap_or_default());
        [
            home.join(".local/share/applications").join(desktop_id),
            PathBuf::from("/usr/share/applications").join(desktop_id),
            PathBuf::from("/var/lib/flatpak/exports/share/applications").join(desktop_id),
        ]
        .iter()
        .any(|p| p.is_file())
    }

    fn act_open_app(&self, params: &BTreeMap<String, Value>) -> ActionResult {
        let app = params
            .get("app")
            .and_then(Value::as_str)
            .unwrap_or("")
            .trim()
            .to_lowercase();
        if app.is_empty() {
            return self.err("open_app", "Which app should I open?");
        }
        if let Some((desktop_id, fallback_bin)) = app_alias(&app) {
            if !self.dry_run && command_exists("gtk-launch") && self.desktop_file_exists(desktop_id) {
                let (rc, _) = self.run_cmd("gtk-launch", &[desktop_id], true);
                if rc == 0 {
                    return self.ok("open_app", format!("Opening {app}."));
                }
            }
            let parts: Vec<&str> = fallback_bin.split_whitespace().collect();
            if self.dry_run || command_exists(parts[0]) {
                self.run_cmd(parts[0], &parts[1..], true);
                return self.ok("open_app", format!("Opening {app}."));
            }
        }
        if let Some(desktop) = self.discover_desktop_app(&app) {
            self.run_cmd("gtk-launch", &[&desktop], true);
            return self.ok("open_app", format!("Opening {app}."));
        }
        if self.dry_run || command_exists(&app) {
            self.run_cmd(&app, &[], true);
            return self.ok("open_app", format!("Launching {app}."));
        }
        self.err("open_app", format!("I couldn't find an installed app named '{app}'."))
    }

    fn act_close_app(&self, params: &BTreeMap<String, Value>) -> ActionResult {
        let mut app = params
            .get("app")
            .and_then(Value::as_str)
            .unwrap_or("")
            .trim()
            .to_lowercase();
        if matches!(app.as_str(), "it" | "that" | "that app" | "this app" | "this") {
            if let Some(ref mem) = self.memory {
                if let Some(last) = mem.get_context("last_app") {
                    app = last.to_lowercase();
                }
            }
        }
        if app.is_empty() {
            return self.err("close_app", "Which app should I close?");
        }
        if self.dry_run {
            return self.ok("close_app", format!("Closed {app}."));
        }

        let base_token = app_alias(&app)
            .map(|(_, b)| b.split_whitespace().next().unwrap_or(&app))
            .unwrap_or(&app);
        let short = Path::new(base_token)
            .file_name()
            .and_then(|s| s.to_str())
            .unwrap_or(base_token)
            .to_lowercase();

        // Match both /proc/<pid>/comm and /proc/<pid>/cmdline (e.g. Mozilla Firefox runs as firefox-bin / MainThread!)
        let mut patterns = vec![short.clone()];
        if short == "firefox" {
            patterns.extend(["firefox-bin".into(), "firefox-esr".into(), "/firefox/firefox".into()]);
        } else if short == "libreoffice" {
            patterns.push("soffice.bin".into());
        } else if short == "code" {
            patterns.push("/share/code/code".into());
        }

        let my_pid = std::process::id();
        let mut killed = 0usize;
        if let Ok(rd) = fs::read_dir("/proc") {
            for entry in rd.flatten() {
                let name = entry.file_name();
                let s = name.to_string_lossy();
                let Ok(pid) = s.parse::<u32>() else { continue };
                if pid == my_pid || pid <= 2 {
                    continue;
                }
                let comm = fs::read_to_string(entry.path().join("comm"))
                    .unwrap_or_default()
                    .trim()
                    .to_lowercase();
                let cmdline = fs::read(entry.path().join("cmdline"))
                    .map(|bytes| {
                        bytes
                            .split(|b| *b == 0)
                            .map(|part| String::from_utf8_lossy(part).to_lowercase())
                            .collect::<Vec<_>>()
                            .join(" ")
                    })
                    .unwrap_or_default();

                // Never terminate our own assistant or core desktop shell
                if comm.starts_with("gaza-ai") || cmdline.contains("gaza-ai") || comm == "gnome-shell" {
                    continue;
                }

                let matched = patterns.iter().any(|p| {
                    comm == *p
                        || comm.starts_with(p.as_str())
                        || cmdline.split_whitespace().next().map(|arg0| {
                            Path::new(arg0)
                                .file_name()
                                .and_then(|f| f.to_str())
                                .unwrap_or("")
                                .contains(p.as_str())
                        }).unwrap_or(false)
                });
                if matched {
                    let (rc, _) = self.run_cmd("kill", &["-TERM", &pid.to_string()], false);
                    if rc == 0 {
                        killed += 1;
                    }
                }
            }
        }

        if killed > 0 {
            self.ok("close_app", format!("Closed {app}."))
        } else {
            self.err("close_app", format!("{app} doesn't appear to be running."))
        }
    }

    fn act_set_volume(&self, params: &BTreeMap<String, Value>) -> ActionResult {
        let mode = params
            .get("mode")
            .and_then(Value::as_str)
            .unwrap_or("")
            .to_lowercase();
        match mode.as_str() {
            "mute" => {
                self.run_cmd("wpctl", &["set-mute", "@DEFAULT_AUDIO_SINK@", "1"], false);
                self.ok("set_volume", "Audio muted.")
            }
            "unmute" => {
                self.run_cmd("wpctl", &["set-mute", "@DEFAULT_AUDIO_SINK@", "0"], false);
                self.ok("set_volume", "Audio unmuted.")
            }
            "up" => {
                let step = params.get("step").and_then(Value::as_i64).unwrap_or(10);
                let arg = format!("{step}%+");
                self.run_cmd("wpctl", &["set-volume", "-l", "1.0", "@DEFAULT_AUDIO_SINK@", &arg], false);
                self.ok("set_volume", format!("Increased volume by {step}%."))
            }
            "down" => {
                let step = params.get("step").and_then(Value::as_i64).unwrap_or(10);
                let arg = format!("{step}%-");
                self.run_cmd("wpctl", &["set-volume", "@DEFAULT_AUDIO_SINK@", &arg], false);
                self.ok("set_volume", format!("Decreased volume by {step}%."))
            }
            _ => {
                if let Some(lvl) = params.get("level").and_then(Value::as_i64) {
                    let pct = lvl.clamp(0, 100);
                    let arg = format!("{pct}%");
                    self.run_cmd("wpctl", &["set-volume", "@DEFAULT_AUDIO_SINK@", &arg], false);
                    return self.ok("set_volume", format!("Set volume to {pct}%."));
                }
                self.err("set_volume", "Specify a volume level or up/down/mute.")
            }
        }
    }

    fn act_media_control(&self, params: &BTreeMap<String, Value>) -> ActionResult {
        let cmd = params
            .get("command")
            .and_then(Value::as_str)
            .unwrap_or("play-pause")
            .to_lowercase();
        if !matches!(cmd.as_str(), "play" | "pause" | "play-pause" | "next" | "previous" | "stop") {
            return self.err("media_control", format!("Unknown media command: {cmd}"));
        }
        self.run_cmd("playerctl", &[&cmd], false);
        self.ok("media_control", format!("Media: {cmd}."))
    }

    fn act_set_brightness(&self, params: &BTreeMap<String, Value>) -> ActionResult {
        let mode = params
            .get("mode")
            .and_then(Value::as_str)
            .unwrap_or("")
            .to_lowercase();
        if mode == "up" {
            self.run_cmd("brightnessctl", &["set", "+15%"], false);
            return self.ok("set_brightness", "Increased screen brightness.");
        }
        if mode == "down" {
            self.run_cmd("brightnessctl", &["set", "15%-"], false);
            return self.ok("set_brightness", "Lowered screen brightness.");
        }
        if let Some(lvl) = params.get("level").and_then(Value::as_i64) {
            let pct = lvl.clamp(5, 100);
            let arg = format!("{pct}%");
            self.run_cmd("brightnessctl", &["set", &arg], false);
            return self.ok("set_brightness", format!("Set screen brightness to {pct}%."));
        }
        self.err("set_brightness", "Specify brightness up, down, or percentage.")
    }

    fn act_set_theme(&self, params: &BTreeMap<String, Value>) -> ActionResult {
        let mode = params
            .get("mode")
            .and_then(Value::as_str)
            .unwrap_or("dark")
            .to_lowercase();
        let dark = mode == "dark" || mode == "night";
        let scheme = if dark { "prefer-dark" } else { "default" };
        let gtk = if dark { "Yaru-sage-dark" } else { "Yaru-sage" };
        self.run_cmd("gsettings", &["set", "org.gnome.desktop.interface", "color-scheme", scheme], false);
        self.run_cmd("gsettings", &["set", "org.gnome.desktop.interface", "gtk-theme", gtk], false);
        self.run_cmd("gsettings", &["set", "org.gnome.desktop.interface", "icon-theme", gtk], false);
        let label = if dark { "Night (Dark)" } else { "Day (Light)" };
        self.ok("set_theme", format!("Switched GazaOS to {label} mode."))
    }

    fn act_set_wifi(&self, params: &BTreeMap<String, Value>) -> ActionResult {
        let st = params.get("state").and_then(Value::as_str).unwrap_or("on").to_lowercase();
        let state = if matches!(st.as_str(), "off" | "disable" | "false") { "off" } else { "on" };
        self.run_cmd("nmcli", &["radio", "wifi", state], false);
        self.ok("set_wifi", format!("Turned Wi-Fi {state}."))
    }

    fn act_set_bluetooth(&self, params: &BTreeMap<String, Value>) -> ActionResult {
        let st = params.get("state").and_then(Value::as_str).unwrap_or("on").to_lowercase();
        let state = if matches!(st.as_str(), "off" | "disable" | "false") { "off" } else { "on" };
        self.run_cmd("bluetoothctl", &["power", state], false);
        self.ok("set_bluetooth", format!("Turned Bluetooth {state}."))
    }

    fn act_lock_screen(&self) -> ActionResult {
        self.run_cmd("loginctl", &["lock-session"], false);
        self.ok("lock_screen", "Locking screen.")
    }

    fn act_take_screenshot(&self) -> ActionResult {
        let home = PathBuf::from(env::var("HOME").unwrap_or_else(|_| "/tmp".into()));
        let out_dir = home.join("Pictures").join("Screenshots");
        if !self.dry_run {
            let _ = fs::create_dir_all(&out_dir);
        }
        let target = out_dir.join("gazaos-screenshot.png");
        self.run_cmd("gnome-screenshot", &["-f", target.to_str().unwrap_or_default()], true);
        self.ok("take_screenshot", "Captured screenshot to Pictures/Screenshots.")
    }

    fn act_web_search(&self, params: &BTreeMap<String, Value>) -> ActionResult {
        let q = params.get("query").and_then(Value::as_str).unwrap_or("").trim();
        if q.is_empty() {
            return self.err("web_search", "What would you like me to search for?");
        }
        let url = format!("https://duckduckgo.com/?q={}", url_encode(q));
        self.run_cmd("xdg-open", &[&url], true);
        self.ok("web_search", format!("Searching the web for '{q}'."))
    }

    fn act_open_url(&self, params: &BTreeMap<String, Value>) -> ActionResult {
        let raw = params.get("url").and_then(Value::as_str).unwrap_or("").trim();
        if raw.is_empty() {
            return self.err("open_url", "No URL specified.");
        }
        let url = if raw.starts_with("http://") || raw.starts_with("https://") {
            raw.to_string()
        } else {
            format!("https://{raw}")
        };
        self.run_cmd("xdg-open", &[&url], true);
        self.ok("open_url", format!("Opening {url}."))
    }

    fn act_find_file(&self, params: &BTreeMap<String, Value>) -> ActionResult {
        let q = params.get("query").and_then(Value::as_str).unwrap_or("").trim().to_lowercase();
        if q.is_empty() {
            return self.err("find_file", "Which file should I search for?");
        }
        let home = PathBuf::from(env::var("HOME").unwrap_or_else(|_| "/tmp".into()));
        let mut matches = Vec::new();
        let mut stack = vec![home];
        while let Some(dir) = stack.pop() {
            if matches.len() >= 5 {
                break;
            }
            let Ok(rd) = fs::read_dir(&dir) else { continue };
            for entry in rd.flatten() {
                let path = entry.path();
                let name = path.file_name().and_then(|s| s.to_str()).unwrap_or_default();
                if name.starts_with('.') || matches!(name, "node_modules" | "target" | "__pycache__") {
                    continue;
                }
                if path.is_dir() {
                    stack.push(path);
                } else if name.to_lowercase().contains(&q) {
                    matches.push(path);
                    if matches.len() >= 5 {
                        break;
                    }
                }
            }
        }
        if matches.is_empty() {
            return self.err("find_file", format!("No files matching '{q}' found in your home folder."));
        }
        if params.get("open_first").and_then(Value::as_bool).unwrap_or(false) {
            self.run_cmd("xdg-open", &[matches[0].to_str().unwrap_or_default()], true);
        }
        let names: Vec<&str> = matches
            .iter()
            .filter_map(|p| p.file_name().and_then(|s| s.to_str()))
            .collect();
        self.ok("find_file", format!("Found {} file(s): {}", names.len(), names.join(", ")))
    }

    fn act_system_status(&self) -> ActionResult {
        let load = fs::read_to_string("/proc/loadavg")
            .ok()
            .and_then(|s| s.split_whitespace().next().map(String::from))
            .unwrap_or_else(|| "0.00".into());
        let mut parts = vec![format!("CPU load {load}")];
        if let Ok(rd) = fs::read_dir("/sys/class/power_supply") {
            for entry in rd.flatten() {
                let name = entry.file_name();
                if name.to_string_lossy().starts_with("BAT") {
                    if let Ok(cap) = fs::read_to_string(entry.path().join("capacity")) {
                        parts.push(format!("battery {}%", cap.trim()));
                        break;
                    }
                }
            }
        }
        self.ok("system_status", format!("System status: {}.", parts.join(", ")))
    }

    fn act_power_action(&self, params: &BTreeMap<String, Value>, confirmed: bool) -> ActionResult {
        let mode = params
            .get("mode")
            .and_then(Value::as_str)
            .unwrap_or("suspend")
            .to_lowercase();
        if !matches!(mode.as_str(), "suspend" | "reboot" | "poweroff" | "shutdown") {
            return self.err("power_action", format!("Unknown power mode: {mode}"));
        }
        if self.config.confirm_destructive_actions && !confirmed {
            let mut p = BTreeMap::new();
            p.insert("mode".into(), Value::String(mode.clone()));
            return ActionResult {
                ok: false,
                message: format!("Please confirm you want to {mode} the computer."),
                action: "power_action".into(),
                needs_confirmation: true,
                pending_action: Some(PendingAction {
                    action: "power_action".into(),
                    params: p,
                }),
            };
        }
        let arg = if mode == "shutdown" { "poweroff" } else { mode.as_str() };
        self.run_cmd("systemctl", &[arg], false);
        self.ok("power_action", format!("Initiating system {mode}."))
    }

    fn act_change_hotword(&mut self, params: &BTreeMap<String, Value>) -> ActionResult {
        let hw = params.get("hotword").and_then(Value::as_str).unwrap_or("").trim();
        match self.config.set_hotword(hw, self.config_dir.as_deref()) {
            Ok(updated) => self.ok(
                "change_hotword",
                format!("Hotword updated! From now on, say '{updated}' to wake me."),
            ),
            Err(e) => self.err("change_hotword", e),
        }
    }

    fn act_set_silence_timeout(&mut self, params: &BTreeMap<String, Value>) -> ActionResult {
        let secs = params.get("seconds").and_then(Value::as_i64).unwrap_or(10);
        match self
            .config
            .set_silence_timeout(secs.max(0) as u64, self.config_dir.as_deref())
        {
            Ok(v) => self.ok(
                "set_silence_timeout",
                format!("Continuous conversation silence timeout set to {v} seconds."),
            ),
            Err(e) => self.err("set_silence_timeout", e),
        }
    }

    fn act_set_language(&mut self, params: &BTreeMap<String, Value>) -> ActionResult {
        let lang = params.get("language").and_then(Value::as_str).unwrap_or("auto");
        match self.config.set_language(lang, self.config_dir.as_deref()) {
            Ok(v) => self.ok(
                "set_language",
                if v == "auto" {
                    "Language set to automatic detection (all languages supported).".into()
                } else {
                    format!("Preferred speech language set to '{v}'.")
                },
            ),
            Err(e) => self.err("set_language", e),
        }
    }

    fn act_tell_time(&self) -> ActionResult {
        let (_, out) = self.run_cmd("date", &["+%A, %B %d, %Y at %I:%M %p"], false);
        let msg = if out.is_empty() {
            "Unable to read system clock.".into()
        } else {
            format!("It is {out}.")
        };
        self.ok("tell_time", msg)
    }

    fn act_set_provider(&mut self, params: &BTreeMap<String, Value>) -> ActionResult {
        let prov = params
            .get("provider")
            .and_then(Value::as_str)
            .unwrap_or("")
            .trim()
            .to_lowercase();
        if !matches!(
            prov.as_str(),
            "auto" | "claude" | "gemini" | "openai" | "ollama" | "builtin"
        ) {
            return self.err("set_provider", format!("Unsupported provider: {prov}"));
        }
        self.config.ai_provider = prov.clone();
        let _ = self.config.save(self.config_dir.as_deref());
        self.ok("set_provider", format!("Switched Gaza AI backend to '{prov}'."))
    }

    fn act_remember_fact(&self, params: &BTreeMap<String, Value>) -> ActionResult {
        let fact = params.get("fact").and_then(Value::as_str).unwrap_or("").trim();
        if fact.is_empty() {
            return self.err("remember_fact", "What should I remember?");
        }
        let key = params
            .get("key")
            .and_then(Value::as_str)
            .filter(|s| !s.trim().is_empty())
            .map(String::from)
            .unwrap_or_else(|| {
                let mut h: u64 = 1469598103934665603;
                for b in fact.as_bytes() {
                    h ^= *b as u64;
                    h = h.wrapping_mul(1099511628211);
                }
                format!("note_{}", h % 100_000)
            });
        if let Some(ref mem) = self.memory {
            mem.set_fact(&key, fact, "user", 1.0);
        }
        self.ok("remember_fact", format!("Got it — I'll remember: {fact}"))
    }

    fn act_recall_facts(&self, params: &BTreeMap<String, Value>) -> ActionResult {
        let query = params.get("query").and_then(Value::as_str).unwrap_or("").trim();
        let Some(ref mem) = self.memory else {
            return self.err("recall_facts", "Memory storage is not enabled.");
        };
        let facts = mem.search_facts(query);
        if facts.is_empty() {
            return self.ok("recall_facts", "I haven't stored any matching knowledge yet.");
        }
        let summary: Vec<String> = facts.into_iter().take(5).map(|f| f.value).collect();
        self.ok("recall_facts", format!("Here is what I remember: {}", summary.join("; ")))
    }

    fn act_run_command(&self, params: &BTreeMap<String, Value>, confirmed: bool) -> ActionResult {
        let command = params.get("command").and_then(Value::as_str).unwrap_or("").trim();
        if command.is_empty() {
            return self.err("run_command", "No shell command provided.");
        }
        if !self.config.allow_shell_commands {
            return self.err("run_command", "Shell execution is disabled in Gaza AI Settings.");
        }
        if self.config.confirm_destructive_actions && is_dangerous_command(command) && !confirmed {
            let mut p = BTreeMap::new();
            p.insert("command".into(), Value::String(command.to_string()));
            return ActionResult {
                ok: false,
                message: format!("Safety check: please confirm before running '{command}'."),
                action: "run_command".into(),
                needs_confirmation: true,
                pending_action: Some(PendingAction {
                    action: "run_command".into(),
                    params: p,
                }),
            };
        }
        let (rc, out) = self.run_cmd("bash", &["-lc", command], false);
        if rc == 0 {
            let snippet = if out.len() > 220 {
                format!("{}...", &out[..220])
            } else if out.is_empty() {
                format!("Executed '{command}'.")
            } else {
                out
            };
            self.ok("run_command", snippet)
        } else {
            self.err("run_command", format!("Command failed (exit {rc}): {out}"))
        }
    }

    fn resolve_base_dir(&self, location: &str) -> PathBuf {
        let home = PathBuf::from(env::var("HOME").unwrap_or_else(|_| "/tmp".into()));
        match location.trim().to_lowercase().as_str() {
            "desktop" => home.join("Desktop"),
            "documents" => home.join("Documents"),
            "downloads" => home.join("Downloads"),
            "home" => home,
            other if !other.is_empty() => {
                if let Some(rest) = other.strip_prefix("~/") {
                    home.join(rest)
                } else if other.starts_with('/') {
                    PathBuf::from(other)
                } else {
                    home.join(other)
                }
            }
            _ => {
                let desktop = home.join("Desktop");
                if desktop.is_dir() {
                    desktop
                } else {
                    home
                }
            }
        }
    }

    fn act_create_folder(&self, params: &BTreeMap<String, Value>) -> ActionResult {
        let raw_name = params
            .get("name")
            .or_else(|| params.get("path"))
            .and_then(Value::as_str)
            .unwrap_or("")
            .trim();
        if raw_name.is_empty() {
            return self.err("create_folder", "What should I name the folder?");
        }
        let location = params
            .get("location")
            .and_then(Value::as_str)
            .unwrap_or("");
        let home = PathBuf::from(env::var("HOME").unwrap_or_else(|_| "/tmp".into()));
        let target = if let Some(rest) = raw_name.strip_prefix("~/") {
            home.join(rest)
        } else if raw_name.starts_with('/') {
            PathBuf::from(raw_name)
        } else {
            self.resolve_base_dir(location).join(raw_name)
        };

        let target_str = target.to_string_lossy().to_string();
        if !self.dry_run {
            if let Err(e) = fs::create_dir_all(&target) {
                return self.err(
                    "create_folder",
                    format!("Could not create folder '{target_str}': {e}"),
                );
            }
        }
        if let Some(ref mem) = self.memory {
            mem.set_context("last_folder", &target_str);
            mem.set_context("last_path", &target_str);
        }
        self.ok("create_folder", format!("Created folder '{target_str}'."))
    }

    fn act_rename_path(&self, params: &BTreeMap<String, Value>) -> ActionResult {
        let from_raw = params
            .get("from")
            .and_then(Value::as_str)
            .unwrap_or("that")
            .trim();
        let to_raw = params
            .get("to")
            .and_then(Value::as_str)
            .unwrap_or("")
            .trim();
        if to_raw.is_empty() {
            return self.err("rename_path", "What new name should I rename it to?");
        }

        let home = PathBuf::from(env::var("HOME").unwrap_or_else(|_| "/tmp".into()));
        let src_path = if from_raw.is_empty()
            || matches!(
                from_raw.to_lowercase().as_str(),
                "that" | "it" | "that folder" | "the folder" | "that file" | "the file"
            ) {
            let ctx = self
                .memory
                .as_ref()
                .and_then(|m| m.get_context("last_path").or_else(|| m.get_context("last_folder")));
            let Some(p) = ctx else {
                return self.err(
                    "rename_path",
                    "I don't know which folder or file you mean yet. Tell me its name first.",
                );
            };
            PathBuf::from(p)
        } else if let Some(rest) = from_raw.strip_prefix("~/") {
            home.join(rest)
        } else if from_raw.starts_with('/') {
            PathBuf::from(from_raw)
        } else {
            let desktop_cand = home.join("Desktop").join(from_raw);
            let home_cand = home.join(from_raw);
            if desktop_cand.exists() {
                desktop_cand
            } else if home_cand.exists() {
                home_cand
            } else if let Some(last) = self.memory.as_ref().and_then(|m| m.get_context("last_folder")) {
                let p = PathBuf::from(&last);
                if p.file_name().and_then(|n| n.to_str()).map(|n| n.eq_ignore_ascii_case(from_raw)).unwrap_or(false) {
                    p
                } else {
                    p.parent().map(|par| par.join(from_raw)).unwrap_or(home_cand)
                }
            } else {
                home_cand
            }
        };

        let dst_path = if let Some(rest) = to_raw.strip_prefix("~/") {
            home.join(rest)
        } else if to_raw.starts_with('/') {
            PathBuf::from(to_raw)
        } else {
            src_path
                .parent()
                .map(|p| p.join(to_raw))
                .unwrap_or_else(|| PathBuf::from(to_raw))
        };

        let src_str = src_path.to_string_lossy().to_string();
        let dst_str = dst_path.to_string_lossy().to_string();
        if !self.dry_run {
            if !src_path.exists() {
                return self.err("rename_path", format!("Could not find '{src_str}' to rename."));
            }
            if let Err(e) = fs::rename(&src_path, &dst_path) {
                return self.err("rename_path", format!("Failed renaming '{src_str}' to '{dst_str}': {e}"));
            }
        }
        if let Some(ref mem) = self.memory {
            mem.set_context("last_path", &dst_str);
            if dst_path.is_dir() || self.dry_run {
                mem.set_context("last_folder", &dst_str);
            }
        }
        self.ok("rename_path", format!("Renamed '{src_str}' to '{dst_str}'."))
    }

    fn act_delete_path(&self, params: &BTreeMap<String, Value>, confirmed: bool) -> ActionResult {
        let raw = params
            .get("path")
            .and_then(Value::as_str)
            .unwrap_or("that")
            .trim();
        let target = if raw.is_empty() || matches!(raw.to_lowercase().as_str(), "that" | "it") {
            let Some(p) = self.memory.as_ref().and_then(|m| m.get_context("last_path")) else {
                return self.err("delete_path", "Which file or folder should I delete?");
            };
            PathBuf::from(p)
        } else {
            PathBuf::from(raw)
        };
        let target_str = target.to_string_lossy().to_string();
        if self.config.confirm_destructive_actions && !confirmed {
            let mut p = BTreeMap::new();
            p.insert("path".into(), Value::String(target_str.clone()));
            return ActionResult {
                ok: false,
                message: format!("Safety check: please say 'confirm' to delete '{target_str}'."),
                action: "delete_path".into(),
                needs_confirmation: true,
                pending_action: Some(PendingAction {
                    action: "delete_path".into(),
                    params: p,
                }),
            };
        }
        if !self.dry_run && target.exists() {
            let res = if target.is_dir() {
                fs::remove_dir_all(&target)
            } else {
                fs::remove_file(&target)
            };
            if let Err(e) = res {
                return self.err("delete_path", format!("Failed deleting '{target_str}': {e}"));
            }
        }
        self.ok("delete_path", format!("Deleted '{target_str}'."))
    }
}

pub fn title_case(s: &str) -> String {
    s.split_whitespace()
        .map(|w| {
            let mut chars = w.chars();
            match chars.next() {
                Some(first) => first.to_uppercase().collect::<String>() + chars.as_str(),
                None => String::new(),
            }
        })
        .collect::<Vec<_>>()
        .join(" ")
}

pub fn action_result_to_json(res: &ActionResult) -> Value {
    json::obj(vec![
        ("ok", Value::Bool(res.ok)),
        ("action", Value::String(res.action.clone())),
        ("message", Value::String(res.message.clone())),
        ("needs_confirmation", Value::Bool(res.needs_confirmation)),
    ])
}
