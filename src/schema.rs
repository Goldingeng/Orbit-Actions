use base64::{engine::general_purpose::STANDARD, Engine};
use serde_json::{json, Map, Value};

use crate::{act, draw, icons, keys, sound, theme, tr};

pub const MAX_DEPTH: usize = 16;
pub const WORKFLOWS: [&str; 4] = ["selectWorkflow", "openWorkflow", "activateWorkflow", "hoverWorkflow"];

pub enum Field {
    Text,
    Flag,
    Seconds,
    Hotkey,
    Macro,
    MenuName,
}

pub struct Action {
    pub kind: &'static str,
    about: &'static str,
    fields: &'static [(&'static str, Field, bool, &'static str)],
}

pub const ACTIONS: &[Action] = &[
    Action { kind: "close-menu", about: "Close the whole menu. Almost every button should end with it, otherwise the menu stays open.", fields: &[] },
    Action { kind: "close-submenu", about: "Go back to the parent menu.", fields: &[] },
    Action { kind: "delay", about: "Wait before the next action.", fields: &[("duration", Field::Seconds, true, "Seconds, 0 to 3600.")] },
    Action {
        kind: "execute-command",
        about: "Run a command line with cmd.exe, without a console window. To start a program use: start \"\" \"C:\\path\\app.exe\".",
        fields: &[
            ("command", Field::Text, true, "The command. {{app_name}}, {{window_name}}, {{pointer_x}} and {{pointer_y}} are replaced."),
            ("detached", Field::Flag, false, "Kept for Kando files, has no effect."),
            ("isolated", Field::Flag, false, "Kept for Kando files, has no effect."),
        ],
    },
    Action { kind: "execute-macro", about: "Press and release keys one after another. Put close-menu before it so that the keys reach the other program.", fields: &[("macro", Field::Macro, true, "Array of {\"type\": \"keyDown\" or \"keyUp\", \"key\": key name, \"delay\": milliseconds}.")] },
    Action {
        kind: "focus-window",
        about: "Bring an open window to the front.",
        fields: &[
            ("appName", Field::Text, false, "Part of the program name without .exe, variants separated by |, or /regex/i."),
            ("windowName", Field::Text, false, "Part of the window title, variants separated by |, or /regex/i."),
        ],
    },
    Action { kind: "inhibit-shortcuts", about: "Turn the menu shortcuts off until the remaining actions of this workflow have run.", fields: &[] },
    Action { kind: "open-file", about: "Open a file or folder with its default program.", fields: &[("path", Field::Text, true, "Absolute path.")] },
    Action { kind: "open-menu", about: "Open another menu.", fields: &[("menu", Field::MenuName, true, "Name of the menu.")] },
    Action { kind: "open-settings", about: "Open the Orbit Actions settings window.", fields: &[] },
    Action { kind: "open-uri", about: "Open a link.", fields: &[("uri", Field::Text, true, "For example https://example.com or mailto:.")] },
    Action {
        kind: "send-websocket-message",
        about: "Send one text message to a WebSocket server.",
        fields: &[("url", Field::Text, true, "ws:// or wss:// address."), ("message", Field::Text, true, "Text to send.")],
    },
    Action { kind: "set-clipboard", about: "Copy text to the clipboard.", fields: &[("text", Field::Text, true, "The text.")] },
    Action { kind: "simulate-hotkey", about: "Press a key combination. Put close-menu before it so that the keys reach the other program.", fields: &[("hotkey", Field::Hotkey, true, "Key names joined with +, for example ControlLeft+KeyC. See the keys topic.")] },
];

