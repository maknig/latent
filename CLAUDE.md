# CLAUDE.md

Rust port of the Qt/C++ analog-film archive app in `../filmarchiv`. It is schema-driven, has no database, and the UI is egui (eframe/egui 0.31) with a native and a wasm build. Table and field labels come from the schema (default schema: German, e.g. Rollfilme, Datum, Kamera); the app's own buttons and labels are English or German (View > Language, stored in eframe storage, default English).

## Layout

Cargo workspace (resolver 2):

- `crates/schema` (`latent-schema`): `Schema`, `Table` (optional `role`: `TableRole::Film` / `Enlargement`), `Field`, `FieldType` (Id, Int, Float, Bool, Date, Time, Text, Enum, Images, ImageRef). JSON in/out and validation.
- `crates/data` (`latent-data`): `Value`, `Row`, `TableData`, `Store`, CSV/JSON I/O. The `fs` module has atomic save, `import_image` and unused-image listing.
- `crates/engine` (`latent-engine`): `Engine` (insert/update/delete, undo/redo) and `view(table, &Query)`. `Query` has sort, search, column filters, enum equals and ranges.
- `crates/i18n` (`latent-i18n`): `Lang`, global `set_lang`/`lang`, `tr("English text")`, `tr_str` (non-literals), `tr_fmt!("… {n}", n = x)`. The English text is the key; the German table is `src/de.rs` (sorted, checked by a test); a missing entry falls back to English. New UI text needs a German entry there. Schema labels and archive data are not translated.
- `crates/ui` (`latent-ui`): the egui `App` (`lib.rs`), thumbnails (`images.rs`) and the dark theme (`apply_theme`).
- `crates/image-edit` (`latent-image-edit`): pixel code without UI, native-only: 16-bit `RawImage`, `tone::Adjust` (exposure, black/white, midtones, contrast, darks, whites, warmth, tint, saturation), `clarity`, `sharpen`, `heal` (dust), crop/rotate, TIFF/PNG/JPEG I/O. Copied from `../latent-scan/crates/latent-image-edit` (keep both in sync).
- `crates/image-edit-ui` (`latent-image-edit-ui`): egui parts of it, native-only: `editor` (`Edits`, `EditorState` with the 2048 px 16-bit preview, the "latest wins" render thread and heal cache, `apply_file`, `load_async` / `apply_async`), `sliders` (grouped sliders, preset row), `presets`, `form`, `histogram`, `preview`, `edit` (`.originals` backup/restore). Copied from latent-scan's `latent-image-edit-ui` minus its editor window and canvas (the image view here draws the picture and overlays itself); keep in sync.
- `crates/vision` (`latent-vision`): native-only ONNX models (`ort`, `Model` trait, `OnnxModel`), cosine/HDBSCAN, embedding cache. Models live in `<archive>/models/<name>.onnx` + `<name>.json` (`size`, optional `mean`, `std`, `output`); embeddings are cached in `latent.vision.json`. UI: image strip context menu "Find similar images" (`crates/ui/src/similar.rs`). Image view "Auto tags" (`crates/ui/src/tagger.rs`) merges tags of similar tagged images with CLIP zero-shot scores of the archive's tags; CLIP needs `clip-image.onnx`+`.json` (`"kind":"clip-image"`), `clip-text.onnx`+`.json` (`"kind":"clip-text"`) and `tokenizer.json` in `models/`, optional `tag_prompts.json` (tag -> English prompt). The CLIP vocabulary besides the archive's tags is `default_tags.json` in the archive (`[{"tag","prompt"}]`, generated once from a vision LLM by `scripts/vlm_tags.py`), else the built-in `DEFAULT_TAGS`. Models with a `kind` are skipped by the plain embedding lookup.
  - **People** (View > People..., `crates/ui/src/people.rs`, `crates/vision/src/faces.rs`+`facestore.rs`): InsightFace SCRFD detector `face-detect.onnx`+`.json` (`"kind":"face-detect"`, `size` 640) and ArcFace embedder `face-embed.onnx`+`.json` (`"kind":"face-embed"`, `size` 112), e.g. `det_500m` and `w600k_mbf` from buffalo_s (InsightFace weights: non-commercial use only). The scan stores faces (box, embedding, person) and names in `latent.faces.json` (biometric data, keep it out of git) and aligned crops in `.thumbs/faces/`. Unnamed faces are clustered with HDBSCAN so a group can be named once; Auto tags then adds the names of matching people (`FACE_MATCH` cosine 0.4: same person about 0.5, different people below 0.3). Examples: `cargo run -p latent-vision --example faces -- <models> <image> [<image2>]`.
- `apps/desktop` (package `latent`): native eframe app. `assets/` holds the icon (png, Windows ico via `build.rs`/winresource, Linux `.desktop`), `macos/Info.plist` the bundle plist. Startup errors also show a dialog (no terminal when started from Finder/Explorer).
- `apps/web` (`latent-web`): wasm build via trunk (`dist` is gitignored).
- `apps/import` (`latent-import`): one-off importer from the old Qt data.
- `schemas/latent.json`: default schema (tables `roll_film`, `plan_film`, `enlargement`), embedded with `include_str!` in the desktop app and the importer.
- `tests/fixtures/`: CSV fixtures used by the data/engine tests.

## Commands

