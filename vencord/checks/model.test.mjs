import assert from "node:assert/strict";
import { test } from "node:test";

import { changeLibrary, changeWorkspace, createExport, parseCollectionExport, readFavorites, readLibrary, readWorkspace, selectFavorites } from "../favoriteGifFolders/model.ts";

const urls = ["https://example.com/first", "https://example.com/second", "https://example.com/third"];
const favorites = readFavorites(Object.fromEntries(urls.map((url, i) => [url, { src: url + ".gif", format: 1, order: 3 - i }])));
const folder = (data, id, name, categoryId = null) => changeLibrary(data, { type: "create", id, name, categoryId });
const assign = (data, links, folderId) => changeLibrary(data, { type: "assignMany", urls: links, folderId });

test("legacy folders and version two merged imports migrate intact into My favorites", () => {
    const legacy = { version: 2, folders: [{ id: "a", name: "Happy", urls: [urls[0]] }], saved: [favorites[1]], sort: "custom", orders: { a: [urls[0]] } };
    const snapshot = structuredClone(legacy);
    const workspace = readWorkspace(legacy);
    assert.equal(workspace.activeId, "mine");
    assert.equal(workspace.collections[0].name, "My favorites");
    assert.deepEqual(workspace.collections[0].library.folders[0], { ...legacy.folders[0], categoryId: null });
    assert.deepEqual(workspace.collections[0].library.saved, legacy.saved);
    assert.equal("sort" in workspace.collections[0].library, false);
    assert.equal("orders" in workspace.collections[0].library, false);
    assert.deepEqual(legacy, snapshot);
    assert.equal(readWorkspace({ version: 1, folders: legacy.folders }).collections[0].library.version, 3);
});

test("folder names are trimmed, unique without case and bounded", () => {
    const data = folder(readLibrary(), "a", "  Happy  ");
    assert.equal(data.folders[0].name, "Happy");
    assert.throws(() => folder(data, "b", "happy"), /already exists/);
    assert.throws(() => folder(data, "b", " "), /between/);
    assert.throws(() => folder(data, "b", "x".repeat(41)), /between/);
    assert.throws(() => folder(data, "all", "Other"), /ID/);
});

test("bulk moves remain atomic and preserve one-folder membership", () => {
    const base = assign(folder(folder(readLibrary(), "a", "Happy"), "b", "Sad"), [urls[0]], "a");
    const moved = assign(base, urls.slice(0, 2), "b");
    assert.deepEqual(moved.folders.map(f => f.urls), [[], urls.slice(0, 2)]);
    assert.deepEqual(assign(moved, urls.slice(0, 2), "").folders.map(f => f.urls), [[], []]);
    assert.throws(() => assign(base, [urls[0], "javascript:alert(1)"], "b"));
    assert.deepEqual(base.folders[0].urls, [urls[0]]);
});

test("categories group folders, collapse, rename and delete without losing content", () => {
    let data = changeLibrary(readLibrary(), { type: "createCategory", id: "music", name: "Music" });
    data = assign(folder(data, "a", "Happy", "music"), urls.slice(0, 2), "a");
    data = changeLibrary(data, { type: "toggleCategory", id: "music" });
    assert.equal(data.categories[0].collapsed, true);
    data = changeLibrary(data, { type: "renameCategory", id: "music", name: "Artists" });
    assert.equal(data.categories[0].name, "Artists");
    const deleted = changeLibrary(data, { type: "deleteCategory", id: "music" });
    assert.deepEqual(deleted.categories, []);
    assert.equal(deleted.folders[0].categoryId, null);
    assert.deepEqual(deleted.folders[0].urls, urls.slice(0, 2));
    assert.throws(() => folder(data, "b", "Other", "missing"), /no longer exists/);
});

test("folder movement inserts before a target, appends and transfers between categories", () => {
    let data = folder(folder(folder(readLibrary(), "a", "One"), "b", "Two"), "c", "Three");
    const original = structuredClone(data);
    data = changeLibrary(data, { type: "moveFolder", id: "c", before: "a", categoryId: null });
    assert.deepEqual(data.folders.map(f => f.id), ["c", "a", "b"]);
    data = changeLibrary(data, { type: "createCategory", id: "music", name: "Music" });
    data = changeLibrary(data, { type: "moveFolder", id: "a", before: null, categoryId: "music" });
    assert.equal(data.folders.find(f => f.id === "a").categoryId, "music");
    data = changeLibrary(data, { type: "moveFolder", id: "c", before: "a", categoryId: "music" });
    assert.deepEqual(data.folders.filter(f => f.categoryId === "music").map(f => f.id), ["c", "a"]);
    assert.throws(() => changeLibrary(data, { type: "moveFolder", id: "b", before: "c", categoryId: null }), /destination/);
    assert.deepEqual(original.folders.map(f => f.id), ["a", "b", "c"]);
});

