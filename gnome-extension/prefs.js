// DimmerBut preferences: an Adwaita window with the same sections as the Windows settings dialog.
// Changes apply immediately (no Save/Cancel): they are sent to the service, which stores them in
// ~/.config/DimmerBut/settings.json. The hotkeys and "start at login" live in GSettings instead.

import Adw from 'gi://Adw';
import Gdk from 'gi://Gdk';
import Gio from 'gi://Gio';
import GLib from 'gi://GLib';
import GObject from 'gi://GObject';
import Gtk from 'gi://Gtk';

import {ExtensionPreferences} from 'resource:///org/gnome/Shell/Extensions/js/extensions/prefs.js';

const BUS_NAME = 'io.github.manor7777.DimmerBut';
const OBJECT_PATH = '/io/github/manor7777/DimmerBut';
const IFACE_XML = `
<node>
  <interface name="io.github.manor7777.DimmerBut1">
    <method name="GetSettings"><arg type="s" direction="out"/></method>
    <method name="SetSettings"><arg type="s" direction="in"/></method>
    <method name="Geocode"><arg type="s" direction="in"/><arg type="s" direction="out"/></method>
  </interface>
</node>`;
const DimmerProxy = Gio.DBusProxy.makeProxyWrapper(IFACE_XML);

const KELVIN_NAMES = [
    [1200, 'Ember'], [1900, 'Candle'], [2300, 'Dim incandescent'], [2700, 'Incandescent'],
    [3400, 'Halogen'], [4200, 'Fluorescent'], [5500, 'Sunlight'], [6500, 'Daylight'],
];

function kelvinName(k) {
    let best = KELVIN_NAMES[0];
    for (const e of KELVIN_NAMES) {
        if (Math.abs(e[0] - k) < Math.abs(best[0] - k))
            best = e;
    }
    return best[1];
}

/** Talks to the service and keeps the working copy of settings.json. */
class Store {
    constructor() {
        this.values = {};
        this._dirty = {};
        this._timeout = 0;
        this.proxy = null;
        try {
            // Starts the service through D-Bus activation if it isn't running yet.
            this.proxy = new DimmerProxy(Gio.DBus.session, BUS_NAME, OBJECT_PATH);
            this.values = JSON.parse(this.proxy.GetSettingsSync()[0]);
        } catch (e) {
            console.error(`DimmerBut prefs: cannot reach the service: ${e.message}`);
        }
    }

    get connected() {
        return this.proxy !== null && Object.keys(this.values).length > 0;
    }

    set(key, value) {
        this.setMany({[key]: value});
    }

    setMany(obj) {
        Object.assign(this.values, obj);
        Object.assign(this._dirty, obj);
        this._queueSave();
    }

    _queueSave() {
        if (this._timeout)
            GLib.source_remove(this._timeout);
        this._timeout = GLib.timeout_add(GLib.PRIORITY_DEFAULT, 350, () => {
            this._timeout = 0;
            this.flush();
            return GLib.SOURCE_REMOVE;
        });
    }

    flush() {
        if (this._timeout) {
            GLib.source_remove(this._timeout);
            this._timeout = 0;
        }
        if (Object.keys(this._dirty).length === 0)
            return;
        // Only what changed is sent, so a toggle made elsewhere (the flyout) isn't overwritten.
        const changes = this._dirty;
        this._dirty = {};
        this.proxy?.SetSettingsRemote(JSON.stringify(changes), (_r, err) => {
            if (err)
                console.error(`DimmerBut prefs: could not save: ${err.message}`);
        });
    }
}

// -------------------------------------------------------------------------------------------------
// Row helpers
// -------------------------------------------------------------------------------------------------

function switchRow(store, key, title, subtitle, {invert = false} = {}) {
    const row = new Adw.SwitchRow({title, subtitle});
    row.active = invert ? !store.values[key] : !!store.values[key];
    row.connect('notify::active', () => store.set(key, invert ? !row.active : row.active));
    return row;
}

function spinRow(store, key, title, subtitle, min, max, step) {
    const row = new Adw.SpinRow({
        title, subtitle,
        adjustment: new Gtk.Adjustment({lower: min, upper: max, step_increment: step, page_increment: step * 5}),
    });
    row.value = store.values[key] ?? min;
    row.connect('notify::value', () => store.set(key, Math.round(row.value)));
    return row;
}

