# README screenshots

```
npm run screenshots
```

builds the app (`npm run build`), starts `src-tauri/target/release/Pelagix.exe` on a demo save
and writes the pictures to `docs/screenshots/` (1440 x 900 PNG, about a minute and a half, needs
a network connection for the sprites). Your own save is never touched: the run uses a scratch data
folder in `%TEMP%\pelagix-screenshots\data`, of which only the downloaded sprites are kept
between runs. The window opens outside every display and never takes the focus, so a run does
not get in your way.

Options go after `--`: `--only 04,05` (shots whose file name starts with one of these),
`--no-build` (use the exe as it is), `--fresh` (download every sprite again), `--out <folder>`.

## How it works

- `shots.mjs` says, per file, how to reach the state it shows: addresses, real clicks and key
  presses, sent over the DevTools protocol by `stage.mjs` and `cdp.mjs`.
- `app.mjs` starts the release build with the app's own test switches: `PELAGIX_DATA_DIR` (the
  scratch folder), `PELAGIX_TEST_OFFSCREEN=1` (the window off screen) and WebView2's DevTools
  port through `WEBVIEW2_ADDITIONAL_BROWSER_ARGUMENTS`, together with the switches that keep an
  off-screen page drawing at full rate. From outside it sets only the page's size (1440 x 900 at
  a display scale of 1, through the protocol's device metrics, so your displays do not matter),
  an `updates.json` that turns the automatic update check off and counts this version as already
  run (no request, no What's new window), and the page clock: pinned to the demo save's "today"
  (9 October 2026, 19:30), so dates, streaks and the greeting do not depend on the day you run it.
- The app is started on an empty save; the demo save is then put in place and the page loaded
  again, so the app itself validates the save on that load. The run stops if the app reports
  anything about it (an entry it had to repair or drop, an achievement the save should already
  hold), checks that the Journal counts every entry, and at the end checks that the app left the
  entries and the achievements in the save file as they were given. It closes the app with the
  window's own close button, so the last save reaches the disk the normal way.
- Before each picture `stage.mjs` waits for fonts, for every visible sprite (a failed download is
  retried by entering the page again), for loading placeholders to go, for the assistant to finish
  its line in the top bar, and for animations, count-ups and scrolling to finish. It refuses to
  take a picture with a warning in the top bar or a notification on screen, and notes any text
  that is cut short with an ellipsis.
- Text is matched in any case: the Smart Dex sets buttons in capitals.
- `png.mjs` re-compresses the pictures without changing a pixel.

The pictures are of the page only. The Smart Dex frame, its window buttons included, is part of
the page, so it is in every picture; the window's shadow is not. Two runs give the same pictures
to the eye, not to the byte: a few icons land half a pixel differently.

Most shots are in the Heat shell on the Holo screen. `15-light-theme.png` is the Light screen in
the Frost shell and `20-appearance.png` is in the Wash shell; each shot sets its look in
Settings → Appearance the way a user would, and the next one sets it back.

## The demo save

`demo-save.mjs` builds it from the datasets in `src/renderer/public/data`, the same way every time
(`node tools/screenshots/demo-save.mjs [out.json]` prints its figures and optionally writes it).
Trainer "Hydro", default Living Dex rules, a year of collecting (1 November 2025 to 9 October
2026, ending on a nine-day streak):

- 389 entries of 310 species from 45 games on nine systems, in 30 kinds of ball;
- boxes 1 to 4 of the Living Dex nearly full, boxes 5 to 7 partly, then a spread over all nine
  generations;
- 20 shinies, 30 regional-form entries, 10 Unown letters, 9 Vivillon patterns, 5 Alcremie (cream
  and sweet), both genders of several Pokémon, 2 Gigantamax and 7 Alpha entries;
- Pikachu from six games, Eevee from four; 14 nicknames and 13 notes;
- every entry caught before 1 May 2026 (182 of them) stored in Pokémon HOME, so the HOME Dex has
  something to show;
- 93 achievements, unlocked between 1 November 2025 and 26 September 2026.

Every entry stands on a record of the datasets (an encounter row, an evolution or a breeding
record of that form in that game): game, method, location, level range, fixed ball, fixed gender
and shiny lock come from it, and a ball that is not fixed is one the datasets list for that game.
Every entry is also logged in a game where the app itself calls that form obtainable: nothing is
evolved or hatched in a game where it, or what it evolves from, is event only or transfer only.
The hand-picked entries at the top of the file name such a record, and the script stops when the
datasets no longer contain it or no longer call it obtainable. Three gifts (Psyduck, Gligar,
Squirtle) are the exception: they are logged under the side game their record names as the
source, Pokémon Stadium, Stadium 2 and HOME, which have no Pokémon of their own. Made up:
nicknames, notes, dates, the choice among possible balls and genders, the level of evolved
Pokémon and the storage location. The figures above change when the datasets are rebuilt.

The achievements are not made up. `unlock-history.mjs` replays the collection, catch by catch in
the order it was logged, through the app's own achievement engine
(`src/renderer/src/domain/achievements`, loaded through Vite as the unit tests load it), and dates
each achievement to the catch that earned it. A save without them would be given all of them on
its first load, dated to the day the pictures are taken.

Timestamps in the save are local wall-clock times, so the dates and times in the pictures do not
depend on the time zone of the computer that takes them.
