// open_hands GNOME Shell extension (SPEC 16 M13): a narrow D-Bus interface that lets the open_hands
// host read what a Wayland client cannot (the pointer, the focused window, the screen, the lock and
// Shell state, input from other devices). Every method answers only the installed `oh` binary.

import Gio from 'gi://Gio';
import GObject from 'gi://GObject';
import GLib from 'gi://GLib';
import Shell from 'gi://Shell';
import St from 'gi://St';
import Meta from 'gi://Meta';
import Clutter from 'gi://Clutter';
import * as Main from 'resource:///org/gnome/shell/ui/main.js';
import * as PanelMenu from 'resource:///org/gnome/shell/ui/panelMenu.js';
import {getInputSourceManager} from 'resource:///org/gnome/shell/ui/status/keyboard.js';
import {getKeyboardManager} from 'resource:///org/gnome/shell/misc/keyboardManager.js';
import {getLoginManager} from 'resource:///org/gnome/shell/misc/loginManager.js';
import {Extension} from 'resource:///org/gnome/shell/extensions/extension.js';

Gio._promisify(Gio.DBusConnection.prototype, 'call');
Gio._promisify(Shell.Screenshot.prototype, 'screenshot_area');

const NAME = 'io.github.SychPL.OpenHands1';
const PATH = '/io/github/SychPL/OpenHands';
const VERSION = '1';
const BOARD = {vendor: '303a', product: '4e54'};
const INPUT_EVENTS = new Set([
    Clutter.EventType.KEY_PRESS, Clutter.EventType.KEY_RELEASE, Clutter.EventType.MOTION,
    Clutter.EventType.BUTTON_PRESS, Clutter.EventType.BUTTON_RELEASE, Clutter.EventType.SCROLL,
    Clutter.EventType.TOUCH_BEGIN, Clutter.EventType.TOUCH_UPDATE, Clutter.EventType.TOUCH_END,
    Clutter.EventType.TOUCHPAD_PINCH, Clutter.EventType.TOUCHPAD_SWIPE, Clutter.EventType.TOUCHPAD_HOLD,
    Clutter.EventType.PROXIMITY_IN, Clutter.EventType.PAD_BUTTON_PRESS, Clutter.EventType.PAD_STRIP,
    Clutter.EventType.PAD_RING,
].filter(t => t !== undefined));

const IFACE = `<node>
  <interface name="${NAME}">
    <method name="Identity"><arg type="s" direction="out"/><arg type="s" direction="out"/></method>
    <method name="SetBoard"><arg type="s" direction="in"/></method>
    <method name="GetPointer"><arg type="i" direction="out"/><arg type="i" direction="out"/><arg type="u" direction="out"/></method>
    <method name="GetMonitors"><arg type="a(iiiid)" direction="out"/></method>
    <method name="GetFocus"><arg type="a{sv}" direction="out"/></method>
    <method name="WindowAt"><arg type="i" direction="in"/><arg type="i" direction="in"/><arg type="a{sv}" direction="out"/></method>
    <method name="GetGuardState">
      <arg type="b" direction="out"/><arg type="b" direction="out"/><arg type="b" direction="out"/><arg type="b" direction="out"/>
      <arg type="b" direction="out"/><arg type="u" direction="out"/><arg type="u" direction="out"/><arg type="u" direction="out"/>
      <arg type="u" direction="out"/><arg type="u" direction="out"/>
    </method>
    <method name="Screenshot">
      <arg type="i" direction="in"/><arg type="i" direction="in"/><arg type="i" direction="in"/><arg type="i" direction="in"/>
      <arg type="ay" direction="out"/>
    </method>
    <method name="GetLayout"><arg type="s" direction="out"/><arg type="s" direction="out"/><arg type="s" direction="out"/><arg type="s" direction="out"/><arg type="s" direction="out"/><arg type="u" direction="out"/><arg type="b" direction="out"/></method>
    <method name="SetClipboard"><arg type="s" direction="in"/></method>
    <method name="ClipboardHolds"><arg type="s" direction="in"/><arg type="b" direction="out"/></method>
    <method name="TestStall"><arg type="u" direction="in"/></method>
    <method name="TestFailNextApply"/>
    <method name="TestCounts"><arg type="u" direction="out"/><arg type="u" direction="out"/></method>
    <signal name="UserInput"/>
    <signal name="FocusChanged"><arg type="u"/></signal>
    <signal name="GuardChanged"><arg type="u"/></signal>
    <signal name="LayoutChanged"/>
  </interface>
</node>`;

