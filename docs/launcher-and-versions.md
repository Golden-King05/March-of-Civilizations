# The launcher and game versions

How versions are published, installed and started, and how the launcher updates
itself. This describes the code as it is.

## The big picture

March of Civilizations is two programs that never depend on each other at build time:

- **The game** (`march-of-civilizations`, Rust + wgpu). It contains no updater. It reads its own
  `assets/` (next to its executable) and the shared `saves/` folder.
- **The launcher** (`moc-launcher`, Rust + egui, with no wgpu or game crates so it starts
  instantly). It owns everything about versions: finding them on GitHub, downloading them,
  keeping them and starting one.

> The program doing the downloading (the launcher) is never the program being replaced (a game
> build). A game version is an ordinary folder, downloaded once and kept. Switching or rolling back
> means choosing a different folder to run; no game executable is ever rewritten in place.

Three things are versioned independently:

| Thing | Looks like | Published by | Consumed by |
|---|---|---|---|
| Game release | tag `v0.2.0` → folder `0.2.0` | push a `v*` tag (`release.yml`) | the launcher's Versions tab |
| Dev build | a commit sha, in one slot named `dev` | every push to the `release` branch (`dev-build.yml`) | the "Enable dev builds" toggle |
| The launcher | `version` in `crates/moc-launcher/Cargo.toml` | push to the `launcher` branch (`launcher-release.yml`) | the launcher, at startup |

Worlds belong to no version or instance: every instance reads and writes the same `saves/`.

## What is on disk

One per-user directory, the same one the game keeps its saves in (`moc_core::data_root()`;
`%APPDATA%\MarchOfCivilizations\data` on Windows, `$XDG_DATA_HOME` or
`~/.local/share/MarchOfCivilizations` on Linux). `MOC_LAUNCHER_ROOT` points the launcher somewhere
else, for a portable install or a trial run.

```
<root>/
├── saves/                every world, shared by ALL instances and versions
├── versions/
│   ├── 0.2.0/            one complete, extracted game build per version
│   └── dev/              the rolling dev build (one slot)
│       └── .dev-commit   launcher bookkeeping: which commit this is
├── instances/<id>/       what one instance keeps for itself
└── launcher/
    ├── settings.json     the instance list and the dev-builds toggle
    ├── launcher.log      startup and crash log
    └── staged/           scratch space for downloads and launcher updates
```

Every path stays inside the one root, and `saves/` sits outside `versions/`, so deleting a version
can never take a world with it. Both are tested.

## Publishing

- **Game release** (`release.yml`): push `vX.Y.Z` (it must match `version` in `Cargo.toml`). Builds
  the game and the map editor for Windows x86-64 and Linux x86-64 (`build-game.yml`), packages each
  as `march-of-civilizations-<target>.zip|tar.gz` (a complete game: executables plus `assets/`),
  builds `MarchOfCivilizationsSetup.exe` (which installs the *launcher*), and publishes whatever
  built, even if one platform failed.
- **Dev build** (`dev-build.yml`): every push to the `release` branch (not `main`) replaces one fixed release tagged `dev`
  (deleted and recreated, which is what moves the tag) and a `dev-manifest.json` of
  `{"commit": "<sha>"}`. It does not build the launcher or the installer.
- **Launcher** (`launcher-release.yml`): a push to the `launcher` branch runs the launcher's tests
  on every platform, builds, publishes `launcher-vX.Y.Z`, and only then writes
  `launcher/manifest.json` back to the branch, listing only the platforms that built.

## The launcher

- **Versions:** the release list comes from the GitHub API once at startup and on **Refresh**. Only
  game releases are kept (a tag whose version starts with a digit), with an asset whose name
  contains this platform's target triple. Offline, the tab still lists what is installed, and Play
  still works. A 403/429 is explained as a rate limit.
- **Installing:** download to a scratch archive, extract into a hidden sibling directory, and rename
  into place only on success. There is no index file: a version is installed if and only if its
  executable exists, so the disk can never disagree with a list.
