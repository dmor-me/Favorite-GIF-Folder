# Favorite GIF Folders for Vencord and Equicord

Organize existing Discord favorite GIFs into folders and categories, and keep friends' shared collections separately.

## Current features

- Create, rename and delete folders.
- Create collapsible categories, rename them, and move folders between them.
- A name field stays at the top of the left sidebar. Enter a name and choose Create folder or Create category. The category selector chooses where new folders go.
- Reorder folders by holding and moving their dotted handles. Pointer capture keeps the movement working even when native drag events are blocked. A line shows the insertion point. Release on a category heading to move a folder into that category. The focused handle also supports Arrow Up and Arrow Down; Escape cancels an in-progress move.
- The visible panel fills 98% of the viewport width and 90% of its height, without a fixed pixel cap. Its header and flexible body belong to the same measured panel, so the GIF area fits inside it with equal top and bottom margins. The panel corrects its position when Discord's parent modal layer is offset or the window is resized. Text inputs use Discord's focus treatment without an extra outline from the plugin.
- Select multiple GIFs, Shift-click a range, or select all matching results. Use Move selected to… to move the selection together.
- GIF previews are not draggable. GIFs follow their source save order, with no GIF ordering controls.
- All favorites, Unfiled, and the current folder are clearly highlighted.
- Discord's ScrollerThin component supplies the folder, GIF and collection scrollbars.
- Clicking a GIF puts its share link into the draft, closes the folder overlay and expression picker, and restores chat focus.
- Inputs and folder controls keep the panel open. Click outside the panel within Discord, use Close, or press Escape to dismiss it.
- The dialog explicitly accepts pointer input even when its parent modal layer disables pointer events. Browser checks verify hit-testing reaches the search field and real clicks still operate selection and folder movement in that configuration.
- Themed Discord dropdowns and side-by-side confirmation buttons.
- The right sidebar holds named collections and Import/Export controls.
- A theme-aware stacked GIF cards icon, with a play symbol and favorite star, replaces the plain folder icon.
- The expanded dialog stays centered and category labels align left.
- Category rename and delete buttons use Discord's native pencil and trash SVG icons, consistent 28-pixel hit areas, and themed hover states.

Each GIF belongs to one folder within each collection. Deleting a folder returns its GIFs to Unfiled. Deleting a category makes its folders uncategorized. Neither action removes Discord favorites.

## Performance settings

Open Equicord Settings → Plugins → Favorite GIF Folders → the gear button. The same settings are available in Vencord.

| Setting | Default | Behavior |
| --- | --- | --- |
| Render Visible GIFs Only | On | Only mounts visible rows and two buffer rows on each side. Scrolling replaces the old Show More button. |
| Load Previews as You Scroll | On | Starts loading media when it approaches the visible area. |
| Pause Offscreen Animations | On | Pauses videos and shows a still frame for offscreen images. Virtualized rows release their media when unmounted. |
| Animate on Hover Only | Off | Decodes frame zero to a canvas without starting image playback, then animates only while hovered or focused. |

These switches apply immediately to an open panel. Reduced-motion preferences still prevent autoplay. Settings do not modify saved GIF links, collection data, or the original media. Replaying an animated image may restart its animation.

Enable Animate on Hover Only to prevent visible previews from autoplaying. With it off, visible previews animate normally. Still images use the browser's ImageDecoder to decode frame zero and cancel the remaining download when possible. If a host blocks that request or the decoder is unavailable, an image loads invisibly and is removed as soon as its first frame is drawn; the loading animation is never displayed. This fallback may still need the full image download. Videos remain paused while showing their initial frame until hovered.

Folder menus open at 300 pixels wide and wrap long names. The closed selector stays at a fixed height with a single-line label, ellipsis when needed, and the full name on hover. The settings introduction has a 14-pixel gap above its Open Favorite GIF Folders button.

## Collections and sharing

My favorites is the original collection. It includes your live Discord favorites and any GIFs imported using the earlier plugin version. You can rename this collection; it will still show your Discord favorites.

Click Export on the right to download the selected collection as FavoriteGifFolders.json. The export includes the collection name, categories, folder order, assignments, and GIF links and preview details. It includes unfiled GIFs in that collection. Media bytes and account identifiers are not included.

Click Import and choose a JSON file. Review or change its name, then click Save collection. The import becomes a separate saved collection in the right sidebar and does not merge into or replace your existing collection. Switch collections by clicking their names. Each collection's folders, categories and assignments are independent. Use the Collection name field and Rename collection button to rename the selected collection.

Friends need this plugin to use your exported collection. Imported GIFs work inside the plugin even if the recipient has not starred them in Discord. Imports do not modify native Discord favorites. Preview availability depends on the original links remaining accessible.

Version 2 JSON exports from the previous plugin are still accepted. Invalid files and files larger than 20 MB are rejected before saving.

## Installation

Custom plugins require building Vencord or Equicord from source.

1. Follow the source setup guide for your client:
   - https://docs.vencord.dev/installing/custom-plugins/
   - https://docs.equicord.org/installing/custom-plugin/
2. Copy the favoriteGifFolders directory into your source checkout's src/userplugins directory.
3. Verify the entry file is src/userplugins/favoriteGifFolders/index.tsx, with model.ts, gallery.tsx, GifCollectionIcon.tsx and styles.css next to it.
4. Run pnpm install --frozen-lockfile.
5. Run pnpm build --dev.
6. If the source checkout is not connected to Discord yet, run pnpm inject and select your Discord installation.
7. Fully quit and reopen Discord, enable Favorite GIF Folders in plugin settings, and restart if prompted. The previous FavoriteGifFolders plugin setting migrates automatically to the stylized name.

If Discord already loads that source checkout, rebuilding and fully restarting Discord is enough. Keep the checkout in place because Discord loads the custom build from it.

The ZIP contains source code, not a BetterDiscord .plugin.js file. The ordinary Vencord installer does not load arbitrary plugin files.

For browser source builds use pnpm buildWeb --dev and load the rebuilt extension according to your client's instructions.

## Storage and upgrades

Data stays local and separate for each Discord account. The original FavoriteGifFolders:v1:<Discord user ID> storage key is retained. Existing version 1 and version 2 folder data migrates to a workspace containing the original My favorites collection. Folder assignments and previously imported media details are retained. Removed GIF ordering data is no longer used.

The new workspace stores each collection's version 3 library, categories, folder order and selected collection. Switching collections and reopening Discord restores the selection.

## Checks

Run the included model tests with Node 22.18+ or Node 24:

    node --test vencord/checks/model.test.mjs

The model tests cover migrations, folder and category changes, collection isolation, and JSON import/export.

## License

GPL-3.0-or-later, consistent with Vencord. See LICENSE.
