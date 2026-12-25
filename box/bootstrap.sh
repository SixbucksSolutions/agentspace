#!/bin/bash
# Installs the agent toolchain for the ubuntu user. Safe to run again.
# Run from the laptop:  ssh host-001.<project>.project.agentspace 'bash -s' < box/bootstrap.sh
# From v0.07 the operator's `agentspace-operator bootstrap` runs it (D46).
set -euo pipefail

echo "== build-essential (gcc, for linking) and bubblewrap (for Codex's sandbox)"
# Every apt-get here waits up to 300 seconds for dpkg's lock, as install.sh's do: on a new host,
# cloud-init's first-boot packages or the boot's patch run can still hold it, above all on the
# minimal image. It is never wrapped in timeout, since a killed dpkg leaves the package database
# half-configured (D183 M3, D121).
# Codex's sandbox needs Ubuntu's bubblewrap: the copy Codex carries cannot start on Ubuntu 26.04,
# whose kernel restricts unprivileged user namespaces. That setting MUST NOT be loosened (D197 S1).
# The program is named on a line of its own, for box/tests, as real_gh is below.
real_bwrap=/usr/bin/bwrap
if ! dpkg -s build-essential bubblewrap >/dev/null 2>&1; then
  sudo apt-get -o DPkg::Lock::Timeout=300 update -qq
  sudo apt-get -o DPkg::Lock::Timeout=300 install -y -qq build-essential bubblewrap
fi

echo "== GitHub CLI"
# The real gh and GitHub's apt source, not any gh on PATH: sync puts agentspace's token wrapper in
# /usr/local/bin first (D191 B1). Each path is named on a line of its own, which box/tests rewrites
# in a copy to point into a throwaway tree; the shipped script has no test seam.
real_gh=/usr/bin/gh
gh_source=/etc/apt/sources.list.d/github-cli.list
if [ ! -x "$real_gh" ] || [ ! -f "$gh_source" ]; then
  sudo install -d -m 0755 /etc/apt/keyrings
  curl -fsSL https://cli.github.com/packages/githubcli-archive-keyring.gpg \
    | sudo tee /etc/apt/keyrings/githubcli-archive-keyring.gpg >/dev/null
  echo "deb [arch=$(dpkg --print-architecture) signed-by=/etc/apt/keyrings/githubcli-archive-keyring.gpg] https://cli.github.com/packages stable main" \
    | sudo tee "$gh_source" >/dev/null
  sudo apt-get -o DPkg::Lock::Timeout=300 update -qq
  sudo apt-get -o DPkg::Lock::Timeout=300 install -y -qq gh
fi

echo "== Node (fnm; each project's .node-version picks its version)"
if [ ! -x "$HOME/.local/share/fnm/fnm" ]; then
  curl -fsSL https://fnm.vercel.app/install | bash -s -- --skip-shell
fi
export PATH="$HOME/.local/share/fnm:$PATH"
if ! grep -q 'fnm env' "$HOME/.bashrc"; then
  cat >> "$HOME/.bashrc" <<'EOF'

# fnm: switch Node to the project's .node-version on cd.
export PATH="$HOME/.local/share/fnm:$PATH"
eval "$(fnm env --use-on-cd --version-file-strategy=recursive --shell bash)"
EOF
fi
eval "$(fnm env --shell bash)"
# The newest Node LTS; agentspace-tools moves the default forward at every boot.
fnm install --lts
fnm default "$(fnm ls-remote --lts | awk '{print $1}' | tail -1)"

echo "== Claude Code (native installer; updates itself)"
command -v claude >/dev/null || curl -fsSL https://claude.ai/install.sh | bash

echo "== Codex"
npm install -g @openai/codex@latest --no-fund --no-audit --loglevel=error

echo "== uv"
command -v uv >/dev/null || curl -LsSf https://astral.sh/uv/install.sh | sh

echo "== Rust (rustup for this user; stable, rustfmt, clippy)"
if [ ! -x "$HOME/.cargo/bin/rustup" ]; then
  # The installer adds ". $HOME/.cargo/env" to the shell profile itself.
  curl --proto '=https' --tlsv1.2 -sSf https://sh.rustup.rs \
    | sh -s -- -y --profile minimal --default-toolchain stable \
      --component rustfmt --component clippy
fi
export PATH="$HOME/.cargo/bin:$PATH"
# On every run, so a host whose Rust was installed by hand ends with this one.
rustup toolchain install stable --profile minimal --component rustfmt --component clippy
rustup default stable
# Links in ~/.local/bin, which a non-interactive ssh shell has on PATH (Ubuntu's ~/.bashrc returns
# early there, so rustup's profile edit is never read). Each points at rustup's proxy, so the
# toolchain is the one `rustup default` names. This makes the box's hand-made links the
# bootstrap's: an existing file or link of the same name is replaced.
mkdir -p "$HOME/.local/bin"
for tool in cargo rustc rustup rustfmt cargo-fmt cargo-clippy clippy-driver; do
  # Only a regular file or a link is replaced; a directory of that name is left alone.
  if [ -d "$HOME/.local/bin/$tool" ] && [ ! -L "$HOME/.local/bin/$tool" ]; then
    continue
  fi
  ln -sfn "$HOME/.cargo/bin/$tool" "$HOME/.local/bin/$tool"
done

echo "== Clean caches"
npm cache clean --force >/dev/null 2>&1 || true
sudo apt-get -o DPkg::Lock::Timeout=300 clean

echo "== Versions"
# ~/.local/bin is first, so the Rust links above resolve to rustup's proxies and print its default.
export PATH="$HOME/.local/bin:$PATH"
# Each tool MUST run, or the bootstrap fails here, before the marker (D191 B2). A failure inside
# printf's argument would not end the script, so the version is read into a variable first. It is
# read whole and then cut to its first line, since a pipe to head under pipefail can fail a sound
# tool with SIGPIPE.
show_version() {   # <label> <command...>
  local label=$1 version rc
  shift
  version="$("$@")" || {
    rc=$?
    printf 'bootstrap.sh: %s did not run: "%s" exited %d. The bootstrap stops here, and writes no marker.\n' "$label" "$*" "$rc" >&2
    exit 1
  }
  printf '%-7s %s\n' "$label" "${version%%$'\n'*}"
}
show_version Node node --version
show_version Claude claude --version
show_version Codex codex --version
show_version uv uv --version
# The real gh, never the wrapper, which answers to the name on PATH.
show_version gh "$real_gh" --version
# Ubuntu's own, which Codex finds on PATH.
show_version bwrap "$real_bwrap" --version
show_version gcc gcc --version
show_version rustc rustc --version
show_version cargo cargo --version
show_version rustfmt rustfmt --version
show_version clippy cargo clippy --version
echo "== Disk"
df -h /
# The bootstrap's last act (D132): the marker that it finished, which install.sh's swap step MUST
# find before it makes a swap file. Under set -e, a bootstrap that failed never reaches this line,
# so it leaves no marker.
sudo install -D -m 0644 /dev/null /var/lib/agentspace/bootstrapped
