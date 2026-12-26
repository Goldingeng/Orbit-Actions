use serde_json::{json, Map, Value};
use std::sync::atomic::Ordering::Relaxed;
use std::sync::Mutex;
use windows_sys::Win32::Foundation::HWND;
use windows_sys::Win32::UI::WindowsAndMessaging::{IsWindowVisible, SendMessageW};

use crate::schema::{self, Problems, Setting, SETTINGS};
use crate::{act, apps, draw, icons, menu, store};

pub enum Reply {
    Json(Value),
    Image(Vec<u8>),
}

struct Change {
    config: bool,
    before: Value,
    after: Value,
}

struct History {
    undo: Vec<Change>,
    redo: Vec<Change>,
}

static HISTORY: Mutex<History> = Mutex::new(History { undo: Vec::new(), redo: Vec::new() });
const HISTORY_LIMIT: usize = 50;

pub fn tools() -> Value {
    let menu = json!({ "type": ["string", "integer"], "description": "Menu name, or its index from list_menus" });
    let path = |about: &str| json!({ "type": "array", "items": { "type": ["string", "integer"] }, "description": about });
    let position = json!({ "type": "integer", "minimum": 0, "description": "Index to insert at, the end by default" });
    let item_path = "Way to the item from the menu root: child indexes or child names, for example [2, 0] or [\"Folders\", \"Disk C\"]";
    let parent_path = "Way to the submenu that gets the items, empty or omitted for the menu root";
    let tool = |name: &str, about: &str, properties: Value, required: &[&str]| {
        let reads = matches!(name, "get_reference" | "list_menus" | "get_menu" | "preview_menu" | "get_settings" | "search_icons" | "list_apps" | "list_windows");
        let mut schema = json!({ "type": "object", "properties": properties, "additionalProperties": false });
        if !required.is_empty() {
            schema["required"] = json!(required);
        }
        json!({
            "name": name,
            "description": about,
            "inputSchema": schema,
            "annotations": { "readOnlyHint": reads, "destructiveHint": name.starts_with("delete"), "openWorldHint": false }
        })
    };
    json!([
        tool("get_reference", "Formats and allowed values. Read topic menus and topic actions before creating a menu, it has a full example.", json!({
            "topic": { "type": "string", "enum": ["menus", "actions", "keys", "settings", "themes"] }
        }), &["topic"]),
        tool("list_menus", "List all menus with index, name, shortcut and tags, the collections, and shortcuts that Windows refused because another program uses them.", json!({}), &[]),
        tool("get_menu", "Read one menu completely. Embedded base64 icons are shortened unless includeIconData is true.", json!({
            "menu": menu, "includeIconData": { "type": "boolean" }
        }), &["menu"]),
        tool("create_menu", "Create a menu with all its items in one call. Missing types, icons and center actions are filled in. The new menu works at once.", json!({
            "menu": { "type": "object", "description": "Menu object with root {name, icon, children} and optional shortcut, tags, conditions, centered, anchored, hoverMode. Format: get_reference topic menus" },
            "position": position
        }), &["menu"]),
        tool("update_menu", "Change fields of a menu. Objects are merged, arrays are replaced, null removes a field. To rename: {\"root\": {\"name\": \"New\"}}.", json!({
            "menu": menu, "changes": { "type": "object" }
        }), &["menu", "changes"]),
        tool("delete_menu", "Delete a menu. undo brings it back.", json!({ "menu": menu }), &["menu"]),
        tool("duplicate_menu", "Copy a menu. The copy has no shortcut.", json!({ "menu": menu, "name": { "type": "string", "description": "Name of the copy" } }), &["menu"]),
        tool("move_menu", "Change the place of a menu in the list.", json!({ "menu": menu, "position": { "type": "integer", "minimum": 0 } }), &["menu", "position"]),
        tool("add_items", "Add buttons or submenus to a menu or submenu.", json!({
            "menu": menu, "parent": path(parent_path),
            "items": { "type": "array", "items": { "type": "object" }, "description": "Items in the format of get_reference topic menus" },
            "position": position
        }), &["menu", "items"]),
        tool("update_item", "Change fields of one item. Objects are merged, arrays such as actions and children are replaced, null removes a field.", json!({
            "menu": menu, "path": path(item_path), "changes": { "type": "object" }
        }), &["menu", "path", "changes"]),
        tool("delete_item", "Delete an item with everything in it. undo brings it back.", json!({ "menu": menu, "path": path(item_path) }), &["menu", "path"]),
        tool("move_item", "Move an item within its submenu, to another submenu or to another menu.", json!({
            "menu": menu, "path": path(item_path),
            "toMenu": { "type": ["string", "integer"], "description": "Target menu, the same menu by default" },
            "toParent": path("Way to the target submenu before the move, empty for the menu root. Without toMenu and toParent the item stays with its siblings"),
            "position": { "type": "integer", "minimum": 0, "description": "Index among the new siblings after the move, the end by default" }
        }), &["menu", "path"]),
        tool("set_collections", "Replace the list of collections. A collection shows the menus that have all of its tags.", json!({
            "collections": { "type": "array", "items": { "type": "object" }, "description": "Array of {name, icon, iconTheme, tags}" }
        }), &["collections"]),
        tool("preview_menu", "Draw a menu or one of its submenus with the current theme and return the picture.", json!({
            "menu": menu, "path": path("Way to the submenu to show, empty for the menu root")
        }), &["menu"]),
        tool("show_menu", "Open a menu on the screen at the pointer, the user can then select something.", json!({ "menu": menu }), &["menu"]),
        tool("close_menu", "Close the menu that is open on the screen.", json!({}), &[]),
        tool("get_settings", "Read all settings: behavior, look, sounds, gamepad. Settings that were never changed show their default.", json!({}), &[]),
        tool("update_settings", "Change settings, including the menu theme and its colors. Names and values: get_reference topics settings and themes. null restores the default.", json!({
            "changes": { "type": "object" }
        }), &["changes"]),
        tool("search_icons", "Find icon names. Without iconTheme it searches material-symbols-rounded (general icons) and simple-icons (brand logos).", json!({
            "query": { "type": "string", "description": "Words in English, for example folder open" },
            "iconTheme": { "type": "string", "description": "material-symbols-rounded, simple-icons, simple-icons-colored, kando or a user icon theme" },
            "limit": { "type": "integer", "minimum": 1, "maximum": 500, "description": "60 by default" }
        }), &["query"]),
        tool("list_apps", "Installed applications with the command that starts each one. The name also works as icon with iconTheme system.", json!({
            "query": { "type": "string", "description": "Part of the name" }
        }), &[]),
        tool("list_windows", "Open windows with program name and title, for menu conditions and focus-window.", json!({}), &[]),
        tool("undo", "Take back the last change made through this API. Refuses if the user has changed the same file since.", json!({}), &[]),
        tool("redo", "Repeat the change that was taken back by undo.", json!({}), &[])
    ])
}

