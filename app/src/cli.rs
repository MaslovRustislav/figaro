//! Command-line agents on this computer (Codex CLI, Claude Code, Ollama): where they
//! are, how they are signed in, and running one with a time limit.

use crate::{tr, trf};
use serde_json::{json, Value};
use std::io::{BufRead, BufReader, Read, Write};
use std::path::PathBuf;
use std::process::{Command, Stdio};
use std::time::{Duration, Instant};

/// Find a tool even when the app was started from Finder (no shell PATH): the
/// usual install folders, the newest nvm Node, the copy of Codex that ships inside
/// the ChatGPT app, then the login shell.
pub fn find_tool(name: &str) -> Option<PathBuf> {
    if cfg!(windows) {
        return find_tool_windows(name);
    }
    let home = dirs::home_dir().unwrap_or_default();
    let mut candidates: Vec<PathBuf> = vec![
        home.join(".local/bin").join(name),
        PathBuf::from("/opt/homebrew/bin").join(name),
        PathBuf::from("/usr/local/bin").join(name),
        home.join(".cargo/bin").join(name),
        home.join(".bun/bin").join(name),
        home.join(".npm-global/bin").join(name),
    ];
    if let Ok(rd) = std::fs::read_dir(home.join(".nvm/versions/node")) {
        let mut vers: Vec<PathBuf> = rd.flatten().map(|e| e.path()).collect();
        // newest Node first: v24.x before v23.x
        vers.sort_by_key(|p| {
            let n = p.file_name().map(|n| n.to_string_lossy().trim_start_matches('v').to_string()).unwrap_or_default();
            std::cmp::Reverse(n.split('.').map(|x| x.parse::<u32>().unwrap_or(0)).collect::<Vec<_>>())
        });
        for v in vers {
            candidates.push(v.join("bin").join(name));
        }
    }
    match name {
        "codex" => {
            for apps in [PathBuf::from("/Applications"), home.join("Applications")] {
                candidates.extend(["ChatGPT.app", "Codex.app"].iter().flat_map(|app| codex_inside(&apps.join(app))));
            }
        }
        "claude" => candidates.push(home.join(".claude/local/claude")),
        _ => {}
    }
    if let Some(p) = candidates.into_iter().find(|p| p.is_file()) {
        return Some(p);
    }
    let from_shell = in_the_shell(name);
    if from_shell.is_some() || name != "codex" {
        return from_shell;
    }
    // the app may be kept in any folder: Spotlight knows where
    let out = Command::new("/usr/bin/mdfind").arg("kMDItemCFBundleIdentifier == 'com.openai.codex'").output().ok()?;
    String::from_utf8_lossy(&out.stdout).lines().flat_map(|app| codex_inside(std::path::Path::new(app))).find(|p| p.is_file())
}

/// Where the ChatGPT app for the Mac keeps its Codex, in its versions so far.
fn codex_inside(app: &std::path::Path) -> [PathBuf; 3] {
    ["codex-cli/bin/codex", "codex-cli/CodexCLI.app/Contents/MacOS/codex", "codex"].map(|p| app.join("Contents/Resources").join(p))
}

fn in_the_shell(name: &str) -> Option<PathBuf> {
    let out = Command::new("/bin/zsh").args(["-lc", &format!("command -v {}", name)]).output().ok()?;
    let p = String::from_utf8_lossy(&out.stdout).trim().to_string();
    if p.starts_with('/') {
        Some(PathBuf::from(p))
    } else {
        None
    }
}

/// Windows: `name.exe` in the usual install folders, then anywhere on PATH, then the
/// Codex inside the ChatGPT app.
fn find_tool_windows(name: &str) -> Option<PathBuf> {
    let home = dirs::home_dir().unwrap_or_default();
    let mut dirs_list = vec![home.join(".local").join("bin")];
    if let Some(local) = dirs::data_local_dir() {
        dirs_list.push(local.join("Programs").join("OpenAI").join("Codex").join("bin"));
    }
    if let Some(roaming) = dirs::data_dir() {
        dirs_list.push(roaming.join("npm"));
    }
    if let Some(path) = std::env::var_os("PATH") {
        dirs_list.extend(std::env::split_paths(&path));
    }
    // an .exe first: npm's .cmd shims cannot take a long prompt with new lines safely
    for ext in ["exe", "cmd"] {
        if let Some(p) = dirs_list.iter().map(|d| d.join(format!("{}.{}", name, ext))).find(|p| p.is_file()) {
            return Some(p);
        }
    }
    if name != "codex" {
        return None;
    }
    #[cfg(windows)]
    if let Some(p) = codex_in_the_package() {
        return Some(p);
    }
    dirs::data_local_dir().and_then(|local| codex_copied_by_the_app(&local))
}

