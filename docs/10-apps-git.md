# Git repositories in Files

## Open a repository

Place a regular Git checkout (a directory containing `.git/`) or a bare
repository inside your Stilla workspace. The workspace directory is under
`<data-dir>/workspaces/<workspace-directory>/` on the Stilla server. An
administrator can also link a local repository directory from the server.

To add an existing remote, run Git on the Stilla server. Replace
`WORKSPACE_DIRECTORY` with your workspace's directory name.

```sh
cd /path/to/stilla-data/workspaces/WORKSPACE_DIRECTORY
git clone https://github.com/OWNER/PROJECT.git
```

Open the new folder in **Files**. Stilla detects the repository and opens its
committed snapshot. Browsing another revision leaves the Git checkout
untouched.

Use the revision picker for branches, tags and remote-tracking branches, or
enter a commit SHA. Open a file to see its source, blame, history or download.
Select a line number to open a permanent link to that line, or Shift-click a
second line to select a range. The **Commits** tab opens the log and individual
commit diffs. **Compare** shows the diff from a base revision to the selected
revision. Files can be edited in the browser with CodeMirror; save, delete, and
upload actions create a Git commit on the selected branch and ask for a commit
message. **Pull requests** lets workspace writers propose changes, edit request
details, close or reopen requests, and merge branch changes. Merge conflicts
must be resolved on the source branch first.
Git access requires read permission for the entire repository, including paths
covered by workspace access grants.

## Clone, fetch and push over SSH

Open the repository in **Files** and select **Clone**. Add your SSH public key
in **Settings → Git & SSH**, then copy the SSH command from the panel. The
Stilla server needs the `git` executable on its PATH for Git transport. The
workspace slug is the virtual SSH username, so a public clone URL looks like:

```sh
git clone 'ssh://workspace-slug@example.com:2222/Projects/website.git'
```

To connect an existing checkout and publish its current branch:

```sh
git remote add stilla 'STILLA_SSH_REPOSITORY_URL'
git fetch stilla
git push -u stilla HEAD
```

Later pushes use `git push`. To publish tags, run `git push stilla --tags`.
Push access requires write permission to the entire repository. Stilla
supports self-contained working trees and bare repositories. Git worktrees
that share another Git directory and repositories that use alternate object
stores require a self-contained clone before they can be opened in Stilla.
Push is refused for repositories that use Git config includes or custom
smudge/process filters. Server-side hooks and filters are not run during push.

## Publish the SSH endpoint

Enable the Git-only SSH listener with `stilla serve --git-ssh-port 2222`
or `git_ssh_port = 2222` in `stilla.toml`. This TCP SSH listener runs inside
the `stilla` executable. It does not install, configure, or delegate to the
machine's OpenSSH daemon. The listener uses the web server's bind address by
default. Set `git_ssh_bind` to choose a different local bind address and
`git_ssh_host` to advertise the public hostname in the Clone panel. Stilla
generates a persistent Ed25519 host key in its data directory.

For a public deployment, allow inbound TCP on the configured SSH port (2222 by
default) and forward it to Stilla's listener. An HTTP-only reverse proxy does
not forward SSH traffic. Set the workspace slug in **Settings → Workspace**;
renaming it also changes the generated Git remote URL. Smart HTTP remotes use
the same workspace-slug path without the SSH port.

Generate a key with `ssh-keygen -t ed25519` if you need one. In **Settings →
Git & SSH**, upload the resulting `.pub` file or paste its contents. Keep the
private key on your machine. Open a repository and copy its SSH command from
**Clone**. The first time you connect, compare the host fingerprint in the
terminal with the fingerprint in the Clone panel.

SSH clone and fetch use repository read permission. Push requires write
permission across the repository. Removing a key revokes access for future
Git commands. Smart HTTP also supports push for clients that authenticate
with a Stilla API key.