fn read(config: bool) -> Result<Value, String> {
    let path = if config { menu::config_path() } else { menu::path() };
    let text = match std::fs::read_to_string(&path) {
        Ok(text) => text,
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => String::new(),
        Err(error) => return Err(format!("cannot read {}: {error}", path.display())),
    };
    let text = text.trim_start_matches('\u{feff}').trim();
    let empty = if config { json!({}) } else { json!({ "version": "3.0.0", "menus": [], "collections": [] }) };
    if text.is_empty() {
        return Ok(empty);
    }
    let value: Value = serde_json::from_str(text).map_err(|error| format!("{} is damaged and was left as it is: {error}", path.display()))?;
    if !value.is_object() || (!config && !value["menus"].as_array().is_some_and(|menus| menus.iter().all(|m| m["root"].is_object()))) {
        return Err(format!("{} has an unexpected format and was left as it is", path.display()));
    }
    Ok(value)
}

fn write(config: bool, value: &Value) -> Result<(), String> {
    let path = if config { menu::config_path() } else { menu::path() };
    store::write_json(&path, value).map_err(|error| format!("cannot write {}: {error}", path.display()))?;
    crate::send_text(crate::MAIN.load(Relaxed) as HWND, "--reload");
    Ok(())
}

fn save(history: &mut History, config: bool, before: Value, after: &Value) -> Result<(), String> {
    if before == *after {
        return Ok(());
    }
    write(config, after)?;
    history.redo.clear();
    history.undo.push(Change { config, before, after: after.clone() });
    if history.undo.len() > HISTORY_LIMIT {
        history.undo.remove(0);
    }
    Ok(())
}

fn find_menu(doc: &Value, wanted: &Value) -> Result<usize, String> {
    let menus = doc["menus"].as_array().map(Vec::as_slice).unwrap_or(&[]);
    if let Some(index) = wanted.as_u64() {
        return if (index as usize) < menus.len() { Ok(index as usize) } else { Err(format!("there is no menu {index}, the list has {} menus", menus.len())) };
    }
    let name = wanted.as_str().ok_or("\"menu\" must be a menu name or index")?;
    let found: Vec<usize> = (0..menus.len()).filter(|&i| menus[i]["root"]["name"] == name).collect();
    match found[..] {
        [index] => Ok(index),
        [] => Err(format!("there is no menu \"{name}\", the menus are: {}", menus.iter().filter_map(|m| m["root"]["name"].as_str()).collect::<Vec<_>>().join(", "))),
        _ => Err(format!("several menus are called \"{name}\", use one of the indexes {found:?}")),
    }
}

