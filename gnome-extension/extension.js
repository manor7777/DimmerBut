// DimmerBut - GNOME Shell side.
//
// The Rust service (`dimmerbut`, on the session bus) owns the settings, schedule and hardware. This
// extension is its face inside the shell:
//   * a top-bar icon whose popup is the flyout (monitor sliders, extra dimming, night mode, settings);
//   * the dim/tint, applied as a colour-gain shader over the whole compositor output;
//   * the optional dimming hotkeys.

import Clutter from 'gi://Clutter';
import Gio from 'gi://Gio';
import GLib from 'gi://GLib';
import GObject from 'gi://GObject';
import Meta from 'gi://Meta';
import Pango from 'gi://Pango';
import Shell from 'gi://Shell';
import St from 'gi://St';

import {Extension} from 'resource:///org/gnome/shell/extensions/extension.js';
import * as Main from 'resource:///org/gnome/shell/ui/main.js';
import * as PanelMenu from 'resource:///org/gnome/shell/ui/panelMenu.js';
import * as PopupMenu from 'resource:///org/gnome/shell/ui/popupMenu.js';
import {Slider} from 'resource:///org/gnome/shell/ui/slider.js';

const BUS_NAME = 'io.github.manor7777.DimmerBut';
const OBJECT_PATH = '/io/github/manor7777/DimmerBut';

const IFACE_XML = `
<node>
  <interface name="io.github.manor7777.DimmerBut1">
    <method name="GetState"><arg type="s" direction="out"/></method>
    <method name="SetLevel"><arg type="i" direction="in"/></method>
    <method name="StepLevel"><arg type="i" direction="in"/></method>
    <method name="SetNight"><arg type="b" direction="in"/></method>
    <method name="SetMonitorBrightness"><arg type="s" direction="in"/><arg type="i" direction="in"/></method>
    <method name="PowerOffMonitor"><arg type="s" direction="in"/></method>
    <method name="SetSuppressPowerWarning"><arg type="b" direction="in"/></method>
    <method name="Rescan"/>
    <method name="Quit"/>
    <signal name="StateChanged"><arg type="s"/></signal>
  </interface>
</node>`;
const DimmerProxy = Gio.DBusProxy.makeProxyWrapper(IFACE_XML);

const GAIN_EPSILON = 0.0005;

// -------------------------------------------------------------------------------------------------
// The dim/tint shader: multiplies each colour channel by a gain (premultiplied alpha, so scaling rgb
// alone is right). One effect is made when dimming starts and kept until it stops; a change only sets
// the gain uniforms. Swapping in a new effect for every step (as before) leaked a full-screen buffer
// per step in gnome-shell while the screen magnifier was on: hundreds of MB during a night-mode fade.
// -------------------------------------------------------------------------------------------------

// GJS passes a whole number (1, 0) as an int, which a float uniform rejects; nudge it off the integer.
const asFloat = v => (Number.isInteger(v) ? v - 1e-6 : v);

const GainEffect = GObject.registerClass(
class DimmerButGainEffect extends Clutter.ShaderEffect {
    _init(r, g, b) {
        // The default shader type is fragment on every supported GNOME. (Clutter.ShaderType was removed
        // in GNOME 50, where it became Cogl.ShaderType, so don't name the enum at all.)
        super._init();
        this.set_shader_source(`
            uniform sampler2D tex;
            uniform float gain_r;
            uniform float gain_g;
            uniform float gain_b;
            void main() {
                vec4 c = texture2D(tex, cogl_tex_coord_in[0].st);
                cogl_color_out = vec4(c.rgb * vec3(gain_r, gain_g, gain_b), c.a);
            }`);
        this.setGains(r, g, b);
    }

    setGains(r, g, b) {
        this.set_uniform_value('gain_r', asFloat(r));
        this.set_uniform_value('gain_g', asFloat(g));
        this.set_uniform_value('gain_b', asFloat(b));
        this.queue_repaint();
    }

    vfunc_paint_target(node, paintContext) {
        this.set_uniform_value('tex', 0);
        super.vfunc_paint_target(node, paintContext);
    }
});

// -------------------------------------------------------------------------------------------------
// Flyout rows
// -------------------------------------------------------------------------------------------------

