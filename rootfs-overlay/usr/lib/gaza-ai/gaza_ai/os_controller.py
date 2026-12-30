"""Full OS Control Dispatcher for GazaOS 26.04 LTS (apps, audio, display, network, files, power, shell)."""

from __future__ import annotations

import os
import re
import shutil
import subprocess
import urllib.parse
from dataclasses import dataclass, field
from pathlib import Path
from typing import Any, Callable, Optional

from .config import GazaAIConfig

APP_ALIASES: dict[str, tuple[str, str]] = {
    "firefox": ("firefox.desktop", "firefox"),
    "browser": ("firefox.desktop", "firefox"),
    "web": ("firefox.desktop", "firefox"),
    "files": ("org.gnome.Nautilus.desktop", "nautilus"),
    "file manager": ("org.gnome.Nautilus.desktop", "nautilus"),
    "nautilus": ("org.gnome.Nautilus.desktop", "nautilus"),
    "terminal": ("org.gnome.Ptyxis.desktop", "ptyxis"),
    "ptyxis": ("org.gnome.Ptyxis.desktop", "ptyxis"),
    "console": ("org.gnome.Ptyxis.desktop", "ptyxis"),
    "vs code": ("code.desktop", "code"),
    "vscode": ("code.desktop", "code"),
    "visual studio code": ("code.desktop", "code"),
    "code": ("code.desktop", "code"),
    "settings": ("org.gnome.Settings.desktop", "gnome-control-center"),
    "system settings": ("org.gnome.Settings.desktop", "gnome-control-center"),
    "software": ("org.gnome.Software.desktop", "gnome-software"),
    "app store": ("org.gnome.Software.desktop", "gnome-software"),
    "libreoffice": ("libreoffice-startcenter.desktop", "libreoffice"),
    "writer": ("libreoffice-writer.desktop", "libreoffice --writer"),
    "calc": ("libreoffice-calc.desktop", "libreoffice --calc"),
    "vlc": ("vlc.desktop", "vlc"),
    "media player": ("vlc.desktop", "vlc"),
    "gimp": ("gimp.desktop", "gimp"),
    "calculator": ("org.gnome.Calculator.desktop", "gnome-calculator"),
    "text editor": ("org.gnome.TextEditor.desktop", "gnome-text-editor"),
    "editor": ("org.gnome.TextEditor.desktop", "gnome-text-editor"),
    "system monitor": ("org.gnome.SystemMonitor.desktop", "gnome-system-monitor"),
    "tweaks": ("org.gnome.tweaks.desktop", "gnome-tweaks"),
    "welcome": ("gazaos-welcome.desktop", "/usr/local/bin/gazaos-welcome"),
    "gaza ai": ("gaza-ai-settings.desktop", "/usr/local/bin/gaza-ai-settings"),
    "ai settings": ("gaza-ai-settings.desktop", "/usr/local/bin/gaza-ai-settings"),
}

DANGEROUS_SHELL_PATTERNS = [
    re.compile(r"\brm\s+-[^\s]*r[^\s]*f", re.IGNORECASE),
    re.compile(r"\bmkfs\b", re.IGNORECASE),
    re.compile(r"\bdd\s+if=", re.IGNORECASE),
    re.compile(r"\b(shutdown|reboot|poweroff|halt)\b", re.IGNORECASE),
    re.compile(r"\b(sudo|pkexec)\b", re.IGNORECASE),
    re.compile(r":\(\)\s*\{\s*:\|:\s*&\s*\};:", re.IGNORECASE),
]


def is_dangerous_command(cmd: str) -> bool:
    return any(pat.search(cmd) for pat in DANGEROUS_SHELL_PATTERNS)


@dataclass
class ActionResult:
    ok: bool
    message: str
    action: str
    needs_confirmation: bool = False
    pending_action: dict[str, Any] = field(default_factory=dict)
    data: dict[str, Any] = field(default_factory=dict)


