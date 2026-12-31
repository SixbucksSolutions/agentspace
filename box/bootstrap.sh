#!/bin/bash
# Installs the agent toolchain for the ubuntu user. Safe to run again.
# Run from the laptop:  ssh <project>-<hostname>.<project>.project.agentspace 'bash -s' < box/bootstrap.sh
# From v0.07 the operator's `agentspace-operator bootstrap` runs it (D46), and from v1.19 box/setup.sh.
# RFC 2119 keywords; the capitals are load-bearing.
#
# The installers run in five rows side by side, one bash function each: apt, node, claude, uv and rust.
# Inside a row they run one after another, and the first failure ends the row. The rows MUST NOT need
# each other's results, and only the row apt may use apt or dpkg.
# - A row's output is kept in a file, and printed whole when the row has ended, in the order they end, so
#   a person who watches reads each one as soon as it is there.
# - Every row runs to its end. Then each failed one is named on stderr, and the script exits 1 with no
#   marker.
# - The script itself may arrive on stdin, so a row's stdin MUST be empty.
# - No row is sent a signal. When this script ends early, it prints what each row that is still running has
#   written, its folder goes, and each such row ends before its next installer (parent_is_there).
# - One run at a time for a user: a row that outlives its run holds the lock until it ends.
set -euo pipefail

# Each of these paths is named on a line of its own, which box/tests rewrites in a copy to point into a
# throwaway tree; the shipped script has no test seam.
# The real gh and GitHub's apt source, not any gh on PATH: sync puts agentspace's token wrapper in
# /usr/local/bin first (D191 B1).
real_gh=/usr/bin/gh
gh_source=/etc/apt/sources.list.d/github-cli.list
real_bwrap=/usr/bin/bwrap

# The seconds that one run waits for apt's own locks, over all its calls, and those between two tries.
apt_lock_limit=600
apt_lock_pause=5
# In MiB, what the user MUST have free for a tool that is there to be updated.
update_room_mib=1024

# The rows' outputs and apt_get's two files, in a folder of this run's own.
rows=""
trap 'if [ -n "$rows" ]; then rm -rf -- "$rows"; fi' EXIT
trap 'ended_early; exit 1' HUP INT TERM PIPE

# The rows that have not been waited for yet, by their process, and when they were started.
declare -A row_of=()
rows_began=0

# So that a reader learns which installer a run that was stopped was waiting for.
ended_early() {
  local pid
  # The reader may be gone, and what is left to do is done all the same.
  trap '' HUP INT TERM PIPE
  for pid in "${!row_of[@]}"; do
    echo "== Row ${row_of[$pid]}: not ended after $((SECONDS - rows_began)) s, when the script was stopped" || true
    cat "$rows/${row_of[$pid]}" 2>/dev/null || true
  done
}

# Run between two installers of a row, where errexit ends the row when it fails.
parent_is_there() { [ -d "$rows" ]; }

