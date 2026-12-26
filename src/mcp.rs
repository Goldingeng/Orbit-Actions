use base64::{engine::general_purpose::STANDARD, Engine};
use serde_json::{json, Value};
use std::io::{BufRead, Read, Write};
use std::net::{SocketAddr, TcpStream};
use std::path::PathBuf;
use std::time::Duration;
use tungstenite::client::IntoClientRequest;
use tungstenite::Message;

use crate::api::{self, Reply};

const MODERN: &str = "2026-07-28";
const LEGACY: [&str; 4] = ["2025-11-25", "2025-06-18", "2025-03-26", "2024-11-05"];
const INSTRUCTIONS: &str = "Orbit Actions is a radial menu for Windows. These tools create and change its menus, items, actions, look and settings. Changes are saved and work at once. Before the first create_menu read get_reference with topics menus and actions. Find icons with search_icons and programs with list_apps, then check the result with preview_menu. Ask the user before deleting menus that you did not create.";

pub fn info_path() -> PathBuf {
    let base = std::env::var_os("APPDATA").map(PathBuf::from).unwrap_or_else(crate::menu::dir);
    base.join("orbit-actions").join("api.json")
}

pub fn publish(port: u16) -> Option<String> {
    use windows_sys::Win32::Security::Cryptography::{BCryptGenRandom, BCRYPT_USE_SYSTEM_PREFERRED_RNG};
    let mut bytes = [0u8; 32];
    if unsafe { BCryptGenRandom(std::ptr::null_mut(), bytes.as_mut_ptr(), bytes.len() as u32, BCRYPT_USE_SYSTEM_PREFERRED_RNG) } != 0 {
        return None;
    }
    let token: String = bytes.iter().map(|b| format!("{b:02x}")).collect();
    let path = info_path();
    std::fs::create_dir_all(path.parent()?).ok()?;
    crate::store::write_json(&path, &json!({ "port": port, "token": token, "version": env!("CARGO_PKG_VERSION") })).ok()?;
    if let Ok(exe) = std::env::current_exe() {
        let guide = include_str!("../docs/AGENTS.md")
            .replace("`orbit-actions.exe`, which stands next to this file.", &format!("`{}`.", exe.display()))
            .replace(".\\orbit-actions.exe", &exe.to_string_lossy())
            .replace("C:\\path\\to\\orbit-actions.exe", &exe.to_string_lossy());
        for folder in path.parent().into_iter().chain(exe.parent()) {
            let file = folder.join("AGENTS.md");
            if std::fs::read_to_string(&file).ok().as_deref() != Some(&guide) {
                let _ = std::fs::write(file, &guide);
            }
        }
    }
    Some(token)
}

pub fn error(id: Value, code: i32, message: &str) -> Value {
    json!({ "jsonrpc": "2.0", "id": id, "error": { "code": code, "message": message } })
}

fn failed(text: &str) -> Value {
    json!({ "content": [{ "type": "text", "text": text }], "isError": true })
}

pub fn handle(text: &str, call: impl FnOnce(&Value) -> Value) -> Option<Value> {
    let Ok(message) = serde_json::from_str::<Value>(text) else { return Some(error(Value::Null, -32700, "Parse error")) };
    let Some(method) = message["method"].as_str() else {
        let reply = message.is_object() && (!message["result"].is_null() || !message["error"].is_null());
        return (!reply).then(|| error(message["id"].clone(), -32600, "Invalid request"));
    };
    let id = message.get("id")?.clone();
    let params = &message["params"];
    let version = params["_meta"]["io.modelcontextprotocol/protocolVersion"].as_str();
    if let Some(requested) = version.filter(|v| *v != MODERN) {
        let mut reply = error(id, -32022, "Unsupported protocol version");
        reply["error"]["data"] = json!({ "supported": [MODERN], "requested": requested });
        return Some(reply);
    }
    let server = json!({ "name": "orbit-actions", "title": "Orbit Actions", "version": env!("CARGO_PKG_VERSION") });
    let cached = |mut result: Value| {
        if version.is_some() {
            result["ttlMs"] = json!(300000);
            result["cacheScope"] = json!("public");
        }
        result
    };
    let mut result = match method {
        "initialize" => {
            let wanted = params["protocolVersion"].as_str().unwrap_or("");
            let agreed = LEGACY.iter().find(|v| **v == wanted).unwrap_or(&LEGACY[0]);
            json!({ "protocolVersion": agreed, "capabilities": { "tools": {} }, "serverInfo": server, "instructions": INSTRUCTIONS })
        }
        "server/discover" => cached(json!({ "supportedVersions": [MODERN], "capabilities": { "tools": {} }, "instructions": INSTRUCTIONS })),
        "ping" => json!({}),
        "tools/list" => cached(json!({ "tools": api::tools() })),
        "tools/call" => {
            let name = params["name"].as_str().unwrap_or("");
            if !api::tools().as_array().is_some_and(|tools| tools.iter().any(|t| t["name"] == name)) {
                return Some(error(id, -32602, &format!("Unknown tool: {name}")));
            }
            call(&message)
        }
        _ => return Some(error(id, -32601, "Method not found")),
    };
    if version.is_some() {
        result["resultType"] = json!("complete");
        result["_meta"] = json!({ "io.modelcontextprotocol/serverInfo": server });
    }
    Some(json!({ "jsonrpc": "2.0", "id": id, "result": result }))
}