pub enum Setting {
    Flag(bool),
    Number(f64, f64, f64),
    Choice(&'static str, &'static [&'static str]),
    Locale,
    Sound,
    Theme,
    Colors,
}

pub const SETTINGS: &[(&str, Setting, &str)] = &[
    ("locale", Setting::Locale, "Language of the program, auto follows Windows."),
    ("trayIconFlavor", Setting::Choice("color", &["color", "white", "black", "none"]), "Tray icon color, none hides it."),
    ("settingsWindowColorScheme", Setting::Choice("system", &["system", "light", "dark"]), "Colors of the settings window."),
    ("enableVersionCheck", Setting::Flag(true), "Check for new versions."),
    ("showIntroductionDialog", Setting::Flag(true), "Show the introduction when the settings window opens."),
    ("hideSettingsButton", Setting::Flag(false), "Hide the settings button on the screen."),
    ("settingsButtonPosition", Setting::Choice("bottom-right", &["top-left", "top-right", "bottom-left", "bottom-right"]), "Corner of the settings button."),
    ("enableMarkingMode", Setting::Flag(true), "Select items by dragging with the mouse button held."),
    ("enableTurboMode", Setting::Flag(true), "Select items by moving the mouse with a modifier key held."),
    ("hoverModeNeedsConfirmation", Setting::Flag(false), "Hover mode needs a click for the final selection."),
    ("enableGamepad", Setting::Flag(true), "Use a gamepad while a menu is open."),
    ("gamepadBackButton", Setting::Number(1.0, -1.0, 15.0), "Gamepad button that goes back, -1 for none."),
    ("gamepadCloseButton", Setting::Number(2.0, -1.0, 15.0), "Gamepad button that closes the menu, -1 for none."),
    ("altClick", Setting::Flag(false), "Open the first menu with Alt + left click."),
    ("keepInputFocus", Setting::Flag(false), "Keep the keyboard focus in the other program, turns turbo mode off."),
    ("rmbSelectsParent", Setting::Flag(false), "The right mouse button goes back instead of closing the menu."),
    ("warpMouse", Setting::Flag(true), "Move the pointer to the menu center when the menu is moved."),
    ("returnPointerToMenuOpeningPosition", Setting::Flag(false), "Move the pointer back after a selection."),
    ("triggerCenterClickOnKeyRelease", Setting::Flag(false), "Releasing the shortcut clicks the menu center."),
    ("sameShortcutBehavior", Setting::Choice("nothing", &["nothing", "cycle-from-first", "cycle-from-recent", "close"]), "What a second press of the same shortcut does."),
    ("soundTheme", Setting::Sound, "Sounds of the menu."),
    ("soundVolume", Setting::Number(0.5, 0.0, 1.0), "Volume of the sounds."),
    ("centerDeadZone", Setting::Number(50.0, 0.0, 500.0), "Radius of the center click zone in pixels."),
    ("minParentDistance", Setting::Number(150.0, 0.0, 1000.0), "Minimum distance between a submenu and its parent in pixels."),
    ("dragThreshold", Setting::Number(15.0, 0.0, 200.0), "Movement in pixels that turns a click into a drag."),
    ("maxSelectionRadius", Setting::Number(0.0, 0.0, 2000.0), "Clicks farther away than this are ignored, 0 for no limit."),
    ("gestureMinStrokeLength", Setting::Number(150.0, 0.0, 1000.0), "Minimum length of a gesture stroke in pixels."),
    ("gestureMinStrokeAngle", Setting::Number(20.0, 0.0, 90.0), "Minimum turn of a gesture in degrees."),
    ("gestureJitterThreshold", Setting::Number(10.0, 0.0, 100.0), "Smaller movements count as a pause, in pixels."),
    ("gesturePauseTimeout", Setting::Number(100.0, 0.0, 2000.0), "Pause that opens a submenu, in milliseconds."),
    ("fixedStrokeLength", Setting::Number(0.0, 0.0, 1000.0), "Open a submenu after exactly this distance, 0 to turn off."),
    ("enableDarkModeForMenuThemes", Setting::Flag(false), "Use darkMenuTheme while Windows is in dark mode."),
    ("menuTheme", Setting::Theme, "Look of the menus."),
    ("darkMenuTheme", Setting::Theme, "Look of the menus in dark mode."),
    ("menuThemeColors", Setting::Colors, "Colors per theme: {\"default\": {\"background-color\": \"#ffffff\"}}."),
    ("darkMenuThemeColors", Setting::Colors, "The same for dark mode."),
    ("zoomFactor", Setting::Number(1.0, 0.25, 4.0), "Size of the menus."),
    ("fadeInDuration", Setting::Number(75.0, 0.0, 2000.0), "Milliseconds."),
    ("fadeOutDuration", Setting::Number(100.0, 0.0, 2000.0), "Milliseconds."),
    ("enableMenuAnimations", Setting::Flag(true), "Animate the menus."),
    ("enablePointerReactiveEffects", Setting::Flag(true), "Items react to the pointer."),
    ("enableSelectionWedges", Setting::Flag(false), "Show the selection wedges."),
    ("drawQuickSelectKey", Setting::Flag(false), "Show the quick select key next to each item."),
    ("underlineQuickSelectKey", Setting::Flag(true), "Underline the quick select key in the item name."),
];

impl Setting {
    fn choices(&self) -> Option<Vec<String>> {
        let own = |list: &[&str]| list.iter().map(|s| s.to_string()).collect();
        match self {
            Setting::Choice(_, list) => Some(own(list)),
            Setting::Locale => Some(std::iter::once("auto".to_string()).chain(tr::LOCALES.iter().map(|l| l.0.to_string())).collect()),
            Setting::Sound => Some(std::iter::once("none".to_string()).chain(sound::installed().into_iter().map(|s| s.0)).collect()),
            Setting::Theme => Some(theme::THEMES.iter().map(|t| t.0.to_string()).collect()),
            _ => None,
        }
    }

    pub fn default(&self) -> Value {
        match self {
            Setting::Flag(b) => json!(b),
            Setting::Number(d, _, _) => json!(d),
            Setting::Choice(d, _) => json!(d),
            Setting::Locale => json!("auto"),
            Setting::Sound => json!("none"),
            Setting::Theme => json!("default"),
            Setting::Colors => json!({}),
        }
    }

    pub fn check(&self, value: &Value) -> Result<(), String> {
        match self {
            Setting::Flag(_) if !value.is_boolean() => Err("must be true or false".into()),
            Setting::Number(_, min, max) if !value.as_f64().is_some_and(|n| n >= *min && n <= *max) => Err(format!("must be a number from {min} to {max}")),
            Setting::Colors => {
                let themes = value.as_object().ok_or("must be an object of themes")?;
                for (id, colors) in themes {
                    if !theme::THEMES.iter().any(|t| t.0 == id) {
                        return Err(format!("unknown theme \"{id}\""));
                    }
                    let known = theme::default_colors(id);
                    for (name, color) in colors.as_object().ok_or("each theme must be an object of colors")? {
                        if !known.iter().any(|k| k.0 == name) {
                            return Err(format!("theme \"{id}\" has no color \"{name}\", it has: {}", known.iter().map(|k| k.0).collect::<Vec<_>>().join(", ")));
                        }
                        if color.as_str().and_then(theme::color).is_none() {
                            return Err(format!("color \"{name}\" must look like #ff8800 or rgba(255, 136, 0, 0.5)"));
                        }
                    }
                }
                Ok(())
            }
            _ => match self.choices() {
                Some(list) if !value.as_str().is_some_and(|v| list.iter().any(|c| c == v)) => Err(format!("must be one of: {}", list.join(", "))),
                _ => Ok(()),
            },
        }
    }
}

#[derive(Default)]
pub struct Problems {
    pub errors: Vec<(String, String)>,
    pub warnings: Vec<(String, String)>,
}

impl Problems {
    pub fn since(mut self, before: Problems) -> Problems {
        for (now, old) in [(&mut self.errors, before.errors), (&mut self.warnings, before.warnings)] {
            for (_, text) in old {
                if let Some(i) = now.iter().position(|(_, t)| *t == text) {
                    now.remove(i);
                }
            }
        }
        self
    }

    fn error(&mut self, at: &str, text: impl Into<String>) {
        self.errors.push((at.into(), text.into()));
    }

    fn warn(&mut self, at: &str, text: impl Into<String>) {
        self.warnings.push((at.into(), text.into()));
    }

    fn unknown(&mut self, at: &str, object: &Map<String, Value>, allowed: &[&str]) {
        for key in object.keys().filter(|k| !allowed.contains(&k.as_str())) {
            self.error(at, format!("unknown field \"{key}\", allowed: {}", allowed.join(", ")));
        }
    }

    fn typed(&mut self, at: &str, object: &Map<String, Value>, keys: &[&str], valid: fn(&Value) -> bool, what: &str) {
        for key in keys {
            if object.get(*key).is_some_and(|v| !v.is_null() && !valid(v)) {
                self.error(at, format!("\"{key}\" must be {what}"));
            }
        }
    }

    fn icon(&mut self, at: &str, object: &Map<String, Value>) {
        let icon = object.get("icon").and_then(Value::as_str).unwrap_or("");
        let set = object.get("iconTheme").and_then(Value::as_str).unwrap_or("");
        if icon.is_empty() {
            return;
        }
        match set {
            "material-symbols-rounded" | "simple-icons" | "simple-icons-colored" | "kando" => {
                if !draw::has_icon(set, icon) {
                    self.error(at, format!("icon \"{icon}\" is not in {set}, use search_icons"));
                }
            }
            "base64" => {
                let png = icon.split_once("base64,").and_then(|(_, data)| STANDARD.decode(data.trim()).ok());
                if !png.is_some_and(|bytes| bytes.starts_with(b"\x89PNG")) {
                    self.error(at, "a base64 icon must be data:image/png;base64, followed by a PNG file");
                }
            }
            "system" => {
                if !icons::installed().iter().any(|a| a.name == icon || a.id == icon) {
                    self.warn(at, format!("no installed application is called \"{icon}\", use list_apps"));
                }
            }
            "emoji" => {}
            _ => {
                let plain = |s: &str| !s.is_empty() && !s.contains(['/', '\\', ':']) && s != "..";
                if !plain(set) || !plain(icon) || !icons::themes_dir().join(set).join(icon).is_file() {
                    self.error(at, format!("icon \"{icon}\" is not in the icon theme \"{set}\", use search_icons"));
                }
            }
        }
    }

    fn action(&mut self, at: &str, action: &Value, menus: &[&str]) {
        let Some(object) = action.as_object() else { return self.error(at, "an action must be an object") };
        let kind = object.get("type").and_then(Value::as_str).unwrap_or("");
        let Some(spec) = ACTIONS.iter().find(|a| a.kind == kind) else {
            return self.error(at, format!("unknown action type \"{kind}\", allowed: {}", ACTIONS.iter().map(|a| a.kind).collect::<Vec<_>>().join(", ")));
        };
        let at = format!("{at}, {kind}");
        let allowed: Vec<&str> = std::iter::once("type").chain(spec.fields.iter().map(|f| f.0)).collect();
        self.unknown(&at, object, &allowed);
        for (name, field, required, _) in spec.fields {
            let Some(value) = object.get(*name).filter(|v| !v.is_null()) else {
                if *required {
                    self.error(&at, format!("\"{name}\" is required"));
                }
                continue;
            };
            match field {
                Field::Flag if !value.is_boolean() => self.error(&at, format!("\"{name}\" must be true or false")),
                Field::Seconds if !value.as_f64().is_some_and(|n| (0.0..=3600.0).contains(&n)) => self.error(&at, format!("\"{name}\" must be a number of seconds from 0 to 3600")),
                Field::Macro => match value.as_array() {
                    None => self.error(&at, "\"macro\" must be an array"),
                    Some(steps) => {
                        for step in steps {
                            let key = step["key"].as_str().unwrap_or("");
                            if !matches!(step["type"].as_str(), Some("keyDown" | "keyUp")) {
                                self.error(&at, "each macro step needs \"type\": \"keyDown\" or \"keyUp\"");
                            }
                            if act::scan(key).is_none() {
                                self.error(&at, format!("unknown key \"{key}\", see get_reference with topic keys"));
                            }
                            if !step["delay"].is_null() && !step["delay"].as_u64().is_some_and(|d| d <= 60000) {
                                self.error(&at, "\"delay\" must be a whole number of milliseconds from 0 to 60000");
                            }
                        }
                    }
                },
                Field::Flag | Field::Seconds => {}
                _ => {
                    let Some(text) = value.as_str() else {
                        self.error(&at, format!("\"{name}\" must be a string"));
                        continue;
                    };
                    if *required && text.is_empty() {
                        self.warn(&at, format!("\"{name}\" is empty"));
                    } else if matches!(field, Field::Hotkey) {
                        for key in text.split('+').filter(|k| act::scan(k).is_none()) {
                            self.error(&at, format!("unknown key \"{key}\", see get_reference with topic keys"));
                        }
                    } else if matches!(field, Field::MenuName) && !menus.contains(&text) {
                        self.warn(&at, format!("there is no menu called \"{text}\" yet"));
                    }
                }
            }
        }
    }

    fn item(&mut self, at: &str, item: &Value, root: bool, menus: &[&str], depth: usize) {
        let Some(object) = item.as_object() else { return self.error(at, "an item must be an object") };
        if depth > MAX_DEPTH {
            return self.error(at, format!("submenus can be nested at most {MAX_DEPTH} levels deep"));
        }
        self.unknown(at, object, &["type", "name", "icon", "iconTheme", "angle", "children", "selectWorkflow", "openWorkflow", "activateWorkflow", "hoverWorkflow"]);
        self.typed(at, object, &["name", "icon", "iconTheme", "type"], Value::is_string, "a string");
        self.typed(at, object, &["children"], Value::is_array, "an array");
        self.typed(at, object, &["angle"], |v| v.as_f64().is_some_and(|a| (0.0..360.0).contains(&a)), "a number from 0 to 359.9");
        if object.get("name").and_then(Value::as_str).unwrap_or("").is_empty() {
            self.error(at, "\"name\" is required");
        }
        self.icon(at, object);

        let children = object.get("children").and_then(Value::as_array).map(Vec::as_slice).unwrap_or(&[]);
        let kind = match object.get("type").and_then(Value::as_str) {
            _ if root => "root",
            Some(kind) => kind,
            None if children.is_empty() => "button",
            None => "submenu",
        };
        let flows: &[&str] = match kind {
            "root" => &["activateWorkflow"],
            "submenu" => &["openWorkflow", "activateWorkflow", "hoverWorkflow"],
            "button" => &["selectWorkflow", "hoverWorkflow"],
            other => return self.error(at, format!("\"type\" must be button or submenu, not \"{other}\"")),
        };
        if kind == "button" && !children.is_empty() {
            self.error(at, "a button cannot have children, use a submenu");
        }
        let names = pressable();
        for key in WORKFLOWS {
            let Some(flow) = object.get(key).filter(|f| !f.is_null()) else { continue };
            let at = format!("{at}, {key}");
            if !flows.contains(&key) {
                self.error(&at, format!("a {kind} has no {key}, it has: {}", flows.join(", ")));
                continue;
            }
            let Some(flow) = flow.as_object() else {
                self.error(&at, "must be an object with \"actions\"");
                continue;
            };
            self.unknown(&at, flow, &["actions", "quickSelectKey"]);
            self.typed(&at, flow, &["actions"], Value::is_array, "an array");
            self.typed(&at, flow, &["quickSelectKey"], Value::is_string, "a string");
            let quick = flow.get("quickSelectKey").and_then(Value::as_str).unwrap_or("").to_lowercase();
            if !quick.is_empty() && !names.contains(&quick) {
                self.error(&at, format!("unknown quickSelectKey \"{quick}\", allowed: {}", names.join(", ")));
            }
            for action in flow.get("actions").and_then(Value::as_array).into_iter().flatten() {
                self.action(&at, action, menus);
            }
        }
        if kind == "button" {
            let actions = object.get("selectWorkflow").and_then(|f| f["actions"].as_array()).map(Vec::as_slice).unwrap_or(&[]);
            if actions.is_empty() {
                self.warn(at, "this button does nothing when selected");
            } else if !actions.iter().any(|a| matches!(a["type"].as_str(), Some("close-menu" | "close-submenu" | "open-menu" | "open-settings"))) {
                self.warn(at, "no close-menu action, the menu stays open after this button");
            }
        }
        for child in children {
            let name = child["name"].as_str().unwrap_or("item");
            self.item(&format!("{at} > {name}"), child, false, menus, depth + 1);
        }
    }

    fn shortcut(&mut self, at: &str, shortcut: &str) {
        if shortcut.is_empty() {
            return;
        }
        let parts: Vec<String> = shortcut.split('+').map(|p| p.trim().to_lowercase()).collect();
        let modifier = |p: &String| matches!(p.as_str(), "control" | "ctrl" | "commandorcontrol" | "cmdorctrl" | "shift" | "alt" | "option" | "super" | "meta" | "win" | "command" | "cmd");
        let keys: Vec<&String> = parts.iter().filter(|p| !modifier(p)).collect();
        if keys.len() != 1 || act::shortcut(keys[0]).is_none() {
            self.error(at, format!("shortcut \"{shortcut}\" must be modifiers (Control, Shift, Alt, Super) and one key joined with +, for example Control+Shift+Space"));
        } else if parts.len() == 1 && !keys[0].starts_with('f') {
            self.warn(at, format!("shortcut \"{shortcut}\" has no modifier and takes this key away from every program"));
        }
    }

    pub fn of(doc: &Value) -> Problems {
        let mut found = Problems::default();
        let list = doc["menus"].as_array().map(Vec::as_slice).unwrap_or(&[]);
        let names: Vec<&str> = list.iter().filter_map(|m| m["root"]["name"].as_str()).collect();
        for menu in list {
            let at = format!("menu \"{}\"", menu["root"]["name"].as_str().unwrap_or(""));
            let Some(object) = menu.as_object() else {
                found.error(&at, "a menu must be an object with \"root\"");
                continue;
            };
            found.unknown(&at, object, &["root", "shortcut", "shortcutID", "centered", "anchored", "hoverMode", "tags", "conditions", "useFixedPosition", "fixedMenuPosition"]);
            found.typed(&at, object, &["shortcut", "shortcutID"], Value::is_string, "a string");
            found.typed(&at, object, &["centered", "anchored", "hoverMode", "useFixedPosition"], Value::is_boolean, "true or false");
            found.typed(&at, object, &["conditions", "fixedMenuPosition"], Value::is_object, "an object");
            found.typed(&at, object, &["tags"], |v| v.as_array().is_some_and(|a| a.iter().all(Value::is_string)), "an array of strings");
            if let Some(position) = object.get("fixedMenuPosition").and_then(Value::as_object) {
                found.unknown(&at, position, &["x", "y"]);
                found.typed(&at, position, &["x", "y"], |v| v.as_f64().is_some_and(|n| (0.0..=1.0).contains(&n)), "a number from 0 to 1");
            }
            if let Some(conditions) = object.get("conditions").and_then(Value::as_object) {
                found.unknown(&at, conditions, &["appName", "windowName", "screenArea"]);
                found.typed(&at, conditions, &["appName", "windowName"], Value::is_string, "a string");
                found.typed(&at, conditions, &["screenArea"], Value::is_object, "an object");
                if let Some(area) = conditions.get("screenArea").and_then(Value::as_object) {
                    found.unknown(&at, area, &["xMin", "xMax", "yMin", "yMax"]);
                    found.typed(&at, area, &["xMin", "xMax", "yMin", "yMax"], Value::is_number, "a number of pixels");
                }
            }
            found.shortcut(&at, menu["shortcut"].as_str().unwrap_or(""));
            found.item(&at, &menu["root"], true, &names, 1);
        }
        for collection in doc["collections"].as_array().into_iter().flatten() {
            let at = format!("collection \"{}\"", collection["name"].as_str().unwrap_or(""));
            let Some(object) = collection.as_object() else {
                found.error(&at, "a collection must be an object");
                continue;
            };
            found.unknown(&at, object, &["name", "icon", "iconTheme", "tags"]);
            found.typed(&at, object, &["name", "icon", "iconTheme"], Value::is_string, "a string");
            found.typed(&at, object, &["tags"], |v| v.as_array().is_some_and(|a| a.iter().all(Value::is_string)), "an array of strings");
            if object.get("name").and_then(Value::as_str).unwrap_or("").is_empty() {
                found.error(&at, "\"name\" is required");
            }
            found.icon(&at, object);
        }
        found
    }
}

fn pressable() -> Vec<String> {
    (1..=255).map(crate::key_name).filter(|n| !n.is_empty()).collect()
}

pub fn complete(item: &mut Value, root: bool) {
    let Some(object) = item.as_object_mut() else { return };
    let nested = object.get("children").is_some_and(|c| c.as_array().is_some_and(|c| !c.is_empty()));
    let kind = match object.get("type").and_then(Value::as_str) {
        _ if root => "root",
        Some(kind) => kind,
        None if nested => "submenu",
        None => "button",
    }
    .to_string();
    let icon = match kind.as_str() {
        "root" => "apps",
        "submenu" => "folder",
        _ => "circle",
    };
    object.insert("type".into(), json!(kind));
    object.entry("icon").or_insert(json!(icon));
    object.entry("iconTheme").or_insert(json!("material-symbols-rounded"));
    if kind != "button" {
        object.entry("children").or_insert(json!([]));
        let back = if kind == "root" { "close-menu" } else { "close-submenu" };
        object.entry("activateWorkflow").or_insert(json!({ "quickSelectKey": "Backspace", "actions": [{ "type": back }] }));
    }
    for flow in WORKFLOWS {
        if let Some(flow) = object.get_mut(flow).and_then(Value::as_object_mut) {
            flow.entry("actions").or_insert(json!([]));
        }
    }
    for child in object.get_mut("children").and_then(Value::as_array_mut).into_iter().flatten() {
        complete(child, false);
    }
}

pub fn reference(topic: &str) -> Result<Value, String> {
    Ok(match topic {
        "menus" => json!({
            "menu": {
                "root": "The center item: name, icon, iconTheme, children, optional activateWorkflow (runs on a click in the center, closes the menu by default).",
                "shortcut": "Global shortcut such as Control+Space or Control+Shift+F1. Empty for none. Several menus can share one shortcut if they have different conditions.",
                "tags": "Strings that put the menu into collections.",
                "centered": "Open in the middle of the screen instead of at the pointer.",
                "anchored": "Submenus open at the same place instead of at the pointer.",
                "hoverMode": "Select by hovering, without clicks.",
                "conditions": "Open only if all match: appName and windowName (part of the text, variants separated by |, or /regex/i), screenArea with xMin, xMax, yMin, yMax in pixels. See list_windows for names.",
                "useFixedPosition": "Open at fixedMenuPosition {x, y}, both from 0 to 1 of the screen."
            },
            "item": {
                "type": "button or submenu.",
                "name": "Label.",
                "icon": "Icon name, see search_icons. For the emoji theme the emoji itself.",
                "iconTheme": "material-symbols-rounded (default), simple-icons, simple-icons-colored, emoji, kando, system (icon of an installed application), base64, or a user icon theme.",
                "angle": "Optional fixed direction in degrees: 0 is up, 90 right, 180 down, 270 left. Fixed angles must grow in the order of the items.",
                "children": "Items of a submenu.",
                "selectWorkflow": "Buttons: what happens on selection.",
                "openWorkflow": "Submenus: runs when the submenu opens, its quickSelectKey opens the submenu.",
                "activateWorkflow": "Submenus: runs on a click in the center, goes back by default.",
                "hoverWorkflow": "Runs when the pointer moves over the item."
            },
            "workflow": "An object {\"quickSelectKey\": \"G\", \"actions\": [...]}. The key is optional. The actions run in order.",
            "advice": [
                "Up to 8 items per level are quick to reach, 12 is the practical limit. Put the rest into submenus.",
                "Items are placed clockwise. Directions 0, 90, 180 and 270 are the easiest to hit.",
                "End every button with close-menu. Before simulate-hotkey and execute-macro put close-menu first.",
                "Look at the result with preview_menu."
            ],
            "example": {
                "shortcut": "Control+Shift+Space",
                "tags": [],
                "root": {
                    "name": "Work",
                    "icon": "work",
                    "children": [
                        { "type": "button", "name": "Browser", "icon": "globe", "selectWorkflow": { "quickSelectKey": "B", "actions": [{ "type": "open-uri", "uri": "https://example.com" }, { "type": "close-menu" }] } },
                        { "type": "button", "name": "Copy", "icon": "content_copy", "selectWorkflow": { "actions": [{ "type": "close-menu" }, { "type": "simulate-hotkey", "hotkey": "ControlLeft+KeyC" }] } },
                        { "type": "submenu", "name": "Folders", "icon": "folder", "children": [
                            { "type": "button", "name": "Disk C", "icon": "hard_drive", "selectWorkflow": { "actions": [{ "type": "open-file", "path": "C:\\" }, { "type": "close-menu" }] } }
                        ] }
                    ]
                }
            }
        }),
        "actions" => ACTIONS
            .iter()
            .map(|a| {
                let fields: Map<String, Value> = a.fields.iter().map(|(name, _, required, about)| (name.to_string(), json!(if *required { format!("Required. {about}") } else { format!("Optional. {about}") }))).collect();
                json!({ "type": a.kind, "about": a.about, "fields": fields })
            })
            .collect(),
        "keys" => json!({
            "simulate-hotkey and execute-macro": { "about": "Names of physical keys, upper and lower case are the same.", "names": keys::KEYS.iter().map(|k| k.0).collect::<Vec<_>>() },
            "shortcut": "Control, Shift, Alt, Super and one of: a letter, a digit, F1 to F24, num0 to num9, Space, Enter, Tab, Backspace, Delete, Insert, Home, End, PageUp, PageDown, Up, Down, Left, Right, Escape, Plus, Minus, `",
            "quickSelectKey": pressable()
        }),
        "settings" => SETTINGS
            .iter()
            .map(|(key, setting, about)| {
                let mut entry = json!({ "about": about, "default": setting.default() });
                if let Some(list) = setting.choices() {
                    entry["values"] = json!(list);
                }
                if let Setting::Number(_, min, max) = setting {
                    entry["range"] = json!([min, max]);
                }
                (key.to_string(), entry)
            })
            .collect::<Map<String, Value>>()
            .into(),
        "themes" => theme::THEMES
            .iter()
            .map(|(id, name, _)| {
                let colors: Map<String, Value> = theme::default_colors(id).iter().map(|(k, v)| (k.to_string(), json!(v))).collect();
                let presets: Map<String, Value> = theme::presets(id)
                    .iter()
                    .filter_map(|(name, text)| Some((name.to_string(), serde_json::from_str::<Value>(text).ok()?["colors"].clone())))
                    .collect();
                json!({ "id": id, "name": name, "colors": colors, "presets": presets })
            })
            .collect(),
        _ => return Err("topic must be one of: menus, actions, keys, settings, themes".into()),
    })
}
