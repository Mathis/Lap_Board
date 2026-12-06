# Handoff

Latest change: own announcements played by hand, on the Announcements page.

- sound.rs: CustomCue {title, text, tone} and SoundSettings.custom (max CUSTOM_MAX = 30), saved in sound.txt as "custom\ttitle\ttext\ttone". The settings now have parse() and to_text() (load/save use them).
- announce_page.rs: below the event list (always visible, its own scroll box) is the "MY OWN ANNOUNCEMENTS" section: name, text, "with signal tone", ▶ Play, delete, "+ New announcement".
  - Playing always works, even with sounds off (tone via Cue::Test, voice via speak) and is logged. Nothing plays by itself.
  - "Reset all to standard" keeps the own announcements.
- The event list is shorter (about 6 rows visible, it scrolls).
- Test aid: --announce --own-announce. 58 tests pass; rebuild_check passed. Not heard on a real speaker.

Earlier: driver profile pictures, new board blocks, own logo and background.

NOT DONE: the earlier refuelling request (consumption differs per driver, cars refuel at different speeds).

Traps:
- If the app is running, build with --target-dir target/side.
- "＋" is not in the UI font; use "+".
- Use the Edit tool for source edits.
