# Focus points

Most cameras record where they focused. LightCraft reads that point from the file, draws it over the photo and
zooms to it, so checking whether the subject is sharp takes one key while culling. Lightroom shows no focus points
(photographers add plug-ins for it); this goes beyond parity (tracker row `LR-VIEW-FOCUSPOINT`).

## Using it

- **View ▸ Loupe Overlay ▸ Focus Point** (⌥F; `view.focusPoint {on?}`) marks where the camera focused in Detail,
  Compare and Survey. The shape follows the AF area: a cross for a single point (Spot, 1-point, Flexible Spot,
  Center), a square for each in-focus frame of a wide or zone area (Whole Area AF, Zone, Wide). The colour follows
  the focus mode: cyan for continuous AF (Servo, AF-C), green for everything else (One-shot, AF-S, AI Focus, DMF,
  or a mode the camera does not state). With no area named, one frame is a cross and several are squares. The Info
  panel's Focus row names the mode and area in words, so the colour is never the only signal. Each recorded
  in-focus frame follows Rotate, flips and the crop. The overlay falls back
  to a single box when the catalog has only that box. The app saves this setting and starts with it off.
- **View ▸ Loupe Overlay ▸ Zoom to Focus Point** (`view.zoomToFocus {on?}`, on by default): Toggle Zoom (Z or Space) zooms in
  centred on the focus point instead of the last position. A click on the photo still zooms where you click, and a
  photo without a focus point zooms as before. On by default because it changes nothing for photos without a point,
  and for those with one the focus point is what a 1:1 check is for. In Compare the two panes share one pan, so Z
  centres on the active photo's point; per-pane focus zoom is a follow-up.
- **Info panel**: a *Focus* row says how the camera focused, e.g. `AF-C · Wide · Animal Eye Tracking` (focus mode,
  the AF area set on the camera, and what it tracked when the camera says).
- **Agents**: `photo.inspect` (and the MCP `lightcraft://photo/active` resource) returns it as `meta.focus`:
  `{rect: {x0, y0, x1, y1}, frames?, mode?, area?, tracking?}`. The enclosing `rect` and the optional array of
  individual `frames` both use the upright (EXIF-oriented) photo's normalized coordinates, with y down.
  Photos without one have no `focus` key. `view.zoomToggle` replies `{focus: [x, y]}` (the pan it centred on) when it
  zoomed to one.

The point is read when a photo is imported. Photos imported earlier get it in the background (below). It is
read-only camera data: never written to XMP, and absent from the catalog JSON when unknown, so older catalogs read
unchanged (no catalog format change).

## Photos imported earlier

A library imported before focus points or individual R10 frames were read gets them by itself. When a library opens,
LightCraft reads the eligible photos in the background, with a
**Reading focus points** row in the activity stack (n of N; ✕ stops it). **Photo ▸ Metadata ▸ Read Focus Points**
(`photo.readFocusPoints`) starts the same job by hand. Photo ▸ Reload from Disk also fills missing focus data, but it
re-reads and hashes whole files and runs while you wait, so it is for a few photos, not a library.

- **What is opened**: photos in the library with no point yet (supported Sony ARW or JPEG, or Canon EOS R10 or R8 Mark II CR3),
  and R10 CR3 photos with a stored enclosing box and no individual frames.
- **What is read**: the header ranges that hold the focus data (`lightcraft_meta::focus::read_header`). For
  Sony this walks the TIFF header and
  IFD0 (Make, Model), the Exif IFD (the MakerNote entry), the maker note's IFD and the values of the focus tags; in a
  JPEG, the segments up to the Exif one — asking only for the ranges the bytes read so far point at, and decodes them
  with the same code as a whole-file read. On the α1 and the A7S III everything sits in the first 16 KB, so one 32 KB
  read per photo does it (instead of 50–120 MB). Rounds (12), bytes (2 MB) and the file size are bounded; a file that
  wants more is treated as having no point. On 109 real α1 / A7S III ARWs (83 with a point) the header read gave the
  same point as the whole-file read for every file. The R10 reader supplies the first 64 KiB to the shared CR3
  parser. It can extend that prefix to the 2 MiB header limit if a metadata box falls outside it.
- **Pace**: one file at a time on one worker thread (the drive may be a spinning disk), in path order so neighbouring
  files are read together. Nothing new is read while you drag, type or scroll, and it rests briefly between files
  while you are around, so your own previews come first. Measured on a 5400 rpm USB drive, cold cache, 200 α1 / A7S III
  ARWs: 1.9 s (about 100 photos a second, 32 KB each), so a library of 58,796 raws takes about ten minutes at full
  pace instead of re-reading 2.25 TB.
- **Saving**: what was read is committed every 200 photos (or every 3 seconds) as LightCraft's own bookkeeping: no
  undo step, no sidecar written, and only `meta.focus` changes, on a photo that still points at the file that was read.
  A stored box can gain frames when the read gives the same enclosing box. Photos that turned out to
  have no point (manual focus, a centre-only Wide report) are listed in `focus-scanned.bin` beside the library, so they
  are not read again at every launch. The list is headed by the decoder's tag. When the tag changes, the list starts
  afresh and those photos are looked at again. A file that can't be read (an offline drive, a
  file gone or replaced during the read) is not listed, and is tried again the next time the library opens.
