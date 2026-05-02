use colored::*;
use serde_json::{json, Value};
use std::{
    env,
    fs,
    io::{self, Write},
};

const ENV_FILE: &str = ".env";
const GEMINI_URL: &str = "https://generativelanguage.googleapis.com/v1beta/models/gemini-2.5-flash:generateContent";

fn header() {
    println!("{}", "╔════════════════════════════════════════════════════╗".purple());
    println!("{}", "   ABYSS MIND // LOCAL-FIRST TERMINAL ASSISTANT".bright_cyan().bold());
    println!("{}", "╚════════════════════════════════════════════════════╝".purple());
}

fn read_env_key() -> Option<String> {
    let raw = fs::read_to_string(ENV_FILE).ok()?;
    for line in raw.lines() {
        if let Some(v) = line.strip_prefix("GEMINI_API_KEY=") {
            return Some(v.replace("\"", "").trim().to_string());
        }
    }
    None
}

fn api_key() -> Option<String> {
    env::var("GEMINI_API_KEY")
        .ok()
        .or_else(read_env_key)
}

fn save_key(key: &str) {
    let content = format!("GEMINI_API_KEY=\"{}\"\n", key.trim());
    fs::write(ENV_FILE, content).unwrap();
    println!("{}", "Key saved locally to .env".green());
}

fn clear_key() {
    let _ = fs::remove_file(ENV_FILE);
    println!("{}", "Local key cleared".yellow());
}

fn key_status() {
    header();

    if env::var("GEMINI_API_KEY").is_ok() {
        println!("{}", "Using session key (temporary)".green());
    } else if read_env_key().is_some() {
        println!("{}", "Using saved .env key (persistent)".green());
    } else {
        println!("{}", "No key set (offline mode)".yellow());
    }
}

fn key_menu(args: &[String]) {
    match args.get(1).map(|s| s.as_str()) {
        Some("set") => {
            if args.len() < 3 {
                println!("Usage: cargo run -- key set YOUR_KEY");
                return;
            }
            save_key(&args[2]);
        }
        Some("status") => key_status(),
        Some("clear") => clear_key(),
        _ => println!("key set / key status / key clear"),
    }
}

fn system_prompt(input: &str) -> String {
    format!(
        "You are Abyss Mind, a Rust terminal AI assistant.

You help with:
- coding (Rust, errors, debugging)
- terminal commands
- system questions

Be direct, useful, and concise.

User request:
{}",
        input
    )
}

async fn gemini(prompt: &str) -> Result<String, String> {
    let key = api_key().ok_or("No API key found")?;

    let body = json!({
        "contents": [{
            "role": "user",
            "parts": [{ "text": prompt }]
        }]
    });

    let res: Value = reqwest::Client::new()
        .post(GEMINI_URL)
        .header("x-goog-api-key", key)
        .json(&body)
        .send()
        .await
        .map_err(|e| e.to_string())?
        .json()
        .await
        .map_err(|e| e.to_string())?;

    res["candidates"][0]["content"]["parts"][0]["text"]
        .as_str()
        .map(|s| s.to_string())
        .ok_or("No response from Gemini".into())
}

async fn ask(input: &str) {
    header();

    if api_key().is_none() {
        println!("{}", "Offline mode — set key with: cargo run -- key set YOUR_KEY".yellow());
        return;
    }

    let full = system_prompt(input);

    match gemini(&full).await {
        Ok(res) => println!("{}", res),
        Err(e) => println!("{} {}", "Error:".red(), e),
    }
}

async fn chat() {
    header();
    println!("{}", "Interactive mode (type 'exit')".dimmed());

    loop {
        print!("{}", "You> ".cyan());
        io::stdout().flush().unwrap();

        let mut input = String::new();
        io::stdin().read_line(&mut input).unwrap();

        let input = input.trim();

        if input == "exit" {
            break;
        }

        if api_key().is_none() {
            println!("{}", "Offline mode — no key set".yellow());
            continue;
        }

        let full = system_prompt(input);

        match gemini(&full).await {
            Ok(res) => println!("{}\n", res),
            Err(e) => println!("{} {}\n", "Error:".red(), e),
        }
    }
}

#[tokio::main]
async fn main() {
    let args: Vec<String> = env::args().skip(1).collect();

    if args.is_empty() {
        println!("Usage: cargo run -- <command>");
        return;
    }

    match args[0].as_str() {
        "key" => key_menu(&args),
        "chat" => chat().await,
        _ => ask(&args.join(" ")).await,
    }
}