fn find_path(root: &Value, wanted: &Value) -> Result<Vec<usize>, String> {
    let steps = match wanted {
        Value::Null => return Ok(vec![]),
        Value::Array(steps) => steps,
        _ => return Err("a path must be an array of child indexes or names".into()),
    };
    let mut node = root;
    let mut path = vec![];
    for step in steps {
        let children = node["children"].as_array().map(Vec::as_slice).unwrap_or(&[]);
        let here = node["name"].as_str().unwrap_or("");
        let index = if let Some(index) = step.as_u64() {
            index as usize
        } else {
            let name = step.as_str().ok_or("a path must be an array of child indexes or names")?;
            let found: Vec<usize> = (0..children.len()).filter(|&i| children[i]["name"] == name).collect();
            match found[..] {
                [index] => index,
                [] => return Err(format!("\"{here}\" has no item \"{name}\", it has: {}", children.iter().filter_map(|c| c["name"].as_str()).collect::<Vec<_>>().join(", "))),
                _ => return Err(format!("\"{here}\" has several items \"{name}\", use one of the indexes {found:?}")),
            }
        };
        node = children.get(index).ok_or_else(|| format!("\"{here}\" has no item {index}, it has {} items", children.len()))?;
        path.push(index);
    }
    Ok(path)
}

fn node<'a>(doc: &'a mut Value, menu: usize, path: &[usize]) -> Result<&'a mut Value, String> {
    let mut item = doc["menus"].get_mut(menu).and_then(|m| m.get_mut("root"));
    for &i in path {
        item = item.and_then(|item| item.get_mut("children")).and_then(|c| c.get_mut(i));
    }
    item.ok_or_else(|| "the item does not exist".into())
}

fn children(item: &mut Value) -> Result<&mut Vec<Value>, String> {
    let name = item["name"].as_str().unwrap_or("").to_string();
    let nested = item["children"].as_array().is_some_and(|c| !c.is_empty());
    if !matches!(item["type"].as_str(), Some("root" | "submenu")) && !nested {
        return Err(format!("\"{name}\" is a button and cannot hold items"));
    }
    let object = item.as_object_mut().ok_or("the item is damaged")?;
    let list = object.entry("children").or_insert(json!([]));
    if list.is_null() {
        *list = json!([]);
    }
    list.as_array_mut().ok_or_else(|| "the item is damaged".into())
}

fn merge(target: &mut Value, changes: &Value) {
    let Some(changes) = changes.as_object() else {
        *target = changes.clone();
        return;
    };
    if !target.is_object() {
        *target = json!({});
    }
    let Some(object) = target.as_object_mut() else { return };
    for (key, value) in changes {
        if value.is_null() {
            object.remove(key);
        } else {
            merge(object.entry(key).or_insert(Value::Null), value);
        }
    }
}

fn prune(item: &mut Value) {
    if let Some(list) = item.get_mut("children").and_then(Value::as_array_mut) {
        list.retain(|child| !child.is_null());
        list.iter_mut().for_each(prune);
    }
}

fn outline(item: &Value, path: &mut Vec<usize>, lines: &mut Vec<String>) {
    for (i, child) in item["children"].as_array().into_iter().flatten().enumerate() {
        path.push(i);
        lines.push(format!("{path:?} {} ({})", child["name"].as_str().unwrap_or(""), child["type"].as_str().unwrap_or("item")));
        outline(child, path, lines);
        path.pop();
    }
}

fn shorten(value: &mut Value) {
    match value {
        Value::Object(object) => {
            if let Some(Value::String(icon)) = object.get_mut("icon") {
                if let Some(at) = icon.find("base64,").filter(|_| icon.len() > 200) {
                    *icon = format!("{}<{} characters, not shown>", &icon[..at + 7], icon.len() - at - 7);
                }
            }
            object.values_mut().for_each(shorten);
        }
        Value::Array(list) => list.iter_mut().for_each(shorten),
        _ => {}
    }
}

fn position(args: &Value, len: usize) -> usize {
    args["position"].as_u64().map_or(len, |p| (p as usize).min(len))
}

