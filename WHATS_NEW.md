# What's New in SkyPath

A summary of recent highlights, improvements, and fixes in **SkyPath**.

---

## v0.2.0

### New Features & Enhancements
- **Windows Installer (`SkyPath-Setup`):** Per-user Inno Setup installer (`%LOCALAPPDATA%\Programs\SkyPath`) with Start Menu & optional Desktop shortcuts alongside the portable `.exe` and `.zip`.
- **Objects Left Drawer & Telescopius CSV Support:** Dedicated **Objects** slide-out tab under **Locations** to add, reorder (drag handle or Up/Down arrows), toggle visibility, change colors, delete, and **Import / Export** Telescopius & N.I.N.A.-compatible CSV object lists (plus drag-and-drop `.csv` files).
- **Remember Window Size & Position:** SkyPath now restores your window size, screen position, and maximized state automatically between sessions.
- **In-App Update Notes:** Startup update checks now display a What's New summary directly in the app when a newer GitHub release is available.

### UI & Usability Polish
- **Brighter Dark & Red-Mode Text:** Improved text and hyperlink contrast across panels, tables, and the About guide.
- **Compact Calendar Date Picker:** Fixed calendar popup sizing and removed the redundant Midnight button.
- **Cleaner Main Object Table:** Renamed the first column to **Color**, moved visibility/delete controls into the **Objects** drawer, and widened `RA / Dec` so full declination seconds never clip.
- **Unified Location Save & Cancel:** All location and custom horizon edits (including `.hrz` imports) now activate **Save** and **Cancel** consistently.

---

## v0.1.0 — Initial Release

- **All-Sky Polar Chart (Sky View):** Full-height dome chart (`N` top, `E` left, `S` bottom, `W` right) with 8-point compass labels, 30°/60° altitude rings, N–S meridian line, and precessed **Polaris** reference marker.
- **Dynamic Sky Brightness & Timeline Scrubber:** Smooth sky dome and scrubber gradient transitioning through Daytime, Civil/Nautical/Astronomical Twilight, Astronomical Darkness, and Dawn with Play/Pause animation.
- **Hybrid Deep Sky Object Catalog:** Embedded **OpenNGC** catalog (13,372 Messier, NGC, IC, and addendum objects) with instant offline autocomplete plus automatic **CDS Sesame / SIMBAD** online fallback and local caching.
- **Moon Overlay & Object Table:** Solid white Moon path, illumination %, pinned Moon row at the top of the table, combined `Rise / Set` column, and optional `Moon angle`, `Transit`, `At Time`, and `Dark h` columns.
- **Remote Observatories & Custom Horizons:** Named observing sites with North American DST-aware timezone abbreviations (`EST/EDT`, `CST/CDT`, `MST/MDT`, `PST/PDT`), plus **Flat**, **Uniform**, **36-point manual (0°–350°)**, and **N.I.N.A. `.hrz` import** custom horizons with adjustable silhouette shading.
- **Left-Edge Slide-Out Tabs & Red Night-Vision Mode:** Expandable left rail for **Locations**, **Options**, and **About**, configurable text scaling, and dark-adaptation-friendly Red Mode.
