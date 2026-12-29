//! The fixtures: today's Linux steps as literals, each copied byte for byte from what today's
//! producer gives at `main` 5d88698, before any caller switched to the seam (E0.12-T03-S03, part 1;
//! the dev lead's pin P1).
//!
//! RFC 2119 keywords, and the capitals are load-bearing.
//!
//! Each literal is the producer's resolved value, written out whole on one line, never read from
//! the producer's file. This file MUST stay free of any `use` and any reference to the rest of the
//! crate, so a one-off check outside the workspace can include it as a module and compare each
//! literal with the producer's own output.

/// `agentspace-sync` `bootstrap.rs`, `REMOTE_COMMAND`.
pub(crate) const BOOTSTRAP_REMOTE_COMMAND: &str = "bash -s";

/// `agentspace-sync` `steps.rs`, `STAGING`. Changed under D181 H8 (#0489): the login user's home.
pub(crate) const STAGING: &str = ".agentspace-system";

/// `agentspace-sync` `steps.rs`, `REMOVE_STAGING`. Changed under D181 H8 (#0489): the login user's
/// home.
pub(crate) const REMOVE_STAGING: &str =
    r"sudo -n rm -rf -- ~/.agentspace-system && test ! -e ~/.agentspace-system";

/// `agentspace-sync` `steps.rs`, `INSTALL`. Changed under D181 H8 (#0489): the login user's home.
pub(crate) const INSTALL: &str =
    r"sudo -n bash ~/.agentspace-system/install.sh && sudo -n rm -rf -- ~/.agentspace-system";

/// `agentspace-sync` `steps.rs`, `MAKE_CLAUDE_FOLDER` (pin P9 of v0.12-T03).
pub(crate) const MAKE_CLAUDE_FOLDER: &str = "mkdir -p -- ~/.claude";

/// `agentspace-sync` `syncing.rs`, step 6's scp target `{alias}:.claude/CLAUDE.md`, after the
/// alias and its colon.
pub(crate) const CLAUDE_MD_PATH: &str = ".claude/CLAUDE.md";

/// Row 6a's command, added by E1.14-T02-S01 (D197 R3; #0530), written from its contract.
pub(crate) const CODEX_RULES: &str = "/usr/local/bin/agentspace-codex-rules 2>/dev/null";

/// `agentspace-sync` `steps.rs`, `LOCALSWIM_STAGING`, step 7's scp target after the alias and its
/// colon (pin P9 of v0.12-T03). Changed under D181 H8 (#0489): the login user's home.
pub(crate) const LOCALSWIM_STAGING: &str = ".agentspace-localswim";

/// `install.sh`'s warnings file, which a provisioning run's resync copies back (D138 S1, "Ruled a
/// third time for #0350"; pin P1 of E1.2-T03-S01).
pub(crate) const INSTALL_WARNINGS: &str = "/var/lib/agentspace/install-warnings";

/// `agentspace-sync` `steps.rs`, `INSTALL_LOCALSWIM`. Changed under D181 H8 (#0489): the login
/// user's home.
pub(crate) const INSTALL_LOCALSWIM: &str = r"sudo -n install -d -o root -g root -m 0755 /usr/local/lib/localswim && sudo -n install -o root -g root -m 0755 ~/.agentspace-localswim /usr/local/lib/localswim/localswim && sudo -n rm -f -- ~/.agentspace-localswim";

/// The set-up's first remote command, added by E1.19-T01-S02 (D244 B3; #0647). Not one of today's steps.
/// `box/tests/test_agentspace_setup.py` runs this text, so each command MUST stay on one line here.
#[rustfmt::skip]
pub(crate) const SETUP_RUN: &str = r"umask 077; export LC_ALL=C; f=; m=manifest.json; no() { echo agentspace-setup: failed unpack 0 $*; exit 1; }; trap 'case $f in .agentspace-setup.*) cd ~ && rm -rf -- $f;; esac' EXIT; trap 'exit 1' HUP INT TERM PIPE; cd ~ && f=$(mktemp -d .agentspace-setup.XXXXXXXXXX) && cd $f || no no folder could be made for the archive; tar -xzmf - || no the archive could not be unpacked; test -f $m && test ! -L $m || no the archive has no manifest; sed -n '1{/^{\x22format\x22:1,\x22entries\x22:\[$/q};q3' $m || no the format of the archive is not one this host knows; sed -znE '\#^\{\x22format\x22:1,\x22entries\x22:\[\n(\{\x22path\x22:\x22[A-Za-z0-9_][A-Za-z0-9._/-]*\x22,\x22sha256\x22:\x22[0-9a-f]{64}\x22\},\n)*\{\x22path\x22:\x22[A-Za-z0-9_][A-Za-z0-9._/-]*\x22,\x22sha256\x22:\x22[0-9a-f]{64}\x22\}\n\]\}\n$#!q3' $m || no a line of the manifest is not in its form; b=$(sed -nE 's#^\{\x22path\x22:\x22([^\x22]*)\x22.*$#./\1#p' $m | sort); set -- $(sed -nE 's#^\{\x22path\x22:\x22([^\x22]*)\x22,\x22sha256\x22:\x22([0-9a-f]*)\x22.*$#\2 \1#p' $m); while test $# -gt 0; do test -f $2 && test ! -L $2 || no the file $2 of the manifest is missing; test x$(sha256sum <$2 | cut -c 1-64) = x$1 || no the SHA-256 of $2 is not the one in the manifest; shift 2; done; a=$(find . ! -type d ! -path ./$m | sort); case $a in $b) ;; *) no the archive holds a file that the manifest does not name;; esac; test -f setup.sh || no the archive has no setup.sh; sudo -n true </dev/null || no sudo could not run a program as root; trap - EXIT; exec sudo -n bash ~/$f/setup.sh start ~/$f </dev/null";