pub fn edit(name: &str, args: &Value, doc: &mut Value) -> Result<Option<usize>, String> {
    let count = doc["menus"].as_array().map_or(0, Vec::len);
    let object = |key: &str| args[key].as_object().map(|_| args[key].clone()).ok_or_else(|| format!("\"{key}\" must be an object"));
    let subject = if matches!(name, "create_menu" | "set_collections") { 0 } else { find_menu(doc, &args["menu"])? };
    let mut result = Some(subject);
    match name {
        "create_menu" => {
            let mut menu = object("menu")?;
            if !menu["root"].is_object() {
                return Err("\"menu\" needs a \"root\" object with name, icon and children, see get_reference with topic menus".into());
            }
            schema::complete(&mut menu["root"], true);
            for (key, value) in [("shortcut", json!("")), ("shortcutID", json!("")), ("centered", json!(false)), ("anchored", json!(false)), ("hoverMode", json!(false)), ("tags", json!([]))] {
                if menu[key].is_null() {
                    menu[key] = value;
                }
            }
            let at = position(args, count);
            doc["menus"].as_array_mut().ok_or("menus.json has no menus")?.insert(at, menu);
            result = Some(at);
        }
        "update_menu" => {
            let changes = object("changes")?;
            let menu = &mut doc["menus"][subject];
            merge(menu, &changes);
            if changes["root"]["children"].is_array() {
                schema::complete(&mut menu["root"], true);
            }
        }
        "delete_menu" => {
            doc["menus"].as_array_mut().ok_or("menus.json has no menus")?.remove(subject);
            result = None;
        }
        "duplicate_menu" => {
            let mut copy = doc["menus"][subject].clone();
            copy["shortcut"] = json!("");
            copy["shortcutID"] = json!("");
            if let Some(name) = args["name"].as_str() {
                copy["root"]["name"] = json!(name);
            }
            doc["menus"].as_array_mut().ok_or("menus.json has no menus")?.insert(subject + 1, copy);
            result = Some(subject + 1);
        }
        "move_menu" => {
            let to = args["position"].as_u64().ok_or("\"position\" must be an index")? as usize;
            let list = doc["menus"].as_array_mut().ok_or("menus.json has no menus")?;
            let menu = list.remove(subject);
            let to = to.min(list.len());
            list.insert(to, menu);
            result = Some(to);
        }
        "add_items" => {
            let parent = find_path(&doc["menus"][subject]["root"], &args["parent"])?;
            let mut items = args["items"].as_array().filter(|i| !i.is_empty()).ok_or("\"items\" must be an array with at least one item")?.clone();
            if items.iter().any(|item| !item.is_object()) {
                return Err("each item must be an object, see get_reference with topic menus".into());
            }
            items.iter_mut().for_each(|item| schema::complete(item, false));
            let list = children(node(doc, subject, &parent)?)?;
            let at = position(args, list.len());
            list.splice(at..at, items);
        }
        "update_item" => {
            let changes = object("changes")?;
            let path = find_path(&doc["menus"][subject]["root"], &args["path"])?;
            let item = node(doc, subject, &path)?;
            merge(item, &changes);
            if changes["children"].is_array() || changes["type"].is_string() {
                schema::complete(item, path.is_empty());
            }
        }
        "delete_item" => {
            let mut path = find_path(&doc["menus"][subject]["root"], &args["path"])?;
            let index = path.pop().ok_or("the path is empty, use delete_menu to delete a whole menu")?;
            children(node(doc, subject, &path)?)?.remove(index);
        }
        "move_item" => {
            let path = find_path(&doc["menus"][subject]["root"], &args["path"])?;
            let (&index, siblings) = path.split_last().ok_or("the path is empty, use move_menu to move a whole menu")?;
            let target = if args["toMenu"].is_null() { subject } else { find_menu(doc, &args["toMenu"])? };
            let parent = if args["toParent"].is_null() && args["toMenu"].is_null() {
                siblings.to_vec()
            } else {
                find_path(&doc["menus"][target]["root"], &args["toParent"])?
            };
            if target == subject && parent.starts_with(&path) {
                return Err("an item cannot be moved into itself".into());
            }
            children(node(doc, target, &parent)?)?;
            let item = std::mem::take(node(doc, subject, &path)?);
            let list = children(node(doc, target, &parent)?)?;
            let mut at = position(args, list.len());
            if target == subject && parent == siblings && at >= index {
                at = (at + 1).min(list.len());
            }
            list.insert(at, item);
            for menu in [subject, target] {
                prune(&mut doc["menus"][menu]["root"]);
            }
            result = Some(target);
        }
        "set_collections" => {
            let mut list = args["collections"].as_array().ok_or("\"collections\" must be an array")?.clone();
            for collection in list.iter_mut().filter_map(Value::as_object_mut) {
                collection.entry("icon").or_insert(json!("sell"));
                collection.entry("iconTheme").or_insert(json!("material-symbols-rounded"));
                collection.entry("tags").or_insert(json!([]));
            }
            doc["collections"] = Value::Array(list);
            result = None;
        }
        _ => return Err(format!("unknown tool {name}")),
    }
    Ok(result)
}

