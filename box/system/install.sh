#!/bin/bash
# Installs the agentspace system files from the directory this script is in.
# Run as root; agentspace-operator sync copies the files up and runs it. Safe to run again: every
# sync runs it, on every host.
#
# With no argument, as sync runs it, every step runs. box/setup.sh runs it with one of three arguments,
# since a new host's swap file and the check of Codex's settings wait for its bootstrap (D244 B3; #0647):
#   --no-swap     Every step but the swap file's, and no line about it.
#   --swap-only   The swap file's step alone. It adds to the warnings file and does not empty it, and
#                 exits 0 whatever the step did.
#   --codex-only  The step for Codex's settings alone, in the same way: with Codex there, it judges them.
# Any other argument, or a second one, is a usage error: one line on stderr and exit 2, before anything
# is done.
#
# AGENTSPACE_ENVIRONMENT_FILE, AGENTSPACE_CLOUDWATCH_RECORD, AGENTSPACE_SWAP_ROOT and
# AGENTSPACE_INSTALL_ONLY are for box/tests alone (D63): a unit, script or file that sync installs
# or runs MUST NOT set any of them. AGENTSPACE_ENVIRONMENT_FILE names the file the PATH step edits
# in place of /etc/environment, its temporary file made beside it. AGENTSPACE_CLOUDWATCH_RECORD
# names the file the CloudWatch agent step records its applied config in, in place of
# /etc/agentspace/cloudwatch-agent.json. AGENTSPACE_SWAP_ROOT names a folder the swap step puts
# before each of its five paths, /swapfile, /proc/swaps, /etc/systemd/system/swapfile.swap,
# /etc/sysctl.d/60-agentspace-swap.conf (D127), and the bootstrap's marker,
# /var/lib/agentspace/bootstrapped (D132). AGENTSPACE_INSTALL_ONLY=environment runs the PATH
# step alone, its checks and its Installed: line included, and exits with its status;
# AGENTSPACE_INSTALL_ONLY=cloudwatch runs the CloudWatch agent step alone, its line or its warning
# included, and exits 0 whatever the step did (D121, C-FAIL); AGENTSPACE_INSTALL_ONLY=swap runs the
# swap step alone in the same way (D127). Each touches nothing else but the warnings file: no CA
# check, no other step's file. AGENTSPACE_INSTALL_WARNINGS, for box/tests alone too (D63), names
# the warnings file in place of /var/lib/agentspace/install-warnings (D138 S1). AGENTSPACE_ALIVE_ROOT,
# for box/tests alone too (D63), names a folder the proof-of-life step puts before its four paths,
# /usr/local/bin/agentspace-touch, /var/lib/agentspace/alive,
# /etc/systemd/system/agentspace-alive.service and /etc/ssh/sshrc (D153 F11, F12; D156 T9);
# AGENTSPACE_INSTALL_ONLY=ca runs the CA check alone, in this script's folder, prints nothing when the key is sound, and exits with its status (D181 H2);
# AGENTSPACE_INSTALL_ONLY=alive runs that step alone in the same way as swap. AGENTSPACE_SSHD_ROOT,
# for box/tests alone too (D63), names a folder the sshd step puts before each of its paths,
# /etc/ssh/agentspace_ca.pub, the two drop-ins in /etc/ssh/sshd_config.d, the kept set
# /var/lib/agentspace/sshd-previous, /usr/local/sbin/agentspace-sshd-restore and the running
# sshd's /proc/<pid>/cmdline (D181 H3 to H5, H7); AGENTSPACE_INSTALL_ONLY=sshd runs that step
# alone, its checks, the Instance Connect purge and its lines included, and exits with its status,
# reading the staged files beside this script and finding sshd, systemctl, dpkg-query and apt-get
# on PATH. AGENTSPACE_GH_ROOT, for box/tests alone too (D63), names a folder the wrappers' step puts
# before /usr/local/bin, where it installs /usr/local/bin/gh and /usr/local/bin/git (D181 G6);
# AGENTSPACE_INSTALL_ONLY=gh runs that step alone in the same way as swap.
# AGENTSPACE_FORWARDS_ROOT, for box/tests alone too (D63), names a folder the board ports' step puts
# before its two paths, /usr/local/sbin/agentspace-forwards and
# /etc/systemd/system/agentspace-forwards.service (D191 F1); AGENTSPACE_INSTALL_ONLY=forwards runs
# that step alone in the same way as swap, finding systemctl on PATH. AGENTSPACE_CODEX_ROOT, for
# box/tests alone too (D63), names a folder the step for Codex's settings puts before
# /usr/local/sbin/agentspace-codex-settings, and that program before each of its own paths (D197 S2);
# AGENTSPACE_INSTALL_ONLY=codex runs that step alone in the same way as swap.
# AGENTSPACE_INSTALL_ONLY=disk runs the step for a project's own disks alone in the same way (D209 X11),
# finding systemctl on PATH, and AGENTSPACE_DISK_ROOT, for box/tests alone too (D63), names a folder that
# step puts before its two paths, /usr/local/sbin/agentspace-disk and
# /etc/systemd/system/agentspace-disks.service.
# AGENTSPACE_JOURNAL_ROOT, for box/tests alone too (D63), names a folder the journal's step puts before
# its one path, /etc/systemd/journald.conf.d/60-agentspace-journal.conf (D209 X16);
# AGENTSPACE_INSTALL_ONLY=journal runs that step alone in the same way as swap, finding timeout,
# systemctl and journalctl on PATH.
# Unset or empty, the files are the host's own and every step runs, as on a host.
#
# A program that reads no stdin is given an empty one all the same, as every other is.
# shellcheck disable=SC2217
set -euo pipefail
run_mode=with-swap
if [ $# -gt 0 ]; then
  case "$#$1" in
    1--no-swap) run_mode=no-swap ;;
    1--swap-only) run_mode=swap-only ;;
    1--codex-only) run_mode=codex-only ;;
    *)
      echo "install.sh: Usage: install.sh, install.sh --no-swap, install.sh --swap-only or install.sh --codex-only" >&2
      exit 2
      ;;
  esac
fi
install_only=${AGENTSPACE_INSTALL_ONLY:-}
case $install_only in
  "" | environment | cloudwatch | swap | alive | ca | sshd | gh | forwards | codex | disk | journal) ;;
  *)
    echo "install.sh: AGENTSPACE_INSTALL_ONLY names no step it can run alone; the ones it takes are environment, cloudwatch, swap, alive, ca, sshd, gh, forwards, codex, disk and journal" >&2
    exit 1
    ;;
esac

# The warnings file (D138 S1, "Ruled a third time for #0350"): every warning this run prints is
# also appended to it, and box/setup.sh sends each to the laptop as a line of its own, since the
# laptop reads no child's stderr through a pipe.
# - It MUST be emptied as this run's first action, before any step and whatever
#   AGENTSPACE_INSTALL_ONLY says, so it holds this run's warnings alone: made empty, mode 0644 and
#   owned by the user this runs as (root on a host), its folder made when missing. The two exceptions
#   are --swap-only and --codex-only, which are the rest of a run and MUST leave what is in it.
# - A failure to empty it or to append to it MUST NOT print anything or change this script's exit
#   status: the warning itself still reaches stderr either way.
install_warnings=${AGENTSPACE_INSTALL_WARNINGS:-/var/lib/agentspace/install-warnings}
if [ "$run_mode" = with-swap ] || [ "$run_mode" = no-swap ]; then
  install -D -m 0644 /dev/null "$install_warnings" 2>/dev/null || true
fi

# Prints one warning line on stderr, byte for byte as given and with one line feed, then appends
# the same line and a line feed to the warnings file, that append's failure silenced.
warn() {
  echo "$1" >&2
  { printf '%s\n' "$1" >>"$install_warnings"; } 2>/dev/null || true
}

# Puts the file $2 in the place of $3 with the mode $1, whole: it is written beside $3, as $3.agentspace-new, brought to the
# disk and renamed over it. So on a full disk, or after a power cut, $3 is the old file or the new one, never a part of one.
# systemd and sshd read no file of that name. On a failure $3 is as it was, nothing is left beside it, the exit status is that
# of the program that failed, and put_failed names it.
# `sync -d` MUST NOT become a plain `sync <file>`: Ubuntu 26.04's writes out every disk of the host.
put_failed=""
put_file() {
  local new=$3.agentspace-new rc=0
  put_failed="install"
  # -T here and below: a folder of the same name is refused, never written into.
  install -D -T -m "$1" "$2" "$new" || rc=$?
  if [ "$rc" -eq 0 ]; then
    put_failed="sync"
    sync -d "$new" || rc=$?
  fi
  if [ "$rc" -eq 0 ]; then
    put_failed="mv"
    mv -fT "$new" "$3" || rc=$?
  fi
  if [ "$rc" -ne 0 ]; then rm -f "$new" || true; fi
  return "$rc"
}

# A service whose program ends at once is `active` right after its start, and `activating` about 60 ms later (seen on a
# host, 2026-12-29), and no property of systemd says it sooner. So a step that has started one asks for its look with
# look_later, and look_now, at the end of the run, waits until a second has gone since the last start and makes them all:
# the steps between cost that second nothing. Only a look says `Installed:`. The time is the host's uptime, which no change
# of its clock moves.
looks=()
looks_since=0
uptime_hundredths() {
  local up
  read -r up _ </proc/uptime
  printf '%d' "$((10#${up/./}))"
}
look_later() {
  looks+=("$1")
  looks_since=$(uptime_hundredths)
}
look_now() {
  local look rest
  if [ "${#looks[@]}" -eq 0 ]; then return 0; fi
  rest=$((100 - ($(uptime_hundredths) - looks_since)))
  if [ "$rest" -gt 0 ]; then sleep "$((rest / 100)).$(printf '%02d' "$((rest % 100))")"; fi
  for look in "${looks[@]}"; do "$look" || true; done
}

# The CloudWatch agent's pins (D120, D121): one version, and the SHA-256 of each architecture's
# .deb, read from Amazon's packages for that version, each verified against Amazon's signing key.
# Each is assigned once here and MUST NOT be changed by the script. They MUST move together, with
# install.ps1's and operator.md's table ("Which CloudWatch agent a host gets"), in one commit.
cloudwatch_version=1.300075.0b2061
cloudwatch_deb_version=1.300075.0b2061-1
cloudwatch_base=https://amazoncloudwatch-agent.s3.amazonaws.com
cloudwatch_sha256_arm64=05ab93819738c616baf7680693e56de0107225edb5371586b1b4d4d7042054db
cloudwatch_sha256_amd64=7b22430a255ebdeae68398f83b1e36d10194c5dc8824526c0d4f26ce3b6ea696

# The swap file's size in bytes (D127): 2 GiB, assigned once here and never changed by the script,
# and never derived from the host's memory, so a host resized at a turn's boundary keeps its file.
# It MUST move with operator.md's "What sync installs" in one commit.
swap_bytes=2147483648

