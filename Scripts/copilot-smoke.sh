#!/usr/bin/env bash
# Exercise only the installed SDK's browser handoff, with no terminal
# tools, account, OAuth approval, model requests or project context.
set -euo pipefail
helper=$1
work=$(mktemp -d)
trap 'rm -rf "$work"' EXIT
mkfifo "$work/request" "$work/response"
exec 3<>"$work/request" 4<>"$work/response"
env -i HOME="$work" PATH="$work" "$helper" <"$work/request" >"$work/response" 3>&- 4>&- &
pid=$!
printf '%s\n' '{"copilot_login":true}' >&3
# The helper validates the exact host, state, PKCE and callback before
# forwarding the URL. Do not print it, even if the test fails.
if ! IFS= read -rt 25 reply <&4 || [[ $reply != '{"copilot_url":"https://github.com/login/oauth/authorize?'* ]]; then
  echo "copilot: no GitHub browser sign-in" >&2
  exit 1
fi
printf 'stop\n' >&3
if ! IFS= read -rt 5 reply <&4 || [[ $reply != '{"error":"Request stopped."}' ]]; then
  echo "copilot: sign-in failed to cancel" >&2
  exit 1
fi
if wait "$pid"; then
  echo "copilot: cancelled sign-in reported success" >&2
  exit 1
fi
echo "copilot: verified browser authorization and cancellation with an empty PATH"