/** A labelled slider row: icon, title, value text and the slider, with an optional trailing button. */
class SliderRow {
    constructor({iconName, title, onChange, steps = 0, trailingIcon = null, onTrailing = null}) {
        this.item = new PopupMenu.PopupBaseMenuItem({activate: false});
        this._onChange = onChange;
        this._steps = steps;
        this._updating = false;
        this.dragging = false;

        const icon = new St.Icon({icon_name: iconName, style_class: 'popup-menu-icon', y_align: Clutter.ActorAlign.START});
        const column = new St.BoxLayout({vertical: true, x_expand: true});
        const top = new St.BoxLayout({x_expand: true});
        this.title = new St.Label({text: title, style_class: 'dimmerbut-row-title', x_expand: true, y_align: Clutter.ActorAlign.CENTER});
        this.value = new St.Label({text: '', style_class: 'dimmerbut-row-value', y_align: Clutter.ActorAlign.CENTER});
        top.add_child(this.title);
        top.add_child(this.value);
        this.slider = new Slider(0);
        this.slider.x_expand = true;
        column.add_child(top);
        column.add_child(this.slider);

        this.item.add_child(icon);
        this.item.add_child(column);
        if (trailingIcon) {
            this.button = new St.Button({
                style_class: 'icon-button',
                can_focus: true,
                child: new St.Icon({icon_name: trailingIcon, icon_size: 16}),
                y_align: Clutter.ActorAlign.CENTER,
            });
            this.button.connect('clicked', () => onTrailing?.());
            this.item.add_child(this.button);
        }

        this.slider.connect('drag-begin', () => (this.dragging = true));
        this.slider.connect('drag-end', () => (this.dragging = false));
        this.slider.connect('notify::value', () => {
            if (this._updating)
                return;
            this._onChange(this._read());
        });
    }

    _read() {
        const v = this.slider.value;
        return this._steps > 0 ? Math.round(v * this._steps) : Math.round(v * 100);
    }

    /** Moves the slider without telling anyone (unless the user is dragging it right now). */
    setValue(v, text) {
        this.value.text = text;
        if (this.dragging)
            return;
        this._updating = true;
        this.slider.value = this._steps > 0 ? v / this._steps : v / 100;
        this._updating = false;
    }
}