pub fn run(message: &Value) -> Value {
    let params = &message["params"];
    match api::call(params["name"].as_str().unwrap_or(""), &params["arguments"]) {
        Ok(Reply::Json(value)) => json!({ "content": [{ "type": "text", "text": value.to_string() }], "isError": false }),
        Ok(Reply::Image(png)) => json!({ "content": [{ "type": "image", "data": STANDARD.encode(png), "mimeType": "image/png" }], "isError": false }),
        Err(text) => failed(&text),
    }
}

fn connect() -> Option<tungstenite::WebSocket<TcpStream>> {
    let info: Value = serde_json::from_str(&std::fs::read_to_string(info_path()).ok()?).ok()?;
    let port = u16::try_from(info["port"].as_u64()?).ok()?;
    let stream = TcpStream::connect_timeout(&SocketAddr::from(([127, 0, 0, 1], port)), Duration::from_secs(2)).ok()?;
    let _ = stream.set_read_timeout(Some(Duration::from_secs(5)));
    let mut request = format!("ws://127.0.0.1:{port}/").into_client_request().ok()?;
    request.headers_mut().insert("authorization", format!("Bearer {}", info["token"].as_str()?).parse().ok()?);
    let (socket, _) = tungstenite::client(request, stream).ok()?;
    let _ = socket.get_ref().set_read_timeout(Some(Duration::from_secs(60)));
    Some(socket)
}

fn relay(message: &Value) -> Value {
    let mut socket = connect();
    if socket.is_none() {
        crate::act::open_path(&std::env::current_exe().unwrap_or_default().to_string_lossy());
        for _ in 0..50 {
            std::thread::sleep(Duration::from_millis(200));
            socket = connect();
            if socket.is_some() {
                break;
            }
        }
    }
    let Some(mut socket) = socket else { return failed("Orbit Actions did not start. Ask the user to start or restart it.") };
    if socket.send(Message::Text(message.to_string())).is_err() {
        return failed("The connection to Orbit Actions was lost before the request was sent. Try again.");
    }
    loop {
        match socket.read() {
            Ok(Message::Text(text)) => {
                let _ = socket.close(None);
                let reply: Value = serde_json::from_str(&text).unwrap_or(Value::Null);
                if reply["result"].is_object() {
                    return reply["result"].clone();
                }
                return failed(reply["error"]["message"].as_str().unwrap_or("Orbit Actions sent an unreadable answer."));
            }
            Ok(_) => {}
            Err(_) => return failed("The connection to Orbit Actions was lost. Check with list_menus whether the change was saved."),
        }
    }
}

pub fn serve() {
    let mut input = std::io::stdin().lock();
    let mut output = std::io::stdout().lock();
    let mut line = vec![];
    while input.read_until(b'\n', &mut line).is_ok_and(|n| n > 0) {
        let text = String::from_utf8_lossy(&line).trim().to_string();
        line.clear();
        if text.is_empty() {
            continue;
        }
        if let Some(reply) = handle(&text, relay) {
            if writeln!(output, "{reply}").and_then(|_| output.flush()).is_err() {
                break;
            }
        }
    }
}

pub fn help() {
    let exe = std::env::current_exe().unwrap_or_default().display().to_string();
    let mut text = format!(
        "Orbit Actions {}, a radial menu for Windows.\n\n{INSTRUCTIONS}\n\nRun a tool:\n  orbit-actions.exe call <tool> [JSON arguments, a UTF-8 file with them, or - for standard input] [--out file]\n  In PowerShell add | Out-String, otherwise the output is lost.\n\nMCP server over stdio:\n  orbit-actions.exe mcp\n  claude mcp add --scope user orbit-actions \"--\" \"{exe}\" mcp\n  codex mcp add orbit-actions \"--\" \"{exe}\" mcp\n\nTools:\n",
        env!("CARGO_PKG_VERSION")
    );
    for tool in api::tools().as_array().into_iter().flatten() {
        let arguments: Vec<&str> = tool["inputSchema"]["properties"].as_object().into_iter().flat_map(|p| p.keys().map(String::as_str)).collect();
        text.push_str(&format!("  {} {{{}}}\n    {}\n", tool["name"].as_str().unwrap_or(""), arguments.join(", "), tool["description"].as_str().unwrap_or("")));
    }
    let _ = write!(std::io::stdout(), "{text}");
}

