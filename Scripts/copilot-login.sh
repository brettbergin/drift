#!/bin/bash
# Opened explicitly in Terminal. Only the CLI sees the sign-in flow.
set -eu
cd "$HOME"
export PATH=/opt/homebrew/bin:/usr/local/bin:/usr/bin:/bin
unset GH_TOKEN GITHUB_TOKEN COPILOT_GITHUB_TOKEN NODE_OPTIONS NODE_PATH
if [[ -x "$HOME/.local/bin/copilot" ]]; then
  cli="$HOME/.local/bin/copilot"
elif ! cli="$(type -P copilot)"; then
  echo 'Install Copilot CLI from Drift > Settings > AI, or run copilot login in your usual terminal.'
  exit 1
fi
echo 'Sign in with GitHub. Use Keychain and decline any offer to save credentials in plain text.'
"$cli" login
echo 'Return to Drift > Settings > AI and choose Check Setup.'
