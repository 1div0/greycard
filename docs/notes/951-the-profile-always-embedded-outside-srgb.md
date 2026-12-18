# §951. The profile always embedded outside sRGB

Issue 555. An export in a wide space with **Embed profile** off was a
file no program could show right: with no profile, every viewer reads
it as sRGB, flat and washed out. The switch only ever made sense for
sRGB, where leaving the profile out saves a few kilobytes and loses
nothing.

**The switch now decides only for sRGB.** `Settings::embeds_profile()`
is the one rule: the stored choice where the file is written in sRGB,
always on elsewhere. The one writer asks it, and so do the export's
fingerprint and the line the XMP keeps of the export.

- **A grey WebP** is written as sRGB, the format holding no grey, so
  the switch still decides for it.
- **A profile file of one's own** is embedded always, an sRGB one
  among them: it was chosen, and embedding it costs nothing.
- **The stored choice is kept.** Presets and settings are not
  rewritten; outside sRGB they behave as if the switch were on, and it
  shows on and greyed. What it shows is set from the export's own
  settings, not a second copy of the rule in the window, so a space
  name this build does not know, which is written as sRGB, leaves the
  switch free.
- **Overwrite if changed** redoes once the files written outside sRGB
  with the switch off: the broken ones. An sRGB export's fingerprint is
  the same as before; a test holds both values for this version.