fn change_menus(name: &str, args: &Value) -> Result<Value, String> {
    let mut history = HISTORY.lock().unwrap_or_else(|e| e.into_inner());
    let before = read(false)?;
    let mut doc = before.clone();
    let result = edit(name, args, &mut doc)?;
    let found = Problems::of(&doc).since(Problems::of(&before));
    let text = |list: &[(String, String)]| list.iter().map(|(at, text)| format!("{at}: {text}")).collect::<Vec<_>>();
    if !found.errors.is_empty() {
        let list = text(&found.errors);
        let more = if list.len() > 20 { format!("\n{} more", list.len() - 20) } else { String::new() };
        return Err(format!("Nothing was changed.\n{}{more}", list[..list.len().min(20)].join("\n")));
    }
    save(&mut history, false, before, &doc)?;

    let mut reply = json!({ "saved": true });
    if let Some(index) = result {
        let menu = &doc["menus"][index];
        let mut items = vec![];
        outline(&menu["root"], &mut vec![], &mut items);
        reply["menu"] = json!({ "index": index, "name": menu["root"]["name"], "shortcut": menu["shortcut"], "items": items });
        let shortcut = menu["shortcut"].as_str().unwrap_or("");
        if crate::BLOCKED.lock().unwrap_or_else(|e| e.into_inner()).iter().any(|b| b == shortcut) {
            reply["shortcutProblem"] = json!(format!("Windows refused {shortcut}, another program already uses it. Choose a different one."));
        }
    }
    if !found.warnings.is_empty() {
        reply["warnings"] = json!(text(&found.warnings));
    }
    Ok(reply)
}

fn change_settings(changes: &Value) -> Result<Value, String> {
    let changes = changes.as_object().ok_or("\"changes\" must be an object")?;
    let mut history = HISTORY.lock().unwrap_or_else(|e| e.into_inner());
    let before = read(true)?;
    let mut config = before.clone();
    let mut errors = vec![];
    let mut now = Map::new();
    for (key, value) in changes {
        let Some((_, setting, _)) = SETTINGS.iter().find(|s| s.0 == key) else {
            errors.push(format!("unknown setting \"{key}\", see get_reference with topic settings"));
            continue;
        };
        merge(&mut config, &json!({ key: value }));
        if !value.is_null() {
            let checked = if matches!(setting, Setting::Colors) {
                let mut given = json!({});
                merge(&mut given, value);
                given
            } else {
                value.clone()
            };
            if let Err(text) = setting.check(&checked) {
                errors.push(format!("\"{key}\" {text}"));
            }
        }
        let value = if config[key].is_null() { setting.default() } else { config[key].clone() };
        now.insert(key.clone(), value);
    }
    if !errors.is_empty() {
        return Err(format!("Nothing was changed.\n{}", errors.join("\n")));
    }
    save(&mut history, true, before, &config)?;
    Ok(json!({ "saved": true, "settings": now }))
}

fn step_back(redo: bool) -> Result<Value, String> {
    let mut history = HISTORY.lock().unwrap_or_else(|e| e.into_inner());
    let from = if redo { &history.redo } else { &history.undo };
    let Some(change) = from.last() else {
        return Err(if redo { "there is nothing to redo" } else { "there is nothing to undo, only changes made through this API since Orbit Actions started can be taken back" }.into());
    };
    let (expected, wanted) = if redo { (&change.before, &change.after) } else { (&change.after, &change.before) };
    if read(change.config)? != *expected {
        return Err("the user has changed this file since, so the change was not taken back. Make the edit directly instead".into());
    }
    write(change.config, wanted)?;
    let what = if change.config { "settings" } else { "menus" };
    let History { undo, redo: later } = &mut *history;
    let (from, to) = if redo { (later, undo) } else { (undo, later) };
    to.extend(from.pop());
    Ok(json!({ "saved": true, "restored": what }))
}

