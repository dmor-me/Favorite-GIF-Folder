# Favorite GIF Folders v1.0

The first native WebAssembly plugin for **Yapfast Enhanced**. Organize favorite GIFs into folders and categories using Yapfast's own Rust/Slint controls.

## Compatibility

Requires the Enhanced build that adds **native media browser API v1**, `gifs.favorites`, and JSON file choosers. Older Enhanced installers do not include those APIs: they may reject the newer permissions in its manifest, or the plugin reports that the native surface is unavailable. Install the compatible host update first. Standard unmodified Yapfast cannot run it.

The gallery is rendered by the host; folder rules, collections, search, selection, and persistence run in this plugin's Wasm module. It does not inject JavaScript or replace Yapfast's GIF picker.

## Install

1. Install the compatible Yapfast Enhanced host update, then launch Yapfast.
2. Open **Settings → Plugins → Advanced → Install from file → Choose a file** (the local-file install control).
3. Choose this folder's **`yapfast-plugin.json`**, review its permissions, and enable it. Keep `plugin.wasm` and `assets/icon.png` beside the manifest as packaged.
4. Open a conversation and click the **Favorite Folders collection icon** beside the composer or inside the normal GIF picker.

For a packaged download, extract the ZIP first and select the manifest. Once this repository is published with the built module, **Add from URL** can also use `https://github.com/dmor-me/Favorite-GIF-Folder`. Until then, use the local manifest.

## Using it

- Create, rename, and delete folders and categories. Names must be unique within their type, up to 40 characters.
- Use each card's folder dropdown, or **Select GIFs → Select all results → Move selected**. A GIF belongs to at most one folder.
- Select a folder, choose a category in the sidebar, and click **Move folder to category**. Drag a folder's handle to reorder it to change its order.
- Search GIF names and URLs. Pages contain at most 200 cards, with viewport-based mounting/loading by default.
- Click a GIF to send its link in the current conversation. Shift-click inserts the link in the composer. Sending requires your click and the host's normal permissions/rate limit.
- **Export** writes a shareable collection JSON file through Windows' file chooser. **Import** adds an independent named collection. Use the collection selector to switch; deleting an import never removes your Discord favorites.
- Delete a folder to unfile its GIFs. Delete a category to uncategorize its folders. Neither action unfavorites GIFs.
- Close with the X button, Escape, or a click outside the panel.

Plugin settings offer **render visible only**, **lazy previews**, **pause offscreen**, and **animate on hover only**. The first three default on; hover-only defaults off. Enable hover-only to keep the exact decoded first frame until hovered.

## Data and limits

Folder assignments and imported collections live in Yapfast's plugin storage, under keys scoped to the signed-in account. No Discord credentials, browser profiles, or Discord installation files are read. The host supplies the current account's favorite GIFs; imports remain separate from that list.

Limits: 10,000 GIFs, 250 folders, 100 categories per collection; 50 collections; imports/exports up to 900 KB (some heavily escaped files also reach the host's 1 MiB message limit). The manifest requests up to 16 MiB of storage and 64 MiB of guest memory. The host currently debounces disk writes; an acknowledged edit is accepted by its store, and an immediate crash before the flush can lose the last edit.

Uninstall with **keep plugin data** to preserve folders for a later reinstall. Choose delete data only if you want to erase them.

## Differences from the original Discord plugin

This is a native port, not a React UI embedded in Slint. It keeps the collection JSON format (`FavoriteGifFolders`, export v2/v3 and library v1/v2/v3 migration), folders/categories, imports, bulk moves, and performance options. Large libraries use explicit 200-card pages. Folder dragging uses row positions; it does not show the original animated drag placeholder. Category movement and full keyboard drag/reorder parity remain follow-ups. HTTP-only sources keep their links but have no preview; video-only sources without a decodable still thumbnail show an informative preview error. Search uses the metadata available from Yapfast, which may label native entries simply “Favorite GIF.”

## Permissions and security

- `storage`: folder assignments, imported collection metadata, view preferences.
- `media.read`: favorite GIF list supplied by the host.
- `ui.modify`: native panel and its entry buttons.
- `files.open` / `files.save`: JSON files explicitly selected through a native chooser after a click; no guest-selected filesystem paths.
- `messages.send`: send a chosen GIF on click. Background sending is not requested.
- `network`: preview downloads through the host's existing network gate. Declared hosts cover Tenor, Giphy, Klipy, and Discord media; another host requires consent. Native previews can read attachment/external image paths on the two approved Discord CDN hosts; guest HTTP calls still cannot reach Discord. Private addresses and Discord API routes remain blocked by the gate.

Preview work is bounded to four concurrent fetches, 4 MiB per response, a 20-second request deadline, and a bounded native preview cache. URLs are not proof of trust: media hosts see preview requests, and imported collections can reference third-party hosts. Module SHA-256 checks detect changed installed files; the local build is unsigned and is not an independent publisher signature. Install code only from sources you trust.

## Build on Windows

Install a current stable Rust toolchain with `wasm32-unknown-unknown` available, then run:

```powershell
rustup target add wasm32-unknown-unknown
.\scripts\build.ps1
```

`plugin.wasm`, its checksum, and `dist/Favorite-GIF-Folders-1.0.0.zip` are produced. Build targets and temporary files are under `.build/` in this project folder. To also run the real-helper integration checks, pass the path to a compatible Yapfast Enhanced helper:

```powershell
.\scripts\build.ps1 -Helper 'D:\path\to\yapfast-plugins.exe'
```

`cargo test --locked -p favorite-gif-folders` checks data rules and 2,400-GIF behavior. `node scripts/smoke-runtime.cjs <compatible-yapfast-plugins.exe>` runs the actual Wasm module with an isolated simulated host; it never contacts your Discord account. The vendored SDK is the GPL Yapfast Rust PDK plus a backwards-compatible `Plugin::batch` callback for timer wakes; see `sdk/NOTICE.md`.

## License

GPL-3.0-or-later. Adapted from the Favorite GIF Folders reference plugin and Yapfast's Rust PDK. The native host extensions are maintained separately in Yapfast Enhanced. See `LICENSE` and `NOTICE.md`.
