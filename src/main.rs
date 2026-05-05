use colored::*;
use serde_json::{json, Value};
use std::{
    env, fs,
    io::{self, Write},
};

use crate::memory::MemoryManager;

mod memory;
mod memory_retrieval;
mod memory_store;

const ENV_FILE: &str = ".env";
const DEFAULT_GEMINI_URL: &str =
    "https://generativelanguage.googleapis.com/v1beta/models/gemini-2.5-flash:generateContent";
const DEFAULT_MEMORY_DB_URL: &str = "sqlite:abyss_mind_memory.db";

fn header() {
    println!("{}", "╔════════════════════════════════════════════════════╗".purple());
    println!(
        "{}",
        " ABYSS MIND // LOCAL-FIRST TERMINAL ASSISTANT"
            .bright_cyan()
            .bold()
    );
    println!("{}", "╚════════════════════════════════════════════════════╝".purple());
}

fn read_env_var(name: &str) -> Option<String> {
    if let Ok(value) = env::var(name) {
        let value = value.trim().to_string();
        if !value.is_empty() {
            return Some(value);
        }
    }

    let raw = fs::read_to_string(ENV_FILE).ok()?;

    for line in raw.lines() {
        let line = line.trim();

        if line.is_empty() || line.starts_with('#') {
            continue;
        }

        let Some((key, value)) = line.split_once('=') else {
            continue;
        };

        if key.trim() == name {
            let cleaned = value
                .trim()
                .trim_matches('"')
                .trim_matches('\'')
                .to_string();

            if !cleaned.is_empty() {
                return Some(cleaned);
            }
        }
    }

    None
}

fn api_key() -> Option<String> {
    read_env_var("GEMINI_API_KEY")
}

fn gemini_url() -> String {
    read_env_var("GEMINI_URL").unwrap_or_else(|| DEFAULT_GEMINI_URL.to_string())
}

fn memory_db_url() -> String {
    read_env_var("MEMORY_DB_URL").unwrap_or_else(|| DEFAULT_MEMORY_DB_URL.to_string())
}

fn save_key(key: &str) {
    let content = format!(
        "GEMINI_API_KEY={}\nGEMINI_URL={}\nMEMORY_DB_URL={}\n",
        key.trim(),
        DEFAULT_GEMINI_URL,
        DEFAULT_MEMORY_DB_URL
    );

    fs::write(ENV_FILE, content).unwrap();
    println!("{}", "Key saved locally to .env".green());
}

fn clear_key() {
    let _ = fs::remove_file(ENV_FILE);
    println!("{}", "Local key cleared".yellow());
}

