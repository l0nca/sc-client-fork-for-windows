# Public test notes

Windows x64, Tauri 2.13.1 with the installed WebView2 runtime. These are measurements on one machine, not universal performance guarantees.

- Initial build: three automated navigation policy tests passed; the official public home page loaded in about 0.57 seconds. Guest idle private working set: 202–207 MiB; CPU 0–0.92%; sampled GPU utilization 0%.
- Daily build: the same three automated tests passed; local test page and guest public home page loaded. After 30 seconds idle, private working set of the eight-process tree was 180–182 MiB; CPU 0–1.42%; sampled GPU utilization 0%. First guest run temporarily reached about 396 MiB. Test processes terminated after closing.
- User manually confirmed valid account sign-in and official playback on the initial build.
- The daily build uses the same local playback profile. Navigation menu interaction, account session persistence in the daily build, playback performance, direct comparison with the official Desktop Player, and gameplay FPS are not independently verified. Results from the two builds used different sampling conditions, so they are not a controlled benchmark.

Automated tests use synthetic navigation inputs and local test pages. The application does not fetch or record audio outside the official player, and no credentials, session logs, or personal account information are included in this repository.