# The folder this script and the files sync sends beside it are in, as an absolute path, read
# before any step changes the working directory.
script_dir=$(cd "$(dirname "$0")" && pwd)

# The temporary files this run makes, removed however it exits.
backup=""
env_tmp=""
cloudwatch_dir=""
cleanup() {
  if [ -n "$backup" ]; then rm -rf "$backup"; fi
  if [ -n "$env_tmp" ]; then rm -f "$env_tmp"; fi
  if [ -n "$cloudwatch_dir" ]; then rm -rf "$cloudwatch_dir"; fi
}
trap cleanup EXIT

# Put the login user's tool folders on the PATH of every session, a non-interactive ssh command
# included: it reads /etc/environment through PAM, while Ubuntu's ~/.bashrc returns early for it,
# before any PATH change there (D61, #0166).
# PAM does not expand variables there, so the folders are absolute. The PATH line's existing value
# is kept, and each folder is appended only if it is absent, in this order; only a file with no
# PATH line gets one, Ubuntu's default followed by the folders (architect, 2026-11-21, for
# v0.08-T01). Every other line is left as it was, and the file is replaced by a rename, so a
# reader never sees half of it. A second run finds nothing to add and leaves it untouched.
env_file=${AGENTSPACE_ENVIRONMENT_FILE:-/etc/environment}
# The messages name the file as operator.md gives them, whatever file the seam names.
env_name=/etc/environment
path_default=/usr/local/sbin:/usr/local/bin:/usr/sbin:/usr/bin:/sbin:/bin:/usr/games:/usr/local/games:/snap/bin
path_user=(/home/ubuntu/.cargo/bin /home/ubuntu/.local/bin /home/ubuntu/.local/share/fnm/aliases/default/bin)

# Prints a PATH line of /etc/environment with each of path_user's folders appended when absent.
# pam_env ends a value at its first "#", so the value is what comes before that and before the
# blanks ahead of it; the trailing text is put back after the value, its closing quote included.
# The line's prefix ("export " as pam_env allows), the value's quotes and a CR ending are kept as
# they were. Returns 1, printing nothing, for a line that does not set PATH, and 2, printing
# nothing, for one whose value is neither plain (no quote character in it) nor quoted whole (one
# matching pair of quotes around it and no other quote character).
path_tail_re='^([^#]*[^#[:space:]])?([[:space:]]*(#.*)?)$'
with_user_path() {
  local line=$1 cr="" prefix value tail q="" dir
  if [[ $line == *$'\r' ]]; then cr=$'\r'; line=${line%$'\r'}; fi
  [[ $line =~ ^([[:space:]]*(export[[:space:]]+)?PATH=)(.*)$ ]] || return 1
  prefix=${BASH_REMATCH[1]}
  value=${BASH_REMATCH[3]}
  [[ $value =~ $path_tail_re ]] || return 2
  value=${BASH_REMATCH[1]}
  tail=${BASH_REMATCH[2]}
  case $value in
    *[\"\']*)
      q=${value:0:1}
      case $q in \"|\') ;; *) return 2 ;; esac
      if [ "${#value}" -lt 2 ] || [ "${value: -1}" != "$q" ]; then return 2; fi
      value=${value:1:${#value}-2}
      case $value in *[\"\']*) return 2 ;; esac
      ;;
  esac
  for dir in "${path_user[@]}"; do
    case ":$value:" in
      *":$dir:"*) ;;
      *) value=${value:+$value:}$dir ;;
    esac
  done
  printf '%s%s%s%s%s%s' "$prefix" "$q" "$value" "$q" "$tail" "$cr"
}

# The PATH step: writes env_file, checks it, and prints its Installed: line, or exits 1. Its
# temporary file is made in env_file's own folder, so the rename never crosses file systems.
install_environment() {
  env_tmp=$(mktemp "$(dirname "$env_file")/.$(basename "$env_file").XXXXXX")
  path_lines=0
  line_no=0
  last_nl=$'\n'
  if [ -f "$env_file" ]; then
    while true; do
      if IFS= read -r line; then last_nl=$'\n'; elif [ -n "$line" ]; then last_nl=""; else break; fi
      line_no=$((line_no + 1))
      path_rc=0
      new=$(with_user_path "$line") || path_rc=$?
      if [ "$path_rc" -eq 0 ]; then
        line=$new
        path_lines=$((path_lines + 1))
      elif [ "$path_rc" -eq 2 ]; then
        echo "install.sh: line $line_no of $env_name sets PATH to a value that is neither plain nor quoted whole; the file is left as it was, so fix that line by hand and run agentspace-operator sync again" >&2
        exit 1
      fi
      printf '%s%s' "$line" "$last_nl"
      if [ -z "$last_nl" ]; then break; fi
    done < "$env_file" > "$env_tmp"
  fi
  if [ "$path_lines" -eq 0 ]; then
    # A last line with no line feed gets one, so the new line is a line of its own.
    if [ -z "$last_nl" ]; then printf '\n' >> "$env_tmp"; fi
    with_user_path "PATH=\"$path_default\"" >> "$env_tmp"
    printf '\n' >> "$env_tmp"
  fi
  if [ -f "$env_file" ] && cmp -s "$env_tmp" "$env_file"; then
    rm -f "$env_tmp"
    env_state="already there"
  else
    chmod 0644 "$env_tmp"
    # A host runs this as root, so the file is root-owned. Only a box test, through the seam
    # above, runs it as another user, and its throwaway file keeps that user as its owner.
    if [ "$EUID" -eq 0 ]; then chown root:root "$env_tmp"; fi
    mv -f "$env_tmp" "$env_file"
    env_state="added"
  fi
  env_tmp=""
  # Check it as the sshd settings are checked below: every PATH line now holds every folder in the
  # value pam_env reads, parsed as above, and none is neither plain nor quoted whole.
  path_lines=0
  while IFS= read -r line || [ -n "$line" ]; do
    path_rc=0
    new=$(with_user_path "$line") || path_rc=$?
    if [ "$path_rc" -eq 0 ]; then
      path_lines=$((path_lines + 1))
      if [ "$new" != "$line" ]; then path_lines=-1; break; fi
    elif [ "$path_rc" -eq 2 ]; then
      path_lines=-1
      break
    fi
  done < "$env_file"
  if [ "$path_lines" -lt 1 ]; then
    echo "install.sh: $env_name has no PATH line holding ${path_user[*]} after the install wrote it" >&2
    exit 1
  fi
  echo "Installed: $env_name's PATH holds the ubuntu user's tool folders ($env_state)"
}

# The CloudWatch agent step (D120, D121): the pinned agent installed, its config applied and its
# service enabled and running, so the host's memory, swap and root disk reach the CWAgent
# namespace every 60 seconds.
# - The state is three readings, in this order: dpkg-query's status and version of the package,
#   the record byte for byte the config file beside this script, and the unit enabled and active.
#   When all three hold, the step MUST start no download, no apt-get and no ctl, and writes nothing.
# - Another version, or none, is replaced: the host's architecture's .deb is fetched from the
#   version-pinned path, never latest, and its SHA-256 MUST be checked before anything installs; a
#   hash that differs is refused, and the download is removed (by cleanup) with nothing installed.
#   apt-get, not dpkg -i, installs it, waiting up to 300 seconds for a dpkg lock that cloud-init or
#   the patch run holds, and --allow-downgrades lets it replace a newer version too. The install
#   MUST NOT be killed: no timeout wraps apt-get or dpkg, since a killed dpkg leaves the package
#   database half-configured and breaks the patch run and every later apt (D121). It is bounded
#   only by that 300-second lock wait.
# - The config is applied by the agent's own ctl, whose -s enables and restarts the unit so the
#   agent survives a stop and start. The ctl MUST be limited by timeout -k 10 120 (D121, as
#   amended): one that outlasts 120 seconds is sent TERM, and one that ignores it is killed 10
#   seconds later, so the apply takes 130 seconds at most. Stopping it is safe because the record
#   is not written. The record MUST be written only after the ctl succeeds, so a failed or stopped
#   apply is retried by the next sync.
# - P4: a failure of this step MUST NOT fail sync or provisioning. It stops at its first failure
#   and prints one warning line on stderr, and nothing else of its own; install.sh's exit status
#   is what the other steps make it. So every command's status is tested here explicitly: the
#   step runs as a function in an || list, where set -e does not apply.
cloudwatch_record=${AGENTSPACE_CLOUDWATCH_RECORD:-/etc/agentspace/cloudwatch-agent.json}
# The messages name the record as operator.md gives it, whatever file the seam names.
cloudwatch_record_name=/etc/agentspace/cloudwatch-agent.json
cloudwatch_unit=amazon-cloudwatch-agent.service

cloudwatch_warn() {
  warn "install.sh: warning: the CloudWatch agent was not set up: $1; memory is not reported, the host is usable, and the next sync tries again"
}

# Prints dpkg-query's status and version of the package, tab-separated, or nothing when it has none.
cloudwatch_package() {
  dpkg-query -W -f '${Status}\t${Version}\n' amazon-cloudwatch-agent 2>/dev/null || true
}

# The step: prints its Installed: line and returns 0, or prints its warning and returns 1.
install_cloudwatch() {
  local config="$script_dir/cloudwatch-agent.json" tab=$'\t' pinned found state arch sha url deb
  local actual enabled active applied=no running=yes rc=0
  pinned="install ok installed${tab}$cloudwatch_deb_version"
  # The three readings, each taken every time, in this order.
  found=$(cloudwatch_package)
  if cmp -s "$cloudwatch_record" "$config"; then applied=yes; fi
  if ! systemctl is-enabled --quiet "$cloudwatch_unit" 2>/dev/null; then running=no; fi
  if ! systemctl is-active --quiet "$cloudwatch_unit" 2>/dev/null; then running=no; fi
  if [ "$found" = "$pinned" ]; then
    if [ "$applied" = yes ] && [ "$running" = yes ]; then
      echo "Installed: CloudWatch agent $cloudwatch_version sends memory and disk to CWAgent every 60 seconds (already there)"
      return 0
    fi
    state="config applied"
  else
    case $found in
      "install ok installed$tab"*) state="replaced ${found#*"$tab"}" ;;
      *) state="installed" ;;
    esac
    arch=$(dpkg --print-architecture 2>/dev/null) || arch=""
    case $arch in
      arm64) sha=$cloudwatch_sha256_arm64 ;;
      amd64) sha=$cloudwatch_sha256_amd64 ;;
      *)
        cloudwatch_warn "no pinned package for architecture $arch"
        return 1
        ;;
    esac
    url=$cloudwatch_base/ubuntu/$arch/$cloudwatch_version/amazon-cloudwatch-agent.deb
    cloudwatch_dir=$(mktemp -d 2>/dev/null) || rc=$?
    if [ "$rc" -ne 0 ]; then
      cloudwatch_dir=""
      cloudwatch_warn "$url could not be downloaded (mktemp exited $rc)"
      return 1
    fi
    deb=$cloudwatch_dir/amazon-cloudwatch-agent.deb
    curl -fsSL --proto =https --tlsv1.2 --connect-timeout 20 --max-time 600 -o "$deb" "$url" \
      </dev/null 2>/dev/null || rc=$?
    if [ "$rc" -ne 0 ]; then
      cloudwatch_warn "$url could not be downloaded (curl exited $rc)"
      return 1
    fi
    # The hash is checked before anything installs; nothing below runs on a mismatch.
    actual=$(sha256sum "$deb" 2>/dev/null) || actual=""
    actual=${actual%% *}
    if [ "$actual" != "$sha" ]; then
      cloudwatch_warn "amazon-cloudwatch-agent.deb from $url has SHA-256 $actual, not the pinned $sha; it was removed and nothing was installed"
      return 1
    fi
    DEBIAN_FRONTEND=noninteractive apt-get install -y -q --allow-downgrades \
      -o DPkg::Lock::Timeout=300 "$deb" </dev/null >/dev/null 2>&1 || rc=$?
    if [ "$rc" -ne 0 ]; then
      cloudwatch_warn "apt-get exited $rc installing amazon-cloudwatch-agent $cloudwatch_version"
      return 1
    fi
  fi
  timeout -k 10 120 amazon-cloudwatch-agent-ctl -a fetch-config -m ec2 -c "file:$config" -s \
    </dev/null >/dev/null 2>&1 || rc=$?
  case $rc in
    0) ;;
    124 | 137)
      cloudwatch_warn "amazon-cloudwatch-agent-ctl did not finish applying cloudwatch-agent.json within 120 seconds and was stopped"
      return 1
      ;;
    *)
      cloudwatch_warn "amazon-cloudwatch-agent-ctl exited $rc applying cloudwatch-agent.json"
      return 1
      ;;
  esac
  install -D -m 0644 "$config" "$cloudwatch_record" 2>/dev/null || rc=$?
  if [ "$rc" -ne 0 ]; then
    cloudwatch_warn "$cloudwatch_record_name could not be written (install exited $rc)"
    return 1
  fi
  cloudwatch_state=$state
  look_later cloudwatch_look
}