const configDir = () => GLib.build_filenamev([GLib.get_user_config_dir(), 'open_hands']);

function readText(path) {
    try {
        const [, bytes] = GLib.file_get_contents(path);
        return new TextDecoder().decode(bytes);
    } catch {
        return null;
    }
}

/** The privilege fields of a process: uids, gids, supplementary groups, permitted capabilities. */
function credentials(pid) {
    const status = pid > 0 ? readText(`/proc/${pid}/status`) : null;
    if (!status)
        return null;
    const field = name => status.match(new RegExp(`^${name}:(.*)$`, 'm'))?.[1].trim().split(/\s+/).filter(Boolean);
    const [uid, gid, groups, capPrm] = ['Uid', 'Gid', 'Groups', 'CapPrm'].map(field);
    return uid && gid && groups && capPrm ? {uid, gid, groups, capPrm: capPrm[0]} : null;
}

/** Whether a process has no more privileges than the Shell: the same uids and gids, no group
 * the Shell lacks, no permitted capability. Unreadable status or no PID counts as more (closed). */
function notElevated(pid, shell) {
    const c = credentials(pid);
    return Boolean(c && shell) &&
        c.uid.length === 4 && c.uid.every(u => u === shell.uid[0]) &&
        c.gid.length === 4 && c.gid.every(g => g === shell.gid[0]) &&
        c.groups.every(g => shell.groups.includes(g)) &&
        /^0+$/.test(c.capPrm);
}

/** The USB serial of an evdev node: up the sysfs parents to the USB device. */
function usbSerial(devNode) {
    if (!devNode?.startsWith('/dev/input/'))
        return null;
    const name = devNode.slice('/dev/input/'.length);
    let dir;
    try {
        dir = Gio.File.new_for_path('/sys/class/input').resolve_relative_path(GLib.file_read_link(`/sys/class/input/${name}`));
    } catch {
        return null;
    }
    for (let i = 0; i < 8 && dir; i++, dir = dir.get_parent()) {
        const vendor = readText(`${dir.get_path()}/idVendor`);
        if (vendor !== null) {
            const product = readText(`${dir.get_path()}/idProduct`)?.trim();
            if (vendor.trim() !== BOARD.vendor || product !== BOARD.product)
                return null;
            return readText(`${dir.get_path()}/serial`)?.trim() ?? null;
        }
    }
    return null;
}

