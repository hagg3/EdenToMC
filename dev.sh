#!/usr/bin/env bash
# Local dev helper: start/stop the web dev server, optionally rebuilding the WASM bundle first.
#
# Usage:
#   ./dev.sh start [--rebuild]   Start the dev server in the background (rebuild WASM first if given)
#   ./dev.sh stop                Stop the background dev server
#   ./dev.sh restart [--rebuild] Stop then start
#   ./dev.sh rebuild             Rebuild the WASM bundle only
#   ./dev.sh status              Show whether the dev server is running
#   ./dev.sh logs                Tail the dev server log

set -euo pipefail

ROOT="$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)"
PID_FILE="$ROOT/.dev-server.pid"
LOG_FILE="$ROOT/.dev-server.log"

export PATH="$HOME/.cargo/bin:$PATH"

rebuild_wasm() {
  echo "Rebuilding WASM bundle..."
  (cd "$ROOT/converter" && wasm-pack build --target web --out-dir ../web/src/wasm)
}

is_running() {
  [[ -f "$PID_FILE" ]] && kill -0 "$(cat "$PID_FILE")" 2>/dev/null
}

start() {
  if is_running; then
    echo "Dev server already running (pid $(cat "$PID_FILE")). Use './dev.sh restart' to restart it."
    return
  fi
  if [[ "${1:-}" == "--rebuild" ]]; then
    rebuild_wasm
  fi
  echo "Starting dev server..."
  (cd "$ROOT/web" && npm install --silent && nohup npm run dev > "$LOG_FILE" 2>&1 &
   echo $! > "$PID_FILE")
  sleep 1
  echo "Dev server started (pid $(cat "$PID_FILE")). Logs: $LOG_FILE"
}

stop() {
  if ! is_running; then
    echo "Dev server is not running."
    rm -f "$PID_FILE"
    return
  fi
  pid="$(cat "$PID_FILE")"
  echo "Stopping dev server (pid $pid)..."
  kill "$pid" 2>/dev/null || true
  pkill -P "$pid" 2>/dev/null || true
  rm -f "$PID_FILE"
  echo "Stopped."
}

status() {
  if is_running; then
    echo "Dev server running (pid $(cat "$PID_FILE"))."
  else
    echo "Dev server not running."
  fi
}

case "${1:-}" in
  start)   start "${2:-}" ;;
  stop)    stop ;;
  restart) stop; start "${2:-}" ;;
  rebuild) rebuild_wasm ;;
  status)  status ;;
  logs)    tail -f "$LOG_FILE" ;;
  *)
    echo "Usage: $0 {start [--rebuild]|stop|restart [--rebuild]|rebuild|status|logs}"
    exit 1
    ;;
esac