pub fn call_once(args: &[String]) -> i32 {
    let (args, out) = match args.iter().position(|a| a == "--out") {
        Some(at) => (&args[..at], args.get(at + 1)),
        None => (args, None),
    };
    let name = args.first().map_or("", String::as_str);
    let mut text = args.get(1).cloned().unwrap_or_default();
    if text == "-" {
        let mut bytes = vec![];
        let _ = std::io::stdin().read_to_end(&mut bytes);
        text = String::from_utf8_lossy(&bytes).to_string();
    } else if !text.trim_start().starts_with('{') && std::path::Path::new(&text).is_file() {
        text = std::fs::read(&text).map(|bytes| String::from_utf8_lossy(&bytes).to_string()).unwrap_or_default();
    }
    let text = text.trim_start_matches('\u{feff}').trim();
    let reply = match serde_json::from_str::<Value>(if text.is_empty() { "{}" } else { text }) {
        Ok(arguments) => {
            let request = json!({ "jsonrpc": "2.0", "id": 1, "method": "tools/call", "params": { "name": name, "arguments": arguments } });
            handle(&request.to_string(), relay).unwrap_or_default()
        }
        Err(problem) => json!({ "result": failed(&format!("The arguments are not valid JSON: {problem}")) }),
    };
    let content = &reply["result"]["content"][0];
    let shown = content["text"].as_str().or(content["data"].as_str()).or(reply["error"]["message"].as_str()).unwrap_or("");
    let failed = reply["result"]["isError"] != false;
    if let Some(path) = out.filter(|_| !failed) {
        let bytes = content["data"].as_str().and_then(|data| STANDARD.decode(data).ok()).unwrap_or_else(|| shown.as_bytes().to_vec());
        let saved = std::fs::write(path, bytes);
        let _ = match &saved {
            Ok(()) => writeln!(std::io::stdout(), "Saved to {path}"),
            Err(error) => writeln!(std::io::stdout(), "The tool has run, but {path} was not written: {error}"),
        };
        return i32::from(saved.is_err());
    }
    let _ = writeln!(std::io::stdout(), "{shown}");
    i32::from(failed)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn ask(message: Value) -> Option<Value> {
        handle(&message.to_string(), |_| json!({ "content": [] }))
    }

    #[test]
    fn speaks_both_protocol_eras() {
        let old = ask(json!({ "jsonrpc": "2.0", "id": 0, "method": "initialize", "params": { "protocolVersion": "2025-06-18" } })).unwrap();
        assert_eq!(old["result"]["protocolVersion"], "2025-06-18");
        assert!(ask(json!({ "jsonrpc": "2.0", "method": "notifications/initialized" })).is_none());
        let old = ask(json!({ "jsonrpc": "2.0", "id": "a", "method": "tools/list" })).unwrap();
        assert!(old["result"].get("resultType").is_none());

        let meta = json!({ "io.modelcontextprotocol/protocolVersion": MODERN });
        for method in ["server/discover", "tools/list"] {
            let new = ask(json!({ "jsonrpc": "2.0", "id": 1, "method": method, "params": { "_meta": meta } })).unwrap();
            assert_eq!(new["result"]["resultType"], "complete");
            assert_eq!(new["result"]["cacheScope"], "public");
        }
        let wrong = ask(json!({ "jsonrpc": "2.0", "id": 1, "method": "tools/list", "params": { "_meta": { "io.modelcontextprotocol/protocolVersion": "1900-01-01" } } })).unwrap();
        assert_eq!(wrong["error"]["code"], -32022);
    }

    #[test]
    fn reports_bad_requests() {
        assert_eq!(handle("{", |_| Value::Null).unwrap()["error"]["code"], -32700);
        assert_eq!(ask(json!([])).unwrap()["error"]["code"], -32600);
        assert_eq!(ask(json!({ "id": 1, "method": "nope" })).unwrap()["error"]["code"], -32601);
        assert_eq!(ask(json!({ "id": 1, "method": "tools/call", "params": { "name": "nope" } })).unwrap()["error"]["code"], -32602);
    }
}