const Indicator = GObject.registerClass(
class DimmerButIndicator extends PanelMenu.Button {
    _init(extension) {
        super._init(0.5, 'DimmerBut', false);
        this._ext = extension;
        this._state = null;
        this._proxy = null;
        this._monitorRows = [];
        this._monitorKey = '';
        this._pendingPower = null;

        const box = new St.BoxLayout({style_class: 'panel-status-menu-box'});
        box.add_child(new St.Icon({
            gicon: Gio.icon_new_for_string(`${extension.path}/icons/dimmerbut-symbolic.svg`),
            style_class: 'system-status-icon',
        }));
        this._label = new St.Label({style_class: 'dimmerbut-panel-label', y_align: Clutter.ActorAlign.CENTER, visible: false});
        box.add_child(this._label);
        this.add_child(box);

        this.menu.actor.add_style_class_name('dimmerbut-popup');
        this.menu.box.set_style('min-width: 340px; max-width: 340px;');
        this._buildMenu();
        this.menu.connect('open-state-changed', (_m, open) => {
            if (!open)
                return;
            this._cancelConfirm();
            if (this._proxy)
                this._proxy.RescanRemote(() => {});
            else
                this._ext.startService();
        });
    }

    // ---------------------------------------------------------------------------------------------
    // Menu
    // ---------------------------------------------------------------------------------------------

    _buildMenu() {
        this._main = new PopupMenu.PopupMenuSection();
        this.menu.addMenuItem(this._main);

        this._monitorSection = new PopupMenu.PopupMenuSection();
        this._main.addMenuItem(this._monitorSection);

        this._dim = new SliderRow({
            iconName: 'display-brightness-symbolic',
            title: 'Extra dimming',
            steps: 9,
            onChange: v => this._proxy?.SetLevelRemote(v * (this._state?.step ?? 10), () => {}),
        });
        this._main.addMenuItem(this._dim.item);

        this._night = new PopupMenu.PopupBaseMenuItem();
        this._night.add_child(new St.Icon({icon_name: 'night-light-symbolic', style_class: 'popup-menu-icon'}));
        this._night.add_child(new St.Label({text: 'Night mode', style_class: 'dimmerbut-row-title', x_expand: true, y_align: Clutter.ActorAlign.CENTER}));
        this._nightStatus = new St.Label({text: 'Off', style_class: 'dimmerbut-row-value', y_align: Clutter.ActorAlign.CENTER});
        this._night.add_child(this._nightStatus);
        this._nightSwitch = new PopupMenu.Switch(false);
        this._night.add_child(this._nightSwitch);
        this._night.connect('activate', () => this._setNight(!this._nightSwitch.state));
        this._main.addMenuItem(this._night);

        // Shown only when the dim/tint effect could not be applied on this GNOME version.
        this._effectError = new PopupMenu.PopupBaseMenuItem({activate: false, can_focus: false});
        this._effectErrorLabel = new St.Label({text: '', style_class: 'dimmerbut-hint', x_expand: true});
        this._effectErrorLabel.clutter_text.line_wrap = true;
        this._effectErrorLabel.clutter_text.line_wrap_mode = Pango.WrapMode.WORD_CHAR;
        this._effectError.add_child(this._effectErrorLabel);
        this._effectError.visible = false;
        this._main.addMenuItem(this._effectError);

        this._main.addMenuItem(new PopupMenu.PopupSeparatorMenuItem());
        const settings = new PopupMenu.PopupMenuItem('Settings…');
        settings.connect('activate', () => {
            try {
                this._ext.openPreferences();
            } catch (e) {
                console.error(`DimmerBut: could not open settings: ${e.message}\n${e.stack}`);
            }
        });
        this._main.addMenuItem(settings);
        const quit = new PopupMenu.PopupMenuItem('Quit DimmerBut');
        quit.connect('activate', () => this._proxy?.QuitRemote(() => {}));
        this._main.addMenuItem(quit);

        // "Turn off this display?" confirmation: replaces the rest of the flyout, like the Windows one.
        this._confirm = new PopupMenu.PopupMenuSection();
        this._confirm.actor.visible = false;
        const body = new PopupMenu.PopupBaseMenuItem({activate: false});
        const col = new St.BoxLayout({vertical: true, x_expand: true});
        col.add_child(new St.Label({text: 'Turn off this display?', style_class: 'dimmerbut-confirm-title'}));
        const text = new St.Label({
            text: 'This puts the display into DPM power-save mode. You can turn it back on with the monitor’s own power button.',
            style_class: 'dimmerbut-confirm-body',
        });
        text.clutter_text.line_wrap = true;
        text.clutter_text.line_wrap_mode = Pango.WrapMode.WORD_CHAR;
        col.add_child(text);
        body.add_child(col);
        this._confirm.addMenuItem(body);
        this._dontAsk = new PopupMenu.PopupSwitchMenuItem('Don’t show this warning again', false);
        this._confirm.addMenuItem(this._dontAsk);
        const yes = new PopupMenu.PopupMenuItem('Turn off');
        yes.connect('activate', () => this._confirmPowerOff());
        this._confirm.addMenuItem(yes);
        const no = new PopupMenu.PopupMenuItem('Cancel');
        no.connect('activate', () => this._cancelConfirm());
        this._confirm.addMenuItem(no);
        this.menu.addMenuItem(this._confirm);
    }

    _setNight(on) {
        if (!this._proxy)
            return;
        this._proxy.SetNightRemote(on, (_res, err) => {
            if (!err)
                return;
            // Night mode needs a location first (the same rule as the Windows build).
            this._nightSwitch.state = false;
            if (`${err.message}`.includes('NeedsLocation')) {
                this.menu.close();
                try {
                    this._ext.openPreferences();
                } catch (e) {
                    console.error(`DimmerBut: could not open settings: ${e.message}\n${e.stack}`);
                }
            } else {
                console.error(`DimmerBut: SetNight failed: ${err.message}`);
            }
        });
    }

    _askPowerOff(mon) {
        if (this._state?.suppress_power_warning) {
            this._powerOff(mon.id);
            return;
        }
        this._pendingPower = mon.id;
        this._dontAsk.setToggleState(false);
        this._main.actor.visible = false;
        this._confirm.actor.visible = true;
    }

    _confirmPowerOff() {
        if (this._pendingPower === null)
            return;
        if (this._dontAsk.state)
            this._proxy?.SetSuppressPowerWarningRemote(true, () => {});
        this._powerOff(this._pendingPower);
        this._cancelConfirm();
    }

    _powerOff(id) {
        this._proxy?.PowerOffMonitorRemote(id, () => {});
        this.menu.close();
    }

    _cancelConfirm() {
        this._pendingPower = null;
        this._confirm.actor.visible = false;
        this._main.actor.visible = true;
    }

    // ---------------------------------------------------------------------------------------------
    // State
    // ---------------------------------------------------------------------------------------------

    setProxy(proxy) {
        this._proxy = proxy;
        this.reactive = true;
        this.opacity = 255;
    }

    /** Shows (or, with null, clears) a flyout warning that dimming/tint cannot be applied. */
    setEffectError(msg) {
        this._effectErrorLabel.text = msg ?? '';
        this._effectError.visible = !!msg;
    }

    setOffline() {
        this._proxy = null;
        this._state = null;
        this._label.visible = false;
        this.opacity = 140;
    }

    setState(state) {
        this._state = state;
        const lvl = state.effective_level;
        this._label.text = `${lvl}%`;
        this._label.visible = lvl > 0;
        // Leave accessible_name as the fixed 'DimmerBut' set in _init: panel managers such as Veil use it to
        // identify the icon, so putting the level or temperature in it makes them see a new icon each change.

        this._dim.setValue(Math.round(lvl / state.step), `${lvl}%`);

        this._nightSwitch.state = state.night_enabled;
        this._nightStatus.text = state.night_enabled ? `${Math.round(state.night_kelvin)}K` : 'Off';

        this._syncMonitors(state);
    }

    _syncMonitors(state) {
        const mons = state.show_hardware_brightness ? state.monitors : [];
        const key = JSON.stringify([state.show_hardware_brightness, state.show_power_control, state.detecting, state.hint, mons.map(m => [m.id, m.name, m.power])]);
        if (key !== this._monitorKey) {
            this._monitorKey = key;
            this._monitorSection.removeAll();
            this._monitorRows = [];
            if (state.show_hardware_brightness && mons.length === 0) {
                const item = new PopupMenu.PopupBaseMenuItem({activate: false});
                const msg = state.detecting ? 'Detecting displays…' : 'No controllable displays found (DDC/CI).';
                const col = new St.BoxLayout({vertical: true, x_expand: true});
                col.add_child(new St.Label({text: msg, style_class: 'dimmerbut-hint'}));
                if (!state.detecting && state.hint) {
                    const hint = new St.Label({text: state.hint, style_class: 'dimmerbut-hint'});
                    hint.clutter_text.line_wrap = true;
                    hint.clutter_text.line_wrap_mode = Pango.WrapMode.WORD_CHAR;
                    col.add_child(hint);
                }
                item.add_child(col);
                this._monitorSection.addMenuItem(item);
            }
            for (const mon of mons) {
                const showPower = state.show_power_control && mon.power;
                const row = new SliderRow({
                    iconName: 'video-display-symbolic',
                    title: mon.name,
                    onChange: v => this._proxy?.SetMonitorBrightnessRemote(mon.id, v, () => {}),
                    trailingIcon: showPower ? 'system-shutdown-symbolic' : null,
                    onTrailing: () => this._askPowerOff(mon),
                });
                row.id = mon.id;
                this._monitorRows.push(row);
                this._monitorSection.addMenuItem(row.item);
            }
        }
        for (const row of this._monitorRows) {
            const mon = mons.find(m => m.id === row.id);
            if (mon)
                row.setValue(mon.percent, `${mon.percent}%`);
        }
    }
});

