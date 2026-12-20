# Favorite GIF Folders

Organize GIFs into folders and categories and share collections between clients.

| Client | Version | Install |
| --- | --- | --- |
| Yapfast 0.6.0 nightly | Preview on this branch | Paste the branch URL below into Yapfast’s **Plugins → Add from URL**. |
| Yapfast Enhanced | Legacy v1.0 | Use the [Enhanced branch](https://github.com/dmor-me/Favorite-GIF-Folder/tree/enhanced) with a compatible Enhanced host. |
| Vencord / Equicord | Original TypeScript plugin | Follow the [Vencord instructions](vencord/README.md) and copy the plugin into the client source build. |

## Stock Yapfast nightly

Test target: [0.6.0-nightly.20261215.31](https://github.com/yapfast/yapfast/releases/tag/v0.6.0-nightly.20261215.31) on Windows x64.

In **Add from URL**, use:

    https://github.com/dmor-me/Favorite-GIF-Folder/tree/yapfast-nightly

Open a conversation and press **Favorite GIF Folders** beside the composer. Import a Favorite GIF Folders JSON exported by Enhanced, Vencord, or Equicord, or save an HTTPS GIF link. You can organize links into folders and categories, search, move selections, and export the active collection. Clicking a GIF inserts its link into the draft for review.

This nightly API has no method for enumerating Discord’s built-in favorite GIFs, so the legacy automatic favorites list and Enhanced’s bespoke gallery are unavailable here. Collections are loaded from JSON or saved links. Previews depend on Yapfast supporting the source and the provider appearing in the manifest. Links outside the declared preview providers can still be saved and inserted. Saved collections are scoped to the signed-in account. Use export/import to move data between different clients or profiles.

## Build and verify

Install Rust with the wasm32-unknown-unknown target. Run:

    .\scripts\build.ps1

For the integration check, pass the path to the stock nightly’s yapfast-plugins.exe:

    .\scripts\build.ps1 -Helper 'D:\path\to\yapfast-plugins.exe'

The build produces the installable manifest and Wasm at the root and a ZIP in dist. The helper tests use a simulated application and never sign in to Discord.

GPL-3.0-or-later. See [LICENSE](LICENSE) and [NOTICE.md](NOTICE.md).
