# Public test notes

Windows x64, Tauri 2.13.1 with the installed WebView2 runtime. These are measurements on one machine, not universal performance guarantees.

- Initial build: three automated navigation policy tests passed; the official public home page loaded in about 0.57 seconds. Guest idle private working set: 202–207 MiB; CPU 0–0.92%; sampled GPU utilization 0%.
- Daily build: the same three automated tests passed; local test page and guest public home page loaded. After 30 seconds idle, private working set of the eight-process tree was 180–182 MiB; CPU 0–1.42%; sampled GPU utilization 0%. First guest run temporarily reached about 396 MiB. Test processes terminated after closing.
- User manually confirmed valid account sign-in and official playback on the initial build.
- The daily build uses the same local playback profile. Navigation menu interaction, account session persistence in the daily build, playback performance, direct comparison with the official Desktop Player, and gameplay FPS are not independently verified. Results from the two builds used different sampling conditions, so they are not a controlled benchmark.

Automated tests use synthetic navigation inputs and local test pages. The application does not fetch or record audio outside the official player, and no credentials, session logs, or personal account information are included in this repository.

## v0.2.0 signed updater

- The x64 application and per-user NSIS installer were built with Tauri CLI 2.13.1. Tauri Updater 2.14.1 verified the signed release package and the advertised version from `latest.json`. All three SHA-256 digests matched `SHA256SUMS.txt`.
- All seven Rust tests passed. Tests rejected a modified installer, an invalid detached signature, a replaced version and installer URLs outside the release repository. A check with the official host unavailable inside the test process returned an error. Production has one GitHub endpoint, no WebView permissions for updater or dialog commands, and a native confirmation before download and another before install and restart.
- The bundled release EXE was checked as PE x64 and launched successfully in isolated `--smoke` and `--guest` modes. The existing player and its profile were left in place. No music was played by the tests.
- Windows reported the installer as `NotSigned` for Authenticode. The detached Tauri updater signature is present and verified.
- The GitHub manifest endpoint returned HTTP 404 before publication. The installer was not run against the current Windows user. Published delivery, native dialog clicks, installation, restart and session preservation after upgrade still need an isolated end-to-end test. Version 0.1.0 needs a one-time manual upgrade.

## v0.3.0 native navigation shell

The Windows sidebar is built from native controls and is 136 logical pixels wide. The shell hosts one WebView2 containing the official site and player. The sidebar provides Back, Forward, Home, Feed and Library. A section shortcut opens an official document in the same WebView and can stop current playback. Selecting the section already open avoids another navigation.

### Verification

- The final PE x64 application opened its local smoke page and verified the native sidebar and the WebView2 client bounds on the actual window. The public guest page also started and exited normally. The installed application and its user data were left in place.
- All 12 release tests passed. They cover native button notifications on owned test controls, resized native controls, DPI-adjusted viewport dimensions, fixed official routes, and avoiding repeat navigation. The computer-use service twice timed out while attaching to the test window. A visual click-through and an interactive drag-resize were not confirmed.
- Official unauthenticated HEAD requests returned 200 for `/discover` and 401 for `/feed` and `/you/library`. Authenticated pages were not opened by the tests.
- The normal WebView2 data directory and the updater identity remain the same. Guest mode still uses a separate InPrivate profile. The shell leaves sign-in challenges visible and uses the installed WebView2 runtime’s normal settings. CAPTCHA recurrence in a signed-in session was not tested.
- The NSIS installer, detached updater signature, manifest and SHA-256 list were generated using the existing signing key. Tauri verified the actual bytes and rejected a modified installer, invalid signature and mismatched release version. Windows Authenticode was absent. No installer or upgrade was run over the existing installation.

### Guest resource samples

Same Windows PC, same public homepage in separate InPrivate guest mode, and the same nominal window size. Six samples of the whole process tree started 30 seconds after the document title was available. Tests were sequential, without music or a Cargo build during sampling.

| Run | Time to document title | Processes | Private working set | Private commit | Machine CPU | GPU at sample times |
| --- | ---: | ---: | ---: | ---: | ---: | ---: |
| v0.2.0 first control | 0.57 s | 12 | 304.1–306.8 MiB | 478.6–486.1 MiB | 0–0.42% | 0% |
| v0.3.0 | 0.50 s | 8 | 181.4–183.8 MiB | 312.6–315.2 MiB | 0–2.25% | 0% |
| v0.2.0 repeat control | 0.67 s | 8 | 183.6–185.9 MiB | 324.9–332.8 MiB | 0–2.33% | 0% |

The matched eight-process runs showed similar private working sets. The public site varied substantially between the two control launches. These samples cover a guest page at rest, without playback or a signed-in session.

## v0.3.0 pre-release navigation confirmation

The native sidebar and Navigation menu now require confirmation before Home, Feed, Library, Back, Forward, or Refresh can load another document. The warning explains the possible interruption to playback. Cancel is the default. Repeated requests for the current section do nothing, and the original command is discarded if the page URL changes while confirmation is open.

The host leaves SoundCloud's links and SPA handlers untouched. It uses the fixed official destinations only after confirmation. There is no injected site JavaScript, remote capability, new endpoint or change to the WebView2 profile or CAPTCHA.

- All 13 tests passed against the replacement staging. The isolated native WebView2 test activated a bundled same-document anchor and checked the retained document marker and unchanged navigation count. A simulated cancellation kept the local page, while explicit confirmation loaded the expected second local document. The route and resize tests also passed.
- The final release EXE loaded the isolated local smoke page and verified the native panel and WebView bounds. The visual automation service timed out twice. Physical confirmation dialog clicks and live authenticated SoundCloud playback were not tested.
- The previous staging installer, signature, manifest, checksums and EXE were archived locally before replacing the release set. The old installer checksum matched after archiving. The new NSIS package passed Tauri signature, version binding and tamper checks, and the SHA-256 list matched its contents. No installer was run and nothing was published.

## v0.3.1 interface correction

Restores the single official-site WebView2 window and the earlier navigation menu while retaining signed updates and the existing profile. The redundant native sidebar and confirmation dialogs are removed. All seven navigation and updater tests passed, including validation of the signed NSIS package and rejection of tampered files, signature and version. The final executable loaded the isolated local smoke page and then exited. The live player was not closed or modified; authenticated playback, installation and end-to-end update remain user tests.