/** Hours and minutes, stored as minutes after midnight. */
function timeRow(store, key, title, subtitle) {
    const row = new Adw.ActionRow({title, subtitle});
    const total = store.values[key] ?? 0;
    const hour = new Gtk.SpinButton({
        adjustment: new Gtk.Adjustment({lower: 0, upper: 23, step_increment: 1}), valign: Gtk.Align.CENTER, orientation: Gtk.Orientation.VERTICAL, wrap: true,
    });
    const minute = new Gtk.SpinButton({
        adjustment: new Gtk.Adjustment({lower: 0, upper: 59, step_increment: 5}), valign: Gtk.Align.CENTER, orientation: Gtk.Orientation.VERTICAL, wrap: true,
    });
    hour.value = Math.floor(total / 60);
    minute.value = total % 60;
    const pad = spin => spin.connect('output', () => {
        spin.text = String(Math.round(spin.value)).padStart(2, '0');
        return true;
    });
    pad(hour);
    pad(minute);
    const save = () => store.set(key, Math.round(hour.value) * 60 + Math.round(minute.value));
    hour.connect('value-changed', save);
    minute.connect('value-changed', save);
    const colon = new Gtk.Label({label: ':', valign: Gtk.Align.CENTER});
    row.add_suffix(hour);
    row.add_suffix(colon);
    row.add_suffix(minute);
    return row;
}

/** A button that records the next key combination pressed, as a GTK accelerator string. */
function shortcutRow(gsettings, key, title, subtitle) {
    const row = new Adw.ActionRow({title, subtitle});
    const button = new Gtk.Button({valign: Gtk.Align.CENTER, has_frame: true});
    const clear = new Gtk.Button({icon_name: 'edit-clear-symbolic', valign: Gtk.Align.CENTER, css_classes: ['flat'], tooltip_text: 'Clear'});
    let capturing = false;

    const refresh = () => {
        const accel = gsettings.get_strv(key)[0] ?? '';
        const [ok, keyval, mods] = accel ? Gtk.accelerator_parse(accel) : [false, 0, 0];
        button.label = capturing ? 'Press a shortcut…' : (ok ? Gtk.accelerator_get_label(keyval, mods) : 'None');
        clear.sensitive = accel !== '';
    };
    const stop = () => {
        capturing = false;
        refresh();
    };

    button.connect('clicked', () => {
        capturing = true;
        refresh();
        button.grab_focus();
    });
    button.connect('notify::has-focus', () => {
        if (!button.has_focus && capturing)
            stop();
    });
    clear.connect('clicked', () => {
        gsettings.set_strv(key, []);
        refresh();
    });

    const keys = new Gtk.EventControllerKey();
    keys.connect('key-pressed', (_c, keyval, _code, state) => {
        if (!capturing)
            return Gdk.EVENT_PROPAGATE;
        const mods = state & Gtk.accelerator_get_default_mod_mask();
        if (keyval === Gdk.KEY_Escape) {
            stop();
            return Gdk.EVENT_STOP;
        }
        if (keyval === Gdk.KEY_BackSpace && mods === 0) {
            gsettings.set_strv(key, []);
            stop();
            return Gdk.EVENT_STOP;
        }
        // Wait for a real key: bare modifiers don't make a shortcut.
        if (mods === 0 || !Gtk.accelerator_valid(keyval, mods))
            return Gdk.EVENT_STOP;
        gsettings.set_strv(key, [Gtk.accelerator_name(keyval, mods)]);
        stop();
        return Gdk.EVENT_STOP;
    });
    button.add_controller(keys);

    row.add_suffix(button);
    row.add_suffix(clear);
    refresh();
    return row;
}

// -------------------------------------------------------------------------------------------------
// Pages
// -------------------------------------------------------------------------------------------------

export default class DimmerButPreferences extends ExtensionPreferences {
    fillPreferencesWindow(window) {
        window.set_default_size(640, 720);
        const store = new Store();
        const gsettings = this.getSettings();
        window.connect('close-request', () => {
            store.flush();
            return false;
        });

        if (!store.connected) {
            const page = new Adw.PreferencesPage({title: 'DimmerBut', icon_name: 'dialog-warning-symbolic'});
            const group = new Adw.PreferencesGroup({title: 'The DimmerBut service is not running'});
            group.add(new Adw.ActionRow({
                title: 'Could not reach the background service',
                subtitle: 'Run "dimmerbut --diagnose" in a terminal, then reopen this window.',
            }));
            page.add(group);
            window.add(page);
            return;
        }

        window.add(this._dimmingPage(store, gsettings));
        window.add(this._nightPage(store));
        window.add(this._locationPage(store, window));
        window.add(this._flyoutPage(store));
        window.add(this._hotkeysPage(gsettings));
        window.add(this._schedulePage(store));
    }