/// The set-up's second remote command, the localswim CLI's, added by E1.19-T01-S02 (D244 B3; #0647).
#[rustfmt::skip]
pub(crate) const SETUP_LOCALSWIM: &str = r"umask 077; t=; n=; d=/usr/local/lib/localswim; trap 'rm -f -- $t; case $n in ?*) sudo -n rm -f -- $n;; esac' EXIT; trap 'exit 255' HUP INT TERM PIPE; cd ~ && rm -f -- .agentspace-localswim.* && t=$(mktemp .agentspace-localswim.XXXXXXXXXX) || exit 1; gzip -dc >$t && test -s $t || exit 255; sudo -n install -d -o root -g root -m 0755 $d || exit 1; sudo -n find $d -maxdepth 1 -name .agentspace-localswim.\* -delete; n=$d/$t; sudo -n install -o root -g root -m 0755 $t $n && sudo -n sync -d $n && sudo -n mv -fT -- $n $d/localswim || exit 1; n=";

/// `agentspace-sync` `go.rs`, the build's `GOOS` and `GOARCH`, and `files.rs`, `localswim_build`'s
/// file name, today's for `linux/arm64`.
pub(crate) const LOCALSWIM_ARM64: (&str, &str, &str) = ("linux", "arm64", "localswim-linux-arm64");

/// `agentspace-box` `wait.rs`, `PATCH_QUESTION`.
pub(crate) const PATCH_QUESTION: &str = r"if test -e /run/agentspace/patched; then echo patched; elif systemctl is-failed --quiet agentspace-patch.service; then if systemctl list-jobs --no-legend agentspace-patch.service | grep -qw -e start -e restart; then echo pending; else echo failed; fi; elif systemctl is-enabled --quiet agentspace-patch.service; then echo pending; else echo unknown; fi";

/// `agentspace-box` `wait.rs`, `PATCHING`, and `agentspace-sync` `patch_wait.rs`, `PATCHING`.
pub(crate) const PATCH_PHASE: &str =
    "Patching Ubuntu (dist-upgrade, reboot if the kernel changed)...";

/// `agentspace-box` `wait.rs` and `agentspace-sync` `patch_wait.rs`: the command their deadline's
/// and failed run's messages name after `ssh <alias> `.
pub(crate) const PATCH_LOG_COMMAND: &str = "journalctl -u agentspace-patch";

/// `agentspace-box` `guard.rs`, `horizon_command(horizon)`, for each horizon here.
pub(crate) const HORIZONS: &[(u64, &str)] = &[
    (
        0,
        r"umask 022; mkdir -p -m 755 /run/agentspace && echo 0 > /run/agentspace/lease-horizon.new && chmod 644 /run/agentspace/lease-horizon.new && mv -f /run/agentspace/lease-horizon.new /run/agentspace/lease-horizon",
    ),
    (
        1764201600,
        r"umask 022; mkdir -p -m 755 /run/agentspace && echo 1764201600 > /run/agentspace/lease-horizon.new && chmod 644 /run/agentspace/lease-horizon.new && mv -f /run/agentspace/lease-horizon.new /run/agentspace/lease-horizon",
    ),
    (
        9223372036854775807,
        r"umask 022; mkdir -p -m 755 /run/agentspace && echo 9223372036854775807 > /run/agentspace/lease-horizon.new && chmod 644 /run/agentspace/lease-horizon.new && mv -f /run/agentspace/lease-horizon.new /run/agentspace/lease-horizon",
    ),
];

