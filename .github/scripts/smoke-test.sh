#!/usr/bin/env bash
# Installs the package that was just built, opens the app, and checks that it
# stays open and creates its database.
set -euo pipefail

out=$(mktemp)
# Job logs need a GitHub sign-in, annotations do not, so failures are reported there.
report() {
  code=$?
  [ "$code" -eq 0 ] && return
  text=$({
    echo "Smoke test exit code $code"
    echo "--- app output"; tail -n 60 "$out"
    echo "--- data folder"; ls -la "${data:-/nonexistent}"
    echo "--- app log"; tail -n 20 "${data:-/nonexistent}/logs/leadflow.log"
  } 2>&1 | tail -c 3500) || true
  echo "$text"
  text=${text//'%'/%25}; text=${text//$'\r'/}; text=${text//$'\n'/%0A}
  echo "::error title=Smoke test::$text"
}
trap report EXIT

# Tells a slow start from a hang, and where the main thread is waiting.
diagnose_start() {
  if [ "$RUNNER_OS" = Linux ]; then
    sudo apt-get install -y gdb >/dev/null 2>&1
    ps -eo pid,etimes,stat,comm | grep -Ei 'leadflow|webkit|portal|dbus'
    sudo gdb -p "$(pgrep -x leadflow)" -batch -ex 'thread 1' -ex 'bt 25' 2>/dev/null |
      grep '^#' | sed 's/0x[0-9a-f]* in //' | cut -c1-90
  fi
  for _ in {1..30}; do
    if [ -s "$data/leadflow.db" ]; then echo "The database appeared after $SECONDS seconds."; return; fi
    sleep 2
  done
  echo "Still no database after $SECONDS seconds."
}

id=ai.leadflow.desktop
case "$RUNNER_OS" in
  Windows)
    MSYS_NO_PATHCONV=1 ./installers/*-setup.exe /S
    app=("$LOCALAPPDATA/LeadFlow AI/leadflow.exe")
    data="$APPDATA/$id"
    ;;
  macOS)
    hdiutil attach installers/*.dmg -nobrowse -mountpoint /tmp/leadflow
    cp -R "/tmp/leadflow/LeadFlow AI.app" /Applications/
    codesign --verify --deep "/Applications/LeadFlow AI.app"
    app=("/Applications/LeadFlow AI.app/Contents/MacOS/leadflow")
    data="$HOME/Library/Application Support/$id"
    ;;
  Linux)
    sudo apt-get install -y ./installers/*.deb
    app=(xvfb-run -a leadflow)
    data="$HOME/.local/share/$id"
    ;;
esac

"${app[@]}" >"$out" 2>&1 &
pid=$!
SECONDS=0
sleep 20
kill -0 "$pid" || { wait "$pid" && status=0 || status=$?; echo "The app closed by itself with status $status." >>"$out"; exit 1; }
test -s "$data/leadflow.db" || { echo "No database in $data." >>"$out"; diagnose_start >>"$out" 2>&1 || true; exit 1; }
echo "The app is running and created its database."
kill "$pid"