class OSController:
    """Executes structured OS control intents safely across GNOME 50, PipeWire, NetworkManager, and shell."""

    def __init__(
        self,
        config: GazaAIConfig,
        memory: Any = None,
        config_dir: Optional[Path] = None,
        dry_run: bool = False,
        confirm_callback: Optional[Callable[[str], bool]] = None,
    ) -> None:
        self.config = config
        self.memory = memory
        self.config_dir = config_dir
        self.dry_run = dry_run
        self.confirm_callback = confirm_callback

    def _run(self, cmd: list[str], detach: bool = False) -> tuple[int, str]:
        if self.dry_run:
            return 0, f"[dry-run] {' '.join(cmd)}"
        try:
            if detach:
                subprocess.Popen(
                    cmd,
                    stdout=subprocess.DEVNULL,
                    stderr=subprocess.DEVNULL,
                    start_new_session=True,
                )
                return 0, ""
            proc = subprocess.run(cmd, capture_output=True, text=True, timeout=20, check=False)
            return proc.returncode, (proc.stdout or proc.stderr).strip()
        except Exception as exc:
            return 1, str(exc)

    def _discover_desktop_app(self, query: str) -> Optional[str]:
        q = query.strip().lower()
        search_dirs = [
            Path.home() / ".local/share/applications",
            Path("/usr/share/applications"),
            Path("/var/lib/flatpak/exports/share/applications"),
        ]
        for d in search_dirs:
            if not d.is_dir():
                continue
            for desktop in d.glob("*.desktop"):
                stem = desktop.stem.lower()
                if q == stem or q in stem:
                    return desktop.name
                try:
                    text = desktop.read_text(encoding="utf-8", errors="ignore")
                    for line in text.splitlines():
                        if line.startswith("Name=") and q in line[5:].lower():
                            return desktop.name
                except OSError:
                    continue
        return None

    def execute(self, action: str, params: dict[str, Any], confirmed: bool = False) -> ActionResult:
        handler = getattr(self, f"_act_{action}", None)
        if handler is None:
            return ActionResult(ok=False, message=f"Unsupported action: {action}", action=action)
        result: ActionResult = handler(params, confirmed=confirmed)
        if result.ok and self.memory is not None and self.config.learning_enabled:
            try:
                target = str(params.get("app") or params.get("mode") or params.get("command") or action)
                self.memory.record_event(event_type=f"action:{action}", target=target, metadata=params)
            except Exception:
                pass
        return result

    def _act_open_app(self, params: dict[str, Any], confirmed: bool = False) -> ActionResult:
        app_query = str(params.get("app", "")).strip().lower()
        if not app_query:
            return ActionResult(ok=False, message="Which app should I open?", action="open_app")

        if app_query in APP_ALIASES:
            desktop_id, fallback_bin = APP_ALIASES[app_query]
            if not self.dry_run and shutil.which("gtk-launch"):
                rc, _ = self._run(["gtk-launch", desktop_id], detach=True)
                if rc == 0:
                    return ActionResult(ok=True, message=f"Opening {app_query}.", action="open_app", data={"app": app_query})
            bin_parts = fallback_bin.split()
            self._run(bin_parts, detach=True)
            return ActionResult(ok=True, message=f"Opening {app_query}.", action="open_app", data={"app": app_query})

        desktop_match = self._discover_desktop_app(app_query)
        if desktop_match:
            self._run(["gtk-launch", desktop_match], detach=True)
            return ActionResult(ok=True, message=f"Opening {app_query}.", action="open_app", data={"desktop": desktop_match})

        if shutil.which(app_query) or self.dry_run:
            self._run([app_query], detach=True)
            return ActionResult(ok=True, message=f"Launching {app_query}.", action="open_app", data={"bin": app_query})

        return ActionResult(ok=False, message=f"I couldn't find an installed app named '{app_query}'.", action="open_app")

    def _act_close_app(self, params: dict[str, Any], confirmed: bool = False) -> ActionResult:
        app_query = str(params.get("app", "")).strip().lower()
        if not app_query:
            return ActionResult(ok=False, message="Which app should I close?", action="close_app")
        proc_name = APP_ALIASES.get(app_query, ("", app_query))[1].split()[0]
        proc_name = Path(proc_name).name
        rc, _ = self._run(["pkill", "-x", proc_name])
        if rc == 0 or self.dry_run:
            return ActionResult(ok=True, message=f"Closed {app_query}.", action="close_app")
        return ActionResult(ok=False, message=f"{app_query} doesn't appear to be running.", action="close_app")

    def _act_set_volume(self, params: dict[str, Any], confirmed: bool = False) -> ActionResult:
        mode = str(params.get("mode", "")).lower()
        level = params.get("level")
        if mode == "mute":
            self._run(["wpctl", "set-mute", "@DEFAULT_AUDIO_SINK@", "1"])
            return ActionResult(ok=True, message="Audio muted.", action="set_volume")
        if mode == "unmute":
            self._run(["wpctl", "set-mute", "@DEFAULT_AUDIO_SINK@", "0"])
            return ActionResult(ok=True, message="Audio unmuted.", action="set_volume")
        if mode == "up":
            step = int(params.get("step", 10))
            self._run(["wpctl", "set-volume", "-l", "1.0", "@DEFAULT_AUDIO_SINK@", f"{step}%+"])
            return ActionResult(ok=True, message=f"Increased volume by {step}%.", action="set_volume")
        if mode == "down":
            step = int(params.get("step", 10))
            self._run(["wpctl", "set-volume", "@DEFAULT_AUDIO_SINK@", f"{step}%-"])
            return ActionResult(ok=True, message=f"Decreased volume by {step}%.", action="set_volume")
        if level is not None:
            pct = max(0, min(100, int(level)))
            self._run(["wpctl", "set-volume", "@DEFAULT_AUDIO_SINK@", f"{pct}%"])
            return ActionResult(ok=True, message=f"Set volume to {pct}%.", action="set_volume", data={"level": pct})
        return ActionResult(ok=False, message="Please specify a volume level or direction.", action="set_volume")

    def _act_media_control(self, params: dict[str, Any], confirmed: bool = False) -> ActionResult:
        cmd = str(params.get("command", "play-pause")).lower()
        if cmd not in {"play", "pause", "play-pause", "next", "previous", "stop"}:
            return ActionResult(ok=False, message=f"Unknown media command: {cmd}", action="media_control")
        self._run(["playerctl", cmd])
        return ActionResult(ok=True, message=f"Media: {cmd}.", action="media_control")

    def _act_set_brightness(self, params: dict[str, Any], confirmed: bool = False) -> ActionResult:
        mode = str(params.get("mode", "")).lower()
        level = params.get("level")
        if mode == "up":
            self._run(["brightnessctl", "set", "+15%"])
            return ActionResult(ok=True, message="Increased screen brightness.", action="set_brightness")
        if mode == "down":
            self._run(["brightnessctl", "set", "15%-"])
            return ActionResult(ok=True, message="Lowered screen brightness.", action="set_brightness")
        if level is not None:
            pct = max(5, min(100, int(level)))
            self._run(["brightnessctl", "set", f"{pct}%"])
            return ActionResult(ok=True, message=f"Set screen brightness to {pct}%.", action="set_brightness")
        return ActionResult(ok=False, message="Specify brightness up, down, or percentage.", action="set_brightness")

    def _act_set_theme(self, params: dict[str, Any], confirmed: bool = False) -> ActionResult:
        mode = str(params.get("mode", "dark")).lower()
        dark = mode in {"dark", "night"}
        scheme = "prefer-dark" if dark else "default"
        gtk_theme = "Yaru-sage-dark" if dark else "Yaru-sage"
        self._run(["gsettings", "set", "org.gnome.desktop.interface", "color-scheme", scheme])
        self._run(["gsettings", "set", "org.gnome.desktop.interface", "gtk-theme", gtk_theme])
        self._run(["gsettings", "set", "org.gnome.desktop.interface", "icon-theme", gtk_theme])
        label = "Night (Dark)" if dark else "Day (Light)"
        return ActionResult(ok=True, message=f"Switched GazaOS to {label} mode.", action="set_theme", data={"mode": mode})

    def _act_set_wifi(self, params: dict[str, Any], confirmed: bool = False) -> ActionResult:
        state = "on" if str(params.get("state", "on")).lower() in {"on", "enable", "true"} else "off"
        self._run(["nmcli", "radio", "wifi", state])
        return ActionResult(ok=True, message=f"Turned Wi-Fi {state}.", action="set_wifi")

    def _act_set_bluetooth(self, params: dict[str, Any], confirmed: bool = False) -> ActionResult:
        state = "on" if str(params.get("state", "on")).lower() in {"on", "enable", "true"} else "off"
        self._run(["bluetoothctl", "power", state])
        return ActionResult(ok=True, message=f"Turned Bluetooth {state}.", action="set_bluetooth")

    def _act_lock_screen(self, params: dict[str, Any], confirmed: bool = False) -> ActionResult:
        self._run(["loginctl", "lock-session"])
        return ActionResult(ok=True, message="Locking screen.", action="lock_screen")

    def _act_take_screenshot(self, params: dict[str, Any], confirmed: bool = False) -> ActionResult:
        out_dir = Path.home() / "Pictures" / "Screenshots"
        if not self.dry_run:
            out_dir.mkdir(parents=True, exist_ok=True)
        self._run(["gnome-screenshot", "-f", str(out_dir / "gazaos-screenshot.png")], detach=True)
        return ActionResult(ok=True, message="Captured screenshot to Pictures/Screenshots.", action="take_screenshot")

    def _act_web_search(self, params: dict[str, Any], confirmed: bool = False) -> ActionResult:
        query = str(params.get("query", "")).strip()
        if not query:
            return ActionResult(ok=False, message="What would you like me to search for?", action="web_search")
        url = f"https://duckduckgo.com/?q={urllib.parse.quote_plus(query)}"
        self._run(["xdg-open", url], detach=True)
        return ActionResult(ok=True, message=f"Searching the web for '{query}'.", action="web_search", data={"url": url})

    def _act_open_url(self, params: dict[str, Any], confirmed: bool = False) -> ActionResult:
        url = str(params.get("url", "")).strip()
        if not url:
            return ActionResult(ok=False, message="No URL specified.", action="open_url")
        if not url.startswith(("http://", "https://")):
            url = "https://" + url
        self._run(["xdg-open", url], detach=True)
        return ActionResult(ok=True, message=f"Opening {url}.", action="open_url")

    def _act_find_file(self, params: dict[str, Any], confirmed: bool = False) -> ActionResult:
        query = str(params.get("query", "")).strip().lower()
        if not query:
            return ActionResult(ok=False, message="Which file should I search for?", action="find_file")
        matches: list[str] = []
        home = Path.home()
        for root, dirs, files in os.walk(home):
            dirs[:] = [d for d in dirs if not d.startswith(".") and d not in {"node_modules", "__pycache__"}]
            for fname in files:
                if query in fname.lower():
                    matches.append(str(Path(root) / fname))
                    if len(matches) >= 5:
                        break
            if len(matches) >= 5:
                break
        if not matches:
            return ActionResult(ok=False, message=f"No files matching '{query}' found in your home folder.", action="find_file")
        if params.get("open_first"):
            self._run(["xdg-open", matches[0]], detach=True)
        return ActionResult(
            ok=True,
            message=f"Found {len(matches)} file(s): {', '.join(Path(m).name for m in matches)}",
            action="find_file",
            data={"matches": matches},
        )

    def _act_system_status(self, params: dict[str, Any], confirmed: bool = False) -> ActionResult:
        load1 = os.getloadavg()[0] if hasattr(os, "getloadavg") else 0.0
        disk = shutil.disk_usage(str(Path.home()))
        free_gb = disk.free / (1024 ** 3)
        bat_pct: Optional[int] = None
        for bat in Path("/sys/class/power_supply").glob("BAT*"):
            cap = bat / "capacity"
            if cap.exists():
                try:
                    bat_pct = int(cap.read_text(encoding="utf-8").strip())
                except ValueError:
                    pass
                break
        parts = [f"CPU load {load1:.2f}", f"{free_gb:.1f} GB disk free"]
        if bat_pct is not None:
            parts.append(f"battery {bat_pct}%")
        return ActionResult(
            ok=True,
            message="System status: " + ", ".join(parts) + ".",
            action="system_status",
            data={"load1": load1, "free_gb": round(free_gb, 1), "battery": bat_pct},
        )

    def _act_power_action(self, params: dict[str, Any], confirmed: bool = False) -> ActionResult:
        mode = str(params.get("mode", "suspend")).lower()
        if mode not in {"suspend", "reboot", "poweroff", "shutdown"}:
            return ActionResult(ok=False, message=f"Unknown power mode: {mode}", action="power_action")
        systemctl_arg = "poweroff" if mode == "shutdown" else mode

        if self.config.confirm_destructive_actions and not confirmed:
            if self.confirm_callback is not None and self.confirm_callback(f"Confirm system {mode}?"):
                confirmed = True
            else:
                return ActionResult(
                    ok=False,
                    message=f"Please confirm you want to {mode} the computer.",
                    action="power_action",
                    needs_confirmation=True,
                    pending_action={"action": "power_action", "params": {"mode": mode}},
                )

        self._run(["systemctl", systemctl_arg])
        return ActionResult(ok=True, message=f"Initiating system {mode}.", action="power_action")

    def _act_change_hotword(self, params: dict[str, Any], confirmed: bool = False) -> ActionResult:
        new_word = str(params.get("hotword", "")).strip()
        try:
            updated = self.config.set_hotword(new_word, config_dir=self.config_dir)
        except ValueError as exc:
            return ActionResult(ok=False, message=str(exc), action="change_hotword")
        return ActionResult(
            ok=True,
            message=f"Hotword updated! From now on, say '{updated}' to wake me.",
            action="change_hotword",
            data={"hotword": updated},
        )

    def _act_remember_fact(self, params: dict[str, Any], confirmed: bool = False) -> ActionResult:
        fact = str(params.get("fact", "")).strip()
        key = str(params.get("key", "")).strip() or f"note_{abs(hash(fact)) % 100000}"
        if not fact:
            return ActionResult(ok=False, message="What should I remember?", action="remember_fact")
        if self.memory is not None:
            self.memory.set_fact(key=key, value=fact, source="user")
        return ActionResult(ok=True, message=f"Got it — I'll remember: {fact}", action="remember_fact", data={"key": key, "fact": fact})

    def _act_recall_facts(self, params: dict[str, Any], confirmed: bool = False) -> ActionResult:
        query = str(params.get("query", "")).strip()
        if self.memory is None:
            return ActionResult(ok=False, message="Memory storage is not enabled.", action="recall_facts")
        facts = self.memory.search_facts(query)
        if not facts:
            return ActionResult(ok=True, message="I haven't stored any matching knowledge yet.", action="recall_facts", data={"facts": []})
        summary = "; ".join(f"{f['value']}" for f in facts[:5])
        return ActionResult(ok=True, message=f"Here is what I remember: {summary}", action="recall_facts", data={"facts": facts})

    def _act_run_command(self, params: dict[str, Any], confirmed: bool = False) -> ActionResult:
        command = str(params.get("command", "")).strip()
        if not command:
            return ActionResult(ok=False, message="No shell command provided.", action="run_command")
        if not self.config.allow_shell_commands:
            return ActionResult(ok=False, message="Shell execution is disabled in Gaza AI Settings.", action="run_command")

        if self.config.confirm_destructive_actions and is_dangerous_command(command) and not confirmed:
            if self.confirm_callback is not None and self.confirm_callback(f"Allow command: {command}?"):
                confirmed = True
            else:
                return ActionResult(
                    ok=False,
                    message=f"Safety check: please confirm before running '{command}'.",
                    action="run_command",
                    needs_confirmation=True,
                    pending_action={"action": "run_command", "params": {"command": command}},
                )

        rc, out = self._run(["bash", "-lc", command])
        if rc == 0:
            snippet = (out[:220] + "...") if len(out) > 220 else out
            return ActionResult(
                ok=True,
                message=snippet or f"Executed '{command}'.",
                action="run_command",
                data={"returncode": rc, "output": out},
            )
        return ActionResult(ok=False, message=f"Command failed (exit {rc}): {out[:200]}", action="run_command")

    def _act_reply(self, params: dict[str, Any], confirmed: bool = False) -> ActionResult:
        text = str(params.get("text", "How can I help?")).strip()
        return ActionResult(ok=True, message=text, action="reply")
