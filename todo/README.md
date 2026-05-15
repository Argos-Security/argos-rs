# Argos Rust Todo — Demo App

A minimal todo app that demonstrates the **Argos Security Rust SDK** running as Actix-web middleware.

---

## 🚀 Running Locally

```bash
# 1. Set your Argos API key
export ARGOS_API_KEY="your_api_key_here"

# 2. Run the app
cd argos-rs/todo
cargo run

# App starts at http://localhost:3001
```

---

## 🧪 Testing Argos Security

1. Open **http://localhost:3001** in your browser
2. Add a normal todo → ✅ succeeds
3. Add `<script>alert('xss')</script>` → 🚫 **403 Blocked**
4. Refresh the page → 🚫 **403 Blocked** (IP auto-blocked)

---

## ⚙️ How it works

```
Every request → Argos Middleware
  ├── 1. Check blocklist (IP / user)   — if blocked → 403 immediately
  ├── 2. Build event payload
  ├── 3. POST /api/v1/ingest           — Argos ML scores the request
  │       ├── 200 ALLOW → pass through to handler
  │       └── 403 BLOCK → return 403 to client + auto-block IP in cache
  └── 4. Next request from same IP → blocked at step 1 (no API call needed)
```

---

## 🔑 Environment Variables

| Variable | Description | Default |
|---|---|---|
| `ARGOS_API_KEY` | Your Argos API key | hardcoded test key |
| `RUST_LOG` | Log level | `info` |

```bash
RUST_LOG=debug cargo run
```