- **Resuming**: quitting mid-run keeps what was committed; the next launch reads the rest.
- **Agents**: `photo.readFocusPoints {ids?, wait?}` — without `ids`, every photo not looked at yet; with `ids`, those
  photos, looked at again even if listed. `wait: true` returns when done with `{last: {total, done, found, none,
  unavailable, bytesRead, seconds, cancelled}}` (`lightcraft-cli run --library DIR photo.readFocusPoints wait=true`).
  The app's frame loop calls `focus.pump {pace}`, which also starts the job once per library opening.

## Cameras

The Sony body list lives in `craft_metadata::focus::SONY_MODELS`. The evidence below covers the
**ILCE-1 (α1)** and **ILCE-7SM3 (A7S III)**. LightCraft also reads native 3:2 CR3 files from the **Canon EOS R10** and **EOS R8 Mark II**.

### Sony layout and evidence

Tag identities and value names come from the public ExifTool tag-name documentation (Sony MakerNotes table). No
third-party code was read or ported. Every field was confirmed on real files by comparing LightCraft's decoder with
ExifTool's output, run as a black box: 333 ARWs sampled across four years of a photographer's library (180 α1,
153 A7S III; 12 portrait or upside-down, 54 in APS-C crop or reduced-size modes), with no mismatch in the point, frame or names.

| MakerNote tag | Layout | Notes |
|---|---|---|
| `0x2027` FocusLocation | 4 × int16u: frame width, frame height, focus x, focus y | in the sensor's landscape frame (a portrait shot still says 8640 × 5760); the frame is the image size (5616 × 3744 in α1 APS-C mode) |
| `0x2037` FocusFrameSize | 6 bytes: int16u width, int16u height, then 2 bytes that are zero when no frame was shown | zero in manual focus; one AF-C α1 file had no frame (a small box is drawn: 3 % of the short side) |
| `0x201b` FocusMode | int8u: 0 Manual, 2 AF-S, 3 AF-C, 4 AF-A, 6 DMF, 7 AF-D | |
| `0x201c` AFAreaModeSetting | int8u: 0 Wide, 1 Center, 3 Flexible Spot, 11 Zone, 12 Expanded Flexible Spot, 13 Custom AF Area | |
| `0x2021` AFTracking | int8u: 0 Off, 1 Face tracking, 2 Lock On AF | |
| `0x9402` bytes 0x16 / 0x17 | enciphered: focus mode (low 7 bits) and the AF area mode used (0 Multi, 2 Spot, 3 Flexible Spot, 11 Zone, 14 Tracking, 15 Face Tracking, 20 Animal Eye Tracking, 21 Human Eye Tracking, 255 Manual…) | read only when its focus mode equals `0x201b`'s |

The documentation says the `0x94xx` blocks use "a simple substitution cipher". On the files each byte `p < 249` is
stored as `p³ mod 249` (bytes 249–255 unchanged): ExifTool's decoded AFAreaMode 20 is stored as `0x20`, a decoded
`0x83` as `0x77`. Cubing is a bijection modulo 249 (= 3 × 83), so the inverse is a table lookup.

On the α1 files the box sits on the subject: drawn on the embedded previews, it lands on the bird's eye in eye-AF
shots and follows spot, zone, wide and tracking shots, in portrait and landscape.

### When there is no real point

Nothing is stored (so nothing is drawn and Z zooms as before) when:

- the body is not one of the checked ones, the tags are missing or malformed, the frame size is zero, or the centre
  lies outside its frame;