    _dimmingPage(store, gsettings) {
        const page = new Adw.PreferencesPage({title: 'Dimming', icon_name: 'display-brightness-symbolic'});
        const g = new Adw.PreferencesGroup({title: 'Dimming'});
        g.add(switchRow(store, 'DimmingEnabled', 'Enable dimming', 'Software dimming below your monitor’s minimum'));
        page.add(g);

        const startup = new Adw.PreferencesGroup({title: 'Startup'});
        startup.add(spinRow(store, 'StartupLevel', 'Startup level', 'Applied when the service starts (0–90%)', 0, 90, 10));
        const login = new Adw.SwitchRow({title: 'Start at login', subtitle: 'Keep the background service running from sign-in'});
        gsettings.bind('start-at-login', login, 'active', Gio.SettingsBindFlags.DEFAULT);
        startup.add(login);
        page.add(startup);
        return page;
    }

    _nightPage(store) {
        const page = new Adw.PreferencesPage({title: 'Night mode', icon_name: 'night-light-symbolic'});
        const g = new Adw.PreferencesGroup({title: 'Night mode'});
        g.add(switchRow(store, 'NightEnabled', 'Enable night mode', 'f.lux-style colour tint that follows the sun (set a location first)'));
        page.add(g);

        const temps = new Adw.PreferencesGroup({title: 'Colour temperature', description: 'Kelvin: lower is warmer.'});
        for (const [key, title, sub] of [
            ['DayKelvin', 'Daytime', 'During the day'],
            ['SunsetKelvin', 'Sunset', 'From sunset'],
            ['BedKelvin', 'Bedtime', 'Before you sleep'],
        ]) {
            const row = spinRow(store, key, title, `${sub} – ${kelvinName(store.values[key])}`, 1200, 6500, 100);
            row.connect('notify::value', () => (row.subtitle = `${sub} – ${kelvinName(row.value)}`));
            temps.add(row);
        }
        page.add(temps);

        const sched = new Adw.PreferencesGroup({title: 'Schedule'});
        sched.add(timeRow(store, 'WakeMinutes', 'Earliest wake time', 'Colours ease back after this'));
        sched.add(spinRow(store, 'TransitionMinutes', 'Transition length', 'Minutes to ease between colours', 1, 240, 5));
        page.add(sched);
        return page;
    }

    _locationPage(store, window) {
        const page = new Adw.PreferencesPage({title: 'Location', icon_name: 'find-location-symbolic'});
        const g = new Adw.PreferencesGroup({
            title: 'Location',
            description: 'Sunrise and sunset are calculated offline from these coordinates. Looking up a city sends only its name to the Open-Meteo geocoding API.',
        });
        const city = new Adw.EntryRow({title: 'City (e.g. "Springfield, Illinois")'});
        city.text = store.values.LocationName ?? '';
        const find = new Gtk.Button({label: 'Find', valign: Gtk.Align.CENTER, css_classes: ['suggested-action']});
        city.add_suffix(find);
        g.add(city);

        const lat = new Adw.SpinRow({
            title: 'Latitude', adjustment: new Gtk.Adjustment({lower: -90, upper: 90, step_increment: 0.01, page_increment: 1}), digits: 4,
        });
        const lon = new Adw.SpinRow({
            title: 'Longitude', adjustment: new Gtk.Adjustment({lower: -180, upper: 180, step_increment: 0.01, page_increment: 1}), digits: 4,
        });
        lat.value = store.values.Latitude ?? 0;
        lon.value = store.values.Longitude ?? 0;
        let loading = false;
        const typed = () => {
            if (loading)
                return;
            store.setMany({HasLocation: true, LocationName: 'Custom coordinates', Latitude: lat.value, Longitude: lon.value});
        };
        lat.connect('notify::value', typed);
        lon.connect('notify::value', typed);
        g.add(lat);
        g.add(lon);
        page.add(g);

        const search = () => {
            const q = city.text.trim();
            if (q.length < 2)
                return;
            find.sensitive = false;
            find.label = '…';
            store.proxy.GeocodeRemote(q, ([json], err) => {
                find.sensitive = true;
                find.label = 'Find';
                let res = {};
                try {
                    res = err ? {error: err.message} : JSON.parse(json);
                } catch (e) {
                    res = {error: e.message};
                }
                if (res.error) {
                    window.add_toast(new Adw.Toast({title: `Lookup failed: ${res.error}`}));
                } else if (res.none) {
                    window.add_toast(new Adw.Toast({title: 'No match. Try "City, Country".'}));
                } else {
                    loading = true;
                    lat.value = res.latitude;
                    lon.value = res.longitude;
                    city.text = res.name;
                    loading = false;
                    store.setMany({HasLocation: true, LocationName: res.name, Latitude: res.latitude, Longitude: res.longitude});
                }
            });
        };
        find.connect('clicked', search);
        city.connect('entry-activated', search);
        return page;
    }