# The check after it, by look_now: the package as pinned, and the unit enabled and active.
cloudwatch_look() {
  local tab=$'\t' found enabled active
  found=$(cloudwatch_package)
  if [ "$found" != "install ok installed${tab}$cloudwatch_deb_version" ]; then
    found=${found/"$tab"/ }
    cloudwatch_warn "after the install, amazon-cloudwatch-agent is '${found:-not installed}' where 'install ok installed $cloudwatch_deb_version' was expected"
    return 1
  fi
  enabled=$(systemctl is-enabled "$cloudwatch_unit" 2>/dev/null) || true
  active=$(systemctl is-active "$cloudwatch_unit" 2>/dev/null) || true
  if [ "$enabled" != enabled ] || [ "$active" != active ]; then
    cloudwatch_warn "after the install, $cloudwatch_unit is '$enabled $active' where 'enabled active' was expected"
    return 1
  fi
  echo "Installed: CloudWatch agent $cloudwatch_version sends memory and disk to CWAgent every 60 seconds ($cloudwatch_state)"
}

# The step as install.sh runs it, on a host and under the seam alike: its failure is reported and
# MUST NOT change install.sh's exit status (P4).
cloudwatch_step() {
  install_cloudwatch || true
}

# The swap step (D127): a 2 GiB swap file at /swapfile, on now and at every boot through the
# systemd unit swapfile.swap, with vm.swappiness 10, so a short memory peak pages out rather than
# meeting the OOM killer.
# - The state is four readings, taken every time, in this order: /proc/swaps listing the path as a
#   file; the path a regular file and not a symlink, with its size and mode (and, when it is not
#   listed, its owner); the unit byte for byte the staged swapfile.swap and enabled; the sysctl
#   file byte for byte the staged 60-agentspace-swap.conf and vm.swappiness reading 10. When all
#   hold, the step MUST start nothing more and write nothing: no df, swapoff, rm, fallocate, chmod,
#   mkswap, swapon, install, daemon-reload, enable or sysctl -w.
# - The file is made only when the root filesystem stays at or under 80% used with it, counted
#   from df's used and available bytes, a listed file being replaced counted as freed. A listed
#   file of another size is turned off and removed first. An unlisted file is not swap: it is
#   removed before df is read, but only when root owns it; any other is left with a warning.
#   Another swap area is never touched.
# - The file MUST NOT be made or replaced before the host's toolchain bootstrap has finished (D132):
#   with no regular file at /var/lib/agentspace/bootstrapped, which box/bootstrap.sh writes as its
#   last act, a making or replacing stops before its first command (the unlisted file's rm, df,
#   swapoff, fallocate and every write), with one warning. The readings, the refusals of a path that
#   is not a regular file or is another user's, "already there" and "settings applied" come before
#   that check and need no marker. The set-up's step `swap`, after its bootstrap, makes the file.
# - fallocate, mkswap and swapoff MUST be limited by timeout -k 10 60; swapon is not. A file that
#   fallocate, chmod, mkswap or swapon failed on is removed, so nothing half-made is left, and the
#   unit is written and enabled only after swapon succeeds.
# - P4, as the CloudWatch agent's step: a failure MUST NOT fail sync or provisioning. The step stops
#   at its first failure and prints one warning line on stderr, and nothing else of its own. Every
#   command's status is tested here explicitly, since the step runs in an || list.
swap_root=${AGENTSPACE_SWAP_ROOT:-}
swap_file=$swap_root/swapfile
swap_proc=$swap_root/proc/swaps
swap_unit_file=$swap_root/etc/systemd/system/swapfile.swap
swap_conf_file=$swap_root/etc/sysctl.d/60-agentspace-swap.conf
swap_marker=$swap_root/var/lib/agentspace/bootstrapped
# The messages name each path as operator.md gives it, whatever folder the seam names.
swap_file_name=/swapfile
swap_unit_file_name=/etc/systemd/system/swapfile.swap
swap_conf_file_name=/etc/sysctl.d/60-agentspace-swap.conf
swap_marker_name=/var/lib/agentspace/bootstrapped
swap_unit=swapfile.swap

swap_warn() {
  warn "install.sh: warning: the swap file is not as pinned: $1; the host is usable, and the next sync tries again"
}

# Sets swap_listed to yes when /proc/swaps has a line whose first field is the path and whose
# second is file, and to no otherwise; returns 1 when /proc/swaps cannot be read.
swap_read_listed() {
  local swaps line field type
  swap_listed=no
  if [ ! -f "$swap_proc" ]; then return 1; fi
  { swaps=$(<"$swap_proc"); } 2>/dev/null || return 1
  while IFS= read -r line; do
    field=""
    type=""
    read -r field type _ <<<"$line" || true
    if [ "$field" = "$swap_file" ] && [ "$type" = file ]; then swap_listed=yes; fi
  done <<<"$swaps"
  return 0
}

# The reason for a bounded program's failure: timeout's 124 and 137 are its limit's.
swap_bounded_reason() {
  case $2 in
    124 | 137) echo "$1 did not finish within 60 seconds and was stopped $3" ;;
    *) echo "$1 exited $2 $3" ;;
  esac
}

# Removes what a failed making left at the path, reporting nothing.
swap_discard() {
  rm -f -- "$swap_file" </dev/null >/dev/null 2>&1 || true
}

