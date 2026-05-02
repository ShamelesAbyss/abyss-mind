# ABYSS MIND

A local-first terminal AI assistant built in Rust.

Runs directly inside a Linux shell and works in both offline mode and AI-enhanced mode using a Gemini API key.

---

## Features

- AI-powered terminal assistant
- Offline mode (no API key required)
- Persistent API key support (.env)
- Interactive chat mode
- Command explanation + guidance
- Lightweight, fast, and local-first

---

## Installation

git clone https://github.com/ShamelesAbyss/abyss-mind.git
cd abyss-mind
cargo build

---

## Usage

Run commands directly:

cargo run -- "what does this command do"
cargo run -- chat

---

## API Key (Optional)

Enable AI mode:

cargo run -- key set YOUR_API_KEY

Check status:

cargo run -- key status

Clear key:

cargo run -- key clear

---

## Modes

Offline Mode:
- basic guidance
- local functionality

AI Mode:
- deeper explanations
- better reasoning
- conversational responses

---

## Why this exists

Most terminal tools are powerful but not intuitive.

Abyss Mind combines:
- local system awareness
- AI reasoning
- simple command interface

---

## Roadmap

- file + folder scanning
- command generation
- automation tools
- ADB integration
- persistent memory

---

## License

MIT
