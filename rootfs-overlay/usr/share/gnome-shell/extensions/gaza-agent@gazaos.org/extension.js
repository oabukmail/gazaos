// GazaOS 26.04 LTS — Native GNOME 50 Live Vision, Top Bar Command Center,
// Live Subtitles Compositor Overlay, Auto Window Tiling & Sovereign Privacy Shield Extension
// Exposes org.gazaos.DesktopAgent on the user session D-Bus with zero permission popups or flashes.

import GLib from 'gi://GLib';
import Gio from 'gi://Gio';
import Shell from 'gi://Shell';
import St from 'gi://St';
import Clutter from 'gi://Clutter';
import * as Main from 'resource:///org/gnome/shell/ui/main.js';
import * as PanelMenu from 'resource:///org/gnome/shell/ui/panelMenu.js';
import * as PopupMenu from 'resource:///org/gnome/shell/ui/popupMenu.js';
import { Extension } from 'resource:///org/gnome/shell/extensions/extension.js';

const DBUS_IFACE_XML = `
<node>
  <interface name="org.gazaos.DesktopAgent">
    <method name="GetDesktopState">
      <arg type="s" direction="out" name="state_json"/>
    </method>
    <method name="CaptureFrame">
      <arg type="s" direction="in" name="filepath"/>
      <arg type="b" direction="out" name="ok"/>
      <arg type="i" direction="out" name="width"/>
      <arg type="i" direction="out" name="height"/>
    </method>
    <method name="FocusWindow">
      <arg type="s" direction="in" name="query"/>
      <arg type="b" direction="out" name="ok"/>
    </method>
    <method name="TileWindows">
      <arg type="s" direction="in" name="left_query"/>
      <arg type="s" direction="in" name="right_query"/>
      <arg type="b" direction="out" name="ok"/>
    </method>
    <method name="SetAgentStatus">
      <arg type="b" direction="in" name="active"/>
      <arg type="s" direction="in" name="label"/>
    </method>
    <method name="SetPrivacyShield">
      <arg type="b" direction="in" name="active"/>
    </method>
    <method name="ShowSubtitle">
      <arg type="s" direction="in" name="text"/>
    </method>
    <method name="HideSubtitle"/>
  </interface>
</node>
`;

export default class GazaDesktopAgentExtension extends Extension {
    enable() {
        this._privacyActive = false;
        this._agentActive = false;
        this._subtitleTimerId = 0;

        /* Permanent sleek Top Bar Command Center for GazaOS Superpowers */
        this._indicator = new PanelMenu.Button(0.0, 'GazaOS AI Center', false);
        this._label = new St.Label({
            text: '✦ GazaOS',
            y_align: Clutter.ActorAlign.CENTER,
            style: 'color: #e6f4ea; font-weight: bold; padding: 0 8px;',
        });
        this._indicator.add_child(this._label);

        this._buildTopBarMenu();
        Main.panel.addToStatusArea(this.uuid, this._indicator, 1, 'right');

        /* Compositor-level translucent Live Subtitles pill (click-through, above all apps & videos) */
        this._subtitleBox = new St.BoxLayout({
            reactive: false,
            visible: false,
            style: 'background-color: rgba(12, 18, 22, 0.86); border: 1px solid rgba(46, 204, 113, 0.45); border-radius: 14px; padding: 10px 20px;',
        });
        this._subtitleLabel = new St.Label({
            text: '',
            style: 'color: #ffffff; font-size: 16pt; font-weight: 600; text-align: center;',
        });
        this._subtitleLabel.clutter_text.set_line_wrap(true);
        this._subtitleBox.add_child(this._subtitleLabel);
        Main.layoutManager.uiGroup.add_child(this._subtitleBox);

        this._dbusImpl = Gio.DBusExportedObject.wrapJSObject(DBUS_IFACE_XML, this);
        this._dbusImpl.export(Gio.DBus.session, '/org/gazaos/DesktopAgent');
        this._busOwnerId = Gio.DBus.own_name(
            Gio.BusType.SESSION,
            'org.gazaos.DesktopAgent',
            Gio.BusNameOwnerFlags.REPLACE,
            null,
            null,
            null
        );
    }

    _spawn(argv) {
        try {
            GLib.spawn_async(null, argv, null, GLib.SpawnFlags.SEARCH_PATH, null);
        } catch (e) {
            logError(e, `GazaOS: failed spawning ${argv.join(' ')}`);
        }
    }