# The step: prints its Installed: line and returns 0, or prints its warning and returns 1.
install_swap() {
  local staged_unit="$script_dir/swapfile.swap" staged_conf="$script_dir/60-agentspace-swap.conf"
  local present=no size="" mode="" owner="" unit_same=no unit_enabled=no conf_same=no swappiness
  local listed state credit=0 df_out df_line used avail total need percent enabled rc=0
  # The four readings, each taken every time, in this order.
  if ! swap_read_listed; then
    swap_warn "/proc/swaps could not be read"
    return 1
  fi
  listed=$swap_listed
  if [ -L "$swap_file" ]; then
    present=other
  elif [ -f "$swap_file" ]; then
    present=yes
    size=$(stat -c '%s %a' -- "$swap_file" 2>/dev/null) || rc=$?
    if [ "$rc" -ne 0 ]; then
      swap_warn "stat exited $rc reading $swap_file_name"
      return 1
    fi
    mode=${size#* }
    size=${size%% *}
    if [ "$listed" = no ]; then
      owner=$(stat -c '%u' -- "$swap_file" 2>/dev/null) || rc=$?
      if [ "$rc" -ne 0 ]; then
        swap_warn "stat exited $rc reading $swap_file_name"
        return 1
      fi
    fi
  elif [ -e "$swap_file" ]; then
    present=other
  fi
  if cmp -s "$staged_unit" "$swap_unit_file"; then unit_same=yes; fi
  if systemctl is-enabled --quiet "$swap_unit" </dev/null >/dev/null 2>&1; then unit_enabled=yes; fi
  if cmp -s "$staged_conf" "$swap_conf_file"; then conf_same=yes; fi
  swappiness=$(sysctl -n vm.swappiness </dev/null 2>/dev/null) || swappiness=""

  if [ "$present" = other ]; then
    swap_warn "$swap_file_name is not a regular file, so it was left as it is"
    return 1
  fi
  if [ "$present" = yes ] && [ "$listed" = no ] && [ "$owner" != 0 ]; then
    swap_warn "$swap_file_name is owned by user $owner, not root, and is not on as swap, so it was left as it is"
    return 1
  fi
  if [ "$listed" = yes ] && [ "$present" = yes ] && [ "$size" = "$swap_bytes" ]; then
    if [ "$mode" = 600 ] && [ "$unit_same" = yes ] && [ "$unit_enabled" = yes ] \
      && [ "$conf_same" = yes ] && [ "$swappiness" = 10 ]; then
      echo "Installed: a 2 GiB swap file at $swap_file_name, on at every boot, swappiness 10 (already there)"
      return 0
    fi
    state="settings applied"
    if [ "$mode" != 600 ]; then
      chmod 0600 "$swap_file" </dev/null >/dev/null 2>&1 || rc=$?
      if [ "$rc" -ne 0 ]; then
        swap_warn "chmod exited $rc on $swap_file_name"
        return 1
      fi
    fi
  else
    # D132: nothing is made or replaced before the toolchain bootstrap has finished.
    if [ ! -f "$swap_marker" ]; then
      swap_warn "the toolchain bootstrap has not finished on this host (no $swap_marker_name), so nothing was made"
      return 1
    fi
    if [ "$listed" = yes ] && [ "$present" = yes ]; then
      state=replaced
      credit=$size
    else
      state=made
      # A file that is not on is not swap: it is removed before df is read.
      if [ "$present" = yes ]; then
        rm -f -- "$swap_file" </dev/null >/dev/null 2>&1 || rc=$?
        if [ "$rc" -ne 0 ]; then
          swap_warn "rm exited $rc removing $swap_file_name"
          return 1
        fi
      fi
    fi
    # The small-root-disk rule: made only when the root filesystem stays at or under 80% used.
    df_out=$(df -B1 --output=used,avail / </dev/null 2>/dev/null) || rc=$?
    if [ "$rc" -ne 0 ]; then
      swap_warn "the root filesystem's use could not be read (df exited $rc)"
      return 1
    fi
    df_line=${df_out##*$'\n'}
    total=0
    if [[ $df_line =~ ^[[:space:]]*([0-9]{1,15})[[:space:]]+([0-9]{1,15})[[:space:]]*$ ]]; then
      used=$((10#${BASH_REMATCH[1]}))
      avail=$((10#${BASH_REMATCH[2]}))
      total=$((used + avail))
    fi
    if [ "$total" -le 0 ]; then
      swap_warn "df printed '$df_line' where the root filesystem's used and available bytes were expected"
      return 1
    fi
    need=$((used - credit + swap_bytes))
    if [ "$swap_bytes" -gt "$credit" ] && [ $((need * 100)) -gt $((80 * total)) ]; then
      percent=$(((need * 100 + total - 1) / total))
      swap_warn "the root filesystem would be ${percent}% used with the swap file, past the 80% grow line, so nothing was made; grow the root volume and sync again"
      return 1
    fi
    if [ "$state" = replaced ]; then
      timeout -k 10 60 swapoff "$swap_file" </dev/null >/dev/null 2>&1 || rc=$?
      if [ "$rc" -ne 0 ]; then
        # shellcheck disable=SC2312  # swap_bounded_reason only prints.
        swap_warn "$(swap_bounded_reason swapoff "$rc" "turning off $swap_file_name to replace it; it is left on")"
        return 1
      fi
      rm -f -- "$swap_file" </dev/null >/dev/null 2>&1 || rc=$?
      if [ "$rc" -ne 0 ]; then
        swap_warn "rm exited $rc removing $swap_file_name"
        return 1
      fi
    fi
    # The making, each failure removing what it made; swapon last, so nothing half-made is on.
    timeout -k 10 60 fallocate -l "$swap_bytes" "$swap_file" </dev/null >/dev/null 2>&1 || rc=$?
    if [ "$rc" -ne 0 ]; then
      swap_discard
      # shellcheck disable=SC2312  # swap_bounded_reason only prints.
      swap_warn "$(swap_bounded_reason fallocate "$rc" "making $swap_file_name")"
      return 1
    fi
    chmod 0600 "$swap_file" </dev/null >/dev/null 2>&1 || rc=$?
    if [ "$rc" -ne 0 ]; then
      swap_discard
      swap_warn "chmod exited $rc on $swap_file_name"
      return 1
    fi
    timeout -k 10 60 mkswap "$swap_file" </dev/null >/dev/null 2>&1 || rc=$?
    if [ "$rc" -ne 0 ]; then
      swap_discard
      # shellcheck disable=SC2312  # swap_bounded_reason only prints.
      swap_warn "$(swap_bounded_reason mkswap "$rc" "on $swap_file_name")"
      return 1
    fi
    swapon "$swap_file" </dev/null >/dev/null 2>&1 || rc=$?
    if [ "$rc" -ne 0 ]; then
      swap_discard
      swap_warn "swapon exited $rc on $swap_file_name"
      return 1
    fi
  fi
  # The unit, then the sysctl file and the running value, each only when it is not as shipped.
  if [ "$unit_same" = no ]; then
    put_file 0644 "$staged_unit" "$swap_unit_file" </dev/null >/dev/null 2>&1 || rc=$?
    if [ "$rc" -ne 0 ]; then
      swap_warn "$swap_unit_file_name could not be written ($put_failed exited $rc); swap is on until the next boot"
      return 1
    fi
    systemctl daemon-reload </dev/null >/dev/null 2>&1 || rc=$?
    if [ "$rc" -ne 0 ]; then
      swap_warn "systemctl daemon-reload exited $rc"
      return 1
    fi
  fi
  if [ "$unit_enabled" = no ]; then
    systemctl enable --quiet "$swap_unit" </dev/null >/dev/null 2>&1 || rc=$?
    if [ "$rc" -ne 0 ]; then
      swap_warn "systemctl enable $swap_unit exited $rc; swap is on until the next boot"
      return 1
    fi
  fi
  if [ "$conf_same" = no ]; then
    install -m 0644 "$staged_conf" "$swap_conf_file" </dev/null >/dev/null 2>&1 || rc=$?
    if [ "$rc" -ne 0 ]; then
      swap_warn "$swap_conf_file_name could not be written (install exited $rc)"
      return 1
    fi
  fi
  if [ "$swappiness" != 10 ]; then
    sysctl -q -w vm.swappiness=10 </dev/null >/dev/null 2>&1 || rc=$?
    if [ "$rc" -ne 0 ]; then
      swap_warn "sysctl exited $rc setting vm.swappiness to 10"
      return 1
    fi
  fi
  # The checks after it: the file listed at its size and mode, the unit enabled, swappiness 10.
  if ! swap_read_listed; then
    swap_warn "/proc/swaps could not be read"
    return 1
  fi
  size=missing
  if [ -f "$swap_file" ] && [ ! -L "$swap_file" ]; then
    size=$(stat -c '%s %a' -- "$swap_file" 2>/dev/null) || size=missing
  fi
  if [ "$swap_listed" = yes ]; then listed=listed; else listed="not listed"; fi
  if [ "$size $listed" != "$swap_bytes 600 listed" ]; then
    swap_warn "after the step, $swap_file_name is '$size $listed' where '$swap_bytes 600 listed' was expected"
    return 1
  fi
  enabled=$(systemctl is-enabled "$swap_unit" </dev/null 2>/dev/null) || true
  if [ "$enabled" != enabled ]; then
    swap_warn "after the step, $swap_unit is '$enabled' where 'enabled' was expected"
    return 1
  fi
  swappiness=$(sysctl -n vm.swappiness </dev/null 2>/dev/null) || swappiness=""
  if [ "$swappiness" != 10 ]; then
    swap_warn "after the step, vm.swappiness is '$swappiness' where '10' was expected"
    return 1
  fi
  echo "Installed: a 2 GiB swap file at $swap_file_name, on at every boot, swappiness 10 ($state)"
}

# The step as install.sh runs it, on a host and under the seam alike: its failure is reported and
# MUST NOT change install.sh's exit status (P4).
swap_step() { install_swap || true; }

# The proof-of-life step (D153 F11, F12; D156 T9, T11): agentspace-touch, the proof file, the boot
# stamp and the per-connection stamp.
# - agentspace-touch is installed at /usr/local/bin/agentspace-touch, mode 0755.
# - The proof file, /var/lib/agentspace/alive, is made when missing, empty and mode 0666 in the root-owned
#   folder /var/lib/agentspace (mode 0755), so any user can set its time to now and none can replace it.
#   A file already there keeps its time and its content; only its mode is put right.
# - agentspace-alive.service, a oneshot unit, is installed and enabled, so that every boot stamps the
#   file (T9). The unit is written, and daemon-reload run, only when it is not as shipped.
# - /etc/ssh/sshrc is agentspace's own sshrc, which stamps the file for every SSH connection and skips
#   the stamp when the session carries AGENTSPACE_NO_PROOF=1 (T9, T11). A file already there that holds
#   the marker line is agentspace's, and is replaced when it differs. A file with no marker is
#   someone else's and MUST NOT be overwritten: it is left as it is, with one warning, and the
#   boot stamp and agentspace-touch still work. Nothing here reads or writes ~/.ssh/rc.
# - As the swap and CloudWatch steps (P4): a failure MUST NOT fail sync or provisioning. The step
#   stops at its first failure and prints one warning line on stderr, and nothing else of its own.
alive_root=${AGENTSPACE_ALIVE_ROOT:-}
alive_bin=$alive_root/usr/local/bin/agentspace-touch
alive_dir=$alive_root/var/lib/agentspace
alive_file=$alive_dir/alive
alive_unit_file=$alive_root/etc/systemd/system/agentspace-alive.service
alive_sshrc=$alive_root/etc/ssh/sshrc
# The messages name each path as operator.md gives it, whatever folder the seam names.
alive_sshrc_name=/etc/ssh/sshrc
alive_unit=agentspace-alive.service
alive_marker=agentspace-sshrc-marker

alive_warn() {
  warn "install.sh: warning: proof of life is not as pinned: $1; the host is usable, and the next sync tries again"
}

install_alive() {
  local staged_touch="$script_dir/agentspace-touch" staged_unit="$script_dir/agentspace-alive.service"
  local staged_sshrc="$script_dir/sshrc" mode rc=0 enabled ssh_state
  mode=$(stat -c '%a' -- "$alive_bin" 2>/dev/null) || mode=""
  if [ "$mode" != 755 ] || ! cmp -s "$staged_touch" "$alive_bin"; then
    put_file 0755 "$staged_touch" "$alive_bin" </dev/null >/dev/null 2>&1 || rc=$?
    if [ "$rc" -ne 0 ]; then
      alive_warn "agentspace-touch could not be installed ($put_failed exited $rc)"
      return 1
    fi
  fi
  install -d -m 0755 "$alive_dir" </dev/null >/dev/null 2>&1 || rc=$?
  if [ "$rc" -ne 0 ]; then
    alive_warn "/var/lib/agentspace could not be made (install exited $rc)"
    return 1
  fi
  if [ ! -e "$alive_file" ]; then
    install -m 0666 /dev/null "$alive_file" </dev/null >/dev/null 2>&1 || rc=$?
    if [ "$rc" -ne 0 ]; then
      alive_warn "/var/lib/agentspace/alive could not be made (install exited $rc)"
      return 1
    fi
  fi
  mode=$(stat -c '%a' -- "$alive_file" 2>/dev/null) || mode=""
  if [ "$mode" != 666 ]; then
    chmod 0666 -- "$alive_file" >/dev/null 2>&1 || rc=$?
    if [ "$rc" -ne 0 ]; then
      alive_warn "chmod exited $rc on /var/lib/agentspace/alive"
      return 1
    fi
  fi
  if ! cmp -s "$staged_unit" "$alive_unit_file"; then
    put_file 0644 "$staged_unit" "$alive_unit_file" </dev/null >/dev/null 2>&1 || rc=$?
    if [ "$rc" -ne 0 ]; then
      alive_warn "/etc/systemd/system/agentspace-alive.service could not be written ($put_failed exited $rc)"
      return 1
    fi
    systemctl daemon-reload </dev/null >/dev/null 2>&1 || rc=$?
    if [ "$rc" -ne 0 ]; then
      alive_warn "systemctl daemon-reload exited $rc"
      return 1
    fi
  fi
  if ! systemctl is-enabled --quiet "$alive_unit" </dev/null >/dev/null 2>&1; then
    systemctl enable --quiet "$alive_unit" </dev/null >/dev/null 2>&1 || rc=$?
    if [ "$rc" -ne 0 ]; then
      alive_warn "systemctl enable $alive_unit exited $rc"
      return 1
    fi
  fi
  enabled=$(systemctl is-enabled "$alive_unit" </dev/null 2>/dev/null) || true
  if [ "$enabled" != enabled ]; then
    alive_warn "after the step, $alive_unit is '$enabled' where 'enabled' was expected"
    return 1
  fi
  # The per-connection stamp. A symlink or a non-file at the path is not agentspace's.
  if [ ! -e "$alive_sshrc" ] && [ ! -L "$alive_sshrc" ]; then
    ssh_state=installed
  elif [ -f "$alive_sshrc" ] && [ ! -L "$alive_sshrc" ] && cmp -s "$staged_sshrc" "$alive_sshrc"; then
    ssh_state="already there"
  elif [ -f "$alive_sshrc" ] && [ ! -L "$alive_sshrc" ] && grep -q "$alive_marker" "$alive_sshrc" 2>/dev/null; then
    ssh_state=replaced
  else
    ssh_state=foreign
  fi
  case $ssh_state in
    installed | replaced)
      put_file 0644 "$staged_sshrc" "$alive_sshrc" </dev/null >/dev/null 2>&1 || rc=$?
      if [ "$rc" -ne 0 ]; then
        alive_warn "$alive_sshrc_name could not be written ($put_failed exited $rc)"
        return 1
      fi
      ;;
    foreign)
      alive_warn "$alive_sshrc_name is not agentspace's, so it was left as it is and SSH connections do not stamp the proof file; the boot stamp and agentspace-touch still do"
      ;;
  esac
  if [ "$ssh_state" = foreign ]; then
    echo "Installed: proof of life, agentspace-touch and the proof file (mode 0666), stamped at boot ($enabled) but not by SSH connections (another sshrc is there)"
  else
    echo "Installed: proof of life, agentspace-touch and the proof file (mode 0666), stamped at boot ($enabled) and by every SSH connection ($ssh_state)"
  fi
}

# The step as install.sh runs it, on a host and under the seam alike: its failure is reported and
# MUST NOT change install.sh's exit status (P4).
alive_step() { install_alive || true; }

# The CA check (D181 H2): agentspace_ca.pub, in the folder this script is in, MUST be the CA's key
# alone, since sshd trusts every key in the file it is given. It is accepted only when its bytes
# are exactly one line and one line feed, with no carriage return and nothing after the line feed;
# the line is `ssh-ed25519`, one space and the key's base64, with no comment; and `ssh-keygen -l`
# reads the file and prints one line. A missing or empty file keeps its own message. Every other
# file is refused, with a message that never shows the file's content, and exits 1. It reads the
# file with bash and `ssh-keygen -l` alone, and writes nothing.
ca_check_step() {
  local refusal="install.sh: agentspace_ca.pub is not one ssh-ed25519 key on one line; run agentspace-operator sync, which sends the CA's key alone"
  # sync sends the CA's public key beside these files; it is never in the repo (decision D17).
  if [ ! -s agentspace_ca.pub ]; then
    echo "install.sh: agentspace_ca.pub is missing; run agentspace-operator sync, which sends it" >&2
    exit 1
  fi
  local LC_ALL=C line='' size='' out=''
  if [ ! -f agentspace_ca.pub ]; then
    echo "$refusal" >&2
    exit 1
  fi
  # The first line, up to its line feed, and the file's length: the length is the line's and one
  # line feed exactly only when there is no other line feed, no line without one, and no more.
  IFS= read -r line <agentspace_ca.pub 2>/dev/null || true
  size=$(wc -c <agentspace_ca.pub)
  if [ "$((size))" -ne "$((${#line} + 1))" ] || ! [[ $line =~ ^ssh-ed25519\ [A-Za-z0-9+/]+={0,2}$ ]]; then
    echo "$refusal" >&2
    exit 1
  fi
  if ! out=$(ssh-keygen -l -f agentspace_ca.pub 2>/dev/null) || [ -z "$out" ]; then
    echo "$refusal" >&2
    exit 1
  fi
  case $out in
    *$'\n'*)
      echo "$refusal" >&2
      exit 1
      ;;
  esac
}

# The sshd step (D7, D12, D14; D181 H3 to H5, H7). Its failures are fatal (exit 1), apart from the
# Instance Connect purge's, which is a warning (H4). In this order:
# a. agentspace-sshd-restore is installed first, so the way back in is there before any change.
# b. Trust the agentspace SSH CA, close root login (D7), let only ubuntu log in (H3), keep refused
#    logins from locking everyone out (E3.01) and a dead client's session from holding the board's
#    forwards (0.02.T1.1): one transaction for the CA key and both drop-ins. The new files stay only
#    if sshd -t accepts them; otherwise every file this run changed is put back, so a later restart
#    or reboot never meets a bad config. Other drop-ins in sshd_config.d are left alone.
# c. The kept set (H7): once sshd -t has passed, and only when this run changed one of the three
#    files, the files it replaced, and an `absent` file naming each that was missing, are kept in
#    /var/lib/agentspace/sshd-previous, made beside and renamed into place, the old set renamed
#    aside first, so it never mixes two runs. A run that changed nothing leaves it, so a second
#    sync of a bad set never overwrites the good set the first one kept.
# d. ssh.service is reloaded.
# e. The effective settings for a login as ubuntu from 127.0.0.1, so a Match block is seen (H5).
#    A failed check, or an sshd -T -C that exits non-zero, when this run wrote the kept set, puts it
#    back with agentspace-sshd-restore before its exit 1 (the architect's ruling 3), since the reload
#    has already applied the files; a run that changed no sshd file puts nothing back.
# f. EC2 Instance Connect is purged when it is installed (H4); its failure is one warning.
# g. ssh.service's ExecStart and the running listener carry -D and nothing sshd -T cannot see (H5).
#    Their failure restores nothing. While a purge that warned leaves EC2 Instance Connect's own
#    form in place, that form passes, and the closing line says so.
sshd_root=${AGENTSPACE_SSHD_ROOT:-}
ca_pub=$sshd_root/etc/ssh/agentspace_ca.pub
ca_dropin=$sshd_root/etc/ssh/sshd_config.d/50-agentspace-ca.conf
logins_dropin=$sshd_root/etc/ssh/sshd_config.d/51-agentspace-logins.conf
sshd_kept=$sshd_root/var/lib/agentspace/sshd-previous
sshd_restore=$sshd_root/usr/local/sbin/agentspace-sshd-restore
# The messages and the checks name each path as on a host, whatever folder the seam names.
ca_pub_name=/etc/ssh/agentspace_ca.pub
sshd_settings_for=user=ubuntu,host=localhost,addr=127.0.0.1
# The literal text systemctl shows, $SSHD_OPTS unexpanded.
# shellcheck disable=SC2016
sshd_argv='/usr/sbin/sshd -D $SSHD_OPTS'
sshd_listener='/usr/sbin/sshd -D'
# EC2 Instance Connect's own form, accepted only when its purge failed this run.
eic_opts='-o AuthorizedKeysCommand /usr/share/ec2-instance-connect/eic_run_authorized_keys %u %f -o AuthorizedKeysCommandUser ec2-instance-connect'

# Replaces the kept set whole with the files saved in $backup, and an `absent` file naming each of
# the three that was missing.
sshd_keep() {
  local f name
  rm -rf "$sshd_kept.new"
  mkdir -p "$(dirname "$sshd_kept")"
  install -d -m 0700 "$sshd_kept.new"
  : >"$sshd_kept.new/absent"
  for f in "$ca_pub" "$ca_dropin" "$logins_dropin"; do
    name=$(basename "$f")
    if [ -e "$backup/$name" ]; then
      cp -p "$backup/$name" "$sshd_kept.new/"
    else
      printf '%s\n' "$name" >>"$sshd_kept.new/absent"
    fi
  done
  # The old set is renamed aside whole before the new one is renamed in, and removed only after, so
  # sshd-previous is at every moment the old set whole, the new one whole or, after a crash between
  # the renames, not there; a half-removed folder is only ever sshd-previous.old, which the restore
  # never reads and the next keep removes.
  rm -rf "$sshd_kept.old"
  if [ -e "$sshd_kept" ]; then mv "$sshd_kept" "$sshd_kept.old"; fi
  mv "$sshd_kept.new" "$sshd_kept"
  rm -rf "$sshd_kept.old"
}

# e's failures (D181 H3, H5; the architect's ruling 3): the check's message, then, when this run
# wrote the kept set (`kept now`: its own files are the change), the restore program's own put back,
# sshd -t and reload-or-restart, its stdout sent to stderr, and one line saying what it did; then
# exit 1. A run that changed no sshd file (`kept earlier`) puts nothing back: a check broken by
# something else, such as a foreign drop-in or Match block, would otherwise put back an older set
# and could undo a CA rotation (D17). The step does not repeat the restore's logic: it runs the
# program it installed in a, under the seam with the same AGENTSPACE_SSHD_ROOT. It reads
# install_sshd's kept_state, which bash's dynamic scope shows it.
sshd_check_failed() {
  local rc=0
  echo "$1" >&2
  if [ "$kept_state" = "kept now" ]; then
    "$sshd_restore" >&2 || rc=$?
    if [ "$rc" -eq 0 ]; then
      echo "install.sh: put back the sshd files kept in /var/lib/agentspace/sshd-previous and reloaded ssh.service" >&2
    else
      echo "install.sh: agentspace-sshd-restore exited $rc; its own line above says which sshd files are in place" >&2
    fi
  elif [ "$kept_state" = "kept earlier" ]; then
    echo "install.sh: this run changed no sshd file, so nothing was put back" >&2
  else
    echo "install.sh: no sshd files are kept, so nothing was put back" >&2
  fi
  exit 1
}

# shellcheck disable=SC2312  # Its one such line only puts the CA's fingerprint into a message, and a comment there makes a plant stale.
install_sshd() {
  local f name changed=no kept_state settings effective rc=0 eic eic_warned=no
  local exec_start argv entries main_pid listener parsed eic_form=no
  # The staged files are read from this script's folder, under the seam as on a host.
  cd "$script_dir"
  install -D -m 0755 agentspace-sshd-restore "$sshd_restore"
  backup=$(mktemp -d)
  for f in "$ca_pub" "$ca_dropin" "$logins_dropin"; do
    if [ -e "$f" ]; then cp -p "$f" "$backup/"; fi
  done
  install -m 0644 agentspace_ca.pub          "$ca_pub"
  install -m 0644 50-agentspace-ca.conf      "$ca_dropin"
  install -m 0644 51-agentspace-logins.conf  "$logins_dropin"
  if ! sshd -t; then
    for f in "$ca_pub" "$ca_dropin" "$logins_dropin"; do
      if [ -e "$backup/$(basename "$f")" ]; then cp -p "$backup/$(basename "$f")" "$f"; else rm -f "$f"; fi
    done
    echo "install.sh: sshd -t rejected the new SSH config; put the old files back and did not reload ssh.service" >&2
    exit 1
  fi
  for f in "$ca_pub" "$ca_dropin" "$logins_dropin"; do
    name=$(basename "$f")
    if [ ! -e "$backup/$name" ] || ! cmp -s "$backup/$name" "$f"; then changed=yes; fi
  done
  if [ "$changed" = yes ]; then
    sshd_keep
    kept_state="kept now"
  elif [ -f "$sshd_kept/absent" ]; then
    kept_state="kept earlier"
  else
    kept_state="none kept yet"
  fi
  systemctl reload ssh.service
  # A failing sshd -T -C goes through the same failure path, which set -e alone would skip; $? is
  # the substitution's exit status, read before sshd_check_failed runs.
  settings=$(sshd -T -C "$sshd_settings_for") || sshd_check_failed "install.sh: sshd -T -C exited $?; sshd's effective settings could not be read"
  effective=$(grep -Ei '^(trustedusercakeys|permitrootlogin) ' <<<"$settings" | sort | tr '\n' ' ') || true
  if [ "$effective" != "permitrootlogin no trustedusercakeys $ca_pub_name " ]; then
    sshd_check_failed "install.sh: sshd reports '$effective'; another setting overrides 50-agentspace-ca.conf"
  fi
  effective=$(grep -Ei '^(clientalivecountmax|clientaliveinterval|logingracetime|persourcepenaltyexemptlist) ' <<<"$settings" | sort | tr '\n' ' ') || true
  if [ "$effective" != "clientalivecountmax 5 clientaliveinterval 15 logingracetime 30 persourcepenaltyexemptlist 127.0.0.1 " ]; then
    sshd_check_failed "install.sh: sshd reports '$effective'; another setting overrides 51-agentspace-logins.conf"
  fi
  # AcceptEnv accumulates across the files sshd reads, so it is checked on its own: sshd -T lists one
  # acceptenv line for each name, and AGENTSPACE_NO_PROOF MUST be among them (D156 T11).
  if ! grep -Eiq '^acceptenv agentspace_no_proof$' <<<"$settings"; then
    sshd_check_failed "install.sh: sshd does not list AcceptEnv AGENTSPACE_NO_PROOF; another setting overrides 51-agentspace-logins.conf"
  fi
  # sshd -T lists one allowusers line for each user, so exactly one, ubuntu, MUST be listed (H3).
  effective=$(grep -Ei '^allowusers ' <<<"$settings" | sort | tr '\n' ' ') || true
  if [ "$effective" != "allowusers ubuntu " ]; then
    sshd_check_failed "install.sh: sshd reports '$effective'; another setting overrides 51-agentspace-logins.conf"
  fi
  echo "Installed: SSH trusts the agentspace CA ($(ssh-keygen -l -f "$ca_pub" | cut -d' ' -f2)), root login closed"
  echo "Installed: 127.0.0.1 exempt from sshd penalties, login grace time 30 seconds"
  echo "Installed: a session whose client has gone is dropped about 90 seconds after it goes quiet (probe every 15 seconds, 5 unanswered)"
  echo "Installed: sshd accepts AGENTSPACE_NO_PROOF from a client, which keeps a session from stamping the proof of life"
  echo "Installed: only ubuntu may log in over SSH (AllowUsers ubuntu)"
  echo "Installed: agentspace-sshd-restore, with the sshd files from before the last change kept in /var/lib/agentspace/sshd-previous ($kept_state)"

  # f. EC2 Instance Connect (H4), after the sshd checks have passed. Its package's own postrm
  # restarts ssh.service, since its ExecStart drop-in goes with it.
  eic=$(dpkg-query -W -f '${Status}\n' ec2-instance-connect 2>/dev/null) || eic=""
  case $eic in
    "" | *not-installed)
      echo "Installed: EC2 Instance Connect is not on this host (already gone)"
      ;;
    *)
      DEBIAN_FRONTEND=noninteractive apt-get purge -y -q -o DPkg::Lock::Timeout=300 \
        ec2-instance-connect </dev/null >/dev/null 2>&1 || rc=$?
      if [ "$rc" -eq 0 ]; then
        echo "Installed: EC2 Instance Connect removed (purged)"
      else
        eic_warned=yes
        warn "install.sh: warning: EC2 Instance Connect was not removed: apt-get exited $rc purging ec2-instance-connect; it is a second way in until the next sync tries again"
      fi
      ;;
  esac

  # g. The sshd that runs (H5): ssh.service's one ExecStart entry, whose argv[] runs until the next
  # " ; ", and the listener's command line as /proc gives it, its NULs read as spaces.
  exec_start=$(systemctl show -p ExecStart --value ssh.service) || exec_start=""
  entries=$(grep -o 'argv\[\]=' <<<"$exec_start" | wc -l) || entries=0
  # A value with no entry or more than one is named whole in the message.
  argv=$exec_start
  if [ "$entries" -eq 1 ]; then
    argv=${exec_start#*argv\[\]=}
    argv=${argv%% ; *}
  fi
  if [ "$entries" -ne 1 ] || { [ "$argv" != "$sshd_argv" ] \
    && { [ "$eic_warned" = no ] || [ "$argv" != "/usr/sbin/sshd -D $eic_opts \$SSHD_OPTS" ]; }; }; then
    echo "install.sh: ssh.service starts sshd as '$argv', not '$sshd_argv'; an option there is one sshd -T cannot see" >&2
    exit 1
  fi
  if [ "$argv" != "$sshd_argv" ]; then eic_form=yes; fi
  main_pid=$(systemctl show -p MainPID --value ssh.service) || main_pid=""
  listener=""
  if [[ $main_pid =~ ^[0-9]+$ ]] && [ -f "$sshd_root/proc/$main_pid/cmdline" ]; then
    listener=$(tr '\0' ' ' <"$sshd_root/proc/$main_pid/cmdline") || listener=""
    listener=${listener%"${listener##*[![:space:]]}"}
  fi
  # A command line not of the form "sshd: <text> [listener]..." fails, and is named whole.
  parsed=no
  if [[ $listener == "sshd: "*" [listener]"* ]]; then
    listener=${listener#sshd: }
    listener=${listener%% \[listener\]*}
    parsed=yes
  fi
  if [ "$parsed" = no ] || { [ "$listener" != "$sshd_listener" ] \
    && { [ "$eic_warned" = no ] || [ "$listener" != "$sshd_listener $eic_opts" ]; }; }; then
    echo "install.sh: the running sshd was started as '$listener', not '$sshd_listener'; an option there is one sshd -T cannot see" >&2
    exit 1
  fi
  if [ "$listener" != "$sshd_listener" ]; then eic_form=yes; fi
  # A failed ExecStart or listener check above restores nothing: the files are not at fault (ruling 2).
  if [ "$eic_form" = yes ]; then
    echo "Installed: ssh.service starts sshd with EC2 Instance Connect's options until its purge succeeds at a later sync"
  else
    echo "Installed: ssh.service starts sshd with -D alone, and so does the running sshd"
  fi
}

# The gh and git wrappers (D181 G6; #0491's pins P12 to P14): /usr/local/bin/gh sets GH_TOKEN from
# the project's GitHub token, which the token push keeps in ~/.config/agentspace/github.env, and
# /usr/local/bin/git has git over HTTPS to github.com ask gh for it. Both come ahead of
# /usr/bin on PATH.
# - Each is installed, mode 0755 and root's, only when the file there differs from the staged one
#   or its mode is not 755: written to <dest>.agentspace-new beside it, then renamed over it, so no
#   reader ever runs half a wrapper. A run that finds both as staged writes nothing.
# - It prints one Installed: line, installed when it wrote either wrapper and already there when
#   it wrote neither.
# - As the swap, CloudWatch and proof-of-life steps (P4): a failure MUST NOT fail sync or
#   provisioning. The step stops at its first failure, leaves no .agentspace-new file, and prints
#   one warning line on stderr, and nothing else of its own.
gh_root=${AGENTSPACE_GH_ROOT:-}
gh_bin_dir=$gh_root/usr/local/bin
gh_wrote=0

gh_warn() {
  warn "install.sh: warning: the gh and git wrappers are not as pinned: $1; the host is usable, and the next sync tries again"
}

# Installs the wrapper box/system names $1 at /usr/local/bin/$1 when it is not as staged; sets
# gh_wrote to 1 when it wrote it. Returns 1, after its one warning, when it could not.
install_gh_wrapper() {
  local name=$1 staged="$script_dir/$1" dest="$gh_bin_dir/$1" new mode rc=0
  new=$dest.agentspace-new
  mode=$(stat -c '%a' -- "$dest" 2>/dev/null) || mode=""
  if [ "$mode" = 755 ] && [ -f "$dest" ] && [ ! -L "$dest" ] && cmp -s "$staged" "$dest"; then
    return 0
  fi
  install -D -m 0755 "$staged" "$new" </dev/null >/dev/null 2>&1 || rc=$?
  if [ "$rc" -ne 0 ]; then
    rm -f -- "$new" </dev/null >/dev/null 2>&1 || true
    gh_warn "/usr/local/bin/$name.agentspace-new could not be written (install exited $rc)"
    return 1
  fi
  # -T: a folder at the destination is refused, never written into.
  mv -fT -- "$new" "$dest" </dev/null >/dev/null 2>&1 || rc=$?
  if [ "$rc" -ne 0 ]; then
    rm -f -- "$new" </dev/null >/dev/null 2>&1 || true
    gh_warn "/usr/local/bin/$name could not be replaced (mv exited $rc)"
    return 1
  fi
  gh_wrote=1
}

install_gh() {
  local state
  gh_wrote=0
  install_gh_wrapper gh || return 1
  install_gh_wrapper git || return 1
  if [ "$gh_wrote" = 1 ]; then state=installed; else state="already there"; fi
  echo "Installed: gh and git use the project's GitHub token when the host has one ($state)"
}

# The step as install.sh runs it, on a host and under the seam alike: its failure is reported and
# MUST NOT change install.sh's exit status (P4).
gh_step() { install_gh || true; }

# The board ports' step (D191 F1; #0512): agentspace-forwards, the root program that ends a dead
# ssh session holding 127.0.0.1:8811 and :53147, and the service that runs it, enabled and active.
# - The unit is written, and daemon-reload run, only when it is not as staged. The program is
#   written only when it differs from the staged one or its mode is not 755: to
#   <path>.agentspace-new beside it, then renamed over it, so systemd never starts half a program.
# - The service is enabled before the program is written, so a run whose daemon-reload or enable
#   failed has left a changed program unwritten, and the next sync writes it and restarts.
# - The files alone say what is left to do: a run reloads systemd only when it writes the unit, and
#   restarts only when it writes a file. So a failed daemon-reload, enable or restart, or a run
#   killed before its restart, can leave a running service on its old program or unit until a boot or
#   the next change (D191). A service that is not running is started.
# - A run that wrote either restarts the service, so the program that runs is the one installed.
#   One that wrote neither starts it only when it is not active, and changes nothing else.
# - It prints one Installed: line, installed when it wrote a file, started when it wrote none and
#   the service was not active, and already there otherwise.
# - As the swap, CloudWatch, proof-of-life and wrappers' steps (P4): a failure MUST NOT fail sync or
#   provisioning. The step stops at its first failure, leaves no .agentspace-new file, and prints
#   one warning line on stderr, and nothing else of its own.
forwards_root=${AGENTSPACE_FORWARDS_ROOT:-}
forwards_bin=$forwards_root/usr/local/sbin/agentspace-forwards
forwards_unit_file=$forwards_root/etc/systemd/system/agentspace-forwards.service
# The messages name each path as operator.md gives it, whatever folder the seam names.
forwards_bin_name=/usr/local/sbin/agentspace-forwards
forwards_unit_name=/etc/systemd/system/agentspace-forwards.service
forwards_unit=agentspace-forwards.service

forwards_warn() {
  warn "install.sh: warning: the check that frees a dead session's board ports is not as pinned: $1; the host is usable, and the next sync tries again"
}

# The step: prints its Installed: line and returns 0, or prints its warning and returns 1.
install_forwards() {
  local staged_bin="$script_dir/agentspace-forwards" staged_unit="$script_dir/$forwards_unit"
  local new=$forwards_bin.agentspace-new mode state="already there" enabled active rc=0
  if ! cmp -s "$staged_unit" "$forwards_unit_file"; then
    put_file 0644 "$staged_unit" "$forwards_unit_file" </dev/null >/dev/null 2>&1 || rc=$?
    if [ "$rc" -ne 0 ]; then
      forwards_warn "$forwards_unit_name could not be written ($put_failed exited $rc)"
      return 1
    fi
    state=installed
    systemctl daemon-reload </dev/null >/dev/null 2>&1 || rc=$?
    if [ "$rc" -ne 0 ]; then
      forwards_warn "systemctl daemon-reload exited $rc"
      return 1
    fi
  fi
  if ! systemctl is-enabled --quiet "$forwards_unit" </dev/null >/dev/null 2>&1; then
    systemctl enable --quiet "$forwards_unit" </dev/null >/dev/null 2>&1 || rc=$?
    if [ "$rc" -ne 0 ]; then
      forwards_warn "systemctl enable $forwards_unit exited $rc"
      return 1
    fi
  fi
  mode=$(stat -c '%a' -- "$forwards_bin" 2>/dev/null) || mode=""
  if [ "$mode" != 755 ] || [ ! -f "$forwards_bin" ] || [ -L "$forwards_bin" ] || ! cmp -s "$staged_bin" "$forwards_bin"; then
    install -D -m 0755 "$staged_bin" "$new" </dev/null >/dev/null 2>&1 || rc=$?
    if [ "$rc" -ne 0 ]; then
      rm -f -- "$new" >/dev/null 2>&1 || true
      forwards_warn "$forwards_bin_name could not be written (install exited $rc)"
      return 1
    fi
    # -T: a folder at the destination is refused, never written into.
    mv -fT -- "$new" "$forwards_bin" >/dev/null 2>&1 || rc=$?
    if [ "$rc" -ne 0 ]; then
      rm -f -- "$new" >/dev/null 2>&1 || true
      forwards_warn "$forwards_bin_name could not be replaced (mv exited $rc)"
      return 1
    fi
    state=installed
  fi
  if [ "$state" = installed ]; then
    systemctl restart "$forwards_unit" </dev/null >/dev/null 2>&1 || rc=$?
    if [ "$rc" -ne 0 ]; then
      forwards_warn "systemctl restart $forwards_unit exited $rc"
      return 1
    fi
  elif ! systemctl is-active --quiet "$forwards_unit" </dev/null >/dev/null 2>&1; then
    state=started
    systemctl start "$forwards_unit" </dev/null >/dev/null 2>&1 || rc=$?
    if [ "$rc" -ne 0 ]; then
      forwards_warn "systemctl start $forwards_unit exited $rc"
      return 1
    fi
  fi
  forwards_state=$state
  if [ "$state" = "already there" ]; then forwards_look; else look_later forwards_look; fi
}

# The check after it, by look_now when the step started the service: enabled and active.
forwards_look() {
  local enabled active
  enabled=$(systemctl is-enabled "$forwards_unit" </dev/null 2>/dev/null) || true
  active=$(systemctl is-active "$forwards_unit" </dev/null 2>/dev/null) || true
  if [ "$enabled" != enabled ] || [ "$active" != active ]; then
    forwards_warn "after the step, $forwards_unit is '$enabled $active' where 'enabled active' was expected"
    return 1
  fi
  echo "Installed: agentspace-forwards ends a dead session that holds the board's ports ($forwards_state)"
}

# The step as install.sh runs it, on a host and under the seam alike: its failure is reported and
# MUST NOT change install.sh's exit status (P4).
forwards_step() { install_forwards || true; }

# The step for Codex's settings (D197 S2 to S4; #0525): agentspace-codex-settings, the root program
# that puts /etc/codex/config.toml in place and checks that Codex starts with it, and one run of it.
# - The program is written only when it differs from the staged one or its mode is not 755: to
#   <path>.agentspace-new beside it, then renamed over it, so a boot never runs half a program.
# - Then it is run on the staged codex-config.toml. Its one line is a state (exit 0), which the
#   step's Installed: line carries, or a reason (any other exit), which the step's warning does.
# - As the wrappers' and the board ports' steps (P4): a failure MUST NOT fail sync or provisioning.
#   The step stops at its first failure, leaves no .agentspace-new file, and prints one warning line
#   on stderr, and nothing else of its own.
codex_root=${AGENTSPACE_CODEX_ROOT:-}
codex_bin=$codex_root/usr/local/sbin/agentspace-codex-settings
# The messages name the path as operator.md gives it, whatever folder the seam names.
codex_bin_name=/usr/local/sbin/agentspace-codex-settings

codex_warn() {
  warn "install.sh: warning: Codex's settings are not as pinned: $1; the host is usable, and the next sync tries again"
}

# The step: prints its Installed: line and returns 0, or prints its warning and returns 1.
install_codex() {
  local staged="$script_dir/agentspace-codex-settings" new=$codex_bin.agentspace-new mode said rc=0
  mode=$(stat -c '%a' -- "$codex_bin" 2>/dev/null) || mode=""
  if [ "$mode" != 755 ] || [ ! -f "$codex_bin" ] || [ -L "$codex_bin" ] || ! cmp -s "$staged" "$codex_bin"; then
    install -D -m 0755 "$staged" "$new" </dev/null >/dev/null 2>&1 || rc=$?
    if [ "$rc" -ne 0 ]; then
      rm -f -- "$new" >/dev/null 2>&1 || true
      codex_warn "$codex_bin_name could not be written (install exited $rc)"
      return 1
    fi
    # -T: a folder at the destination is refused, never written into.
    mv -fT -- "$new" "$codex_bin" >/dev/null 2>&1 || rc=$?
    if [ "$rc" -ne 0 ]; then
      rm -f -- "$new" >/dev/null 2>&1 || true
      codex_warn "$codex_bin_name could not be replaced (mv exited $rc)"
      return 1
    fi
  fi
  said=$("$codex_bin" install "$script_dir/codex-config.toml" </dev/null 2>/dev/null) || rc=$?
  if [ "$rc" -ne 0 ]; then
    codex_warn "${said:-agentspace-codex-settings exited $rc}"
    return 1
  fi
  echo "Installed: Codex's settings in /etc/codex/config.toml ($said)"
}

# The step as install.sh runs it, on a host and under the seam alike: its failure is reported and
# MUST NOT change install.sh's exit status (P4).
codex_step() { install_codex || true; }

# The step for the disks a project adds (D209 X11; #0567): agentspace-disk, the root program that
# agentspace-operator disk runs on the host, and the service that mounts those disks at every boot.
# - The unit is written, and daemon-reload run, only when it is not as staged. The program is
#   written only when it differs from the staged one or its mode is not 755: to
#   <path>.agentspace-new beside it, then renamed over it, so neither a boot nor the operator starts
#   half a program.
# - The service is enabled and MUST NOT be started or restarted: a disk is set up by the operator's
#   own step, and the service mounts it from the next boot on.
# - It prints one Installed: line, installed when it wrote a file, and already there otherwise.
# - As the wrappers' and the board ports' steps (P4): a failure MUST NOT fail sync or provisioning.
#   The step stops at its first failure, leaves no .agentspace-new file, and prints one warning line
#   on stderr, and nothing else of its own.
disk_root=${AGENTSPACE_DISK_ROOT:-}
disk_bin=$disk_root/usr/local/sbin/agentspace-disk
disk_unit_file=$disk_root/etc/systemd/system/agentspace-disks.service
# The messages name each path as operator.md gives it, whatever folder the seam names.
disk_bin_name=/usr/local/sbin/agentspace-disk
disk_unit_name=/etc/systemd/system/agentspace-disks.service
disk_unit=agentspace-disks.service

disk_warn() {
  warn "install.sh: warning: the disks a project adds are not as pinned: $1; the host is usable, and the next sync tries again"
}

# The step: prints its Installed: line and returns 0, or prints its warning and returns 1.
install_disk() {
  local staged_bin="$script_dir/agentspace-disk" staged_unit="$script_dir/$disk_unit"
  local new=$disk_bin.agentspace-new mode state="already there" enabled rc=0
  if ! cmp -s "$staged_unit" "$disk_unit_file"; then
    put_file 0644 "$staged_unit" "$disk_unit_file" </dev/null >/dev/null 2>&1 || rc=$?
    if [ "$rc" -ne 0 ]; then
      disk_warn "$disk_unit_name could not be written ($put_failed exited $rc)"
      return 1
    fi
    state=installed
    systemctl daemon-reload </dev/null >/dev/null 2>&1 || rc=$?
    if [ "$rc" -ne 0 ]; then
      disk_warn "systemctl daemon-reload exited $rc"
      return 1
    fi
  fi
  if ! systemctl is-enabled --quiet "$disk_unit" </dev/null >/dev/null 2>&1; then
    systemctl enable --quiet "$disk_unit" </dev/null >/dev/null 2>&1 || rc=$?
    if [ "$rc" -ne 0 ]; then
      disk_warn "systemctl enable $disk_unit exited $rc"
      return 1
    fi
  fi
  mode=$(stat -c '%a' -- "$disk_bin" 2>/dev/null) || mode=""
  if [ "$mode" != 755 ] || [ ! -f "$disk_bin" ] || [ -L "$disk_bin" ] || ! cmp -s "$staged_bin" "$disk_bin"; then
    install -D -m 0755 "$staged_bin" "$new" </dev/null >/dev/null 2>&1 || rc=$?
    if [ "$rc" -ne 0 ]; then
      rm -f -- "$new" >/dev/null 2>&1 || true
      disk_warn "$disk_bin_name could not be written (install exited $rc)"
      return 1
    fi
    # -T: a folder at the destination is refused, never written into.
    mv -fT -- "$new" "$disk_bin" >/dev/null 2>&1 || rc=$?
    if [ "$rc" -ne 0 ]; then
      rm -f -- "$new" >/dev/null 2>&1 || true
      disk_warn "$disk_bin_name could not be replaced (mv exited $rc)"
      return 1
    fi
    state=installed
  fi
  # The check after it: the service enabled.
  enabled=$(systemctl is-enabled "$disk_unit" </dev/null 2>/dev/null) || true
  if [ "$enabled" != enabled ]; then
    disk_warn "after the step, $disk_unit is '$enabled' where 'enabled' was expected"
    return 1
  fi
  echo "Installed: agentspace-disk mounts the disks a project adds, at every boot ($state)"
}

# The journal's step (D209 X16; #0568): the drop-in that keeps the systemd journal to 200 MiB, which
# systemd's own default would let grow to 10% of the file system.
# - A file there that is already the staged one, a regular file with mode 644, is left alone, and
#   nothing more is started: journald is not restarted, and no entry is deleted.
# - Otherwise it is written to <path>.agentspace-new beside it, then renamed over it, so journald
#   never reads half a file. Then journald is restarted, so the running one takes the limit, and
#   journalctl closes the files in use and deletes the oldest entries down to 200 MiB. So a host that
#   exists loses its older entries at the first sync that brings the file.
# - The file alone says what is left to do. So a run whose restart or journalctl failed leaves that
#   part undone, and the next sync, which finds the file in place, does not do it either.
# - As the swap, CloudWatch and Codex's steps (P4): a failure MUST NOT fail sync or provisioning. The
#   step stops at its first failure, leaves no .agentspace-new file, and prints one warning line on
#   stderr, and nothing else of its own.
journal_root=${AGENTSPACE_JOURNAL_ROOT:-}
journal_conf=$journal_root/etc/systemd/journald.conf.d/60-agentspace-journal.conf
# The messages name the path as operator.md gives it, whatever folder the seam names.
journal_conf_name=/etc/systemd/journald.conf.d/60-agentspace-journal.conf

journal_warn() {
  warn "install.sh: warning: the systemd journal's limit is not as pinned: $1"
}

# The step: prints its Installed: line and returns 0, or prints its warning and returns 1.
install_journal() {
  local staged="$script_dir/60-agentspace-journal.conf" new=$journal_conf.agentspace-new mode rc=0
  mode=$(stat -c '%a' -- "$journal_conf" 2>/dev/null) || mode=""
  if [ "$mode" = 644 ] && [ -f "$journal_conf" ] && [ ! -L "$journal_conf" ] && cmp -s "$staged" "$journal_conf"; then
    echo "Installed: the systemd journal takes 200 MiB at most (already there)"
    return 0
  fi
  install -D -m 0644 "$staged" "$new" </dev/null >/dev/null 2>&1 || rc=$?
  if [ "$rc" -ne 0 ]; then
    rm -f -- "$new" >/dev/null 2>&1 || true
    journal_warn "$journal_conf_name could not be written (install exited $rc); the host is usable, and the next sync tries again"
    return 1
  fi
  # -T: a folder at the destination is refused, never written into.
  mv -fT -- "$new" "$journal_conf" </dev/null >/dev/null 2>&1 || rc=$?
  if [ "$rc" -ne 0 ]; then
    rm -f -- "$new" >/dev/null 2>&1 || true
    journal_warn "$journal_conf_name could not be replaced (mv exited $rc); the host is usable, and the next sync tries again"
    return 1
  fi
  timeout -k 10 60 systemctl restart systemd-journald.service </dev/null >/dev/null 2>&1 || rc=$?
  if [ "$rc" -ne 0 ]; then
    journal_warn "systemctl restart systemd-journald.service exited $rc; the file is in place, so the limit holds from the next boot"
    return 1
  fi
  timeout -k 10 60 journalctl --rotate --vacuum-size=200M </dev/null >/dev/null 2>&1 || rc=$?
  if [ "$rc" -ne 0 ]; then
    journal_warn "journalctl exited $rc deleting the oldest entries; the limit holds, and journald deletes them itself as it writes"
    return 1
  fi
  echo "Installed: the systemd journal takes 200 MiB at most (installed)"
}

# The step as install.sh runs it, on a host and under the seam alike: its failure is reported and
# MUST NOT change install.sh's exit status (P4).
disk_step() { install_disk || true; }
journal_step() { install_journal || true; }

# The seam's one step, for box/tests alone (D63): nothing before or after it runs.
if [ "$install_only" = environment ]; then
  install_environment
  exit 0
fi
if [ "$install_only" = cloudwatch ]; then
  cloudwatch_step
  look_now
  exit 0
fi
if [ "$install_only" = swap ]; then
  swap_step
  exit 0
fi
if [ "$install_only" = alive ]; then
  alive_step
  exit 0
fi
if [ "$install_only" = ca ]; then
  cd "$(dirname "$0")"
  ca_check_step
  exit 0
fi
if [ "$install_only" = sshd ]; then
  install_sshd
  exit 0
fi
if [ "$install_only" = gh ]; then
  gh_step
  exit 0
fi
if [ "$install_only" = forwards ]; then
  forwards_step
  look_now
  exit 0
fi
if [ "$install_only" = codex ]; then
  codex_step
  exit 0
fi
if [ "$install_only" = disk ]; then
  disk_step
  exit 0
fi
if [ "$install_only" = journal ]; then
  journal_step
  exit 0
fi

if [ "$run_mode" = swap-only ]; then
  swap_step
  exit 0
fi
if [ "$run_mode" = codex-only ]; then
  codex_step
  exit 0
fi

cd "$(dirname "$0")"

ca_check_step

# What a unit of the host runs or reads is put in place whole. The others are programs that a person or a session starts, and
# the next sync writes each of them again.
put_file 0644 idle.conf                  /etc/agentspace/idle.conf
put_file 0755 agentspace-idle-check      /usr/local/sbin/agentspace-idle-check
put_file 0755 agentspace-patch           /usr/local/sbin/agentspace-patch
put_file 0755 agentspace-tools           /usr/local/bin/agentspace-tools
install -D -m 0755 localswim                  /usr/local/bin/localswim
install -D -m 0755 agentspace-footprint       /usr/local/bin/agentspace-footprint
install -D -m 0755 agentspace-agents          /usr/local/bin/agentspace-agents
install -D -m 0755 agentspace-sample          /usr/local/bin/agentspace-sample
install -D -m 0755 agentspace-ask             /usr/local/bin/agentspace-ask
install -D -m 0755 agentspace-answer          /usr/local/bin/agentspace-answer
# Codex's rules: the program and agentspace's preface. `sync` runs the program itself, after it has copied
# CLAUDE.md; this script MUST NOT (D197 R3).
install -D -m 0755 agentspace-codex-rules     /usr/local/bin/agentspace-codex-rules
install -D -m 0644 codex-rules.md             /usr/local/share/agentspace/codex-rules.md
put_file 0644 agentspace-idle.service    /etc/systemd/system/agentspace-idle.service
put_file 0644 agentspace-idle.timer      /etc/systemd/system/agentspace-idle.timer
put_file 0644 agentspace-patch.service   /etc/systemd/system/agentspace-patch.service
systemctl daemon-reload
systemctl enable --now agentspace-idle.timer
systemctl enable agentspace-patch.service
# shellcheck disable=SC2312  # Both exit non-zero for states that this line is there to show.
echo "Installed: idle check (timer $(systemctl is-active agentspace-idle.timer)), patch at boot ($(systemctl is-enabled agentspace-patch.service))"

# Proof of life (D153 F11, F12; D156 T9): beside the idle timer, since the idle check reads it.
alive_step

# The gh and git wrappers (D181 G6): right after proof of life. Their failure is a warning, never
# this script's exit status (P4).
gh_step

# The board ports' step (D191 F1). Its failure is a warning, never this script's exit status (P4).
forwards_step

# Codex's settings (D197 S2). Their failure is a warning, never this script's exit status (P4).
codex_step

# The disks a project adds (D209 X11). Its failure is a warning, never this script's exit status (P4).
disk_step

# The journal's limit (D209 X16). Its failure is a warning, never this script's exit status (P4).
journal_step

install_environment

# The sshd step (D7; D181 H3 to H5, H7): its transaction, its checks, the Instance Connect purge
# and the running sshd's check, as install_sshd above gives them.
install_sshd

# The CloudWatch agent (D120): after the SSH steps, so a failed SSH step never reaches it, and
# before this sync starts this boot's patch run, so that start never races it for the dpkg lock;
# a patch run already under way, or cloud-init, is waited for by apt-get's lock timeout. Its
# failure is a warning, never this script's exit status (P4).
cloudwatch_step

# The swap file (D127): after the CloudWatch agent's step and before this sync starts this boot's
# patch run, so the patch run's upgrades and any reboot never overlap its making. Its failure is a
# warning, never this script's exit status (P4). With --no-swap it is left to a later --swap-only.
if [ "$run_mode" != no-swap ]; then swap_step; fi

# Start this boot's patch run if it has not finished (D61's change, #0163): a host whose first
# boot came before sync installed the patch service has had no patch run, and sync waits for the
# marker after this install. It is started last, so its package upgrades and any reboot never
# overlap the SSH steps above, and with --no-block, so this install returns at once. With the
# marker present it is not started. A patch run already under way removed the marker as it
# began; its start job is still queued, so systemd merges this start into that job and no
# second run begins. A run that ended without the marker (a failure) is started again.
if [ -e /run/agentspace/patched ]; then
  echo "Patch run: finished this boot; not started again"
else
  patch_before=$(systemctl is-active agentspace-patch.service || true)
  if ! systemctl start --no-block agentspace-patch.service; then
    echo "install.sh: systemd refused to start agentspace-patch.service; this boot's patch run has not started" >&2
    look_now
    exit 1
  fi
  if [ "$patch_before" = activating ]; then
    echo "Patch run: already running this boot; not started again"
  else
    echo "Patch run: started for this boot, as /run/agentspace/patched is missing"
  fi
fi

# Last: the services that the steps above started have had their second by now, or nearly.
look_now