/// The Codex inside the folder of the ChatGPT app, which only Windows can name: nobody may list
/// `WindowsApps`. None as well when this person may not run it from there.
#[cfg(windows)]
fn codex_in_the_package() -> Option<PathBuf> {
    use std::os::windows::fs::OpenOptionsExt;
    use windows_sys::Win32::Storage::FileSystem::{FILE_GENERIC_EXECUTE, FILE_GENERIC_READ};
    use windows_sys::Win32::Storage::Packaging::Appx::{GetPackagePathByFullName, GetPackagesByPackageFamily};
    let family: Vec<u16> = "OpenAI.Codex_2p2nqsd0c76g0\0".encode_utf16().collect();
    let (mut count, mut len) = (0u32, 0u32);
    // the first call only tells how much room the names take
    unsafe { GetPackagesByPackageFamily(family.as_ptr(), &mut count, std::ptr::null_mut(), &mut len, std::ptr::null_mut()) };
    if count == 0 {
        return None;
    }
    let (mut names, mut text) = (vec![std::ptr::null_mut::<u16>(); count as usize], vec![0u16; len as usize]);
    if unsafe { GetPackagesByPackageFamily(family.as_ptr(), &mut count, names.as_mut_ptr(), &mut len, text.as_mut_ptr()) } != 0 {
        return None;
    }
    names.iter().take(count as usize).find_map(|name| {
        let mut path = [0u16; 1024];
        let mut len = path.len() as u32;
        if unsafe { GetPackagePathByFullName(*name, &mut len, path.as_mut_ptr()) } != 0 {
            return None;
        }
        let dir = PathBuf::from(String::from_utf16_lossy(path.split(|c| *c == 0).next()?));
        let exe = dir.join("app").join("resources").join("codex.exe");
        std::fs::OpenOptions::new().access_mode(FILE_GENERIC_READ | FILE_GENERIC_EXECUTE).open(&exe).is_ok().then_some(exe)
    })
}

/// Some versions of the ChatGPT app on Windows copy their Codex to `OpenAI\Codex\bin\<16 hex
/// digits>` in the local data and start it there, a new folder for each version; Windows may
/// keep that under the app's package. The newest one counts: an old folder stays while its
/// program runs.
fn codex_copied_by_the_app(local: &std::path::Path) -> Option<PathBuf> {
    let inside = |dir: PathBuf| std::fs::read_dir(dir).into_iter().flatten().flatten().map(|e| e.path());
    let own = |base: PathBuf| base.join("OpenAI").join("Codex").join("bin");
    let packages = inside(local.join("Packages")).filter(|p| p.file_name().is_some_and(|n| n.to_string_lossy().starts_with("OpenAI."))).map(|p| own(p.join("LocalCache").join("Local")));
    std::iter::once(own(local.to_path_buf()))
        .chain(packages)
        // `.staging-…` is a copy still being made
        .flat_map(|bin| inside(bin.clone()).filter(|p| !p.file_name().is_some_and(|n| n.to_string_lossy().starts_with('.'))).chain([bin]))
        .map(|dir| dir.join("codex.exe"))
        .filter(|p| p.is_file())
        .max_by_key(|p| p.metadata().and_then(|m| m.modified()).ok())
}

/// How a command-line agent is signed in.
#[derive(Clone, Debug, Default)]
pub struct Account {
    pub tool: Option<PathBuf>,
    pub checked: bool,
    pub logged_in: bool,
    /// How it is signed in, in English whatever the program's language: `--check-agents`
    /// prints it for other programs. `method_words` says it to the person.
    pub method: String,
    pub subscription: bool,
    /// The model Figaro asks Codex for, when this account does not have the one in Codex's settings.
    pub instead: Option<String>,
}

