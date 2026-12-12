# packaging

**STATUS: READY FOR M7 RELEASE.** AUR recipes live under `packaging/aur/`, and
systemd report-only units live under `dist/`. The full design is
`docs/CI-CD.md` §7.1.

## Layout

```
dist/
├── sweep.service           # Type=oneshot, read-only `sweep scan --json` -> journal
└── sweep.timer             # weekly, Persistent=true (ships disabled)
packaging/
├── aur/
│   ├── sweep-bin/          # prebuilt static musl release asset
│   │   ├── PKGBUILD
│   │   └── .SRCINFO
│   └── sweep/              # source build
│       ├── PKGBUILD
│       └── .SRCINFO
└── README.md               # this file
```

The AUR repository name must equal `pkgname`; each package is pushed to its own
`ssh://aur@aur.archlinux.org/<pkgname>.git` repo. This directory is the staging
copy, not the AUR repo.

## Package order

1. `sweep-bin`, static `x86_64-unknown-linux-musl` tarball from the GitHub
   release, verified with `sha256sums_x86_64`. No runtime dependencies.
2. `sweep`, source tarball (`sweep-v<ver>-src.tar.gz`) built with
   `cargo build --release --locked` (**not** `--frozen`), then
   `cargo test --release --locked` in `check()`.

## Rules

- `arch=('x86_64')` only; aarch64 binaries are served from GitHub Releases.
- Both packages install `/usr/bin/sweep`, so they must `conflicts` on each
  other; `sweep-bin` also `provides=('sweep')`.
- `.SRCINFO` is generated (`makepkg --printsrcinfo`), never hand-edited.
- Use release tarballs, not `archive/refs/tags/...`.
- Installing the man page (`sweep internal-man-page`), completions (`sweep completion bash|zsh|fish`), and systemd units (`dist/sweep.{service,timer}`) is part of `package()`. The timer ships **disabled**.

## Publishing

First upload is manual. The sequence is in `docs/CI-CD.md` §6.5. After `v0.1.0`
is published, replace `SKIP` checksums in the PKGBUILDs with the SHA-256
values from `checksums.sha256` and regenerate `.SRCINFO`.