fn key_status() {
    header();

    match api_key() {
        Some(key) => {
            let visible_tail = key.chars().rev().take(4).collect::<String>();
            let visible_tail = visible_tail.chars().rev().collect::<String>();
            println!("{} ****{}", "Gemini key loaded:".green(), visible_tail);
        }
        None => println!("{}", "No key set (offline mode)".yellow()),
    }

    println!("{} {}", "Gemini URL:".bright_black(), gemini_url());
    println!("{} {}", "Memory DB:".bright_black(), memory_db_url());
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

async fn init_memory_manager() -> Option<MemoryManager> {
    let db_url = memory_db_url();

    match MemoryManager::new(&db_url).await {
        Ok(manager) => Some(manager),
        Err(e) => {
            eprintln!(
                "{} {:?}",
                "Warning: memory system failed to initialize:".yellow(),
                e
            );
            None
        }
    }
}

async fn memory_context(memory_manager: Option<&MemoryManager>, input: &str) -> String {
    let Some(manager) = memory_manager else {
        return String::new();
    };

    match manager.get_relevant_memories(input, 6).await {
        Ok(memories) if !memories.is_empty() => {
            let mut out = String::from("\nRelevant long-term memories:\n");

            for item in memories {
                out.push_str(&format!(
                    "- score {:.3}: {}\n",
                    item.score, item.memory.content
                ));
            }

            out
        }
        _ => String::new(),
    }
}

async fn remember_exchange(
    memory_manager: Option<&MemoryManager>,
    user_input: &str,
    assistant_response: &str,
) {
    let Some(manager) = memory_manager else {
        return;
    };

    let _ = manager
        .add_memory(
            format!("User asked: {}", user_input),
            json!({
                "type": "conversation",
                "role": "user"
            }),
        )
        .await;

    let _ = manager
        .add_memory(
            format!("Abyss Mind answered: {}", assistant_response),
            json!({
                "type": "conversation",
                "role": "assistant"
            }),
        )
        .await;
}

fn system_prompt(input: &str, memory_context: &str) -> String {
    format!(
        "You are Abyss Mind, a Rust-first local terminal AI assistant.

Core behavior:
- Help with Rust code, terminal workflows, and project continuity.
- Prefer full file replacements when code is requested.
- Avoid Python unless explicitly requested.
- Be direct and useful.
- Use long-term memory only when relevant.

{}

User request:
{}",
        memory_context, input
    )
}

async fn gemini(prompt: &str) -> Result<String, String> {
    let key = api_key().ok_or("No GEMINI_API_KEY found in .env or environment")?;
    let url = gemini_url();

    let body = json!({
        "contents": [
            {
                "parts": [
                    {
                        "text": prompt
                    }
                ]
            }
        ]
    });

    let response = reqwest::Client::new()
        .post(&url)
        .query(&[("key", key.as_str())])
        .json(&body)
        .send()
        .await
        .map_err(|e| format!("Gemini request failed: {}", e))?;

    let status = response.status();
    let text = response
        .text()
        .await
        .map_err(|e| format!("Failed to read Gemini response body: {}", e))?;

    if !status.is_success() {
        return Err(format!("Gemini API returned HTTP {}:\n{}", status, text));
    }

    let json: Value = serde_json::from_str(&text)
        .map_err(|e| format!("Failed to parse Gemini JSON: {}\nRaw body:\n{}", e, text))?;

    if let Some(message) = json["error"]["message"].as_str() {
        return Err(format!("Gemini API error: {}", message));
    }

    json["candidates"][0]["content"]["parts"][0]["text"]
        .as_str()
        .map(|s| s.to_string())
        .ok_or_else(|| format!("Gemini returned no text. Raw body:\n{}", json))
}

async fn ask(input: &str) {
    header();

    let memory_manager = init_memory_manager().await;

    if let Some(manager) = memory_manager.as_ref() {
        println!(
            "{} {}",
            "Memory online. Cached memories:".bright_black(),
            manager.cached_memory_count().await
        );
    }

    if api_key().is_none() {
        println!("{}", "Offline mode. Set key with: cargo run -- key set YOUR_KEY".yellow());

        if let Some(manager) = memory_manager.as_ref() {
            let _ = manager
                .add_memory(
                    format!("Offline user request: {}", input),
                    json!({
                        "type": "offline_request",
                        "role": "user"
                    }),
                )
                .await;
        }

        return;
    }

    let memories = memory_context(memory_manager.as_ref(), input).await;
    let full_prompt = system_prompt(input, &memories);

    match gemini(&full_prompt).await {
        Ok(response) => {
            println!("{}", response);
            remember_exchange(memory_manager.as_ref(), input, &response).await;
        }
        Err(e) => println!("{} {}", "Error:".red(), e),
    }
}

async fn chat() {
    header();

    let memory_manager = init_memory_manager().await;

    if let Some(manager) = memory_manager.as_ref() {
        println!(
            "{} {}",
            "Memory online. Cached memories:".bright_black(),
            manager.cached_memory_count().await
        );
    }

    println!("{}", "Interactive mode. Type 'exit' to quit.".dimmed());

    loop {
        print!("{}", "You> ".cyan());
        io::stdout().flush().unwrap();

        let mut input = String::new();

        if io::stdin().read_line(&mut input).is_err() {
            println!("{}", "Failed to read input".red());
            continue;
        }

        let input = input.trim();

        if input.eq_ignore_ascii_case("exit") {
            break;
        }

        if input.is_empty() {
            continue;
        }

        if api_key().is_none() {
            println!("{}", "Offline mode. No GEMINI_API_KEY set.".yellow());

            if let Some(manager) = memory_manager.as_ref() {
                let _ = manager
                    .add_memory(
                        format!("Offline chat input: {}", input),
                        json!({
                            "type": "offline_chat",
                            "role": "user"
                        }),
                    )
                    .await;
            }

            continue;
        }

        let memories = memory_context(memory_manager.as_ref(), input).await;
        let full_prompt = system_prompt(input, &memories);

        match gemini(&full_prompt).await {
            Ok(response) => {
                println!("{}\n", response);
                remember_exchange(memory_manager.as_ref(), input, &response).await;
            }
            Err(e) => println!("{} {}\n", "Error:".red(), e),
        }
    }
}

#[tokio::main]
async fn main() {
    let args: Vec<String> = env::args().skip(1).collect();

    if args.is_empty() {
        println!("Usage: cargo run --release -- <prompt>");
        println!("Usage: cargo run --release -- chat");
        println!("Usage: cargo run --release -- key set YOUR_KEY");
        println!("Usage: cargo run --release -- key status");
        return;
    }

    match args[0].as_str() {
        "key" => key_menu(&args),
        "chat" => chat().await,
        _ => ask(&args.join(" ")).await,
    }
}
