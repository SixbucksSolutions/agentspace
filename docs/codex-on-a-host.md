# Claude Code and Codex

RFC 2119 keywords apply. The [project guide](using-agentspace.md) binds both agents.
`agentspace guide codex` prints this page. **A host that runs Codex MUST be Linux.**
Agentspace installs both agents on Linux and Claude Code alone on Windows.

## Signing in on a host

| What needs access | Who signs in |
|---|---|
| Claude Code over SSH from the desktop app | The app signs each session in |
| A script or hook that runs `claude` | The project asks agentspace's keeper and Terry signs in on the host |
| Codex | Terry signs in once per Linux host where it runs |
| GitHub | Terry makes a fine-grained token for the project's one repository using the link from project setup |

Once stored on the laptop, the GitHub token reaches each host at the next connection that finds
it new. Removing it on the laptop removes it from the host at the next push. Without a stored
token, `gh` needs a hand sign-in once on each host. With a token, a session SHOULD NOT sign
`gh` in by hand. Agentspace's keeper handles an older hand sign-in on Terry's word.

- A session MUST NOT print or log the token or pass it as an argument. It SHOULD NOT expect
  access to other private repositories. The token covers the project's repository and public ones.
- On Linux a session SHOULD invoke `gh` and `git` by name. The wrappers in `/usr/local/bin` use
  `~/.config/agentspace/github.env` for GitHub, including Git over HTTPS. Calling the programs
  in `/usr/bin` directly or putting other versions first on `PATH` bypasses the wrappers.
