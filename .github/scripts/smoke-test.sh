#!/usr/bin/env bash
# Installs the package that was just built, opens the app, and checks that it
# stays open and creates its database.
set -euo pipefail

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

"${app[@]}" &
pid=$!
sleep 20
kill -0 "$pid" || { echo "The app closed by itself."; exit 1; }
test -s "$data/leadflow.db" || { echo "No database in $data."; exit 1; }
echo "The app is running and created its database."
kill "$pid"