- **Removing** deletes `versions/<version>/` only. Your worlds are untouched.
- **Dev builds:** off by default. While the toggle is on and the launcher is open, the manifest is
  re-checked every 60 seconds (a plain file download, not the rate-limited API). A newer commit
  shows a banner on every tab.
- **Instances:** named launch configurations in `settings.json` (name, game version, extra
  arguments), each with a permanent hidden id passed to the game as `--instance <id>`.
- **Play:** runs `versions/<v>/march-of-civilizations` in its own folder, hides the launcher, and
  shows it again when the game exits: one process the whole time.
- **Map editor:** every build ships `map-editor` beside the game, and each instance has a **Map
  editor** button that opens the editor of the version the instance uses, the same way Play does
  (own folder, launcher hidden until it is closed). The editor changes that version's own
  `assets/`, so its edits are not shared between versions and are lost if the version is removed or
  reinstalled; copy finished work back into the repository. A build published without an editor
  has the button greyed with a reason.
- **Self-update:** at startup the launcher reads `launcher/manifest.json` from the `launcher` branch
  (raw file URL). If it names a strictly newer version with a build for this platform, the banner
  offers it; the swap replaces the launcher in place and takes effect at the next start. Every
  failure is non-blocking.

## Worlds across versions

All instances share `saves/`, so version skew is normal. Each save records its format number
(`FORMAT_VERSION`, currently 2):

| World's format vs this build | What happens |
|---|---|
| Same | Loaded as-is. |
| Older | Migrated forward (one step per format number), and written to disk immediately, not at the next save. |
| Newer | Refused. It stays in the load list, greyed out and labelled, so it never looks like it vanished. |

Practical rule: a world can always move forward to a newer version; it can only go back to an older
one if it was never opened in a newer one.

## Failure behaviour

| Situation | Result |
|---|---|
| No internet | Versions tab says so and lists what is installed; Play still works. |
| GitHub rate limit | Plain-language message: wait, then Refresh. The dev check and self-update avoid the API. |
| Download cut off or corrupt | Scratch folder deleted; nothing appears installed; try again. |
| Deleting a version | Only that folder. Worlds and instance data untouched. |
| Instance names a version you don't have | "not downloaded"; Play disabled with an explanation. |
| Corrupt `settings.json` | Loads as empty; the launcher still starts. |
| Launcher update fails | You keep the current launcher; the failure is shown quietly. |
| Game crashes | The launcher reappears; the crash cannot affect it. |
| Opening a world made by a newer game | Refused and greyed out; never silently downgraded. |

## Shipping each kind of update

- **A new game version:** make sure `version` in `Cargo.toml` matches, push the tag `vX.Y.Z`, wait
  for `release.yml`, check the release has both archives and `MarchOfCivilizationsSetup.exe`.
  Players press Refresh in the Versions tab and download it; nobody is updated automatically.
- **A new launcher:** bump `version` in `crates/moc-launcher/Cargo.toml` and push to the `launcher`
  branch. Each existing launcher updates itself at its next start and asks for a restart. Don't
  hand-edit the manifest.
- **A dev build:** merge `main` into `release` and push it. A plain push to `main` builds nothing.
- **A release:** tag a commit that is on `release` (`vX.Y.Z`); the workflow refuses a tag that was never promoted there.

## Limits worth knowing

- **Integrity:** downloads rely on HTTPS to GitHub; there is no checksum or signature verification
  of archives or of the launcher update.
- **No automatic game updates, by design.** The launcher never changes an instance's version for
  you; it only tells you when the dev build or the launcher itself has an update.
- **Platforms:** Windows x86-64 and Linux x86-64. A platform with no matching asset sees no versions
  and no launcher update. The launcher's macOS and Windows-on-ARM targets are not built.
- **Not yet exercised in CI.** The workflows were written together with the code but have not run
  against GitHub; the first tag push and the first push to `launcher` are their first real test.