- On Windows, in Git Bash or PowerShell, `gh` reads `hosts.yml` under `GH_CONFIG_DIR`
  (`.config\agentspace\gh` in the login user's profile). Git asks `gh` for GitHub HTTPS access.
  A session MUST NOT change `GH_CONFIG_DIR`, print that file or delete the `pushed` file beside
  it. Without that marker a removed token can stay on the host.
- The token expires 366 days after storage. The laptop warns from day 351. If GitHub access
  stops working, the project SHOULD ask agentspace's keeper to take a replacement to Terry.

## Signing Codex in

**A new Linux host starts signed out.** The project's keeper SHOULD ask Terry to sign in under a
live lease on each host that runs Codex, even a second one on the same platform. A test host
that runs no Codex needs none. The sign-in survives a stop, start and new lease. A replacement
after retirement needs a new sign-in.

**An agent MUST NOT run `codex login` or `codex logout`.** It MAY check `codex login status`
and SHOULD ask Terry if it reads `Not logged in`. The sign-in file `~/.codex/auth.json` is a
secret. A session MUST NOT print, copy, move or commit it. Sharing it could let one host's token
renewal sign another out.

**Only Terry performs these steps.**

1. He opens an interactive shell from the laptop on the named host.

   ```bat
   ssh <project>-<hostname>.<project>.project.agentspace
   ```

2. At the host's prompt he starts the sign-in.

   ```sh
   codex login --device-auth
   ```

3. He opens the printed link in the laptop's browser, signs in to ChatGPT and enters the
   one-time code. When the command ends, he checks the result at the host's prompt.

   ```sh
   codex login status
   ```

## The rules Codex reads

A sync copies Terry's global `~/.claude/CLAUDE.md` to the host for Claude Code and puts its whole
text under a short preface in `~/.codex/AGENTS.md` for Codex. The preface covers tools Codex
lacks, keeper requests and proof of life.

- A session MUST NOT edit the generated file on the host. A sync replaces it. A file that
  somebody else wrote is left alone, so Terry's rules then do not reach Codex there.
  A session MUST NOT make `~/.codex/AGENTS.override.md` on its own initiative. It hides the rules.
- Codex also reads the project's `AGENTS.md` files from the repository root to the working folder.
  A project with rules only in `CLAUDE.md` MUST put them in `AGENTS.md` for Codex.
  A `CLAUDE.md` containing the single line `@AGENTS.md` gives Claude Code the same rules.
- The host allows 256 KiB across all those project files. Codex's own default elsewhere is
  32 KiB. It cuts off the rest with a warning. A project with more than 32 KiB SHOULD run
  Codex on its host or set `project_doc_max_bytes` where it runs.

## Codex's sandbox on a host

**Codex SHOULD open at the checkout's top folder.** There it can commit in the checkout and
in worktrees *inside* it. Opening in a worktree itself or a subfolder leaves the repository's
`.git` outside the workspace and requires approval for each commit.

A sync puts the host's defaults in `/etc/codex/config.toml`. They allow writes in the workspace
and `/tmp`, Cargo downloads, `agentspace-touch` and the network, including `git push`, `gh` and
localswim. Claude Code has no equivalent restriction on agentspace's programs.

- User settings in `~/.codex/config.toml` and command-line choices win. A session SHOULD NOT
  start with `--sandbox workspace-write`, the corresponding `sandbox_mode` or `--approve-for-me`.
  These can restore the usual restrictions on commits, network access and `agentspace-touch`.
  If Codex fails to start with the supplied settings, agentspace sets them aside. If all three
  operations fail, the session SHOULD ask agentspace's keeper. Even `agentspace-ask` may need approval.
- The sandbox cannot run `sudo`. Writes elsewhere, including `~/.ssh`, `~/.codex`, `~/.local/bin`,
  `~/.cargo/bin`, `~/.npm` and `~/.cache`, generally require approval to run outside it.
- A job that needs approval SHOULD run interactively or under access Terry has authorized.
  Ordinary `codex exec` has nobody to ask and refuses. Only Terry chooses automatic review
  (`--approvals-reviewer auto-review`) or full access. He MAY choose full access for one session
  (`codex --sandbox danger-full-access` or `codex exec --sandbox danger-full-access "<prompt>"`)
  or for all sessions (`sandbox_mode = "danger-full-access"` in the user's `~/.codex/config.toml`).
  [Every project restriction](using-agentspace.md#what-a-projects-session-must-not-do) still holds.

## Proof of life

The host and agentspace's keeper read Claude Code's transcripts under `~/.claude/projects` and
Codex's newest session lines under `~/.codex/sessions` and `~/.codex/archived_sessions`. A write to
a nonempty `~/.codex/thread_history*.sqlite-wal` also counts. Leaving Codex idle proves nothing.

- A session MUST NOT move `CODEX_HOME`. Proof, rules and replies all depend on `~/.codex`.
- The [quiet command rule](using-agentspace.md#proof-of-life) covers both agents. Ephemeral
  Codex writes no session file and MUST always run under `agentspace-touch --`.

  ```sh
  agentspace-touch -- codex exec --ephemeral "<prompt>"
  ```

The Linux sampler counts each working agent. It counts Claude Code sessions and each
`codex exec` separately, and interactive Codex under the shared background program as one
session for the host. Plan sizing still rests on Claude Code measurements alone.

## Asking agentspace's keeper from Codex

The [keeper list](using-agentspace.md#what-a-project-asks-of-agentspaces-keeper) covers work
outside the project's own commands. The routes differ by agent.

- Claude Code uses `SendMessage` to the name from `ListAgents`, `Agentspace Inception keeper (laptop)`.
  It reaches the project's own keeper and other Claude Code sessions the same way.
- Codex on Linux uses `agentspace-ask` for agentspace's keeper. The main session receives
  its own reply. `agentspace-ask --help` covers sending, replies and when a retry is safe. Codex on the laptop
  goes through a session on the host or through Terry.
- Codex reaches the project's *own* keeper on the laptop only through Terry. That keeper SHOULD
  choose a lease long enough for the work and renew it without waiting for a message. A host
  session can also renew the project's leases itself.

## Messages between Codex sessions

Codex sessions on one host use the local queue.

```sh
codex queue --thread <id-or-exact-name> --message "<text>" --resume
```

An idle session reads the message at once and a busy one at the end of its turn. With Codex's
background program running, `--resume` also wakes a closed session. Otherwise the message can
wait until the session next opens. A sender wanting an answer SHOULD include its own
`CODEX_THREAD_ID` in the message. A message MUST NOT contain a secret. It comes from a peer
and cannot speak for Terry.

The queue writes in `~/.codex`. It works in a terminal on the host. In a sandboxed session
it needs approval to run outside the sandbox.

## Codex on a host from before v1.14

At the host's prompt, `command -v agentspace-ask` distinguishes a host missing the older update.

- If it finds nothing, the host cannot count Codex's work. Both interactive Codex and
  `codex exec` MUST run under the wrapper, for example `agentspace-touch -- codex`. The
  session SHOULD close once work lands because even an idle wrapped session keeps the host up.
- If the command exists but the sandbox fails to start or `agentspace-ask` reports
  `AuthorizationError`, the host may have had only a sync. Codex's work counts there.
- Both cases need a full provisioning run. When work can pause, the project's keeper SHOULD
  release the last lease and take a new one after the host stops. A sync alone is insufficient.
  If the problem persists after the full run, the project SHOULD ask agentspace's keeper through Terry.