test("deleting a folder returns its GIFs to Unfiled without changing favorites", () => {
    const data = assign(folder(readLibrary(), "a", "Happy"), urls.slice(0, 2), "a");
    const deleted = changeLibrary(data, { type: "delete", id: "a" });
    assert.equal(selectFavorites(favorites, deleted, "unfiled").length, 3);
    assert.equal(favorites.length, 3);
    assert.equal(selectFavorites(favorites, data, "a", "first").length, 1);
});

test("named imports stay separate from My favorites and are independently editable", () => {
    let workspace = readWorkspace();
    const incoming = assign(folder(readLibrary(), "a", "Friend folder"), [urls[0]], "a");
    const shared = parseCollectionExport(createExport(incoming, favorites.slice(0, 2), "Friend"));
    workspace = changeWorkspace(workspace, { type: "importCollection", id: "friend", ...shared });
    assert.equal(workspace.activeId, "friend");
    assert.equal(workspace.collections.length, 2);
    assert.deepEqual(workspace.collections[0].library.folders, []);
    assert.equal(selectFavorites([], workspace.collections[1].library, "all").length, 2);
    workspace = changeWorkspace(workspace, { type: "renameCollection", id: "friend", name: "Best reactions" });
    assert.equal(workspace.collections[1].name, "Best reactions");
    workspace = changeWorkspace(workspace, { type: "edit", collectionId: "friend", change: { type: "rename", id: "a", name: "Renamed folder" } });
    assert.deepEqual(workspace.collections[0].library.folders, []);
    workspace = changeWorkspace(workspace, { type: "selectCollection", id: "mine" });
    assert.equal(workspace.activeId, "mine");
    assert.equal(workspace.collections[1].library.folders[0].name, "Renamed folder");
    assert.deepEqual(readWorkspace(JSON.parse(JSON.stringify(workspace))), workspace);
});

test("collection names are unique and importing never replaces existing collections", () => {
    const base = readWorkspace();
    const workspace = changeWorkspace(base, { type: "importCollection", id: "friend", name: "Friend", library: readLibrary() });
    assert.throws(() => changeWorkspace(workspace, { type: "importCollection", id: "other", name: "FRIEND", library: readLibrary() }), /already exists/);
    assert.throws(() => changeWorkspace(workspace, { type: "renameCollection", id: "friend", name: "My favorites" }), /already exists/);
    assert.equal(base.collections.length, 1);
});

test("exports preserve category membership, folder order and media for friends", () => {
    let data = changeLibrary(readLibrary(), { type: "createCategory", id: "music", name: "Music" });
    data = assign(folder(folder(data, "a", "One", "music"), "b", "Two", "music"), [urls[0]], "a");
    data = changeLibrary(data, { type: "moveFolder", id: "b", before: "a", categoryId: "music" });
    const exported = JSON.parse(JSON.stringify(createExport(data, favorites, "My music")));
    const restored = parseCollectionExport(exported);
    assert.equal(restored.name, "My music");
    assert.deepEqual(restored.library.folders.map(f => f.id), ["b", "a"]);
    assert.equal(restored.library.folders[0].categoryId, "music");
    assert.equal(selectFavorites([], restored.library, "all").length, 3);
    assert.equal(selectFavorites([], restored.library, "a")[0].src, favorites[0].src);
    assert.equal("sort" in exported.library, false);
});

test("old version two export files remain importable as separate collections", () => {
    const old = { format: "FavoriteGifFolders", version: 2, library: { version: 2, folders: [{ id: "a", name: "Old", urls: [urls[0]] }], saved: favorites, sort: "custom", orders: {} } };
    const parsed = parseCollectionExport(old);
    assert.equal(parsed.name, "Imported collection");
    assert.equal(parsed.library.folders[0].categoryId, null);
    assert.equal(parsed.library.saved.length, 3);
});

test("malformed collections, unsafe media and dangling category references are rejected", () => {
    const good = createExport(readLibrary(), favorites);
    for (const bad of [null, {}, { ...good, version: 99 }, { ...good, library: undefined },
        { ...good, library: { ...good.library, saved: [{ ...favorites[0], src: "javascript:alert(1)" }] } },
        { ...good, library: { ...good.library, folders: [{ id: "a", name: "Bad", urls: [], categoryId: "missing" }] } },
        { ...good, library: { ...good.library, folders: [{ id: "__proto__", name: "Bad", urls: [], categoryId: null }] } }])
        assert.throws(() => parseCollectionExport(bad));
    assert.throws(() => readWorkspace({ workspaceVersion: 1, activeId: "missing", collections: [] }));
});
