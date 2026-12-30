// GazaOS 26.04 LTS — Native GNOME 50 Live Vision & Desktop State Extension
// Exposes org.gazaos.DesktopAgent on the user session D-Bus with zero permission popups or flashes.

import GLib from 'gi://GLib';
import Gio from 'gi://Gio';
import Shell from 'gi://Shell';
import St from 'gi://St';
import Clutter from 'gi://Clutter';
import * as Main from 'resource:///org/gnome/shell/ui/main.js';
import * as PanelMenu from 'resource:///org/gnome/shell/ui/panelMenu.js';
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
    <method name="SetAgentStatus">
      <arg type="b" direction="in" name="active"/>
      <arg type="s" direction="in" name="label"/>
    </method>
  </interface>
</node>
`;

export default class GazaDesktopAgentExtension extends Extension {
    enable() {
        this._indicator = new PanelMenu.Button(0.0, 'Gaza AI Live Control', false);
        this._label = new St.Label({
            text: '● Gaza AI Active (Click to Stop)',
            y_align: Clutter.ActorAlign.CENTER,
            style: 'color: #2ecc71; font-weight: bold; padding: 0 8px;',
        });
        this._indicator.add_child(this._label);
        this._indicator.visible = false;
        this._indicator.connect('button-press-event', () => {
            this._writeStopFlag();
            return Clutter.EVENT_STOP;
        });
        Main.panel.addToStatusArea(this.uuid, this._indicator, 1, 'right');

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

    disable() {
        if (this._busOwnerId) {
            Gio.DBus.unown_name(this._busOwnerId);
            this._busOwnerId = 0;
        }
        if (this._dbusImpl) {
            this._dbusImpl.unexport();
            this._dbusImpl = null;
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
            if (this._label) {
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

    FocusWindow(query) {
        const q = (query || '').toLowerCase().trim();
        if (!q) return false;
        const now = global.get_current_time();
        for (const actor of global.get_window_actors()) {
            const win = actor.get_meta_window();
            if (!win) continue;
            const title = (win.get_title() || '').toLowerCase();
            const wmClass = (win.get_wm_class() || '').toLowerCase();
            if (title.includes(q) || wmClass.includes(q)) {
                win.unminimize();
                win.activate(now);
                return true;
            }
        }
        return false;
    }

    SetAgentStatus(active, label) {
        if (!this._indicator || !this._label) return;
        this._indicator.visible = Boolean(active);
        if (active) {
            const txt = (label && label.trim().length > 0)
                ? `● Gaza AI: ${label.trim()} (Click to Stop)`
                : '● Gaza AI Active (Click to Stop)';
            this._label.set_text(txt);
        }
    }
}