export default class OpenHandsExtension extends Extension {
    enable() {
        this._uid = new Gio.Credentials().get_unix_user();
        this._shell = credentials(Number(GLib.file_read_link('/proc/self')));
        this._boardSerial = null;
        this._board = new Set();
        this._inputCount = 0;
        this._filterCount = 0; // user events seen by the event filter (test only)
        this._deviceCount = 0; // user events seen as a change of the last device (test only)
        this._focusGen = 0;
        this._elevatedFocus = 0; // focus moves to a window of another uid or without a PID
        this._guardGen = 0;
        this._layoutGen = 0;
        this._guard = '';
        this._callers = new Map(); // accepted sender -> name watch id
        this._signals = [];
        this._session = GLib.getenv('XDG_SESSION_ID') ?? '';
        this._sessionProxy = null; // logind: input from the board follows the seat's active session
        getLoginManager().getCurrentSessionProxy?.().then(p => {
            this._session = p?.Id ?? this._session;
            this._sessionProxy = p;
            this._sessionSignal = p?.connect('g-properties-changed', () => this._guardState());
        }).catch(() => {});

        this._dbus = Gio.DBusExportedObject.wrapJSObject(IFACE, this);
        this._dbus.export(Gio.DBus.session, PATH);
        this._nameId = Gio.bus_own_name_on_connection(Gio.DBus.session, NAME, Gio.BusNameOwnerFlags.NONE, null, null);

        const on = (obj, sig, fn) => this._signals.push([obj, obj.connect(sig, fn)]);
        on(global.backend, 'last-device-changed', (_b, device) => {
            if (this._user(device)) {
                this._deviceCount++;
                this._userInput();
            }
        });
        // per event, if Mutter lets the filter see events that go to windows (SPEC 16 M13, R18)
        this._filterId = Clutter.Event.add_filter(global.stage, event => {
            if (INPUT_EVENTS.has(event.type()) && this._user(event.get_source_device())) {
                this._filterCount++;
                this._userInput();
            }
            return Clutter.EVENT_PROPAGATE;
        });
        on(global.display, 'notify::focus-window', () => {
            // counted here, at the change, so a brief move to an elevated window is never missed
            const w = global.display.focus_window;
            if (w) {
                const pid = w.get_pid();
                if (!notElevated(pid, this._shell))
                    this._elevatedFocus++;
            }
            this._focusGen++;
            this._dbus.emit_signal('FocusChanged', new GLib.Variant('(u)', [this._focusGen]));
        });
        on(global.stage, 'notify::key-focus', () => this._guardState());
        on(Main.sessionMode, 'updated', () => this._guardState());
        on(Main.layoutManager.modalDialogGroup, 'child-added', () => this._guardState());
        on(Main.layoutManager.modalDialogGroup, 'child-removed', () => this._guardState());
        on(Main.overview, 'showing', () => this._guardState());
        on(Main.overview, 'hidden', () => this._guardState());
        // GNOME applies a keymap asynchronously (KeyboardManager._doApply awaits set_keymap_async and
        // only then sets _current): count the applies in flight, so `applied` never reports a
        // keymap Mutter does not use yet, also after two quick switches
        const layoutChanged = () => {
            this._layoutGen++;
            this._dbus?.emit_signal('LayoutChanged', null);
        };
        this._km = getKeyboardManager();
        this._applying = 0;
        this._applyFailed = false; // a failed apply leaves _currentKeymap ahead of Mutter
        this._doApply = this._km._doApply;
        const self = this;
        this._failNextApply = false; // test only (TestFailNextApply)
        this._km._doApply = async function (id) {
            self._applying++;
            layoutChanged();
            try {
                if (self._failNextApply) {
                    self._failNextApply = false;
                    this._currentKeymap = null; // as a failure after _updateCurrentKeymap leaves it
                    throw new Error('open_hands test: keymap apply failed');
                }
                const r = await self._doApply.call(this, id);
                self._applyFailed = false;
                return r;
            } catch (e) {
                self._applyFailed = true;
                throw e;
            } finally {
                self._applying--;
                layoutChanged();
            }
        };
        this._sources = new Gio.Settings({schema_id: 'org.gnome.desktop.input-sources'});
        on(getInputSourceManager(), 'current-source-changed', layoutChanged);
        on(this._sources, 'changed::xkb-model', layoutChanged);
        on(this._sources, 'changed::xkb-options', layoutChanged);
        on(global.backend, 'keymap-changed', layoutChanged);
        // Mutter's active layout group: GNOME 51 has no getter, only this signal
        this._mutterGroup = null;
        on(global.backend, 'keymap-layout-group-changed', (_b, group) => {
            this._mutterGroup = group;
            layoutChanged();
        });
        const seat = global.stage.get_context().get_backend().get_default_seat();
        on(seat, 'device-added', () => this._boardDevices());
        on(seat, 'device-removed', () => this._boardDevices());
        this._boardDevices();
        this._guardState();
    }