    _buildTopBarMenu() {
        const menu = this._indicator.menu;

        const hudItem = new PopupMenu.PopupMenuItem('Open Gaza AI HUD (Super+Space)');
        hudItem.connect('activate', () => this._spawn(['/usr/local/bin/gaza-ai-hud']));
        menu.addMenuItem(hudItem);

        const settingsItem = new PopupMenu.PopupMenuItem('Gaza AI Settings & Superpowers');
        settingsItem.connect('activate', () => this._spawn(['/usr/local/bin/gaza-ai-settings']));
        menu.addMenuItem(settingsItem);

        menu.addMenuItem(new PopupMenu.PopupSeparatorMenuItem());

        const subItem = new PopupMenu.PopupMenuItem('Toggle Live Subtitles (Desktop Audio)');
        subItem.connect('activate', () => this._spawn(['/usr/local/bin/gaza-ai-ctl', 'subtitles', 'toggle']));
        menu.addMenuItem(subItem);

        const trItem = new PopupMenu.PopupMenuItem('Translate Screen Now (Super+Shift+T)');
        trItem.connect('activate', () => this._spawn(['/usr/local/bin/gaza-ai-ctl', 'translate-screen']));
        menu.addMenuItem(trItem);

        const modesSub = new PopupMenu.PopupSubMenuMenuItem('Smart Context Modes');
        for (const [label, id] of [
            ['Coding Mode (VS Code + Terminal)', 'coding'],
            ['Design Mode (Studio + Creative)', 'design'],
            ['Study Mode (Day + Focus)', 'study'],
            ['Focus / Gaming Mode (DND)', 'focus'],
            ['Normal Mode', 'normal'],
        ]) {
            const mi = new PopupMenu.PopupMenuItem(label);
            mi.connect('activate', () => this._spawn(['/usr/local/bin/gaza-ai-ctl', 'mode', id]));
            modesSub.menu.addMenuItem(mi);
        }
        menu.addMenuItem(modesSub);

        const docItem = new PopupMenu.PopupMenuItem('Self-Healing OS Doctor');
        docItem.connect('activate', () => this._spawn(['/usr/local/bin/gaza-ai-settings']));
        menu.addMenuItem(docItem);

        const privItem = new PopupMenu.PopupMenuItem('Toggle Sovereign Privacy Shield (100% Offline)');
        privItem.connect('activate', () => this._spawn(['/usr/local/bin/gaza-ai-ctl', 'privacy', 'toggle']));
        menu.addMenuItem(privItem);

        menu.addMenuItem(new PopupMenu.PopupSeparatorMenuItem());

        const stopItem = new PopupMenu.PopupMenuItem('Stop Active AI Agent / Subtitles');
        stopItem.connect('activate', () => {
            this._writeStopFlag();
            this.HideSubtitle();
        });
        menu.addMenuItem(stopItem);
    }

    _refreshPanelLabel() {
        if (!this._label) return;
        if (this._agentActive) {
            this._label.set_style('color: #2ecc71; font-weight: bold; padding: 0 8px;');
        } else if (this._privacyActive) {
            this._label.set_text('🛡 GazaOS Offline');
            this._label.set_style('color: #f39c12; font-weight: bold; padding: 0 8px;');
        } else {
            this._label.set_text('✦ GazaOS');
            this._label.set_style('color: #e6f4ea; font-weight: bold; padding: 0 8px;');
        }
    }

    disable() {
        if (this._subtitleTimerId) {
            GLib.source_remove(this._subtitleTimerId);
            this._subtitleTimerId = 0;
        }
        if (this._busOwnerId) {
            Gio.DBus.unown_name(this._busOwnerId);
            this._busOwnerId = 0;
        }
        if (this._dbusImpl) {
            this._dbusImpl.unexport();
            this._dbusImpl = null;
        }
        if (this._subtitleBox) {
            Main.layoutManager.uiGroup.remove_child(this._subtitleBox);
            this._subtitleBox.destroy();
            this._subtitleBox = null;
            this._subtitleLabel = null;
        }
        if (this._indicator) {
            this._indicator.destroy();
            this._indicator = null;
            this._label = null;
        }
    }

    _writeStopFlag() {
        try {
            const runDir = GLib.get_user_runtime_dir();
            const dir = GLib.build_filenamev([runDir, 'gaza-ai']);
            GLib.mkdir_with_parents(dir, 0o700);
            const flag = GLib.build_filenamev([dir, 'stop-agent']);
            GLib.file_set_contents(flag, 'stop\n');
            if (this._label && this._agentActive) {
                this._label.set_text('● Stopping Gaza AI...');
            }
        } catch (e) {
            logError(e, 'GazaOS DesktopAgent: failed to write stop flag');
        }
    }

    GetDesktopState() {
        const [width, height] = global.display.get_size();
        const [cx, cy] = global.get_pointer();
        const focusedWin = global.display.get_focus_window();
        const windows = [];

        for (const actor of global.get_window_actors()) {
            const win = actor.get_meta_window();
            if (!win || win.is_skip_taskbar())
                continue;
            const rect = win.get_frame_rect();
            windows.push({
                id: win.get_id(),
                title: win.get_title() || '',
                wm_class: win.get_wm_class() || '',
                x: rect.x,
                y: rect.y,
                width: rect.width,
                height: rect.height,
                focused: focusedWin ? win.get_id() === focusedWin.get_id() : false,
                minimized: win.minimized,
            });
        }

        return JSON.stringify({
            width,
            height,
            cursor: [cx, cy],
            focused_title: focusedWin ? (focusedWin.get_title() || '') : '',
            focused_class: focusedWin ? (focusedWin.get_wm_class() || '') : '',
            windows,
        });
    }

