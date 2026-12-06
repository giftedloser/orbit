#!/bin/bash
# A tidy demo home for recordings and screenshots: a prompt, hosts and a small
# git project to type in. Sourced with HERE (this folder) and H (the home) set.
rm -rf "$H"
mkdir -p "$H/.config/orbit" "$H/src/orbit/scripts" "$H/src/orbit/src"
touch "$H/.hushlogin"
cat > "$H/.zshrc" <<EOF
PROMPT='%F{243}%1~%f %F{173}❯%f '
HISTFILE="$H/.zsh_history"
setopt no_beep
export CLICOLOR=1 GIT_PAGER=cat
cd "$H/src/orbit" 2>/dev/null
EOF
printf '[appearance]\nterminal_font_size = 14.0\nui_font_size = 12.5\n' \
  > "$H/.config/orbit/settings.toml"
cp "$HERE/home/hosts.toml" "$H/.config/orbit/hosts.toml"
cp "$HERE/home/check.sh" "$HERE/home/deploy.sh" "$HERE/home/build.sh" "$HERE/home/logs.sh" "$H/src/orbit/scripts/"
chmod +x "$H/src/orbit/scripts/"*.sh
(
  cd "$H/src/orbit"
  printf '[package]\nname = "orbit"\nversion = "2.4.1"\n' > Cargo.toml
  printf '# orbit\n\nRealtime event fan-out.\n' > README.md
  printf 'fn main() {\n    orbit::serve();\n}\n' > src/main.rs
  export GIT_AUTHOR_NAME=demo GIT_AUTHOR_EMAIL=demo@example.com
  export GIT_COMMITTER_NAME=demo GIT_COMMITTER_EMAIL=demo@example.com
  git init -q -b main && git add -A && git commit -qm "Initial fan-out server"
  for m in "Add rate limiting to the API" "Retry failed queue jobs with backoff" \
           "Websocket fan-out for live dashboards" "Deploy script with health checks"; do
    echo "$m" >> CHANGES && git add -A && git commit -qm "$m"
  done
  # A GitHub remote two commits behind, and one edit in progress, so the
  # status bar's repository chip has something to say. Nothing is fetched.
  git remote add origin https://github.com/orbit-dev/orbit.git
  git update-ref refs/remotes/origin/main HEAD~2
  git branch -q --set-upstream-to=origin/main main
  printf '\nSee CHANGES for what is new.\n' >> README.md
)