    disable() {
        for (const [obj, id] of this._signals)
            obj.disconnect(id);
        this._signals = [];
        if (this._sessionSignal)
            this._sessionProxy.disconnect(this._sessionSignal);
        Clutter.Event.remove_filter(this._filterId);
        this._km._doApply = this._doApply;
        for (const id of this._callers.values())
            Gio.bus_unwatch_name(id);
        this._callers.clear();
        this._indicator?.destroy();
        this._indicator = null;
        Gio.bus_unown_name(this._nameId);
        this._dbus.unexport();
        this._dbus = null;
    }

    // --- who may call -------------------------------------------------------------------------

    async _allowed(invocation) {
        const sender = invocation.get_sender();
        const reply = await Gio.DBus.session.call('org.freedesktop.DBus', '/org/freedesktop/DBus',
            'org.freedesktop.DBus', 'GetConnectionCredentials', new GLib.Variant('(s)', [sender]),
            new GLib.VariantType('(a{sv})'), Gio.DBusCallFlags.NONE, 1000, null);
        const [creds] = reply.deepUnpack();
        const uid = creds.UnixUserID?.deepUnpack();
        const pid = creds.ProcessID?.deepUnpack();
        let exe = '';
        try {
            exe = GLib.file_read_link(`/proc/${pid}/exe`);
        } catch {}
        const allowed = [GLib.build_filenamev([GLib.get_home_dir(), '.local', 'bin', 'oh'])];
        for (const line of (readText(`${configDir()}/extension-callers`) ?? '').split('\n'))
            if (line.trim().startsWith('/'))
                allowed.push(line.trim());
        if (uid !== this._uid || !pid || !allowed.includes(exe))
            return false;
        if (!this._callers.has(sender)) {
            this._callers.set(sender, Gio.bus_watch_name_on_connection(Gio.DBus.session, sender,
                Gio.BusNameWatcherFlags.NONE, null, () => this._callerGone(sender)));
            this._showIndicator();
        }
        return true;
    }

    _callerGone(sender) {
        const id = this._callers.get(sender);
        if (id !== undefined)
            Gio.bus_unwatch_name(id);
        this._callers.delete(sender);
        if (this._callers.size === 0) {
            this._indicator?.destroy();
            this._indicator = null;
        }
    }

    _showIndicator() {
        if (this._indicator)
            return;
        this._indicator = new PanelMenu.Button(0.0, 'open_hands', true);
        this._icon = new St.Icon({icon_name: 'input-mouse-symbolic', style_class: 'system-status-icon'});
        this._indicator.add_child(this._icon);
        Main.panel.addToStatusArea('open_hands', this._indicator);
    }

    _flash() {
        if (!this._icon)
            return;
        this._icon.opacity = 80;
        GLib.timeout_add(GLib.PRIORITY_DEFAULT, 300, () => {
            if (this._icon)
                this._icon.opacity = 255;
            return GLib.SOURCE_REMOVE;
        });
    }

    /** Runs `fn` for an allowed caller and returns its value, or refuses. */
    _serve(invocation, fn) {
        this._allowed(invocation).then(async ok => {
            if (!ok) {
                invocation.return_dbus_error('org.freedesktop.DBus.Error.AccessDenied', 'open_hands answers only the installed oh');
                return;
            }
            invocation.return_value(await fn());
        }).catch(e => invocation.return_dbus_error('io.github.SychPL.OpenHands1.Error', String(e?.message ?? e)));
    }

    // --- input from other devices -------------------------------------------------------------

    _boardDevices() {
        const seat = global.stage.get_context().get_backend().get_default_seat();
        this._board = new Set(seat.list_devices()
            .filter(d => this._boardSerial && usbSerial(d.get_device_node()) === this._boardSerial));
    }

    /** An event with no source device counts as the user's (fail closed). */
    _user(device) {
        return !(device && this._board.has(device));
    }

    _userInput() {
        this._inputCount++;
        this._dbus?.emit_signal('UserInput', null);
    }

    // --- guards -------------------------------------------------------------------------------