- **manual focus** (`0x201b` = 0, or the block's area mode is Manual). The camera still records where the AF frame was
  parked: 83 of the 91 sampled manual-focus files carry an off-centre location that says nothing about focus;
- the location is the **exact frame centre while the area used was Multi** (Wide with nothing tracked; without the
  block, Wide with tracking off). The wide area reports the centre when it picked no particular spot; 7 of the 34
  sampled autofocus Multi files did. A centred Spot, Zone or Flexible Spot frame is a choice the photographer made, and
  is kept (49 of the 111 sampled spot and zone files were centred, the camera's default position).

DMF (AF, then manual touch-up) keeps its point.

### Canon EOS R10 layout and evidence

The R10 overlay draws each frame that the camera marks in focus. The catalog also retains the
smallest box that contains them. Zoom centres on that combined box, which can fall between individual frames.
The overlay is absent in manual focus or when the camera records a selection without an in-focus frame.
Other Canon bodies, R10 JPEGs and in-camera aspect crops are outside the verified scope.

The **EOS R8 Mark II** writes the same AFInfo2 layout and is read by the same rule. Its records store 1,053 slots
on the 6000 × 4000 grid. With subject tracking it records one valid slot, the tracked subject's box, with in-focus
bit 0 set; otherwise it records the in-focus grid squares like the R10. A private corpus of 1,239 R8 Mark II CR3 files
(one day, RF 24-105 mm F4L and RF 100-400 mm) covered Whole Area AF, Flexizone Single (1-point), Spot AF, Servo and
One-shot, and manual focus. Frames drawn on the previews of 70 of them, up to 10 for each AF-mode pattern, sat on
the sharp subject in every checked case; the two Whole Area files with no in-focus slot are black frames.
Orientations 1 and 8 were checked; Flexible Zone AF and sharp off-centre Spot AF were not in the sample.

| Field | Layout used | Evidence |
|---|---|---|
| CR3 container | The shared CR3 parser reads `ftyp` with brand `crx ` and locates `CMT1` and `CMT3` inside the Canon metadata UUID in `moov`. Each CMT payload is a separate TIFF stream. | The container notes in `craft_metadata::cr3` at the pinned revision cite ISO/IEC 14496-12 and Laurent Clévy's CR3 notes. All 5,341 tested R10 headers have this box structure. |
| `CMT1` | TIFF IFD0 supplies Make, Model and EXIF Orientation. The reader requires `Canon` and `Canon EOS R10` or `Canon EOS R8 Mark II`. Orientation turns the frame to match the upright photo. | IFD0 and ExifTool agreed across the corpus. The JPEGs confirmed placement in orientations 1, 6 and 8. |
| `CMT3` tag `0x0026` | AFInfo2 stores a byte count, AF area mode, stored and valid slot counts, then the Canon image and AF grid dimensions. | [Canon MakerNotes and AFInfo2](https://exiftool.org/TagNames/Canon.html#AFInfo2). Each sample stores 2,736 SHORT words (5,472 bytes), 651 slots and a 6000 × 4000 grid. The valid slot count varies. |
| AFInfo2 geometry and in-focus flags | Four arrays of the stored slot count hold widths, heights, signed X offsets and signed Y offsets. The in-focus mask follows the four arrays. The least significant bit of each word is first. Offsets start at the image centre. Positive Y goes up. | [Canon AFInfo2](https://exiftool.org/TagNames/Canon.html#AFInfo2) lists the field sequence. [Canon AFInfo](https://exiftool.org/TagNames/Canon.html#AFInfo) documents the EOS coordinate direction. Raw array words and masks agreed with ExifTool 13.55 across the corpus. The embedded JPEGs verified the direction on the R10. |
| `CMT3` tag `0x0001` | CameraSettings word 7 gives focus mode. Modes 3 and 6 are manual. AFInfo2 area 0 also means manual. | [Canon CameraSettings](https://exiftool.org/TagNames/Canon.html#CameraSettings) and [AFInfo2](https://exiftool.org/TagNames/Canon.html#AFInfo2). All 98 manual files had area 0 and focus mode 3. |
| `CMT3` tag `0x009a` | AspectInfo holds the aspect code and crop width, height, left and top. The reader requires the native 3:2 code, zero crop offsets, and matching crop, image and AF grid dimensions. | [Canon AspectInfo](https://exiftool.org/TagNames/Canon.html#AspectInfo), the pinned `craft-raw` CR3 crop notes, and the 6000 × 4000 uncropped records in the corpus. |

LightCraft and ExifTool agreed on which of 5,341 files had an in-focus frame and on the resulting upright bounds.
There were 5,128 boxes, including 2,480 that covered multiple frames. The 213 files without a box included
98 manual-focus files and 115 autofocus files with a selection but no in-focus flag. The header scan read
64 KiB per file. A separate check on 307 whole CR3 files gave the same result as each file's header scan.
The synthetic regression tests generate their TIFF and CR3 test bytes in Rust. The test suite and this change
include no photographs from the private verification corpus.

The earlier Canon contribution by OneSlips documented related behaviour for other bodies in
[LightCraft PR #3566](https://github.com/storytold/lightcraft/pull/3566).

## Code

- `crates/meta/src/focus.rs`: the decoder dispatch and header read. The Sony decoder and header walk live
  in `craft-metadata`. The R10 reader uses the same shared CR3 and TIFF parsers in `crates/meta/src/focus/canon.rs`.
- `crates/meta/tests/it/canon_focus.rs`: regression tests for the R10's in-focus frames, orientation, supported
  crop, and bounded header read.
- `crates/engine/src/focus_scan.rs`: the background job (`photo.readFocusPoints`, `focus.pump`) and
  `crates/engine/src/tests/focus_scan.rs`, with an opt-in comparison over real files
  (`LIGHTCRAFT_FOCUS_FILES=<a list of paths>`); `crates/ui-egui/src/focus_scan.rs` drives it from the frame loop.
- `crates/ui-egui/src/panels/detail.rs` (`focus_box`, `focus_pan`, `draw_focus_point`): mapping through the user's
  rotation and crop, the overlay, and the zoom target; `crates/ui-egui/src/tests/focus_point.rs`.