    _flyoutPage(store) {
        const page = new Adw.PreferencesPage({title: 'Flyout', icon_name: 'video-display-symbolic'});
        const g = new Adw.PreferencesGroup({title: 'Monitors'});
        const hw = switchRow(store, 'ShowHardwareBrightness', 'Monitor brightness sliders', 'DDC/CI monitors and laptop panels');
        const power = switchRow(store, 'ShowPowerControl', 'Power buttons', 'Show a power-off button for each monitor');
        const warn = switchRow(store, 'SuppressPowerWarning', 'Warn before turning off', 'Ask for confirmation first', {invert: true});
        const poll = switchRow(store, 'AutoPollMonitors', 'Rescan monitors periodically', 'Picks up displays that were power-cycled');
        const interval = spinRow(store, 'PollIntervalSeconds', 'Rescan interval', 'Seconds between scans', 5, 120, 5);
        for (const r of [hw, power, warn, poll, interval])
            g.add(r);
        const sync = () => {
            const on = hw.active;
            for (const r of [power, warn, poll, interval])
                r.sensitive = on;
            warn.sensitive = on && power.active;
            interval.sensitive = on && poll.active;
        };
        for (const r of [hw, power, poll])
            r.connect('notify::active', sync);
        sync();
        page.add(g);
        return page;
    }

    _hotkeysPage(gsettings) {
        const page = new Adw.PreferencesPage({title: 'Hotkeys', icon_name: 'input-keyboard-symbolic'});
        const g = new Adw.PreferencesGroup({
            title: 'Hotkeys',
            description: 'Change dimming from any app. You can also bind "dimmerbut --increase" and "dimmerbut --decrease" in GNOME’s keyboard settings.',
        });
        const enabled = new Adw.SwitchRow({title: 'Enable hotkeys', subtitle: 'Change dimming from any app'});
        gsettings.bind('hotkeys-enabled', enabled, 'active', Gio.SettingsBindFlags.DEFAULT);
        g.add(enabled);
        const inc = shortcutRow(gsettings, 'hotkey-increase', 'Increase dimming', 'Dimmer by 10%');
        const dec = shortcutRow(gsettings, 'hotkey-decrease', 'Decrease dimming', 'Brighter by 10%');
        g.add(inc);
        g.add(dec);
        enabled.bind_property('active', inc, 'sensitive', GObject.BindingFlags.SYNC_CREATE);
        enabled.bind_property('active', dec, 'sensitive', GObject.BindingFlags.SYNC_CREATE);
        page.add(g);
        return page;
    }

    _schedulePage(store) {
        const page = new Adw.PreferencesPage({title: 'Schedule', icon_name: 'alarm-symbolic'});
        const g = new Adw.PreferencesGroup({title: 'Schedule'});
        g.add(switchRow(store, 'SchedEnabled', 'Dim on a schedule', 'Fade the screen down at night, and back up in the morning'));
        page.add(g);

        const timing = new Adw.PreferencesGroup({title: 'Timing'});
        timing.add(timeRow(store, 'SchedStartMinutes', 'Start dimming', 'Fades down from this time'));
        timing.add(timeRow(store, 'SchedEndMinutes', 'Stop dimming', 'Fades back up from this time'));
        timing.add(spinRow(store, 'SchedRampMinutes', 'Fade length', 'Minutes to ease each way', 1, 240, 5));
        page.add(timing);

        const levels = new Adw.PreferencesGroup({
            title: 'Brightness',
            description: 'Uses monitor brightness when a display can be controlled, and extra dimming otherwise.',
        });
        levels.add(spinRow(store, 'SchedDayBrightness', 'Daytime', 'Brightness outside the schedule', 10, 100, 5));
        levels.add(spinRow(store, 'SchedNightBrightness', 'Night', 'Brightness at the darkest point', 10, 100, 5));
        page.add(levels);
        return page;
    }
}
