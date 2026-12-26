#!/bin/bash
# Samples the used space of a new Linux host's root file system through its first provisioning run,
# and works out the boot disk's size from the readings (D209 X16, #0568).
#
# RFC 2119 keywords; the capitals are load-bearing.
# - It is for a throwaway host alone. It MUST NOT be started on a host that a project uses: it adds
#   a unit and two files, and `start` refuses a host whose bootstrap marker is there already.
# - Run as root on the host:   root-sample.sh start | report | stop
#   scripts/live/root-sample.ps1 sends it there from the laptop.
# - Run anywhere, on reports:  root-sample.sh size <report file> <report file>...
#
# A sample is one line a second:
#   <epoch> <uptime seconds> <boot> <used> <avail> <size> <swap file's bytes> <bootstrapped> <patched>
# used is statfs's blocks less its free blocks, as df's Used is: space the kernel has promised but not
# written yet is in it, and so is a file that is deleted and still open. avail is what ubuntu may use.
# A peak that comes and goes between two samples is not seen; the report's largest step says how fast
# the reading moved.
set -u

name=agentspace-root-sample
# ROOT_SAMPLE_ROOT is for scripts/test-root-sample.sh alone: a folder put before every path here.
top=${ROOT_SAMPLE_ROOT:-}
dir=$top/var/lib/$name
samples=$dir/samples
program=$top/usr/local/sbin/$name
unit=$top/etc/systemd/system/$name.service
marker=$top/var/lib/agentspace/bootstrapped
patched=$top/run/agentspace/patched
swap_file=$top/swapfile

die() { echo "root-sample: $1" >&2; exit 1; }

# Prints one sample line, or fails with nothing printed.
take_sample() {
  local fs bs blocks free avail up swap=0 b=0 p=0
  fs=$(stat -f -c '%S %b %f %a' "$top/") || return 1
  read -r bs blocks free avail <<<"$fs"
  read -r up _ < /proc/uptime
  if [ -f "$swap_file" ]; then swap=$(($(stat -c '%b * %B' "$swap_file" 2>/dev/null || echo 0))); fi
  if [ -f "$marker" ]; then b=1; fi
  if [ -e "$patched" ]; then p=1; fi
  printf '%s %s %s %s %s %s %s %s %s\n' "$EPOCHSECONDS" "${up%.*}" "$1" \
    $(((blocks - free) * bs)) $((avail * bs)) $((blocks * bs)) "$swap" "$b" "$p"
}

run() {
  local boot line
  boot=$(cut -c1-8 /proc/sys/kernel/random/boot_id)
  mkdir -p "$dir" || die "cannot make $dir"
  while :; do
    # A write that fails, on a full disk above all, MUST NOT end the sampler: the report shows a gap.
    if line=$(take_sample "$boot"); then echo "$line" >> "$samples"; fi
    sleep 1
  done
}

start() {
  [ "$(id -u)" = 0 ] || die "start needs root"
  if [ -f "$unit" ]; then
    if systemctl is-active --quiet "$name.service"; then echo "root-sample: already sampling"; exit 0; fi
    systemctl start "$name.service" || die "the sampler did not start again"
    echo "root-sample: sampling again"; exit 0
  fi
  if [ -f "$marker" ]; then die "this host's bootstrap has finished, so its first provisioning is over; nothing was started"; fi
  mkdir -p "$dir" || die "cannot make $dir"
  # What was there before the first sample, for the minutes that no sample covers.
  {
    echo "start_epoch=$EPOCHSECONDS"
    echo "start_uptime=$(cut -d. -f1 /proc/uptime)"
    echo "start_cloud_init=$(cloud-init status 2>/dev/null | head -1 | tr -cd 'a-z: ')"
    echo "start_deb_bytes=$(du -sb /var/cache/apt/archives 2>/dev/null | cut -f1)"
    echo "start_dpkg_unpacks=$(grep -c ' status unpacked ' /var/log/dpkg.log 2>/dev/null)"
  } > "$dir/start"
  install -m 0755 "$0" "$program" || die "cannot write $program"
  # Started before the rest of a boot, so the restart that the patch run asks for hides as little as it can.
  cat > "$unit" <<UNIT || die "cannot write the unit"
[Unit]
Description=Samples the root file system on a throwaway host (D209 X16)
DefaultDependencies=no
After=systemd-remount-fs.service
Conflicts=shutdown.target
Before=shutdown.target

[Service]
ExecStart=$program run
Restart=always
RestartSec=1

[Install]
WantedBy=sysinit.target
UNIT
  systemctl daemon-reload && systemctl enable --quiet "$name.service" && systemctl start "$name.service" \
    || die "the sampler did not start"
  local _
  for _ in 1 2 3 4 5 6 7 8 9 10; do
    if [ -s "$samples" ]; then echo "root-sample: sampling"; exit 0; fi
    sleep 1
  done
  die "the sampler started and wrote no sample in 10 seconds"
}