impl Account {
    pub fn method_words(&self) -> &str {
        match self.method.as_str() {
            "ChatGPT subscription" => tr!("ChatGPT subscription"),
            "Claude subscription" => tr!("Claude subscription"),
            "API key" => tr!("API key"),
            "not signed in: codex login" => tr!("not signed in: codex login"),
            "not signed in: claude, then /login" => tr!("not signed in: claude, then /login"),
            other => other,
        }
    }
}

fn quick(tool: &PathBuf, args: &[&str]) -> String {
    let mut c = Command::new(tool);
    c.args(args).env("PATH", path_env(tool));
    user_env(&mut c);
    match run_with_timeout(c, Duration::from_secs(15)) {
        Ok((out, err, _)) => format!("{}\n{}", out, err),
        Err(e) => e,
    }
}

fn check_codex() -> Account {
    let tool = find_tool("codex");
    let mut a = Account { tool: tool.clone(), ..Default::default() };
    if let Some(t) = tool {
        let s = quick(&t, &["login", "status"]);
        a.checked = true;
        if s.contains("ChatGPT") && !s.to_lowercase().contains("not logged") {
            a.logged_in = true;
            a.subscription = true;
            a.method = "ChatGPT subscription".into();
            a.instead = codex_instead(&t);
        } else if s.to_lowercase().contains("api key") && !s.to_lowercase().contains("not logged") {
            a.logged_in = true;
            a.method = "API key".into();
        } else {
            a.method = "not signed in: codex login".into();
        }
    }
    a
}

/// Asks Codex which model its settings name and which ones the account has, and gives the
/// one to use instead, if it must be another. No task is sent, so nothing is taken from the
/// plan; no conversation is begun, so the person's connected servers do not start.
/// None as well when it cannot be told.
fn codex_instead(tool: &PathBuf) -> Option<String> {
    let mut c = Command::new(tool);
    c.arg("app-server").env("PATH", path_env(tool)).env_remove("OPENAI_API_KEY");
    user_env(&mut c);
    #[cfg(windows)]
    crate::ipc::no_console(&mut c);
    let mut child = c.stdin(Stdio::piped()).stdout(Stdio::piped()).stderr(Stdio::null()).spawn().ok()?;
    let found = ask_codex_models(&mut child);
    let _ = child.kill();
    let _ = child.wait();
    let (config, models) = found?;
    instead_of(&config, &models)
}

fn ask_codex_models(child: &mut std::process::Child) -> Option<(Value, Value)> {
    let (mut to, from) = (child.stdin.take()?, child.stdout.take()?);
    let (tx, rx) = std::sync::mpsc::channel();
    std::thread::spawn(move || {
        for v in BufReader::new(from).lines().map_while(Result::ok).filter_map(|l| serde_json::from_str::<Value>(&l).ok()) {
            if tx.send(v).is_err() {
                break;
            }
        }
    });
    let until = Instant::now() + Duration::from_secs(10);
    let answer = |id: u64| loop {
        let v = rx.recv_timeout(until.saturating_duration_since(Instant::now())).ok()?;
        if v["id"].as_u64() == Some(id) {
            return v.get("result").cloned();
        }
    };
    writeln!(to, "{}", json!({"jsonrpc": "2.0", "id": 1, "method": "initialize", "params": {"clientInfo": {"name": "figaro", "version": env!("CARGO_PKG_VERSION")}}})).ok()?;
    answer(1)?;
    writeln!(to, "{}", json!({"jsonrpc": "2.0", "method": "initialized"})).ok()?;
    writeln!(to, "{}", json!({"jsonrpc": "2.0", "id": 2, "method": "config/read", "params": {}})).ok()?;
    let config = answer(2)?;
    writeln!(to, "{}", json!({"jsonrpc": "2.0", "id": 3, "method": "model/list", "params": {"includeHidden": true}})).ok()?;
    Some((config, answer(3)?))
}