// -------------------------------------------------------------------------------------------------
// The extension
// -------------------------------------------------------------------------------------------------

export default class DimmerButExtension extends Extension {
    enable() {
        this._settings = this.getSettings();
        this._effect = null;
        this._gains = [1, 1, 1];
        this._proxy = null;
        this._signalId = 0;

        this._indicator = new Indicator(this);
        this._indicator.setOffline();
        Main.panel.addToStatusArea(this.uuid, this._indicator);

        this._settingsIds = [
            this._settings.connect('changed::hotkeys-enabled', () => this._syncHotkeys()),
            this._settings.connect('changed::hotkey-increase', () => this._syncHotkeys()),
            this._settings.connect('changed::hotkey-decrease', () => this._syncHotkeys()),
        ];
        this._syncHotkeys();

        const flags = this._settings.get_boolean('start-at-login')
            ? Gio.BusNameWatcherFlags.AUTO_START
            : Gio.BusNameWatcherFlags.NONE;
        this._watchId = Gio.bus_watch_name(Gio.BusType.SESSION, BUS_NAME, flags,
            () => this._onServiceAppeared(), () => this._onServiceVanished());
    }

    disable() {
        if (this._watchId) {
            Gio.bus_unwatch_name(this._watchId);
            this._watchId = 0;
        }
        this._dropProxy();
        this._removeEffect();
        this._removeHotkeys();
        for (const id of this._settingsIds ?? [])
            this._settings.disconnect(id);
        this._settingsIds = null;
        this._indicator?.destroy();
        this._indicator = null;
        this._settings = null;
    }

    /** Starts the service on demand (when "start at login" is off and the icon is opened). */
    startService() {
        Gio.DBus.session.call('org.freedesktop.DBus', '/org/freedesktop/DBus', 'org.freedesktop.DBus',
            'StartServiceByName', new GLib.Variant('(su)', [BUS_NAME, 0]), null, Gio.DBusCallFlags.NONE, -1, null, null);
    }