# The report has no address, name or ID in it: it MAY go into the record as it is.
report() {
  [ "$(id -u)" = 0 ] || [ -n "$top" ] || die "report needs root"
  [ -s "$samples" ] || die "there are no samples here"
  local dev part disk super
  echo "root-sample report 1"
  echo "arch=$(uname -m)"
  echo "os=$(. /etc/os-release; echo "$PRETTY_NAME")"
  echo "kernel=$(uname -r)"
  cat "$dir/start" 2>/dev/null
  echo "sampler=$(systemctl is-active "$name.service" 2>/dev/null)"
  dev=$(findmnt -no MAJ:MIN / | tr -d ' ')
  part=$(($(cat "/sys/dev/block/$dev/size") * 512))
  disk=$(($(cat "/sys/dev/block/$dev/../size") * 512))
  echo "disk_bytes=$disk"
  echo "partition_bytes=$part"
  super=$(LC_ALL=C dumpe2fs -h "/dev/block/$dev" 2>/dev/null)
  echo "fs_blocks=$(awk -F: '/^Block count/ {print $2+0}' <<<"$super")"
  echo "fs_block_size=$(awk -F: '/^Block size/ {print $2+0}' <<<"$super")"
  echo "fs_reserved_blocks=$(awk -F: '/^Reserved block count/ {print $2+0}' <<<"$super")"
  echo "journal_blocks=$(awk -F: '/^Total journal blocks/ {print $2+0}' <<<"$super")"
  awk '
    NR == 1 { first = $1; fu = $4 }
    NR > 1 {
      if ($1 - pt > 3) { gaps++; gapsec += $1 - pt; if ($1 - pt > maxgap) maxgap = $1 - pt }
      if ($4 - pu > step) { step = $4 - pu; stepat = $1 }
    }
    $3 != pb { boots++ }
    $4 > peak { peak = $4; peakline = $0 }
    $4 - $7 > bare { bare = $4 - $7 }
    { pt = $1; pu = $4; pb = $3; last = $0; m = int(($1 - first) / 60); if ($4 > max[m]) max[m] = $4; if (m > mm) mm = m }
    END {
      split(peakline, k); split(last, l)
      print "samples=" NR
      print "boots=" boots
      print "gaps_over_3s=" gaps + 0
      print "gap_seconds=" gapsec + 0
      print "longest_gap_seconds=" maxgap + 0
      print "first_used=" fu
      print "peak_used=" peak
      print "peak_epoch=" k[1]
      print "peak_swap=" k[7]
      print "peak_bootstrapped=" k[8]
      print "peak_patched=" k[9]
      print "peak_without_swap=" bare
      print "largest_step=" step + 0
      print "largest_step_epoch=" stepat + 0
      print "end_epoch=" l[1]
      print "end_used=" l[4]
      print "end_avail=" l[5]
      print "end_size=" l[6]
      print "end_swap=" l[7]
      print "end_bootstrapped=" l[8]
      print "end_patched=" l[9]
      for (i = 0; i <= mm; i++) if (i in max) printf "minute %d max_used_mib %d\n", i, max[i] / 1048576
    }' "$samples"
  echo "journal_bytes=$(du -sb /var/log/journal 2>/dev/null | cut -f1)"
  echo "boot_used_percent=$(df --output=pcent /boot | tail -1 | tr -d ' ')"
  # apt's own totals for cloud-init's packages: they bound what the minutes before the first sample held.
  grep -E '^(Need to get|After this operation)|^  (Download size|Space needed):' /var/log/cloud-init-output.log 2>/dev/null | cut -c1-120 | sed 's/^ */cloud-init apt: /'
  du -xBM --max-depth=2 / 2>/dev/null | sort -rn | awk 'NR <= 20 {print "du " $1 " " $2}'
}

stop() {
  [ "$(id -u)" = 0 ] || die "stop needs root"
  systemctl disable --quiet --now "$name.service" 2>/dev/null
  rm -f -- "$unit" "$program"
  systemctl daemon-reload
  echo "root-sample: stopped; the samples are kept"
}

# The smallest whole GiB at which the highest reading and the use at the end are each at most 80% of the
# file system, by every report given. A file system of N GiB is N GiB less what is outside the root
# partition, less ext4's own share, whose journal is one size and whose rest grows with the file system.
# 80% is of used plus avail, as df's Use% and install.sh's swap step count it.
size() {
  [ $# -ge 1 ] || die "size needs at least one report file"
  local f n worst=0
  for f in "$@"; do
    n=$(tr -d '\r' < "$f" | awk -F= '
      { v[$1] = $2 }
      END {
        split("disk_bytes partition_bytes fs_blocks fs_block_size fs_reserved_blocks journal_blocks peak_used end_used end_size end_swap end_bootstrapped end_patched", need, " ")
        for (i in need) if (v[need[i]] !~ /^[0-9]+$/ || (need[i] != "fs_reserved_blocks" && v[need[i]] + 0 == 0)) { print "bad " need[i]; exit }
        gib = 1073741824; bs = v["fs_block_size"]
        outside = v["disk_bytes"] - v["partition_bytes"]
        fs = v["fs_blocks"] * bs; journal = v["journal_blocks"] * bs
        share = (fs - v["end_size"] - journal) / fs
        if (share < 0 || outside < 0) { print "bad overhead"; exit }
        top = v["peak_used"]; if (v["end_used"] > top) top = v["end_used"]
        for (n = 8; n <= 1024; n++) {
          room = (n * gib - outside) * (1 - share) - journal - v["fs_reserved_blocks"] * bs
          if (top <= 0.8 * room) { printf "%d %.1f\n", n, 100 * top / room; exit }
        }
        print "bad size"
      }')
    case $n in
      bad* | "") die "$f cannot be used: ${n#bad }" ;;
    esac
    echo "$(sed -n 's/^arch=//p' "$f" | tr -d '\r'): ${n% *} GiB, ${n#* }% used at the highest"
    if [ "${n% *}" -gt "$worst" ]; then worst=${n% *}; fi
  done
  echo "RootVolumeGiB=$worst"
}

case ${1:-} in
  run | start | report | stop) "$1" ;;
  size) shift; size "$@" ;;
  *) die "usage: root-sample.sh start | report | stop | size <report file>..." ;;
esac