There is no justfile or Makefile. GitHub Actions: `ci.yml` (fmt, clippy `-D warnings`, test on Ubuntu, every push and PR) and `release.yml` (on tag `v*` or by hand: macOS arm64 `.app` zip, Windows x86_64 zip, Linux x86_64 tar.gz, each built on its own runner; a tag also creates the GitHub Release). Release: `git tag v0.1.0 && git push origin v0.1.0`. No Intel Mac build: `ort` has no prebuilt ONNX Runtime for it.

```
nix develop                          # dev shell (rust stable + wasm32, trunk, GL/wayland/X11 libs)
cargo run -p latent [archive_dir]
nix run . -- [archive_dir]           # flake app: cargo run --release from the flake source, target dir in ~/.cache/latent
cargo test --workspace
cargo clippy --workspace
cargo fmt
cd apps/web && trunk serve
scripts/bundle-macos.sh [version]      # target/release/Latent.app, ad-hoc signed (icon from apps/desktop/assets/icon.png)
cargo run -p latent-import -- <src> <dst> [--apply] [--force]
```

## Architecture

- **Archive folder** (`apps/desktop/src/main.rs`): first CLI arg, else `<Documents>/Latent`, else `~/Latent`. It contains `latent.schema.json` (copied from the default if missing), `latent.data.json` and `images/`.
- **Name-based storage**: data is loaded and saved by field name, so reordering fields is safe. Cells that no longer match the schema are kept as orphans and reported as warnings. They can be purged.
- **Saves** are atomic (temp file + rename) and keep a `.bak`.
- **Ids**: a table with an `id` field stores it. Tables without one use a persistent `_id` plus a per-table `next_id`.
- **Images**: an `images` field holds newline-separated paths relative to the archive folder. `import_image` copies files to `images/<table>/<id:04>/`, reuses identical files and suffixes name clashes with `-n`. The app can list and delete unused images. Images can be rotated (strip menu, image view); this rewrites the file (JPEG re-encoded). In the image view the wheel zooms at the pointer and dragging pans. The image view has two modes, **View** (details, tags, black/white markers) and **Edit** (`crates/ui/src/edit.rs`, toggle in the toolbar). Edit shows a 16-bit preview rendered on a worker thread with the sliders (Light, Levels, Colour, Detail, presets in `<config dir>/latent/presets.toml`, Film negative, Save as 8 bit, Auto), Crop (drag a rectangle, latent's own `crop_overlay` in `lib.rs`) and Dust (mark spots with the brush; the healed preview appears when the mouse is released, `heal` in `latent-image-edit`, nearby texture copied, grain kept). Both modes have Black / White / Gray marker checkboxes under the histogram (rings on the darkest, brightest and most neutral spot, `histogram::marker_points`; in Edit mode measured on the rendered preview). The Gray tool (colour images) takes Warm/cool and Tint from a clicked spot (`editor::neutral_gray`, `Adjust::balance_for`), "Gray from marker" does the same at the marker. Nothing is written until **Apply**: a worker thread backs the original up to `<archive>/.originals/<same relative path>` (kept if it exists) and writes heal -> crop -> tone -> clarity -> sharpen over the file atomically (16 bit kept, JPEG stays 8-bit and is re-encoded); "Restore original" puts the backup back. Pending edits are dropped, with a status message, when another image is shown or the view closes. Rotate is outside the edit set in both modes: it rewrites the file at once (JPEG re-encoded, no backup) and reloads the edit preview, dropping a crop and dust spots. - **Image links**: the table with `"role": "enlargement"` has exactly one `image_ref` field holding the archive-relative path of a film image (film tables have `"role": "film"`). One image can have many enlargements. `latent_data::enlargements_for` / `film_row_for` resolve links; the film image strip offers "New enlargement" / "Show enlargements", the enlargement form has a picker. Old schemas (default table names, no roles) are upgraded on load by `Schema::upgrade_links`; the upgrade is kept on the next save.
- **Printing** (`crates/ui/src/print.rs`, File > Print): writes a PDF by hand (Courier, no dependency). "Table" lists the chosen columns; "Cards" prints a table's schema `card` (optional `Table.card`: mm geometry, `height_field` + `heights`, `cells` rows of label/field pairs, free `text`) in the Qt sheet layout, or generic cards if the table has none. The default schema carries the Qt values for `roll_film` and `plan_film`; archives with an older schema copy need the `card` block added by hand.
- **Times** are stored as seconds (`u32`), formatted `%H:%M` or `%M:%S`.
- **App wiring**: `App::new(store)` takes `base_dir` (root for image paths). `on_save` is the save hook. `persist` selects eframe storage (localStorage on web) for autosave.

## Relation to the Qt original

- Old data lives in `~/.filmarchiv`: `archiv.csv` (roll film), `planFilmArchiv.csv`, `images/<film id>/`, and per-image `.txt` files (first line tags, then enlargement rows: date, enlarger, lens, exposure, height, paper, developer, develop time, notice). `x.png.txt` matches an image by full name, `x.txt` by stem.
- `latent-import` migrates it. It is a dry run unless `--apply`, and refuses to overwrite existing data without `--force`.
- Not ported as far as known (unverified): image clustering (`ImageCluster.cpp`, `hdbscan/`) and the dedicated enlargement dialog. The generic table/form UI replaces the per-widget Qt forms.

## Conventions

- rustfmt defaults; run `cargo fmt` before committing.
- Libraries use `thiserror` enums (`DataError`, `SchemaError`). Binaries use `String` errors with `eprintln!` and `process::exit`.
- Tests are inline `#[cfg(test)]` modules in `data` and `engine`.
- Commit messages are short English imperative sentences.
- `latent.schema.json`, `latent.data.json` and `*.bak` in the repo root are gitignored sample data.
