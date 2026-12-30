//! Gaza AI Control Center (native Rust) — Configure hotword, continuous 10s silence timeout, all languages, Claude/Ollama/Gemini & memory.

use std::io::{Read, Write};
use std::net::{TcpListener, TcpStream};
use std::process::{Command, Stdio};
use std::thread;

use gaza_ai::brain::GazaAIBrain;
use gaza_ai::config::GazaAIConfig;
use gaza_ai::json::{self, Value};
use gaza_ai::memory::MemoryStore;
use gaza_ai::os_controller::{action_result_to_json, OSController};

const HTML_UI: &str = r##"<!doctype html>
<html lang="en">
<head>
<meta charset="utf-8" />
<meta name="viewport" content="width=device-width,initial-scale=1" />
<title>Gaza AI — Continuous Multilingual Voice &amp; Intelligence</title>
<style>
  :root { --bg:#09161d; --card:#10232d; --border:#1f3d4a; --accent:#10b981; --accent2:#34d399; --text:#f8fafc; --muted:#94a3b8; --danger:#ef4444; }
  * { box-sizing:border-box; font-family:Inter, Ubuntu, system-ui, sans-serif; }
  body { margin:0; background:linear-gradient(160deg,#09161d,#0d2522); color:var(--text); min-height:100vh; padding:28px 16px; }
  .wrap { max-width:800px; margin:0 auto; display:flex; flex-direction:column; gap:18px; }
  header { display:flex; align-items:center; justify-content:space-between; }
  h1 { margin:0; font-size:24px; }
  .badge { background:#064e3b; color:var(--accent2); padding:4px 10px; border-radius:999px; font-size:12px; font-weight:600; }
  .card { background:var(--card); border:1px solid var(--border); border-radius:14px; padding:18px 20px; display:flex; flex-direction:column; gap:12px; }
  .card h2 { margin:0; font-size:16px; color:var(--accent2); }
  .desc { margin:0; font-size:13px; color:var(--muted); }
  .row { display:grid; grid-template-columns:1fr 1fr; gap:12px; }
  label { display:flex; flex-direction:column; gap:5px; font-size:13px; color:#cbd5e1; }
  input[type=text], input[type=password], input[type=number], select {
    background:#081319; border:1px solid var(--border); color:var(--text);
    padding:9px 11px; border-radius:8px; font-size:14px;
  }
  .checks { display:flex; flex-wrap:wrap; gap:18px; }
  .check { display:flex; align-items:center; gap:8px; font-size:14px; cursor:pointer; }
  .actions { display:flex; gap:10px; justify-content:flex-end; flex-wrap:wrap; align-items:center; }
  button {
    border:none; border-radius:8px; padding:9px 16px; font-weight:600; font-size:14px; cursor:pointer;
    background:var(--accent); color:#042019;
  }
  button.secondary { background:#1e3a46; color:var(--text); }
  button.danger { background:var(--danger); color:#fff; }
  .status { font-size:13px; color:var(--accent2); min-height:20px; }
  .list { display:flex; flex-direction:column; gap:8px; }
  .item { background:#081319; border:1px solid var(--border); border-radius:8px; padding:10px 12px; display:flex; justify-content:space-between; align-items:center; gap:10px; }
  .item small { color:var(--muted); display:block; }
  .cmdbar { display:flex; gap:10px; }
  .cmdbar input { flex:1; }
</style>
</head>
<body>
<div class="wrap">
  <header>
    <div>
      <h1>Gaza AI Control Center</h1>
      <p class="desc">Continuous all-languages voice control • Say your hotword once, keep talking naturally until silent</p>
    </div>
    <span class="badge">Rust Native • All Languages</span>
  </header>

  <section class="card">
    <h2>Continuous Voice, Hotword &amp; Languages</h2>
    <div class="row">
      <label>Wake Hotword (default: "hey gaza" / "يا غزة")
        <input id="hotword" type="text" placeholder="hey gaza" />
      </label>
      <label>Silence Timeout Before Re-requiring Hotword (seconds)
        <input id="conversation_silence_timeout_seconds" type="number" min="2" max="600" value="10" />
      </label>
    </div>
    <div class="row">
      <label>Speech &amp; Response Language
        <select id="speech_language">
          <option value="auto">Auto-Detect (All 99+ Languages)</option>
          <option value="ar">Arabic (العربية)</option>
          <option value="en">English</option>
          <option value="fr">French (Français)</option>
          <option value="es">Spanish (Español)</option>
          <option value="de">German (Deutsch)</option>
          <option value="tr">Turkish (Türkçe)</option>
          <option value="zh">Chinese (中文)</option>
          <option value="ja">Japanese (日本語)</option>
          <option value="ru">Russian (Русский)</option>
          <option value="hi">Hindi (हिन्दी)</option>
          <option value="ur">Urdu (اردو)</option>
        </select>
      </label>
      <label>AI Brain Provider
        <select id="ai_provider">
          <option value="auto">Auto (Claude → Ollama → Gemini/OpenAI → Built-in)</option>
          <option value="claude">Anthropic Claude</option>
          <option value="ollama">Local Ollama (100% Offline)</option>
          <option value="openai_compat">OpenAI / Gemini Compatible API</option>
          <option value="builtin">Built-in Offline Engine</option>
        </select>
      </label>
    </div>
    <div class="checks">
      <label class="check"><input id="voice_enabled" type="checkbox" /> Always-On Voice Daemon</label>
      <label class="check"><input id="continuous_conversation" type="checkbox" /> Continuous Conversation Mode</label>
      <label class="check"><input id="tts_enabled" type="checkbox" /> Spoken Voice Feedback (TTS)</label>
      <label class="check"><input id="learning_enabled" type="checkbox" /> Learn Behavior &amp; Habits</label>
      <label class="check"><input id="suggestions_enabled" type="checkbox" /> Show Proactive Popups</label>
    </div>
  </section>

  <section class="card">
    <h2>AI Model Configuration (Anthropic Claude, Local Ollama &amp; OpenAI/Gemini)</h2>
    <div class="row">
      <label>Claude Model
        <input id="claude_model" type="text" placeholder="claude-sonnet-4-5" />
      </label>
      <label>Claude API Key (or set ANTHROPIC_API_KEY)
        <input id="claude_api_key" type="password" placeholder="sk-ant-..." />
      </label>
    </div>
    <div class="row">
      <label>Local Ollama Model
        <input id="ollama_model" type="text" placeholder="llama3.2:3b" />
      </label>
      <label>Ollama URL
        <input id="ollama_url" type="text" placeholder="http://127.0.0.1:11434" />
      </label>
    </div>
    <div class="row">
      <label>OpenAI / Gemini Model
        <input id="api_model" type="text" placeholder="gemini-2.5-flash" />
      </label>
      <label>OpenAI / Gemini API Key
        <input id="api_key" type="password" placeholder="API key" />
      </label>
    </div>
    <div class="actions">
      <span id="save_status" class="status"></span>
      <button onclick="saveConfig()">Save Settings</button>
    </div>
  </section>

  <section class="card">
    <h2>Try Gaza AI Now (Any Language)</h2>
    <div class="cmdbar">
      <input id="cmd_input" type="text" placeholder="e.g. open firefox, افتح فايرفوكس, set silence timeout to 15 seconds" onkeydown="if(event.key==='Enter')runCmd()" />
      <button onclick="runCmd()">Run Command</button>
    </div>
    <div id="cmd_out" class="status"></div>
  </section>

  <section class="card">
    <h2>Learned Knowledge &amp; Habits (Local SQLite)</h2>
    <div id="facts_list" class="list"></div>
    <div class="actions">
      <button class="secondary" onclick="loadAll()">Refresh</button>
      <button class="danger" onclick="clearMemory()">Clear Learned Memory</button>
    </div>
  </section>
</div>
<script>
async function loadAll() {
  const cfg = await (await fetch('/api/config')).json();
  for (const id of ['hotword','conversation_silence_timeout_seconds','speech_language','ai_provider','claude_model','claude_api_key','ollama_model','ollama_url','api_model','api_key']) {
    if (cfg[id] !== undefined) document.getElementById(id).value = cfg[id];
  }
  for (const id of ['voice_enabled','continuous_conversation','tts_enabled','learning_enabled','suggestions_enabled']) {
    document.getElementById(id).checked = !!cfg[id];
  }
  const facts = await (await fetch('/api/knowledge')).json();
  const box = document.getElementById('facts_list');
  if (!facts.length) {
    box.innerHTML = '<p class="desc">No knowledge learned yet. Use GazaOS normally or say "Hey Gaza, remember ..."</p>';
    return;
  }
  box.innerHTML = facts.map(f => `<div class="item"><div><b>${esc(f.value)}</b><small>Source: ${esc(f.source)} • Key: ${esc(f.key)}</small></div></div>`).join('');
}
function esc(s){return String(s).replace(/[&<>"]/g,m=>({'&':'&amp;','<':'&lt;','>':'&gt;','"':'&quot;'}[m]));}
async function saveConfig() {
  const body = {
    hotword: document.getElementById('hotword').value,
    conversation_silence_timeout_seconds: parseInt(document.getElementById('conversation_silence_timeout_seconds').value || '10', 10),
    speech_language: document.getElementById('speech_language').value,
    ai_provider: document.getElementById('ai_provider').value,
    claude_model: document.getElementById('claude_model').value,
    claude_api_key: document.getElementById('claude_api_key').value,
    ollama_model: document.getElementById('ollama_model').value,
    ollama_url: document.getElementById('ollama_url').value,
    api_model: document.getElementById('api_model').value,
    api_key: document.getElementById('api_key').value,
    voice_enabled: document.getElementById('voice_enabled').checked,
    continuous_conversation: document.getElementById('continuous_conversation').checked,
    tts_enabled: document.getElementById('tts_enabled').checked,
    learning_enabled: document.getElementById('learning_enabled').checked,
    suggestions_enabled: document.getElementById('suggestions_enabled').checked
  };
  const r = await (await fetch('/api/config', {method:'POST', headers:{'Content-Type':'application/json'}, body:JSON.stringify(body)})).json();
  document.getElementById('save_status').textContent = r.message || 'Saved!';
  loadAll();
}
async function runCmd() {
  const text = document.getElementById('cmd_input').value.trim();
  if (!text) return;
  const r = await (await fetch('/api/ask', {method:'POST', headers:{'Content-Type':'application/json'}, body:JSON.stringify({text})})).json();
  document.getElementById('cmd_out').textContent = `[${r.action}] ${r.message}`;
  loadAll();
}
async function clearMemory() {
  await fetch('/api/clear', {method:'POST'});
  document.getElementById('save_status').textContent = 'Cleared all learned behavior and knowledge.';
  loadAll();
}
loadAll();
</script>
</body>
</html>
"##;

fn write_http(stream: &mut TcpStream, status: &str, content_type: &str, body: &str) {
    let resp = format!(
        "HTTP/1.1 {status}\r\nContent-Type: {content_type}\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{body}",
        body.len()
    );
    let _ = stream.write_all(resp.as_bytes());
}

fn handle_client(mut stream: TcpStream) {
    let mut buf = vec![0u8; 65536];
    let Ok(n) = stream.read(&mut buf) else { return };
    if n == 0 {
        return;
    }
    let req = String::from_utf8_lossy(&buf[..n]);
    let mut lines = req.lines();
    let first = lines.next().unwrap_or("");
    let parts: Vec<&str> = first.split_whitespace().collect();
    if parts.len() < 2 {
        return;
    }
    let (method, path) = (parts[0], parts[1]);
    let body = req.split("\r\n\r\n").nth(1).unwrap_or("").trim();

    match (method, path) {
        ("GET", "/") => write_http(&mut stream, "200 OK", "text/html; charset=utf-8", HTML_UI),
        ("GET", "/api/config") => {
            let cfg = GazaAIConfig::load(None);
            write_http(&mut stream, "200 OK", "application/json", &cfg.to_json().to_json_string());
        }
        ("POST", "/api/config") => {
            let mut cfg = GazaAIConfig::load(None);
            if let Ok(val) = json::parse(body) {
                if let Some(hw) = val.get("hotword").and_then(Value::as_str) {
                    let _ = cfg.set_hotword(hw, None);
                }
                if let Some(secs) = val
                    .get("conversation_silence_timeout_seconds")
                    .and_then(Value::as_i64)
                {
                    let _ = cfg.set_silence_timeout(secs.clamp(2, 600) as u64, None);
                }
                if let Some(lang) = val.get("speech_language").and_then(Value::as_str) {
                    let _ = cfg.set_language(lang, None);
                }
                if let Some(s) = val.get("ai_provider").and_then(Value::as_str) { cfg.ai_provider = s.into(); }
                if let Some(s) = val.get("claude_model").and_then(Value::as_str) { cfg.claude_model = s.into(); }
                if let Some(s) = val.get("claude_api_key").and_then(Value::as_str) { cfg.claude_api_key = s.into(); }
                if let Some(s) = val.get("ollama_model").and_then(Value::as_str) { cfg.ollama_model = s.into(); }
                if let Some(s) = val.get("ollama_url").and_then(Value::as_str) { cfg.ollama_url = s.into(); }
                if let Some(s) = val.get("api_model").and_then(Value::as_str) { cfg.api_model = s.into(); }
                if let Some(s) = val.get("api_key").and_then(Value::as_str) { cfg.api_key = s.into(); }
                if let Some(b) = val.get("voice_enabled").and_then(Value::as_bool) { cfg.voice_enabled = b; }
                if let Some(b) = val.get("continuous_conversation").and_then(Value::as_bool) {
                    cfg.continuous_conversation = b;
                }
                if let Some(b) = val.get("tts_enabled").and_then(Value::as_bool) { cfg.tts_enabled = b; }
                if let Some(b) = val.get("learning_enabled").and_then(Value::as_bool) { cfg.learning_enabled = b; }
                if let Some(b) = val.get("suggestions_enabled").and_then(Value::as_bool) { cfg.suggestions_enabled = b; }
                let _ = cfg.save(None);
                let _ = Command::new("systemctl")
                    .args(["--user", "reload-or-restart", "gaza-ai.service"])
                    .stdout(Stdio::null())
                    .stderr(Stdio::null())
                    .status();
            }
            let out = json::obj(vec![
                ("ok", Value::Bool(true)),
                ("message", Value::String("Settings saved & daemon reloaded.".into())),
            ]);
            write_http(&mut stream, "200 OK", "application/json", &out.to_json_string());
        }
        ("GET", "/api/knowledge") => {
            let mem = MemoryStore::new(None);
            let arr: Vec<Value> = mem
                .list_facts(30)
                .into_iter()
                .map(|f| {
                    json::obj(vec![
                        ("key", Value::String(f.key)),
                        ("value", Value::String(f.value)),
                        ("source", Value::String(f.source)),
                    ])
                })
                .collect();
            write_http(&mut stream, "200 OK", "application/json", &Value::Array(arr).to_json_string());
        }
        ("POST", "/api/ask") => {
            let text = json::parse(body)
                .ok()
                .and_then(|v| v.get("text").and_then(Value::as_str).map(String::from))
                .unwrap_or_default();
            let cfg = GazaAIConfig::load(None);
            let mem = MemoryStore::new(None);
            let brain = GazaAIBrain::new(cfg.clone(), Some(mem.clone()));
            let mut ctrl = OSController::new(cfg, Some(mem), None, false);
            let intent = brain.parse(&text);
            let res = ctrl.execute(&intent.action, &intent.params, false);
            write_http(
                &mut stream,
                "200 OK",
                "application/json",
                &action_result_to_json(&res).to_json_string(),
            );
        }
        ("POST", "/api/clear") => {
            MemoryStore::new(None).clear_all();
            write_http(&mut stream, "200 OK", "application/json", r#"{"ok":true}"#);
        }
        _ => write_http(&mut stream, "404 Not Found", "text/plain", "Not Found"),
    }
}

fn main() {
    let listener = TcpListener::bind("127.0.0.1:0").expect("Failed to bind local Gaza AI Settings port");
    let addr = listener.local_addr().expect("Failed to read bound address");
    let url = format!("http://{addr}/");
    println!("Gaza AI Control Center running at {url}");

    let _ = Command::new("xdg-open")
        .arg(&url)
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .spawn();

    for stream in listener.incoming().flatten() {
        thread::spawn(move || handle_client(stream));
    }
}
