# 11 — Automations (Actions)

An automation **is a directory** ending in `.flow`:

```
Deploy Docs.flow/
├── flow.yaml              # definition
├── scripts/               # optional helper files referenced by steps
└── runs/
    ├── 0001/
    │   ├── run.json       # status, trigger, timings, exit codes, per-step results
    │   ├── log.txt        # combined log (also per-step logs/step-<id>.log)
    │   ├── logs/
    │   └── artifacts/     # files produced by steps (browsable/downloadable like any folder)
    └── 0002/ …
```

Everything is browsable in the file manager; the flow app is a nicer view over the same files.

## Definition (`flow.yaml`) — GitHub-Actions-inspired

```yaml
stilla: flow/1
name: Build & publish docs
on:
  - manual: { inputs: { version: { type: string, default: latest } } }
  - schedule: "0 3 * * *"
  - file.changed: { paths: ["/Work/Docs/**/*.md"], debounce: 30s }
  - git.push: { repo: "/Code/site.git", branches: [main] }
  - kanban.card_moved: { board: "/Work/Dev.kanban", to: done }
  - webhook: {}                       # POST /p/automations/hook/<flow-uuid>/<secret>
concurrency: { group: docs, cancel_in_progress: true }
timeout: 30m
env: { NODE_ENV: production }
secrets: [DEPLOY_TOKEN]               # from secret store, masked in logs
runner: { image: "node-22", vcpus: 2, memory: 2GiB, disk: 10GiB, network: restricted }   # Firecracker microVM
jobs:
  build:
    steps:
      - id: checkout
        uses: git/checkout             # built-in action provided by a plugin
        with: { repo: "/Code/site.git", ref: "${{ trigger.ref }}" }
      - id: install
        run: npm ci
      - id: build
        run: npm run build
      - uses: artifacts/upload
        with: { path: dist/, name: site }
  publish:
    needs: [build]
    if: "${{ trigger.kind != 'schedule' }}"
    steps:
      - uses: fs/copy
        with: { from: "${{ artifacts.site }}", to: "/Public/site" }
      - uses: kanban/create-card
        if: failure()
        with: { board: "/Work/Dev.kanban", title: "Docs build failed #${{ run.number }}" }
```

### Model

- **Jobs** form a DAG (`needs`), run in parallel when possible. **Steps** run sequentially in a job workspace
  (the VM's `/workspace` disk, see Runner below).
- Step kinds: `run:` (shell command), `uses: <plugin>/<action>` (actions registered by plugins via `Registrar::action`). `uses:` actions provided by host plugins run **on the host** only when they are trusted host operations (fs/copy into the workspace, kanban/create-card, artifacts/*); everything user-supplied runs in the VM.
- Expressions `${{ }}`: small safe expression language (inputs, trigger, env, steps.<id>.outputs, run, artifacts, status functions success()/failure()/always()).
- Outputs: steps write `KEY=VALUE` to `$STILLA_OUTPUT` file (like `$GITHUB_OUTPUT`).
- Artifacts: anything uploaded via `artifacts/upload` or written to `$STILLA_ARTIFACTS` → `runs/<n>/artifacts/`.
- VFS access from steps: declared inputs are copied into `/workspace`; writes back to the workspace only via host actions allowed by `permissions: { fs: { write: ["/Public/**"] } }`; optional scoped API token via the vsock proxy.

### Runner: Firecracker microVMs (only runner)

User-defined steps **never run on the host**. Every job runs in its own [Firecracker](https://firecracker-microvm.github.io/) microVM, launched under the
Firecracker `jailer` (chroot, seccomp, cgroups, unprivileged uid).

| Concern | Design |
|---|---|
| Host requirements | Linux + KVM (`/dev/kvm`). Without KVM, automations are disabled (UI explains why). Admin config in apiplant resource `automation_runner`. |
| Images | Kernel (`vmlinux`) + ext4 rootfs images per "runner image" (`base`, `node-22`, `python-3.13`, `rust`, …) in `<data_dir>/runner/images/`. Built from OCI images by `stilla runner image build <oci-ref>` (rootfs export → ext4). Each includes `stilla-vm-agent` as init. |
| Boot speed | Snapshot/restore: a booted-and-idle VM snapshot per image → ~100–200ms starts. A small warm pool is optional. |
| Job inputs | Firecracker has no shared FS (only virtio-block, net, vsock). Inputs (checkout, files listed in `with.inputs`, scripts/) are packed into a per-job ext4 **workspace disk** (copy-on-write overlay of a base) attached as `/dev/vdb` → mounted `/workspace`. |
| Step execution | `stilla-vm-agent` (guest, Rust) listens on **vsock**; host sends steps, receives streamed stdout/stderr (→ live logs), exit codes, outputs. |
| Outputs & artifacts | Agent streams `$STILLA_ARTIFACTS` back over vsock at job end (tar stream) → `runs/<n>/artifacts/`. Writes into the workspace happen only through declared host actions (`fs/copy` with `permissions.fs.write`). |
| Secrets | Sent over vsock into the step env only; masked in logs; never written to the disk image. |
| Network | tap device per VM + nftables: `none`, `restricted` (egress allowlist from flow `permissions.net`), `full` (admin-allowed only). No access to host/LAN by default. |
| Limits | vCPU/memory/disk caps from flow (bounded by admin max); rate limiter on disk & net (Firecracker built-in); wall-clock timeout → VM kill. |
| Stilla API from steps | Optional scoped run token; reachable via vsock proxy (`http://stilla.internal`), never via the network. |
| Cleanup | VM + overlay disks destroyed after job (`keep_workspace: true` keeps the disk image for debugging, retention-limited). |

Executed by `stilla-jobs` with a dedicated automation queue (max concurrent VMs configurable from host CPU/RAM). Live logs streamed over SSE.
Retention: keep last N runs / X days; artifacts size cap.

Crates: `stilla-runner` (host: firecracker API client over unix socket, jailer setup, image mgmt, vsock protocol), `stilla-vm-agent` (static musl binary in the guest).

## UI

Flow app: definition editor (YAML with schema validation & autocomplete + visual DAG view), "Run" button with inputs form, run list (status, trigger,
duration), run detail (job graph, step logs live, artifacts browser, re-run, cancel), triggers overview. Project/kanban/git apps show linked runs.