    _guardFlags() {
        const locked = Boolean(Main.sessionMode.isLocked || Main.screenShield?.locked);
        const systemModal = Main.layoutManager.modalDialogGroup.get_children().some(c => c.visible);
        const shellGrab = Main.modalCount > 0 || Boolean(global.stage.get_grab_actor?.());
        const keyFocus = global.stage.get_key_focus();
        const shellKeyFocus = keyFocus !== null && keyFocus !== global.stage;
        // inactive when the seat shows a text console or another session; unknown counts as inactive
        const active = this._sessionProxy?.Active === true;
        return [locked, systemModal, shellGrab, shellKeyFocus, active];
    }

    _guardState() {
        const flags = this._guardFlags();
        const key = flags.join();
        if (key !== this._guard) {
            this._guard = key;
            this._guardGen++;
            this._dbus?.emit_signal('GuardChanged', new GLib.Variant('(u)', [this._guardGen]));
        }
        return flags;
    }

    _windowInfo(w) {
        if (!w)
            return {};
        const r = w.get_frame_rect();
        const pid = w.get_pid();
        return {
            id: new GLib.Variant('t', w.get_stable_sequence()),
            generation: new GLib.Variant('u', this._focusGen),
            pid: new GLib.Variant('i', pid),
            users: new GLib.Variant('b', notElevated(pid, this._shell)),
            client: new GLib.Variant('s', w.get_client_type() === Meta.WindowClientType.X11 ? 'x11' : 'wayland'),
            title: new GLib.Variant('s', w.get_title() ?? ''),
            wm_class: new GLib.Variant('s', w.get_wm_class() ?? ''),
            rect: new GLib.Variant('(iiii)', [r.x, r.y, r.width, r.height]),
        };
    }

    // --- the interface ------------------------------------------------------------------------

    IdentityAsync(_params, invocation) {
        this._serve(invocation, () => new GLib.Variant('(ss)', [this._session, VERSION]));
    }

    SetBoardAsync([serial], invocation) {
        this._serve(invocation, () => {
            this._boardSerial = serial;
            this._boardDevices();
            return null;
        });
    }

    GetPointerAsync(_params, invocation) {
        this._serve(invocation, () => {
            const [x, y, mods] = global.get_pointer();
            return new GLib.Variant('(iiu)', [x, y, mods]);
        });
    }

    GetMonitorsAsync(_params, invocation) {
        this._serve(invocation, () => new GLib.Variant('(a(iiiid))', [Main.layoutManager.monitors.map((m, i) =>
            [m.x, m.y, m.width, m.height, global.display.get_monitor_scale(i)])]));
    }

    GetFocusAsync(_params, invocation) {
        this._serve(invocation, () => new GLib.Variant('(a{sv})', [this._windowInfo(global.display.focus_window)]));
    }

    WindowAtAsync([x, y], invocation) {
        this._serve(invocation, () => {
            // Shell chrome (top bar, dash, notifications, popups) lies above the window group; the
            // pick does not always return a window's own actor (X11 windows), so the window is the
            // topmost one at the point by stacking order
            const top = global.stage.get_actor_at_pos(Clutter.PickMode.ALL, x, y);
            const inWindows = top === global.window_group || global.window_group.contains(top);
            const background = !top || top === global.stage || top instanceof Meta.BackgroundActor ||
                Main.layoutManager._backgroundGroup?.contains?.(top);
            if (!inWindows && !background) {
                return new GLib.Variant('(a{sv})', [{
                    shell: new GLib.Variant('b', true),
                    pick: new GLib.Variant('s', GObject.type_name(top.constructor.$gtype)),
                }]);
            }
            const actors = global.get_window_actors();
            for (let i = actors.length - 1; i >= 0; i--) {
                const w = actors[i].get_meta_window();
                if (!w || w.minimized || !actors[i].visible || !w.showing_on_its_workspace())
                    continue;
                const r = w.get_frame_rect();
                if (x >= r.x && y >= r.y && x < r.x + r.width && y < r.y + r.height)
                    return new GLib.Variant('(a{sv})', [this._windowInfo(w)]);
            }
            return new GLib.Variant('(a{sv})', [{}]);
        });
    }