    // ---------------------------------------------------------------------------------------------
    // Service connection
    // ---------------------------------------------------------------------------------------------

    _onServiceAppeared() {
        this._dropProxy();
        new DimmerProxy(Gio.DBus.session, BUS_NAME, OBJECT_PATH, (proxy, error) => {
            if (error || !this._indicator) {
                if (error)
                    console.error(`DimmerBut: could not connect to the service: ${error.message}`);
                return;
            }
            this._proxy = proxy;
            this._signalId = proxy.connectSignal('StateChanged', (_p, _sender, [json]) => this._onState(json));
            this._indicator.setProxy(proxy);
            proxy.GetStateRemote(([json], err) => {
                if (!err)
                    this._onState(json);
            });
        });
    }

    _onServiceVanished() {
        // No service means nobody is controlling the screen: put it back to normal.
        this._dropProxy();
        this._removeEffect();
        this._indicator?.setOffline();
    }

    _dropProxy() {
        if (this._proxy && this._signalId)
            this._proxy.disconnectSignal(this._signalId);
        this._signalId = 0;
        this._proxy = null;
    }

    _onState(json) {
        let state;
        try {
            state = JSON.parse(json);
        } catch (e) {
            console.error(`DimmerBut: bad state from service: ${e.message}`);
            return;
        }
        this._applyGains(state.gains);
        this._indicator?.setState(state);
    }

    // ---------------------------------------------------------------------------------------------
    // Shader
    // ---------------------------------------------------------------------------------------------

    _applyGains(gains) {
        const [r, g, b] = gains;
        if (r >= 1 - GAIN_EPSILON && g >= 1 - GAIN_EPSILON && b >= 1 - GAIN_EPSILON) {
            this._removeEffect();
            return;
        }
        if (this._effect && this._gains.every((v, i) => Math.abs(v - gains[i]) < GAIN_EPSILON))
            return;
        this._gains = [r, g, b];
        if (this._effect) {
            this._effect.setGains(r, g, b);
            return;
        }
        try {
            this._effect = new GainEffect(r, g, b);
            Main.uiGroup.add_effect_with_name('dimmerbut-gain', this._effect);
            this._setNoScanout(true);
            Main.uiGroup.queue_redraw();
            this._indicator?.setEffectError(null);
        } catch (e) {
            console.error(`DimmerBut: could not apply the dim/tint effect: ${e.message}\n${e.stack}`);
            this._effect = null;
            this._gains = [1, 1, 1];
            this._indicator?.setEffectError(`Dimming unavailable on this GNOME version (${e.message})`);
        }
    }

    // A fullscreen window with nothing over it (a video whose controls have faded) is sent straight to the
    // display ("direct scanout"), bypassing the compositor and so our effect. Switch that off while dimming.
    _setNoScanout(on) {
        if (on === !!this._noScanout)
            return;
        try {
            if (on)
                Meta.add_debug_paint_flag(Meta.DebugPaintFlag.DISABLE_DIRECT_SCANOUT);
            else
                Meta.remove_debug_paint_flag(Meta.DebugPaintFlag.DISABLE_DIRECT_SCANOUT);
            this._noScanout = on;
        } catch (e) {
            console.error(`DimmerBut: could not toggle direct scanout: ${e.message}`);
        }
    }

    _removeEffect() {
        if (!this._effect)
            return;
        Main.uiGroup.remove_effect(this._effect);
        this._setNoScanout(false);
        this._effect = null;
        this._gains = [1, 1, 1];
        Main.uiGroup.queue_redraw();
    }

    // ---------------------------------------------------------------------------------------------
    // Hotkeys
    // ---------------------------------------------------------------------------------------------

    _syncHotkeys() {
        this._removeHotkeys();
        if (!this._settings?.get_boolean('hotkeys-enabled'))
            return;
        for (const [name, sign] of [['hotkey-increase', 1], ['hotkey-decrease', -1]]) {
            if (this._settings.get_strv(name).length === 0)
                continue;
            Main.wm.addKeybinding(name, this._settings, Meta.KeyBindingFlags.IGNORE_AUTOREPEAT, Shell.ActionMode.ALL,
                () => this._proxy?.StepLevelRemote(sign * 10, () => {}));
            (this._boundKeys ??= []).push(name);
        }
    }

    _removeHotkeys() {
        for (const name of this._boundKeys ?? [])
            Main.wm.removeKeybinding(name);
        this._boundKeys = [];
    }
}
