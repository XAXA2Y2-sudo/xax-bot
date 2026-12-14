# X2Y2 Bot - VPS Deployment Guide (Hetzner CPX12)
#
# YOUR SERVER: CPX12 Nuremberg (or your choice), Ubuntu 26.04
# IMPORTANT: Do NOT share your root password with anyone.
# NOTE: Your current bot REQUIRES a keypair even in paper mode (see src/main.rs load_keypair).
# Generate a NEW throwaway wallet for VPS testing. Never use your main wallet private key here.

== STEP 1: Connect to your VPS ==
On Windows, enable OpenSSH Client if needed:
  Settings > Apps > Optional features > OpenSSH Client
Then in PowerShell:
  ssh root@<YOUR_SERVER_IP>
  # Type the root password from Hetzner email when prompted

== STEP 2: Install build tools ==
  apt-get update && apt-get install -y curl git build-essential pkg-config libssl-dev libsqlite3-dev
  curl --proto '=https' --tlsv1.2 -sSf https://sh.rustup.rs | sh -s -- -y
  source $HOME/.cargo/env

== STEP 3: Prepare directories ==
  mkdir -p /opt/xax-bot /etc/xax-bot /var/log/xax-bot
  chmod 700 /etc/xax-bot

== STEP 4: Upload bot files from your PC ==
The Windows .exe will NOT run on Ubuntu. You must upload source and build on VPS.
From your Windows PC (PowerShell), create a zip EXCLUDING target/:
  cd D:\xax-a2y2-bot
  # Using Windows Explorer: select Cargo.toml, Cargo.lock, src/, web/, xax-*/ — zip as xax-bot.zip
  # Or with tar if available:
  # tar -czf xax-bot.tar.gz --exclude=target --exclude='*.exe' .
Then copy to VPS:
  scp xax-bot.tar.gz root@<YOUR_SERVER_IP>:/opt/

On VPS:
  cd /opt/xax-bot && tar -xzf /opt/xax-bot.tar.gz
  cp /opt/xax-bot/config.yaml.example /etc/xax-bot/config.yaml

== STEP 5: Create a test wallet (paper mode first) ==
  # This creates a NEW wallet just for VPS testing - do NOT use your main wallet yet
  curl -sSf https://raw.githubusercontent.com/solana-labs/solana/v1.18.26/install/releases/solana-release-v1.18.26-x86_64-unknown-linux-gnu.tar.bz2 | tar -xj
  export PATH="/opt/solana-release/bin:$PATH"
  solana-keygen new -o /etc/xax-bot/test-wallet.json --force
  chmod 600 /etc/xax-bot/test-wallet.json
  # Edit config.yaml and set wallet.keypair_path to this file
  nano /etc/xax-bot/config.yaml

In config.yaml set:
  wallet:
    keypair_path: "/etc/xax-bot/test-wallet.json"
    private_key_base64: null
  rpc:
    primary_url: "https://api.mainnet-beta.solana.com"   # <-- replace with Helius/QuickNode URL when you have one
    ws_url: "wss://api.mainnet-beta.solana.com"
  trading:
    mode: "paper"
    target_profit_sol: 1000.0

IMPORTANT: Public RPC (api.mainnet-beta.solana.com) is rate-limited and SLOW.
Get a free Helius endpoint at https://helius.dev and use it for real testing.

== STEP 6: Build the bot (takes 10-20 min on CPX12) ==
  cd /opt/xax-bot
  cargo build --release
  ls -lh target/release/xax-bot

== STEP 7: Test run manually ==
  ./target/release/xax-bot --web --config /etc/xax-bot/config.yaml --web-port 8080
  # Open http://<YOUR_SERVER_IP>:8080 in your browser (if firewall allows)
  # Ctrl+C to stop

== STEP 8: Install as service ==
  cp /opt/xax-bot/xax-bot.service /etc/systemd/system/
  systemctl daemon-reload
  systemctl enable xax-bot
  systemctl start xax-bot
  systemctl status xax-bot
  journalctl -u xax-bot -f   # live logs, Ctrl+C to exit

== STEP 9: Firewall (Hetzner Cloud > Firewalls) ==
Create firewall and attach to server:
  - Port 22/tcp  Source: your IP only (secure) or 0.0.0.0/0 if you need any IP
  - Port 8080/tcp Source: your IP only (dashboard holds wallet control - do NOT open to world)
Do NOT leave 8080 open to 0.0.0.0/0 — anyone could access your bot dashboard.

== STEP 10: Go live (later) ==
Only after paper testing works:
  1. Get Helius RPC: export XAX_RPC_URL="https://mainnet.helius-rpc.com/?api-key=YOUR_KEY"
  2. Edit /etc/xax-bot/config.yaml — set trading.mode: "live", wallet to your REAL wallet path
  3. Fund wallet with small SOL amount first (0.1-0.5 SOL test)
  4. systemctl restart xax-bot

== Troubleshooting ==
Bot exits "No keypair configured": set wallet.keypair_path in config.yaml (Step 5)
Cannot connect 8080: check Hetzner firewall + `ss -tlnp | grep 8080` + journalctl logs
Build runs out of memory on 2GB: add swap:
  fallocate -l 2G /swapfile && chmod 600 /swapfile && mkswap /swapfile && swapon /swapfile
Logs: journalctl -u xax-bot -n 100
Stop bot: systemctl stop xax-bot