/// `agentspace-operator` `commands.rs`, `GROW_REMOTE_COMMAND`.
pub(crate) const GROW_SCRIPT: &str = r"sudo -n sh -c 'dev=$(findmnt -n -o SOURCE /); disk=/dev/$(lsblk -n -o PKNAME $dev); part=$(cat /sys/class/block/${dev##*/}/partition); growpart $disk $part; resize2fs $dev && df -h /'";

/// `agentspace-push` `boxside.rs`, `remote_command(zone)`, for each zone here: the empty zone, two
/// zones that pass the zone check, and two that fail it, which give the empty zone's command. Each
/// is the text E1.10-T01-S05 (#0491; D181 G5, its pins P7 to P11) gives, which takes a third line,
/// the project's GitHub token, in place of the two-line text 5d88698's producer gave, and works in
/// `~/.config` with relative paths, so a home whose path holds a space is not split.
pub(crate) const PUSH_SCRIPTS: &[(&str, &str)] = &[
    (
        "",
        r"umask 077; export LC_ALL=C; t=; b=; g=; trap 'rm -f -- $t $b $g' EXIT; trap 'exit 1' HUP INT TERM PIPE; mkdir -p ~/.config/localswim && cd ~/.config || exit 1; t=$(mktemp localswim/bot.env.XXXXXXXXXX) || exit 1; timeout 30 head -n 3 | tr -d '\r' | sed '1s/^\xEF\xBB\xBF//' | sed '/^$/d' >$t || exit 1; n=$(wc -l <$t) || exit 1; case $n in 2|3) ;; *) exit 1;; esac; test $(grep -c '' <$t) -eq $n || exit 1; head -n 2 <$t | grep -q '^LOCALSWIM_URL=.' || exit 1; head -n 2 <$t | grep -q '^LOCALSWIM_TOKEN=.' || exit 1; b=$(mktemp localswim/bot.env.XXXXXXXXXX) || exit 1; head -n 2 <$t >$b || exit 1; if test $n -eq 3; then sed -n 3p <$t | grep -q '^GITHUB_TOKEN=.' || exit 1; mkdir -p agentspace || exit 1; g=$(mktemp agentspace/github.env.XXXXXXXXXX) || exit 1; sed -n 3p <$t >$g || exit 1; mv -f -- $g agentspace/github.env || exit 1; g=; else rm -f -- agentspace/github.env || exit 1; fi; mv -f -- $b localswim/bot.env || exit 1; b=; if test $n -eq 3; then cat localswim/bot.env agentspace/github.env; else cat localswim/bot.env; fi | sha256sum || exit 1; exit 0",
    ),
    (
        "America/New_York",
        r"umask 077; export LC_ALL=C; t=; b=; g=; trap 'rm -f -- $t $b $g' EXIT; trap 'exit 1' HUP INT TERM PIPE; mkdir -p ~/.config/localswim && cd ~/.config || exit 1; t=$(mktemp localswim/bot.env.XXXXXXXXXX) || exit 1; timeout 30 head -n 3 | tr -d '\r' | sed '1s/^\xEF\xBB\xBF//' | sed '/^$/d' >$t || exit 1; n=$(wc -l <$t) || exit 1; case $n in 2|3) ;; *) exit 1;; esac; test $(grep -c '' <$t) -eq $n || exit 1; head -n 2 <$t | grep -q '^LOCALSWIM_URL=.' || exit 1; head -n 2 <$t | grep -q '^LOCALSWIM_TOKEN=.' || exit 1; b=$(mktemp localswim/bot.env.XXXXXXXXXX) || exit 1; head -n 2 <$t >$b || exit 1; if test $n -eq 3; then sed -n 3p <$t | grep -q '^GITHUB_TOKEN=.' || exit 1; mkdir -p agentspace || exit 1; g=$(mktemp agentspace/github.env.XXXXXXXXXX) || exit 1; sed -n 3p <$t >$g || exit 1; mv -f -- $g agentspace/github.env || exit 1; g=; else rm -f -- agentspace/github.env || exit 1; fi; mv -f -- $b localswim/bot.env || exit 1; b=; if test $n -eq 3; then cat localswim/bot.env agentspace/github.env; else cat localswim/bot.env; fi | sha256sum || exit 1; if timeout -k 1 5 sudo -n timedatectl set-timezone America/New_York </dev/null >/dev/null 2>&1; then echo zone America/New_York; else echo zone-failed; fi; exit 0",
    ),
    (
        "Etc/GMT+5",
        r"umask 077; export LC_ALL=C; t=; b=; g=; trap 'rm -f -- $t $b $g' EXIT; trap 'exit 1' HUP INT TERM PIPE; mkdir -p ~/.config/localswim && cd ~/.config || exit 1; t=$(mktemp localswim/bot.env.XXXXXXXXXX) || exit 1; timeout 30 head -n 3 | tr -d '\r' | sed '1s/^\xEF\xBB\xBF//' | sed '/^$/d' >$t || exit 1; n=$(wc -l <$t) || exit 1; case $n in 2|3) ;; *) exit 1;; esac; test $(grep -c '' <$t) -eq $n || exit 1; head -n 2 <$t | grep -q '^LOCALSWIM_URL=.' || exit 1; head -n 2 <$t | grep -q '^LOCALSWIM_TOKEN=.' || exit 1; b=$(mktemp localswim/bot.env.XXXXXXXXXX) || exit 1; head -n 2 <$t >$b || exit 1; if test $n -eq 3; then sed -n 3p <$t | grep -q '^GITHUB_TOKEN=.' || exit 1; mkdir -p agentspace || exit 1; g=$(mktemp agentspace/github.env.XXXXXXXXXX) || exit 1; sed -n 3p <$t >$g || exit 1; mv -f -- $g agentspace/github.env || exit 1; g=; else rm -f -- agentspace/github.env || exit 1; fi; mv -f -- $b localswim/bot.env || exit 1; b=; if test $n -eq 3; then cat localswim/bot.env agentspace/github.env; else cat localswim/bot.env; fi | sha256sum || exit 1; if timeout -k 1 5 sudo -n timedatectl set-timezone Etc/GMT+5 </dev/null >/dev/null 2>&1; then echo zone Etc/GMT+5; else echo zone-failed; fi; exit 0",
    ),
    (
        "UTC; reboot",
        r"umask 077; export LC_ALL=C; t=; b=; g=; trap 'rm -f -- $t $b $g' EXIT; trap 'exit 1' HUP INT TERM PIPE; mkdir -p ~/.config/localswim && cd ~/.config || exit 1; t=$(mktemp localswim/bot.env.XXXXXXXXXX) || exit 1; timeout 30 head -n 3 | tr -d '\r' | sed '1s/^\xEF\xBB\xBF//' | sed '/^$/d' >$t || exit 1; n=$(wc -l <$t) || exit 1; case $n in 2|3) ;; *) exit 1;; esac; test $(grep -c '' <$t) -eq $n || exit 1; head -n 2 <$t | grep -q '^LOCALSWIM_URL=.' || exit 1; head -n 2 <$t | grep -q '^LOCALSWIM_TOKEN=.' || exit 1; b=$(mktemp localswim/bot.env.XXXXXXXXXX) || exit 1; head -n 2 <$t >$b || exit 1; if test $n -eq 3; then sed -n 3p <$t | grep -q '^GITHUB_TOKEN=.' || exit 1; mkdir -p agentspace || exit 1; g=$(mktemp agentspace/github.env.XXXXXXXXXX) || exit 1; sed -n 3p <$t >$g || exit 1; mv -f -- $g agentspace/github.env || exit 1; g=; else rm -f -- agentspace/github.env || exit 1; fi; mv -f -- $b localswim/bot.env || exit 1; b=; if test $n -eq 3; then cat localswim/bot.env agentspace/github.env; else cat localswim/bot.env; fi | sha256sum || exit 1; exit 0",
    ),
    (
        "-UTC",
        r"umask 077; export LC_ALL=C; t=; b=; g=; trap 'rm -f -- $t $b $g' EXIT; trap 'exit 1' HUP INT TERM PIPE; mkdir -p ~/.config/localswim && cd ~/.config || exit 1; t=$(mktemp localswim/bot.env.XXXXXXXXXX) || exit 1; timeout 30 head -n 3 | tr -d '\r' | sed '1s/^\xEF\xBB\xBF//' | sed '/^$/d' >$t || exit 1; n=$(wc -l <$t) || exit 1; case $n in 2|3) ;; *) exit 1;; esac; test $(grep -c '' <$t) -eq $n || exit 1; head -n 2 <$t | grep -q '^LOCALSWIM_URL=.' || exit 1; head -n 2 <$t | grep -q '^LOCALSWIM_TOKEN=.' || exit 1; b=$(mktemp localswim/bot.env.XXXXXXXXXX) || exit 1; head -n 2 <$t >$b || exit 1; if test $n -eq 3; then sed -n 3p <$t | grep -q '^GITHUB_TOKEN=.' || exit 1; mkdir -p agentspace || exit 1; g=$(mktemp agentspace/github.env.XXXXXXXXXX) || exit 1; sed -n 3p <$t >$g || exit 1; mv -f -- $g agentspace/github.env || exit 1; g=; else rm -f -- agentspace/github.env || exit 1; fi; mv -f -- $b localswim/bot.env || exit 1; b=; if test $n -eq 3; then cat localswim/bot.env agentspace/github.env; else cat localswim/bot.env; fi | sha256sum || exit 1; exit 0",
    ),
];
