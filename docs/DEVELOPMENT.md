# Developing Pelagix

How to run, test, package and find your way around the code. For what the app does, see the
[README](../README.md); for the datasets, see [DATA.md](DATA.md).

From 1.0.0 Pelagix is a [Tauri 2](https://tauri.app/) app: a Rust core (`src-tauri/`) and a React
interface (`src/renderer/`) shown in Microsoft Edge WebView2. The Electron app of 0.11.0 and
earlier is on the branch `pelagix-v0.11.0-electron`.

- [Setup](#setup)
- [Scripts](#scripts)
- [Ways to run the app](#ways-to-run-the-app)
- [How the app is put together](#how-the-app-is-put-together)
- [The save file](#the-save-file)
- [Languages](#languages)
- [Tests](#tests)
- [Packaging](#packaging)
- [Importing from a game save](#importing-from-a-game-save)
- [Updates](#updates)
- [Moving users from 0.x](#moving-users-from-0x)
- [Releasing](#releasing)
- [Assets](#assets)

## Setup

- Windows 10 or 11, 64-bit, with WebView2. The build targets Windows x64 only.
- Node.js 24 and npm 11. The data scripts run `.ts` files directly, which relies on Node's
  built-in type stripping.
- Rust 1.85 or newer (MSVC toolchain) and the Visual Studio C++ Build Tools.
- The .NET SDK 10 and the `PKHeX/` source tree, for the save reader (once) and for rebuilding the
  datasets. `PokeAPI/` is needed only for the datasets (see
  [DATA.md](DATA.md#rebuilding-the-datasets)).
- Only for redrawing the app icon: Python 3 with Pillow.

```
npm install
git clone --depth 1 --branch 26.08.26 https://github.com/kwsch/PKHeX PKHeX
npm run reader:build
```

The Rust build needs the save reader in `src-tauri/binaries/` (it is bundled with the app), so
run `npm run reader:build` once before `npm run dev`, `npm run build` or `npm run test:rust`.
`npm test` does not need it.

## Scripts

| Script | What it does |
| --- | --- |
| `npm run dev` | Starts the app with hot reload, on the data folder `.dev-data/` unless `PELAGIX_DATA_DIR` is set. |
| `npm run dev:web` | Serves only the interface at http://127.0.0.1:5199 for a normal browser. Set `PELAGIX_WEB_PORT` to use another port. |
| `npm run build` | Type-checks, then builds `src-tauri/target/release/Pelagix.exe` without an installer. |
| `npm run build:debug` | The same as a debug build, without the type check. |
| `npm run dist` | Builds the save reader, then the installer, the portable exe and `latest.json` into `dist/`. See [Packaging](#packaging). |
| `npm run reader:build` | Builds the game-save reader (`tools/save-reader`) and copies it to `src-tauri/binaries/`. Needs the .NET SDK and `PKHeX/`. |
| `npm run typecheck` | Type-checks the interface, `src/shared` and `scripts/`. |
| `npm run typecheck:tools` | Type-checks the tooling in `tools/`. |
| `npm test` | Runs the TypeScript unit tests with Vitest. |
| `npm run test:rust` | Runs the Rust tests (`cargo test`). |
| `npm run test:all` | Both type checks, then both test suites. |
| `npm run data:extract` | Runs the PKHeX extractor (`tools/extractor`). Needs the .NET SDK and `PKHeX/`. |
| `npm run data:build` | Builds the datasets into `src/renderer/public/data/`, including the Pokémon terms of each language. |
| `npm run data:validate` | Checks the built datasets. Read-only. |
| `npm run data` | `data:extract`, `data:build` and `data:validate` in sequence. |
| `npm run screenshots` | Builds the app, then takes the README pictures in `docs/screenshots/` from it on a demo collection, with the window off screen. See [`tools/screenshots`](../tools/screenshots/README.md). |
| `npm run bulbapedia:titles` | Rewrites `src/shared/bulbapedia-titles.json`, the Bulbapedia page of every place in the datasets. Builds candidate titles from `tools/bulbapedia/rules.ts`, checks them against the wiki's MediaWiki API (batches of 50, a second apart) and stops without writing if the wiki answers with anything but API data. `-- --offline` writes the table from the rules alone, `--dry-run` writes nothing, `--report <file>` lists every verdict. Not part of `data:build`; run it after a data build that changes places (a unit test fails until it has been). |

## Ways to run the app

**With hot reload:** `npm run dev`. It runs on its own data folder, `.dev-data/` in the project
(git-ignored), so it never touches your real save. Point `PELAGIX_DATA_DIR` at another folder to
use that instead.

**In a browser:** `npm run dev:web`. There is no Rust core there, so the save goes to
`localStorage` and renders load straight from the CDN. Each port has its own save. This is the
quickest way to work on the interface.

**A built exe against a scratch folder:**

```
npm run build
$env:PELAGIX_DATA_DIR = "$env:TEMP\pelagix-try"
.\src-tauri\target\release\Pelagix.exe
```

A release build without `PELAGIX_DATA_DIR` uses the real `%APPDATA%\Pelagix`; a debug build
without it uses `dev-data\` beside the exe.

Environment switches for tests and checks:

- `PELAGIX_SMOKE=1` prints `SMOKE_OK` once the page has loaded and then quits, which is enough to
  confirm that a build boots.
- `PELAGIX_TEST_OFFSCREEN=1` opens the window outside every display, without taking the focus or
  a taskbar button, and does not remember its size and position. Use it for automated runs so they
  never cover what you are doing.
- `WEBVIEW2_ADDITIONAL_BROWSER_ARGUMENTS=--remote-debugging-port=<port>` opens WebView2's DevTools
  protocol, for driving the page from a script. Take screenshots with the protocol's
  `Page.captureScreenshot`, which captures the page only.

Two things exist only in development and are left out of every production build:

- a small **fixture dataset** (`src/renderer/public/data-fixture`, 24 species) that the app falls
  back to when the real datasets are missing;
- the **component gallery** at `#/_kit`, described in
  [`src/renderer/src/components/README.md`](../src/renderer/src/components/README.md).

## How the app is put together

```
src-tauri/       The Rust core
src/shared/      Types and static data shared by the interface and the data tools
src/renderer/    The React interface
scripts/         npm run dev and npm run dist
```

**The contract.** [`src/shared/api.ts`](../src/shared/api.ts) defines `PelagixApi`, everything
the page may ask of the core: the save, the sprite cache, app info, `openExternal`, `setTheme`,
the game-save import, the update calls, and `onUpdateState`, the one event the core pushes.
`src/renderer/src/bridge/tauri.ts` implements it on Tauri's `invoke` and installs it as
`window.api` when the page runs inside the app (`bridge/install.ts`); in a browser or under Vitest
it does nothing and the page falls back to `localStorage`.

**Rust core** (`src-tauri/src`)

| File | What it does |
| --- | --- |
| `lib.rs` | Starts the app: data folder, single instance, the one window, the `sprite` protocol, the commands. |
| `commands.rs` | The Tauri commands behind `window.api`, one per call of `PelagixApi`. Only the app's own page in the main window may call them. |
| `validate.rs` | Checks everything that arrives from the page. |
| `paths.rs` | Where the app keeps its files (see the README's *Where your data lives*). |
| `save.rs` | The save on disk: atomic writes, daily backups (the newest 14 are kept), recovery from a corrupt file. |
| `sprites.rs`, `sprite_request.rs` | The `sprite` protocol: the page asks for `http://sprite.localhost/home/<path>[?w=<px>]`; renders are fetched from the CDN once and then served from `sprite-cache\`, with thumbnails made on demand. |
| `window_state.rs` | The window's size, position and theme in `window.json` (1360 × 860 by default, 1040 × 680 at least). |
| `frame.rs` | The frameless window's title-bar behaviour, including a native child window over the page's maximise button so that Windows 11 shows its snap layouts there. |
| `single_instance.rs` | One running copy per data folder; a second start brings the first window to the front. |
| `game_save.rs`, `portable_reader.rs` | Running the save reader: see [Importing from a game save](#importing-from-a-game-save). |
| `main_text.rs` | The text the core shows itself (file dialogs), a port of `src/shared/main-text.ts`; a test keeps the two the same. |
| `updates/` | The updater: see [Updates](#updates). |
| `distribution.rs` | What kind of build this is: installed, portable (cargo feature `portable`) or the release tests' "Pelagix Test" (feature `test-identity`). |
| `release.rs` | Tests of what a release is made of: the installer settings, the Electron uninstall key, the updater key, and the files in `dist/`. |

The window has no native title bar. The page draws the Smart Dex frame, its window buttons
included (`shell/WindowControls.tsx`, `bridge/frame.ts`). Navigation away from the app's own page
is blocked, and `https` links open in the system browser.

**Interface** (`src/renderer/src`)

| Folder | Contents |
| --- | --- |
| `features/` | One folder per page or app-wide feature: `home`, `pokedex`, `species`, `entry`, `living`, `homedex`, `journal`, `achievements`, `settings`, `search`, `gamesave`, `updates`, `assistant` (and `kit`, development only). |
| `domain/` | The rules, as pure functions: Living Dex slots, progress, encounters, achievements. |
| `components/` | Shared components (`ui/`) and Pokémon-specific ones (`pokemon/`). Controls share their cut-corner shape through `components/ui/cut.css`. |
| `lib/` | Data loading, sprites, storage, search, formatting, animation helpers. |
| `store/` | zustand stores: the save, and the interface state. |
| `shell/` | The Smart Dex frame: top bar, rail, window buttons, routing. |
| `styles/` | The look: `smartdex.css` (the shells Heat, Wash, Frost, Fan and Mow, each with a Holo and a Light screen), `hud.css` (the HUD pieces), `tokens.css` (the design tokens the components use, mapped onto the shell). |
| `bridge/` | The calls into the Rust core (see above). |

The shell, screen and assistant are settings in the save (`settings.shell`, `settings.theme`,
`settings.assistant`). Routing is hash-based: `#/`, `#/dex`, `#/dex/<number>?form=<index>`,
`#/living`, `#/home-dex`, `#/journal`, `#/achievements` and `#/settings`.

Animation goes through `lib/anim.ts`, a thin layer over anime.js that honours the reduce-motion
setting.

Preferences that belong to a device rather than to a collection (tile size, sort orders, the
Living Dex view, the shiny toggle, recently opened Pokémon) are kept in `localStorage`, not in
the save.

## The save file

`save.json` is plain JSON, described by
[`src/shared/save-types.ts`](../src/shared/save-types.ts). The Rust core reads and writes the
same file, with the same names, as the Electron versions did, so a data folder works with either.

| Part | Contents |
| --- | --- |
| `version` | The format version, currently 1. |
| `entries` | Every logged catch: species, form, optional sweet, gender, shiny, Gigantamax, Alpha, game, how it was obtained, method, location, what it was caught as, ball, level, date, nickname, Original Trainer, notes, storage location, and when it was logged and last changed. |
| `settings` | The Living Dex rules, language, shell, screen (`theme`), assistant, reduce motion and trainer name. |
| `achievements` | The id of each unlocked achievement and when it was unlocked. |

Species and forms are stored as National Pokédex numbers and PKHeX form indices, games as the
ids in [`src/shared/games.ts`](../src/shared/games.ts), balls as PKHeX ball ids. Those ids are
part of the save format and must never be renamed.

The core only checks the top-level shape. The interface validates each entry when a save is
loaded or imported, and reports what it had to drop or repair.

## Languages

The app is shown in ten languages (`src/shared/languages.ts`). One setting,
`settings.language` in the save, drives two things:

- **Interface text** lives in `src/renderer/src/i18n/`. English is the source, in
  `en/<namespace>.ts` (one file per feature folder), and every other language is a folder with
  the same files. `t('namespace.key')`, `useT()` and `rich()` read it; keys are type-checked.
  The rules for adding text are in [`src/renderer/src/i18n/README.md`](../src/renderer/src/i18n/README.md):
  whole sentences with `{placeholders}`, plural objects, nothing resolved at module top level.
  A missing message reads in English. `es-419` is written as the differences from `es`
  (`LANGUAGE_BASE` in `i18n/runtime.ts`). The core's file dialogs have their own small table,
  `src/shared/main-text.ts`, mirrored in `src-tauri/src/main_text.rs`.
- **Pokémon terms** go through the accessors in `src/renderer/src/i18n/terms.ts`
  (`speciesName`, `formFullName`, `typeName`, `abilityName`, `ballName`, `gameName`,
  `locationName` ...). English comes from the datasets; each other language loads
  `data/terms/<language>.json` when it is chosen. See [DATA.md](DATA.md).

The save always stores the datasets' English labels (an entry's method and location) and the
user's own text as typed. Translation happens only when something is shown, so a save reads the
same in every language. Never write translated text into the save or compare stored text with
translated text.

`src/renderer/src/i18n/parity.test.ts` guards the translations: every translated message must
belong to an English key, keep its placeholders and tags, and carry the plural forms its
language needs. Languages listed in `COMPLETE` there may not miss a key.
`PELAGIX_I18N_REPORT=1 npx vitest run src/renderer/src/i18n/parity.test.ts` lists what a
language still lacks.

The language pop-up (`src/renderer/src/shell/LanguagePrompt.tsx`) opens while the save has no
language. Smoke runs always get English, so it never blocks them.

## Tests

```
npm run test:all
```

- **Vitest**, in a Node environment: 1,701 tests in 66 files at the time of writing, in `src/`,
  `scripts/` and `tools/`. They cover the logic: slot rules, progress, encounter handling,
  achievements (including that every one of them can be earned on the real datasets), search, the
  entry editor's draft handling, the page models, the save store, the bridge, the release
  manifest, and the data tools.
- **Rust**: 214 tests: the save, the sprite protocol, the validation, the updater's state machine
  and manifest, the portable reader, the installer settings and the release files.

There is no DOM test environment, so components are not tested automatically. What is on screen
is checked by running the app.

## Packaging

```
npm run dist
```

builds the save reader, then runs [`scripts/dist.ts`](../scripts/dist.ts), which builds the app
twice (installed and portable) and writes to `dist/`:

| File | What it is |
| --- | --- |
| `Pelagix-<version>-setup.exe` | Tauri's NSIS installer, x64, per user (no administrator rights), in the app's languages. Signed for the updater. |
| `Pelagix-<version>-portable.exe` | The single-file portable exe, with the save reader inside it. |
| `latest.json` | The updater manifest: the version, the setup exe's address on GitHub and its signature. |
| `latest.yml` | The same news for the 0.x (Electron) copies, in electron-updater's format: the version, the setup exe's name, size and SHA-512 ([`scripts/release/electron.ts`](../scripts/release/electron.ts)). |

- The version comes from `package.json` only; `tauri.conf.json` reads it from there. Change it
  with `npm version <x.y.z> --no-git-tag-version`.
- The installer is signed with the updater's private key, which `dist.ts` passes to Tauri by path
  only, in `TAURI_SIGNING_PRIVATE_KEY` (default `%USERPROFILE%\.pelagix-keys\pelagix-updater.key`,
  no password). It never opens the key itself. It then checks the signature against the public
  key in `tauri.conf.json` before writing `latest.json`.
- `-- --notes <file.md>` fills `latest.json`'s notes, which the app shows only when it cannot
  get GitHub's release notes; without it they point at the release page.
- `-- --test-identity [--version <x.y.z>]` builds the release tests' "Pelagix Test" instead
  (`tauri.test.conf.json`), into `dist-test/<version>/`, its `latest.json` pointing at a local
  server on 127.0.0.1:47613. Never publish those.
- WebView2 is not bundled: the installer downloads Microsoft's bootstrapper when a computer lacks
  it.
- The executables are **not code-signed** with a Windows certificate.
- Nothing is uploaded.

## Importing from a game save

`tools/save-reader` is a small .NET 10 console program on PKHeX.Core. Given the path of a save
file it prints one JSON document: the save, and every Pokémon in the party and the boxes with
PKHeX's legality match for how it was first obtained. It only reads the file.

- It is published as a trimmed, self-contained single file (about 16 MB).
  `npm run reader:build` copies it to
  `src-tauri/binaries/pelagix-save-reader-x86_64-pc-windows-msvc.exe`, the name Tauri's
  `externalBin` expects.
- **Installed**: the setup puts it beside `Pelagix.exe`.
- **Portable**: it is built into the exe (`portable_reader.rs`) and unpacked on first use to
  `%LOCALAPPDATA%\Pelagix\save-reader\<version>\`. Before every run its SHA-256 is checked
  against the value recorded at build time (`build.rs`) and the file is rewritten if it differs;
  the file is held open while it runs. Folders of other versions are removed.
- `game_save.rs` runs it (no shell, a timeout, an output cap) and checks every field of what
  comes back. The core opens the file dialog itself, so the page never passes a path.
- `src/renderer/src/features/gamesave` turns the result into preview rows and entries, through
  the same functions the entry editor uses. Each imported entry keeps the reader's
  `fingerprint`, which is how a second import recognises it.
- The encounter kinds in `tools/save-reader/Pokemon.cs` repeat the rules of `tools/extractor` by
  hand. Change them together.

## Updates

An installed copy updates itself from the GitHub releases of `HydrosPlays/Pelagix`. The contract
with the page is `UpdateState` in [`src/shared/api.ts`](../src/shared/api.ts): the core owns the
state and always sends the whole snapshot.

| Mode | When | What it does |
| --- | --- | --- |
| `auto` | A built exe with Tauri's `uninstall.exe` beside it and a valid updater configuration | Checks, downloads, verifies the signature, installs. |
| `manual` | The portable exe, or an exe run from a build folder | Checks and shows the notes; the button opens the release page. Never downloads. |
| `off` | `npm run dev`, `PELAGIX_SMOKE=1`, or not Windows | Nothing: no request, no timer, no file. |

- **Core** (`src-tauri/src/updates`): `service.rs` is the state machine; `model.rs` holds the
  rules (mode, snapshots, what to show after an update); `releases.rs` reads GitHub's release list
  for the notes; `manifest.rs` and `installer.rs` drive tauri-plugin-updater; `version.rs`
  compares versions; `store.rs` reads and writes `updates.json` and `updates.log`.
- **The manifest**: the updater reads
  `https://github.com/HydrosPlays/Pelagix/releases/latest/download/latest.json` and accepts only a
  setup whose minisign signature matches the public key in `tauri.conf.json`. A release build
  accepts no other address.
- **Interface** (`src/renderer/src/features/updates`): the watcher that decides when a window may
  open by itself, the changelog and What's-new windows, the rail marker, and a dependency-free
  Markdown parser and renderer (`markdown.ts`, `render.ts`). Release notes are untrusted text:
  they are never rendered as HTML, and links are `https` only.
- **Timing**: the first check about 12 seconds after the page loads, then every six hours, only
  while the automatic check is on. With it off, the app sends no update request of its own.
- **Installing**: the page flushes the save, the core waits for it to reach the disk, and only
  then starts the setup in passive mode (a progress window, no questions), which reopens the app.
  The setup folders the updater leaves in `%TEMP%` are removed on a later start.
- **Seeing the windows without a release**: a development run is in mode `off`. The development
  page `#/_kit` has previews of every update state.

## Moving users from 0.x

The installer's hook, [`src-tauri/nsis/installer-hooks.nsh`](../src-tauri/nsis/installer-hooks.nsh),
runs before the files are copied:

1. It looks for the Electron install by the per-user uninstall key electron-builder derived from
   `com.pelagix.app` (`00399ba2-579d-5754-a9bc-eeb6d37e4983`; `release.rs` recomputes it).
2. If that copy is running, it closes it through the Restart Manager, asking first unless the
   install is silent.
3. It runs the old uninstaller silently, with `--updated`, which keeps `%APPDATA%\Pelagix`. As a
   guard, it copies `save.json`, `updates.json`, `window.json` and the backups first and puts them
   back should they be gone.
4. It removes electron-updater's cache, `%LOCALAPPDATA%\pelagix-updater`.

After a silent install it also stores the installer language, so that the first passive update
does not stop at the language selector. On uninstall it removes the portable exe's unpacked save
reader. The save is never removed.

**The update from inside 0.x.** The 0.x versions learn of new versions from `latest.yml` in the
newest release, through electron-updater, so every release carries one (`npm run dist` writes it).
An installed 0.x copy then offers the new version, downloads the setup exe in full (there is no
`.blockmap`, so electron-updater falls back to a full download), checks its SHA-512 against
`latest.yml` (0.x has no publisher name configured, so no Windows code signature is asked for),
and starts it as `--updated /S --force-run` from `%LOCALAPPDATA%\pelagix-updater\pending\`:

- `/S` makes the setup silent; the hook above closes the old copy without asking.
- `--force-run` is how electron-updater asks for the app to be opened afterwards. Tauri's setup
  only does that for `/R`, so `NSIS_HOOK_POSTINSTALL` opens it for `--force-run` when there is no
  `/R` (and passes on `/ARGS`, as `/R` does).
- The hook cannot delete the setup exe it is running from, so the new app removes what is left of
  `%LOCALAPPDATA%\pelagix-updater` 30 seconds after its first start
  (`remove_electron_updater_cache` in `src-tauri/src/updates/installer.rs`).

A 0.x portable copy shows the offer with a button that opens the release page. Per-machine
Electron installs (made with administrator rights) are not removed by the hook.

## Releasing

Users see the release description as the changelog inside the app, so write it for them, in
Markdown (headings, lists, tables, bold, italics, code and links are rendered; images become
links; HTML is shown as text).

1. Set the new version: `npm version <x.y.z> --no-git-tag-version`.
2. Run `npm run dist` once (about five minutes).
3. On GitHub, create a release with the tag exactly `v<version>`, for example `v1.0.1`, and paste
   the description. A draft is fine while you upload.
4. Upload these four files from that same run of `npm run dist`, without renaming them:
   `Pelagix-<version>-setup.exe`, `Pelagix-<version>-portable.exe`, `latest.json` and
   `latest.yml`.
5. Publish it as a normal release: not a pre-release, and marked as the latest.
6. Check that `https://github.com/HydrosPlays/Pelagix/releases/latest/download/latest.json` and
   `.../latest.yml` open.

What goes wrong otherwise:

- **A newest release without `latest.json`** makes the update check of every installed copy fail
  until the file is added. Without `latest.yml`, 0.x copies say the release is not ready yet.
- **A `latest.yml` from a different build than the uploaded setup exe** fails 0.x's checksum.
- **A `latest.json` from a different build than the uploaded setup exe** fails the signature
  check, and the download is rejected. Never rebuild between uploading the files.
- **A pre-release or a draft** is not seen by the updater.
- **A lost private key** means installed copies can never update again; they can only be
  reinstalled by hand. Keep a backup of `%USERPROFILE%\.pelagix-keys\pelagix-updater.key`
  somewhere safe, and never commit it.

## Assets

- `tools/make-assets.py` draws the app icon into `src-tauri/icons/` and derives the logo sizes and
  game icons used by the interface: `python -I tools/make-assets.py <project root> [icon|logo|games|all]`.
- `games/` holds the 46 game icons as supplied; the copies the app ships are in
  `src/renderer/public/games/`.
- The pictures in `docs/screenshots/` are taken by `npm run screenshots` from the release build,
  on a generated demo collection: see [`tools/screenshots/README.md`](../tools/screenshots/README.md).