pub fn call(name: &str, args: &Value) -> Result<Reply, String> {
    if menu::config()["enableAgentApi"] == false {
        return Err("The user has turned access for AI agents off. It can be turned on in the general settings of Orbit Actions.".into());
    }
    let main = crate::MAIN.load(Relaxed) as HWND;
    let query = args["query"].as_str().unwrap_or("").to_lowercase();
    let matches = |text: &str| query.split_whitespace().all(|word| text.to_lowercase().contains(word));
    let reply = match name {
        "get_reference" => schema::reference(args["topic"].as_str().unwrap_or(""))?,
        "list_menus" => {
            let mut doc = read(false)?;
            shorten(&mut doc["collections"]);
            let menus: Vec<Value> = doc["menus"]
                .as_array()
                .into_iter()
                .flatten()
                .enumerate()
                .map(|(i, m)| json!({ "index": i, "name": m["root"]["name"], "shortcut": m["shortcut"], "tags": m["tags"], "items": m["root"]["children"].as_array().map_or(0, Vec::len) }))
                .collect();
            json!({ "menus": menus, "collections": doc["collections"], "refusedShortcuts": *crate::BLOCKED.lock().unwrap_or_else(|e| e.into_inner()) })
        }
        "get_menu" => {
            let doc = read(false)?;
            let index = find_menu(&doc, &args["menu"])?;
            let mut menu = doc["menus"][index].clone();
            if args["includeIconData"] != true {
                shorten(&mut menu);
            }
            json!({ "index": index, "menu": menu })
        }
        "preview_menu" => {
            let doc = read(false)?;
            let index = find_menu(&doc, &args["menu"])?;
            let root = &doc["menus"][index]["root"];
            let path = find_path(root, &args["path"])?;
            let item = menu::item(root, true);
            let shown = path.iter().try_fold(&item, |item, &i| item.children.get(i));
            if shown.is_none_or(|shown| shown.kind == menu::Kind::Button) {
                return Err("only a menu or a submenu can be shown, not a button".into());
            }
            return draw::preview(&item, &path, &menu::settings()).map(Reply::Image).ok_or_else(|| "the menu could not be drawn".into());
        }
        "show_menu" => {
            let index = find_menu(&read(false)?, &args["menu"])?;
            unsafe { SendMessageW(main, crate::OPEN, index, 0) };
            if unsafe { IsWindowVisible(main) } == 0 {
                return Err("the menu did not open".into());
            }
            json!({ "open": true })
        }
        "close_menu" => {
            unsafe { SendMessageW(main, crate::HIDE, 0, 0) };
            json!({ "open": false })
        }
        "get_settings" => {
            let config = read(true)?;
            SETTINGS.iter().map(|(key, setting, _)| (key.to_string(), if config[*key].is_null() { setting.default() } else { config[*key].clone() })).collect::<Map<_, _>>().into()
        }
        "update_settings" => change_settings(&args["changes"])?,
        "search_icons" => {
            let limit = args["limit"].as_u64().unwrap_or(60).clamp(1, 500) as usize;
            let themes: Vec<&str> = args["iconTheme"].as_str().map_or(vec!["material-symbols-rounded", "simple-icons"], |t| vec![t]);
            let mut found = Map::new();
            for theme in themes {
                let mut names: Vec<String> = match theme {
                    "material-symbols-rounded" | "simple-icons" | "simple-icons-colored" | "kando" => draw::icon_names(theme).into_iter().map(String::from).collect(),
                    "system" => icons::installed().iter().map(|a| a.name.clone()).collect(),
                    _ if theme.is_empty() || theme.contains(['/', '\\', ':']) || theme == ".." => return Err("unknown icon theme".into()),
                    _ => std::fs::read_dir(icons::themes_dir().join(theme))
                        .map_err(|_| format!("there is no icon theme \"{theme}\""))?
                        .flatten()
                        .map(|e| e.file_name().to_string_lossy().to_string())
                        .filter(|n| matches!(n.to_lowercase().rsplit('.').next(), Some("png" | "svg")))
                        .collect(),
                };
                names.retain(|n| matches(&n.replace('_', " ")) || matches(n));
                names.sort_by_key(|n| (n.len(), n.clone()));
                let total = names.len();
                names.truncate(limit);
                found.insert(theme.into(), json!({ "total": total, "names": names }));
            }
            found.into()
        }
        "list_apps" => apps::list()
            .into_iter()
            .filter(|a| matches(&a.name))
            .map(|a| json!({ "name": a.name, "command": format!("start \"\" \"shell:AppsFolder\\{}\"", a.id) }))
            .collect(),
        "list_windows" => act::windows().into_iter().map(|(app, title)| json!({ "appName": app, "windowName": title })).collect(),
        "undo" => step_back(false)?,
        "redo" => step_back(true)?,
        _ => change_menus(name, args)?,
    };
    Ok(Reply::Json(reply))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::theme;

    fn doc() -> Value {
        json!({ "menus": [], "collections": [] })
    }

    fn run(doc: &mut Value, name: &str, args: Value) -> Result<Vec<String>, String> {
        let before = doc.clone();
        let mut next = doc.clone();
        edit(name, &args, &mut next)?;
        let found = Problems::of(&next).since(Problems::of(&before));
        if !found.errors.is_empty() {
            return Err(found.errors.iter().map(|e| format!("{}: {}", e.0, e.1)).collect::<Vec<_>>().join("\n"));
        }
        *doc = next;
        Ok(found.warnings.into_iter().map(|w| w.1).collect())
    }

    fn names(item: &Value) -> Vec<&str> {
        item["children"].as_array().unwrap().iter().map(|c| c["name"].as_str().unwrap()).collect()
    }

    fn sample() -> Value {
        let mut doc = doc();
        let button = |name: &str| json!({ "name": name, "icon": "globe", "selectWorkflow": { "actions": [{ "type": "close-menu" }] } });
        let menu = |name: &str| json!({ "root": { "name": name, "children": [button("a"), button("b"), { "name": "s", "children": [button("c"), button("d")] }] } });
        run(&mut doc, "create_menu", json!({ "menu": menu("one") })).unwrap();
        run(&mut doc, "create_menu", json!({ "menu": menu("two") })).unwrap();
        doc
    }

    #[test]
    fn example_and_actions_are_valid() {
        let mut doc = doc();
        let example = schema::reference("menus").unwrap()["example"].clone();
        assert!(run(&mut doc, "create_menu", json!({ "menu": example })).unwrap().is_empty());
        assert!(Problems::of(&menu::example()).errors.is_empty());
        for topic in ["actions", "keys", "settings", "themes"] {
            schema::reference(topic).unwrap();
        }
        for (_, setting, _) in SETTINGS {
            setting.check(&setting.default()).unwrap();
        }
        assert_eq!(tools().as_array().unwrap().len(), 23);
    }

    #[test]
    fn fills_missing_fields() {
        let doc = sample();
        let root = &doc["menus"][0]["root"];
        assert_eq!(root["type"], "root");
        assert_eq!(root["activateWorkflow"]["actions"][0]["type"], "close-menu");
        assert_eq!(root["children"][2]["type"], "submenu");
        assert_eq!(root["children"][0]["iconTheme"], "material-symbols-rounded");
    }

    #[test]
    fn moves_items() {
        let mut doc = sample();
        run(&mut doc, "move_item", json!({ "menu": "one", "path": ["a"], "position": 1 })).unwrap();
        assert_eq!(names(&doc["menus"][0]["root"]), ["b", "a", "s"]);
        run(&mut doc, "move_item", json!({ "menu": "one", "path": ["s"], "position": 0 })).unwrap();
        assert_eq!(names(&doc["menus"][0]["root"]), ["s", "b", "a"]);
        run(&mut doc, "move_item", json!({ "menu": "one", "path": ["s"] })).unwrap();
        assert_eq!(names(&doc["menus"][0]["root"]), ["b", "a", "s"]);
        run(&mut doc, "move_item", json!({ "menu": "one", "path": ["b"], "toParent": ["s"], "position": 1 })).unwrap();
        assert_eq!(names(&doc["menus"][0]["root"]), ["a", "s"]);
        assert_eq!(names(&doc["menus"][0]["root"]["children"][1]), ["c", "b", "d"]);
        run(&mut doc, "move_item", json!({ "menu": "one", "path": ["s", "c"], "toMenu": "two", "position": 0 })).unwrap();
        assert_eq!(names(&doc["menus"][1]["root"]), ["c", "a", "b", "s"]);
        run(&mut doc, "move_item", json!({ "menu": "one", "path": ["s", "b"], "toParent": [], "position": 0 })).unwrap();
        assert_eq!(names(&doc["menus"][0]["root"]), ["b", "a", "s"]);
        assert!(run(&mut doc, "move_item", json!({ "menu": "one", "path": ["s"], "toParent": ["s"] })).is_err());
        assert!(run(&mut doc, "move_item", json!({ "menu": "one", "path": ["a"], "toParent": ["b"] })).is_err());
    }

    #[test]
    fn edits_items_and_menus() {
        let mut doc = sample();
        run(&mut doc, "add_items", json!({ "menu": 0, "parent": ["s"], "position": 0, "items": [{ "name": "x" }] })).unwrap();
        assert_eq!(names(&doc["menus"][0]["root"]["children"][2]), ["x", "c", "d"]);
        run(&mut doc, "update_item", json!({ "menu": 0, "path": [2, "x"], "changes": { "name": "y", "angle": 90 } })).unwrap();
        run(&mut doc, "update_item", json!({ "menu": 0, "path": [2, "y"], "changes": { "angle": null } })).unwrap();
        assert!(doc["menus"][0]["root"]["children"][2]["children"][0].get("angle").is_none());
        run(&mut doc, "delete_item", json!({ "menu": 0, "path": [2, "y"] })).unwrap();
        run(&mut doc, "update_menu", json!({ "menu": "two", "changes": { "shortcut": "Control+Shift+K", "root": { "name": "three" } } })).unwrap();
        assert_eq!(names(&doc["menus"][1]["root"]), ["a", "b", "s"]);
        run(&mut doc, "duplicate_menu", json!({ "menu": "three", "name": "four" })).unwrap();
        assert_eq!(doc["menus"][2]["shortcut"], "");
        run(&mut doc, "move_menu", json!({ "menu": "four", "position": 0 })).unwrap();
        run(&mut doc, "delete_menu", json!({ "menu": "one" })).unwrap();
        assert_eq!(doc["menus"].as_array().unwrap().iter().map(|m| m["root"]["name"].as_str().unwrap()).collect::<Vec<_>>(), ["four", "three"]);
    }

    #[test]
    fn rejects_mistakes() {
        let mut doc = sample();
        let kept = doc.clone();
        let bad = |changes: Value| json!({ "menu": "one", "path": ["a"], "changes": changes });
        for changes in [
            json!({ "nmae": "x" }),
            json!({ "name": null }),
            json!({ "icon": "no-such-icon" }),
            json!({ "iconTheme": "..", "icon": "menus.json" }),
            json!({ "iconTheme": "base64", "icon": "data:image/png;base64,<900 characters, not shown>" }),
            json!({ "angle": 400 }),
            json!({ "type": "folder" }),
            json!({ "children": [{ "name": "x" }] }),
            json!({ "openWorkflow": { "actions": [] } }),
            json!({ "selectWorkflow": { "quickSelectKey": "ctrl" } }),
            json!({ "selectWorkflow": { "actions": [{ "type": "run" }] } }),
            json!({ "selectWorkflow": { "actions": [{ "type": "open-uri", "url": "x" }] } }),
            json!({ "selectWorkflow": { "actions": [{ "type": "simulate-hotkey", "hotkey": "Ctrl+C" }] } }),
            json!({ "selectWorkflow": { "actions": [{ "type": "execute-macro", "macro": [{ "type": "keyPress", "key": "KeyA" }] }] } }),
            json!({ "selectWorkflow": 5 }),
        ] {
            assert!(run(&mut doc, "update_item", bad(changes.clone())).is_err(), "{changes}");
        }
        for shortcut in ["Control+", "Foo+A", "Control+Shift", "A+B", "f65535"] {
            assert!(run(&mut doc, "update_menu", json!({ "menu": "one", "changes": { "shortcut": shortcut } })).is_err(), "{shortcut}");
        }
        for args in [json!({}), json!({ "menu": "none" }), json!({ "menu": 9 }), json!({ "menu": -1 })] {
            assert!(run(&mut doc, "delete_menu", args).is_err());
        }
        let mut deep = json!({ "name": "x" });
        for _ in 0..schema::MAX_DEPTH {
            deep = json!({ "name": "x", "children": [deep] });
        }
        assert!(run(&mut doc, "add_items", json!({ "menu": "one", "items": [deep] })).is_err());
        assert_eq!(doc, kept);
    }

    #[test]
    fn old_mistakes_do_not_block_edits() {
        let mut doc = sample();
        doc["menus"][0]["root"]["children"][0] = json!({ "type": "command", "name": "old", "data": { "command": "x" } });
        run(&mut doc, "update_menu", json!({ "menu": "one", "changes": { "root": { "name": "new" } } })).unwrap();
        run(&mut doc, "move_item", json!({ "menu": "new", "path": ["old"], "toMenu": "two" })).unwrap();
        assert!(run(&mut doc, "update_item", json!({ "menu": "new", "path": ["b"], "changes": { "type": "command" } })).is_err());
    }

    #[test]
    fn draws_previews() {
        let doc = sample();
        let item = menu::item(&doc["menus"][0]["root"], true);
        let mut settings = menu::settings();
        for (id, _, _) in theme::THEMES {
            settings.theme = theme::load(&json!({ "menuTheme": id }));
            for path in [&[][..], &[2]] {
                assert!(draw::preview(&item, path, &settings).unwrap().starts_with(b"\x89PNG"));
            }
        }
    }
}