/// Codex's answers to `config/read` and `model/list`: the model to ask for when the one in
/// the settings is not on the list. Codex's own first choice, and one that takes pictures.
/// With a provider of the person's own the list says nothing.
pub(crate) fn instead_of(config: &Value, models: &Value) -> Option<String> {
    let config = &config["config"];
    let model = config["model"].as_str()?;
    let all = models["data"].as_array()?;
    let own = config["model_provider"].as_str().is_some_and(|p| p != "openai");
    if own || !models["nextCursor"].is_null() || all.iter().any(|m| m["model"] == model || m["id"] == model) {
        return None;
    }
    let sees = |m: &&Value| m["inputModalities"].as_array().is_none_or(|a| a.iter().any(|i| i == "image"));
    let mut fit = all.iter().filter(|m| m["hidden"] != true).filter(sees);
    let first = fit.clone().find(|m| m["isDefault"] == true).or_else(|| fit.next())?;
    first["model"].as_str().map(str::to_string)
}

fn check_claude() -> Account {
    let tool = find_tool("claude");
    let mut a = Account { tool: tool.clone(), ..Default::default() };
    if let Some(t) = tool {
        let s = quick(&t, &["auth", "status"]);
        a.checked = true;
        let json = s.find('{').and_then(|i| serde_json::from_str::<serde_json::Value>(s[i..].trim()).ok().or_else(|| {
            s[i..].rfind('}').and_then(|j| serde_json::from_str(&s[i..i + j + 1]).ok())
        }));
        let logged = json.as_ref().and_then(|j| j["loggedIn"].as_bool()).unwrap_or(false);
        let method = json.as_ref().and_then(|j| j["authMethod"].as_str().map(|s| s.to_string())).unwrap_or_default();
        if logged {
            a.logged_in = true;
            a.subscription = method.contains("claude.ai");
            a.method = if a.subscription { "Claude subscription".into() } else { "API key".into() };
        } else {
            a.method = "not signed in: claude, then /login".into();
        }
    }
    a
}

/// Check the sign-in now (blocking), e.g. for `--check-agents`.
pub fn accounts_now() -> (Account, Account) {
    std::thread::scope(|sc| {
        let x = sc.spawn(check_codex);
        let y = sc.spawn(check_claude);
        (x.join().unwrap_or_default(), y.join().unwrap_or_default())
    })
}

/// PATH that includes the tool's own folder (Codex is a node script).
pub(crate) fn path_env(tool: &std::path::Path) -> String {
    if cfg!(windows) {
        let mut v: Vec<PathBuf> = tool.parent().map(|p| vec![p.to_path_buf()]).unwrap_or_default();
        if let Some(p) = std::env::var_os("PATH") {
            v.extend(std::env::split_paths(&p));
        }
        return std::env::join_paths(v).map(|s| s.to_string_lossy().to_string()).unwrap_or_default();
    }
    let mut parts = vec![tool.parent().map(|p| p.display().to_string()).unwrap_or_default()];
    parts.push("/opt/homebrew/bin:/usr/local/bin:/usr/bin:/bin:/usr/sbin:/sbin".into());
    if let Ok(p) = std::env::var("PATH") {
        parts.push(p);
    }
    parts.join(":")
}

/// The sign-in of Claude Code and Codex lives in the login keychain, found by user
/// name: make sure USER/LOGNAME are set even in a bare environment.
pub(crate) fn user_env(c: &mut Command) {
    if std::env::var("USER").is_err() {
        if let Some(name) = dirs::home_dir().and_then(|h| h.file_name().map(|n| n.to_string_lossy().to_string())) {
            c.env("USER", &name).env("LOGNAME", &name);
        }
    }
}

pub(crate) fn run_with_timeout(cmd: Command, timeout: Duration) -> Result<(String, String, bool), String> {
    run_until(cmd, timeout, &|| false)
}