    GetGuardStateAsync(_params, invocation) {
        this._serve(invocation, () => {
            const [locked, systemModal, shellGrab, shellKeyFocus, active] = this._guardState();
            return new GLib.Variant('(bbbbbuuuuu)', [locked, systemModal, shellGrab, shellKeyFocus, active,
                this._guardGen, this._inputCount, this._focusGen, this._elevatedFocus, this._layoutGen]);
        });
    }

    ScreenshotAsync([x, y, w, h], invocation) {
        this._serve(invocation, async () => {
            const [locked, systemModal, , , active] = this._guardState();
            const gen = this._guardGen;
            if (locked || systemModal || !active)
                throw new Error('the screen is locked or a system dialog is open');
            const stream = Gio.MemoryOutputStream.new_resizable();
            await new Shell.Screenshot().screenshot_area(x, y, w, h, stream);
            stream.close(null);
            const [lockedAfter, modalAfter] = this._guardState();
            if (this._guardGen !== gen || lockedAfter || modalAfter)
                throw new Error('the lock or a system dialog changed while the screenshot was taken');
            this._flash();
            return GLib.Variant.new_tuple([GLib.Variant.new_from_bytes(new GLib.VariantType('ay'), stream.steal_as_bytes(), true)]);
        });
    }

    GetLayoutAsync(_params, invocation) {
        this._serve(invocation, () => {
            // the keymap Mutter uses: what the keyboard manager applied, not what was requested
            const src = getInputSourceManager().currentSource;
            const km = this._km;
            // isExternal: Mutter's keymap description is not the one the keyboard manager applied
            const applied = this._applying === 0 && !this._applyFailed && !km.isExternal() && km._current !== null && km._current?.id === src?.id &&
                (this._mutterGroup === null || this._mutterGroup === km._current?.groupIndex) &&
                km._currentKeymap?.model === km._xkbModel && km._currentKeymap?.options === km._xkbOptions.join(',');
            // the whole applied group (comma-separated layouts and variants) and the active group,
            // so the host builds exactly Mutter's keymap
            return new GLib.Variant('(sssssub)', [src?.type ?? '', km._currentKeymap?.model ?? '',
                km._currentKeymap?.layouts ?? '', km._currentKeymap?.variants ?? '', km._currentKeymap?.options ?? '',
                km._current?.groupIndex ?? 0, applied]);
        });
    }

    SetClipboardAsync([text], invocation) {
        this._serve(invocation, () => {
            St.Clipboard.get_default().set_text(St.ClipboardType.CLIPBOARD, text);
            return null;
        });
    }

    ClipboardHoldsAsync([text], invocation) {
        this._serve(invocation, () => new Promise(resolve => St.Clipboard.get_default().get_text(St.ClipboardType.CLIPBOARD,
            (_c, t) => resolve(new GLib.Variant('(b)', [t === text])))));
    }

    /** Test only (HIL): the next keymap apply fails, deterministically. */
    TestFailNextApplyAsync(_params, invocation) {
        this._serve(invocation, () => {
            if (readText(`${configDir()}/extension-test`) === null)
                throw new Error('test methods are off');
            this._failNextApply = true;
            return null;
        });
    }

    /** Test only (HIL): which source saw the user's events (R18). */
    TestCountsAsync(_params, invocation) {
        this._serve(invocation, () => {
            if (readText(`${configDir()}/extension-test`) === null)
                throw new Error('test methods are off');
            return new GLib.Variant('(uu)', [this._filterCount, this._deviceCount]);
        });
    }

    /** Test only (HIL): blocks the Shell's main loop, when ~/.config/open_hands/extension-test exists. */
    TestStallAsync([ms], invocation) {
        this._serve(invocation, () => {
            if (readText(`${configDir()}/extension-test`) === null)
                throw new Error('test methods are off');
            GLib.usleep(Math.min(ms, 3000) * 1000);
            return null;
        });
    }
}