# Every apt-get call of this script MUST go through here. Its option waits up to 300 seconds for dpkg's
# lock, as install.sh's do: on a new host, cloud-init's first-boot packages or the boot's patch run can
# still hold it, above all on the minimal image. apt-get MUST NOT be wrapped in timeout, since a killed
# dpkg leaves the package database half-configured (D183 M3, D121).
# apt has two more locks, on its lists and on its downloads, and that option does not wait for them:
# apt-get fails at once when another apt holds one (#0654). So the call is made again until the lock is
# free, for apt_lock_limit seconds at most in one run. Any other failure ends the call as it is.
# - The lock is known by its path, which apt does not translate. "- open (<n>:" is a failure that the
#   system numbered, such as no permission or a full disk, and waiting does not mend it. 11 alone is a lock
#   that is held: apt says so when it finds no holder.
# - stderr goes to a file, never through a pipe: a daemon that a package starts could keep a pipe open.
# - The seconds waited are in a file too, since the row apt cannot set a variable of the script's.
# - Once the script has ended, its folder is gone, the file cannot be made, and apt-get is not started.
apt_get() {
  local rc held left first="" before=0 said="$rows/apt-get.err" spent="$rows/apt-waited"
  if [ -f "$spent" ]; then before="$(<"$spent")"; fi
  while true; do
    rc=0
    held=""
    # The script itself may be on stdin.
    sudo apt-get -o DPkg::Lock::Timeout=300 "$@" </dev/null 2>"$said" || rc=$?
    if [ "$rc" -eq 0 ] || [ ! -f "$said" ]; then break; fi
    held="$(awk '
      /^E: .*\/(lists|archives)\/lock([^[:alnum:]\/_-]|$)/ {
        if (/ - open \([0-9]+:/ && !/ - open \(11:/) other = 1
        else if (line == "") line = substr($0, 4)
      }
      END { if (!other) print line }' "$said")"
    if [ -z "$held" ]; then break; fi
    if [ -z "$first" ]; then
      first=$SECONDS
      if [ "$before" -lt "$apt_lock_limit" ]; then echo "Waiting for another run of apt to end: $held"; fi
    fi
    left=$((apt_lock_limit - before - (SECONDS - first)))
    if [ "$left" -le 0 ]; then break; fi
    sleep $((left < apt_lock_pause ? left : apt_lock_pause))
    echo $((before + SECONDS - first)) >"$spent"
  done
  cat "$said" >&2 || true
  if [ -n "$held" ]; then
    echo "bootstrap.sh: apt's lock, named above, was still held when this run had waited its 10 minutes." >&2
  fi
  return "$rc"
}

# Puts fnm, and the Node that is its default, on PATH. What fnm prints is read into a variable first,
# since a failure inside eval's argument would not end the row.
use_node() {
  local settings
  export PATH="$HOME/.local/share/fnm:$PATH"
  settings="$(fnm env --shell bash)"
  eval "$settings"
}

row_apt() {
  echo "== build-essential (gcc, for linking) and bubblewrap (for Codex's sandbox)"
  # Codex's sandbox needs Ubuntu's bubblewrap: the copy Codex carries cannot start on Ubuntu 26.04,
  # whose kernel restricts unprivileged user namespaces. That setting MUST NOT be loosened (D197 S1).
  if ! dpkg -s build-essential bubblewrap >/dev/null 2>&1; then
    apt_get update -qq
    apt_get install -y -qq build-essential bubblewrap
  fi

  parent_is_there
  echo "== GitHub CLI"
  if [ ! -x "$real_gh" ] || [ ! -f "$gh_source" ]; then
    sudo install -d -m 0755 /etc/apt/keyrings
    curl -fsSL https://cli.github.com/packages/githubcli-archive-keyring.gpg \
      | sudo tee /etc/apt/keyrings/githubcli-archive-keyring.gpg >/dev/null
    # shellcheck disable=SC2312  # dpkg names its own architecture, and apt-get below fails on a list it cannot use.
    echo "deb [arch=$(dpkg --print-architecture) signed-by=/etc/apt/keyrings/githubcli-archive-keyring.gpg] https://cli.github.com/packages stable main" \
      | sudo tee "$gh_source" >/dev/null
    apt_get update -qq
    apt_get install -y -qq gh
  fi
}

# Whether the user has too little room on the home's disk for a tool to be updated. An update is unpacked beside
# the old one. npm, with 486 MiB free, took Codex away, put none in its place and ended with exit 0 (#0686).
# So with little room the tools that run stay as they are. A count that cannot be read is no reason to keep them.
little_room() {
  local free
  free="$(stat -f -c '%a %S' "$HOME" 2>/dev/null)" || return 1
  [[ $free =~ ^([0-9]+)\ ([0-9]+)$ ]] && [ $((BASH_REMATCH[1] * BASH_REMATCH[2] / 1024 / 1024)) -lt "$update_room_mib" ]
}
# Whether each of the programs named here runs.
they_run() {
  local tool
  for tool in "$@"; do "$tool" --version >/dev/null 2>&1 || return 1; done
}

# In the rows below a program that is there MUST also run, or it is installed again: a run that was cut
# can leave half a file under its name.
row_node() {
  local newest
  echo "== Node (fnm; each project's .node-version picks its version)"
  # In a subshell, since use_node changes PATH.
  if little_room && (use_node && they_run node npm codex) 2>/dev/null; then
    echo "Not updated: Node and Codex, since less than $update_room_mib MiB is free. They run as they are."
    return 0
  fi
  if ! "$HOME/.local/share/fnm/fnm" --version >/dev/null 2>&1; then
    # --skip-shell: it leaves ~/.bashrc alone, whose fnm lines are written below.
    curl -fsSL https://fnm.vercel.app/install | bash -s -- --skip-shell
  fi
  use_node
  # The newest Node LTS; agentspace-tools moves the default forward at every boot.
  fnm install --lts
  newest="$(fnm ls-remote --lts | awk '{print $1}' | tail -1)"
  fnm default "$newest"

  parent_is_there
  echo "== Codex"
  npm install -g @openai/codex@latest --no-fund --no-audit --loglevel=error
}

row_claude() {
  echo "== Claude Code (native installer; updates itself)"
  claude --version >/dev/null 2>&1 || curl -fsSL https://claude.ai/install.sh | bash
}

row_uv() {
  echo "== uv"
  uv --version >/dev/null 2>&1 || curl -LsSf https://astral.sh/uv/install.sh | sh
}

row_rust() {
  local tool
  echo "== Rust (rustup for this user; stable, rustfmt, clippy)"
  # rustup-init writes ~/.cargo/env once rustup and all its proxies are in place.
  if [ ! -x "$HOME/.cargo/bin/rustup" ] || [ ! -f "$HOME/.cargo/env" ]; then
    # The installer adds ". $HOME/.cargo/env" to the shell profile itself. It looks for a linker only to
    # warn that there is none, which on a new host can be so until the row apt has gcc.
    curl --proto '=https' --tlsv1.2 -sSf https://sh.rustup.rs \
      | sh -s -- -y --profile minimal --default-toolchain stable \
        --component rustfmt --component clippy
  fi

  parent_is_there
  export PATH="$HOME/.cargo/bin:$PATH"
  if little_room && they_run cargo rustc rustfmt cargo-clippy; then
    echo "Not updated: Rust, since less than $update_room_mib MiB is free. It runs as it is."
  else
    # On every run, so a host whose Rust was installed by hand ends with this one.
    rustup toolchain install stable --profile minimal --component rustfmt --component clippy
    rustup default stable
  fi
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
}

# Starts the rows it is given, prints each one's output as it ends, and exits 1 when one failed.
# It MUST be called as a plain command: errexit does not reach into the rows from a condition or an
# `||` list. The rows start and are waited for in one function, so a script that was cut on its way
# here starts none.
run_rows() {
  local row ended rc line at began=$SECONDS
  local failed=()
  rows_began=$began
  echo "== Side by side: $*. The output of each follows when it has ended."
  for row in "$@"; do
    "row_$row" </dev/null >"$rows/$row" 2>&1 &
    row_of[$!]=$row
  done
  while [ "${#row_of[@]}" -gt 0 ]; do
    rc=0
    ended=""
    wait -n -p ended "${!row_of[@]}" || rc=$?
    if [ -z "${ended:-}" ]; then
      echo "bootstrap.sh: The rows could not be waited for. The bootstrap stops here, and writes no marker." >&2
      exit 1
    fi
    row=${row_of[$ended]}
    unset "row_of[$ended]"
    if [ "$rc" -eq 0 ]; then
      echo "== Row $row: done after $((SECONDS - began)) s"
    else
      echo "== Row $row: failed with exit code $rc after $((SECONDS - began)) s"
      # The installer that failed is the row's last heading.
      at=""
      while IFS= read -r line; do
        if [[ $line == "== "* ]]; then at=${line#== }; fi
      done <"$rows/$row"
      failed+=("Row $row failed with exit code $rc, at \"$at\".")
    fi
    cat "$rows/$row"
  done
  echo "== All rows ended after $((SECONDS - began)) s"
  if [ "${#failed[@]}" -gt 0 ]; then
    for line in "${failed[@]}"; do
      echo "bootstrap.sh: $line The other rows were not stopped for it. The bootstrap stops here, and writes no marker." >&2
    done
    exit 1
  fi
}

# The lock is on the home folder itself, so it leaves no file. Each row has it too, by what it inherits.
exec 8<"$HOME"
if ! flock -w 600 8; then
  echo "bootstrap.sh: Another bootstrap of this user did not end within 10 minutes. This one stops here." >&2
  exit 1
fi
rows="$(mktemp -d)"

# fnm's installer needs unzip, which a new host gets from cloud-init's packages. Before the rows, so that
# only one of them uses apt.
if ! command -v unzip >/dev/null; then
  echo "== unzip (for fnm's installer)"
  apt_get update -qq
  apt_get install -y -qq unzip
fi

# ~/.bashrc and ~/.profile have one writer while the rows run, rustup's installer. This block is
# written before them, so it stays above rustup's line. uv's installer edits both files, and Claude
# Code's asks for an edit, only when ~/.local/bin is not on PATH, so it is put there first. When fnm's install then fails, an
# interactive shell says that fnm is not found, until the next run.
if ! grep -q 'fnm env' "$HOME/.bashrc"; then
  cat >> "$HOME/.bashrc" <<'EOF'

# fnm: switch Node to the project's .node-version on cd.
export PATH="$HOME/.local/share/fnm:$PATH"
eval "$(fnm env --use-on-cd --version-file-strategy=recursive --shell bash)"
EOF
fi
case ":$PATH:" in
  *":$HOME/.local/bin:"*) ;;
  *) export PATH="$PATH:$HOME/.local/bin" ;;
esac

run_rows apt node claude uv rust

# What a row put on its own PATH ended with it, and the steps below need it.
use_node
export PATH="$HOME/.cargo/bin:$PATH"

echo "== Clean caches"
npm cache clean --force >/dev/null 2>&1 || true
apt_get clean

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