    CaptureFrameAsync(params, invocation) {
        const [filepath] = params;
        const [width, height] = global.display.get_size();
        try {
            const file = Gio.File.new_for_path(filepath);
            const stream = file.replace(null, false, Gio.FileCreateFlags.REPLACE_DESTINATION, null);
            const screenshot = new Shell.Screenshot();
            screenshot.screenshot(true, stream, (src, res) => {
                try {
                    const [ok] = src.screenshot_finish(res);
                    try { stream.close(null); } catch (_e) {}
                    invocation.return_value(new GLib.Variant('(bii)', [Boolean(ok), width, height]));
                } catch (err) {
                    try { stream.close(null); } catch (_e) {}
                    logError(err, 'GazaOS DesktopAgent: CaptureFrame finish failed');
                    invocation.return_value(new GLib.Variant('(bii)', [false, width, height]));
                }
            });
        } catch (err) {
            logError(err, 'GazaOS DesktopAgent: CaptureFrame failed');
            invocation.return_value(new GLib.Variant('(bii)', [false, width, height]));
        }
    }

    _findWindow(query) {
        const q = (query || '').toLowerCase().trim();
        if (!q) return null;
        for (const actor of global.get_window_actors()) {
            const win = actor.get_meta_window();
            if (!win) continue;
            const title = (win.get_title() || '').toLowerCase();
            const wmClass = (win.get_wm_class() || '').toLowerCase();
            if (title.includes(q) || wmClass.includes(q)) {
                return win;
            }
        }
        return null;
    }

    FocusWindow(query) {
        const win = this._findWindow(query);
        if (!win) return false;
        win.unminimize();
        win.activate(global.get_current_time());
        return true;
    }

    TileWindows(leftQuery, rightQuery) {
        const mon = Main.layoutManager.primaryMonitor;
        if (!mon) return false;
        const topPad = Main.panel ? Main.panel.height : 32;
        const usableH = Math.max(300, mon.height - topPad - 64);
        const halfW = Math.floor(mon.width / 2);
        let tiled = false;

        const wLeft = this._findWindow(leftQuery);
        if (wLeft) {
            wLeft.unminimize();
            wLeft.unmaximize();
            wLeft.move_resize_frame(true, mon.x, mon.y + topPad, halfW, usableH);
            tiled = true;
        }
        const wRight = this._findWindow(rightQuery);
        if (wRight && wRight !== wLeft) {
            wRight.unminimize();
            wRight.unmaximize();
            wRight.move_resize_frame(true, mon.x + halfW, mon.y + topPad, mon.width - halfW, usableH);
            tiled = true;
        }
        return tiled;
    }

    SetAgentStatus(active, label) {
        this._agentActive = Boolean(active);
        if (!this._label) return;
        if (this._agentActive) {
            const txt = (label && label.trim().length > 0)
                ? `● Gaza AI: ${label.trim()}`
                : '● Gaza AI Active';
            this._label.set_text(txt);
        }
        this._refreshPanelLabel();
    }

    SetPrivacyShield(active) {
        this._privacyActive = Boolean(active);
        this._refreshPanelLabel();
    }

    ShowSubtitle(text) {
        if (!this._subtitleBox || !this._subtitleLabel) return;
        const clean = (text || '').trim();
        if (!clean) {
            this.HideSubtitle();
            return;
        }
        this._subtitleLabel.set_text(clean);
        const mon = Main.layoutManager.primaryMonitor;
        if (mon) {
            const maxW = Math.min(Math.floor(mon.width * 0.78), 1100);
            this._subtitleBox.set_width(maxW);
            const x = mon.x + Math.floor((mon.width - maxW) / 2);
            const y = mon.y + mon.height - 150;
            this._subtitleBox.set_position(x, y);
        }
        this._subtitleBox.visible = true;
        if (this._subtitleTimerId) {
            GLib.source_remove(this._subtitleTimerId);
        }
        this._subtitleTimerId = GLib.timeout_add_seconds(GLib.PRIORITY_DEFAULT, 8, () => {
            if (this._subtitleBox) this._subtitleBox.visible = false;
            this._subtitleTimerId = 0;
            return GLib.SOURCE_REMOVE;
        });
    }

    HideSubtitle() {
        if (this._subtitleTimerId) {
            GLib.source_remove(this._subtitleTimerId);
            this._subtitleTimerId = 0;
        }
        if (this._subtitleBox) {
            this._subtitleBox.visible = false;
        }
    }
}
