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
