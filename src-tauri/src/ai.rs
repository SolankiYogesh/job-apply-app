//! One `ask` function over every supported model provider.
//! Job posts are untrusted text, so command line tools run in an empty folder with tools turned off or restricted.
use crate::store::{get_secret, Settings};
use std::{path::PathBuf, process::Stdio, time::Duration};
use tokio::{io::AsyncWriteExt, process::Command};

fn extra_dirs() -> Vec<PathBuf> {
    let home = std::env::var_os("HOME").or_else(|| std::env::var_os("USERPROFILE")).map(PathBuf::from).unwrap_or_default();
    let mut dirs: Vec<PathBuf> = std::env::split_paths(&std::env::var_os("PATH").unwrap_or_default()).collect();
    for d in [".local/bin", ".opencode/bin", ".cargo/bin", ".npm-global/bin"] {
        dirs.push(home.join(d));
    }
    if let Ok(nodes) = std::fs::read_dir(home.join(".nvm/versions/node")) {
        dirs.extend(nodes.flatten().map(|n| n.path().join("bin")));
    }
    dirs.push("/usr/local/bin".into());
    dirs.push("/opt/homebrew/bin".into());
    dirs
}

/// Apps opened from the desktop do not get the shell PATH, so look in the usual install folders.
fn find(bin: &str) -> Result<PathBuf, String> {
    let names = if cfg!(windows) { vec![format!("{bin}.exe"), format!("{bin}.cmd")] } else { vec![bin.to_string()] };
    for dir in extra_dirs() {
        for n in &names {
            let p = dir.join(n);
            if p.is_file() {
                return Ok(p);
            }
        }
    }
    Err(format!("`{bin}` was not found on this computer. Install it or pick another provider."))
}

async fn run(bin: &str, args: &[&str], stdin: Option<&str>) -> Result<String, String> {
    let work = std::env::temp_dir().join("job-apply-ai");
    std::fs::create_dir_all(&work).map_err(|e| e.to_string())?;
    let path = std::env::join_paths(extra_dirs()).map_err(|e| e.to_string())?;
    let mut child = Command::new(find(bin)?)
        .args(args)
        .current_dir(&work)
        .env("PATH", path)
        .env("OPENCODE_PERMISSION", r#"{"*":"deny"}"#)
        .stdin(if stdin.is_some() { Stdio::piped() } else { Stdio::null() })
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .kill_on_drop(true)
        .spawn()
        .map_err(|e| format!("could not start {bin}: {e}"))?;
    if let (Some(text), Some(mut pipe)) = (stdin, child.stdin.take()) {
        pipe.write_all(text.as_bytes()).await.map_err(|e| e.to_string())?;
    }
    let out = tokio::time::timeout(Duration::from_secs(300), child.wait_with_output())
        .await
        .map_err(|_| format!("{bin} took longer than 5 minutes"))?
        .map_err(|e| e.to_string())?;
    let stdout = String::from_utf8_lossy(&out.stdout).to_string();
    if !out.status.success() {
        let err = String::from_utf8_lossy(&out.stderr);
        let msg: String = format!("{err}{stdout}").chars().take(400).collect();
        return Err(format!("{bin} failed: {msg}"));
    }
    Ok(stdout)
}

async fn post(url: String, key: Option<String>, body: serde_json::Value) -> Result<serde_json::Value, String> {
    let client = reqwest::Client::builder().timeout(Duration::from_secs(600)).build().map_err(|e| e.to_string())?;
    let mut req = client.post(&url).json(&body);
    if let Some(k) = key {
        req = req.bearer_auth(k);
    }
    let res = req.send().await.map_err(|e| format!("cannot reach {url}: {e}"))?;
    let status = res.status();
    let text = res.text().await.map_err(|e| e.to_string())?;
    if !status.is_success() {
        return Err(format!("{url} returned {status}: {}", text.chars().take(300).collect::<String>()));
    }
    serde_json::from_str(&text).map_err(|e| e.to_string())
}

pub async fn ask(s: &Settings, prompt: &str) -> Result<String, String> {
    let model = s.model.trim();
    match s.provider.as_str() {
        "claude" | "" => {
            let mut a = vec!["-p", "--tools", "", "--strict-mcp-config", "--setting-sources", "", "--disable-slash-commands", "--no-session-persistence"];
            if !model.is_empty() {
                a.extend(["--model", model]);
            }
            run("claude", &a, Some(prompt)).await
        }
        "antigravity" => {
            let mut a = vec!["--mode", "plan", "--sandbox"];
            if !model.is_empty() {
                a.extend(["--model", model]);
            }
            a.extend(["-p", prompt]);
            run("agy", &a, None).await
        }
        "opencode" => {
            let mut a = vec!["run"];
            if !model.is_empty() {
                a.extend(["--model", model]);
            }
            a.push(prompt);
            run("opencode", &a, None).await
        }
        "ollama" => {
            if model.is_empty() {
                return Err("Type the Ollama model name in Settings, for example qwen2.5:14b-instruct".into());
            }
            let base = if s.base_url.trim().is_empty() { "http://127.0.0.1:11434" } else { s.base_url.trim() };
            let body = serde_json::json!({"model": model, "prompt": prompt, "stream": false, "options": {"num_ctx": 16384}});
            let v = post(format!("{}/api/generate", base.trim_end_matches('/')), None, body).await?;
            v["response"].as_str().map(String::from).ok_or("Ollama sent no text".into())
        }
        "custom" => {
            let base = s.base_url.trim();
            if base.is_empty() || model.is_empty() {
                return Err("A custom provider needs a base URL and a model name".into());
            }
            let body = serde_json::json!({"model": model, "messages": [{"role": "user", "content": prompt}]});
            let v = post(format!("{}/chat/completions", base.trim_end_matches('/')), get_secret("api-key").ok(), body).await?;
            v["choices"][0]["message"]["content"].as_str().map(String::from).ok_or("The provider sent no text".into())
        }
        other => Err(format!("unknown provider {other}")),
    }
}

/// Models often wrap JSON in prose or code fences.
pub fn json_of(text: &str) -> Result<serde_json::Value, String> {
    let start = text.find('{').ok_or("The model did not return JSON. Try again or use another model.")?;
    serde_json::Deserializer::from_str(&text[start..])
        .into_iter::<serde_json::Value>()
        .next()
        .and_then(Result::ok)
        .ok_or("The model returned broken JSON. Try again or use another model.".into())
}