/// As `run_with_timeout`, and the program is killed as soon as `stop` says so.
pub(crate) fn run_until(mut cmd: Command, timeout: Duration, stop: &dyn Fn() -> bool) -> Result<(String, String, bool), String> {
    #[cfg(windows)]
    crate::ipc::no_console(&mut cmd);
    let mut child = cmd
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .map_err(|e| trf!("Could not start: {}", e))?;
    let mut out = child.stdout.take().unwrap();
    let mut err = child.stderr.take().unwrap();
    let to = std::thread::spawn(move || {
        let mut s = String::new();
        let _ = out.read_to_string(&mut s);
        s
    });
    let te = std::thread::spawn(move || {
        let mut s = String::new();
        let _ = err.read_to_string(&mut s);
        s
    });
    let start = Instant::now();
    loop {
        match child.try_wait() {
            Ok(Some(st)) => {
                return Ok((to.join().unwrap_or_default(), te.join().unwrap_or_default(), st.success()));
            }
            Ok(None) if start.elapsed() > timeout => {
                let _ = child.kill();
                return Err(trf!("The agent did not answer in {} s.", timeout.as_secs()));
            }
            Ok(None) if stop() => {
                let _ = child.kill();
                let _ = child.wait();
                return Err(tr!("Stopped.").into());
            }
            Ok(None) => std::thread::sleep(Duration::from_millis(50)),
            Err(e) => return Err(e.to_string()),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn codex_gets_a_model_the_account_has() {
        let set = |model: Value, provider: Value| json!({"config": {"model": model, "model_provider": provider}});
        let list = json!({"data": [{"model": "blind", "isDefault": true, "inputModalities": ["text"]}, {"model": "kept", "hidden": true}, {"model": "other"}, {"model": "best", "isDefault": true, "inputModalities": ["text", "image"]}], "nextCursor": null});
        assert_eq!(instead_of(&set(json!("old"), Value::Null), &list).as_deref(), Some("best"));
        assert_eq!(instead_of(&set(json!("old"), Value::Null), &json!({"data": [{"model": "a"}, {"model": "b"}]})).as_deref(), Some("a"));
        // the person's choice stays while the account has it, a hidden one too
        assert_eq!(instead_of(&set(json!("other"), Value::Null), &list), None);
        assert_eq!(instead_of(&set(json!("kept"), Value::Null), &list), None);
        // Codex's own choice, a provider of one's own, a list that is empty or goes on
        assert_eq!(instead_of(&set(Value::Null, Value::Null), &list), None);
        assert_eq!(instead_of(&set(json!("old"), json!("azure")), &list), None);
        assert_eq!(instead_of(&set(json!("old"), Value::Null), &json!({"data": []})), None);
        assert_eq!(instead_of(&set(json!("old"), Value::Null), &json!({"data": [{"model": "new"}], "nextCursor": "2"})), None);
    }

    #[test]
    fn the_codex_of_the_windows_app_is_found() {
        let local = std::env::temp_dir().join(format!("figaro-codex-{}", std::process::id()));
        let put = |dir: &str, age: u64| {
            let dir = local.join(dir);
            std::fs::create_dir_all(&dir).unwrap();
            let f = std::fs::File::create(dir.join("codex.exe")).unwrap();
            f.set_modified(std::time::SystemTime::now() - Duration::from_secs(age)).unwrap();
            dir.join("codex.exe")
        };
        assert_eq!(codex_copied_by_the_app(&local), None);
        let packaged = put("Packages/OpenAI.Codex_0/LocalCache/Local/OpenAI/Codex/bin/0123456789abcdef", 300);
        assert_eq!(codex_copied_by_the_app(&local), Some(packaged));
        put("OpenAI/Codex/bin/00000000000000aa", 200);
        let new = put("OpenAI/Codex/bin/00000000000000bb", 100);
        put("OpenAI/Codex/bin/.staging-00000000000000cc-x", 0);
        put("Packages/Other.App_0/LocalCache/Local/OpenAI/Codex/bin/00000000000000dd", 0);
        assert_eq!(codex_copied_by_the_app(&local), Some(new));
        std::fs::remove_dir_all(&local).unwrap();
    }

    #[cfg(unix)]
    #[test]
    fn a_stop_kills_the_program_at_once() {
        let mut c = Command::new("/bin/sleep");
        c.arg("30");
        let t = Instant::now();
        let r = run_until(c, Duration::from_secs(60), &|| t.elapsed() > Duration::from_millis(200));
        assert!(r.is_err());
        assert!(t.elapsed() < Duration::from_secs(3));
    }
}
