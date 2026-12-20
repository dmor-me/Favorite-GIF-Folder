/*
 * Vencord, a Discord client mod
 * Copyright (c) 2026 Vendicated and contributors
 * SPDX-License-Identifier: GPL-3.0-or-later
 */

export interface Folder {
    id: string;
    name: string;
    urls: string[];
    categoryId: string | null;
}
export interface Category {
    id: string;
    name: string;
    collapsed: boolean;
}
export interface Favorite {
    url: string;
    src: string;
    name: string;
    video: boolean;
    order: number;
}
export interface Library {
    version: 3;
    folders: Folder[];
    categories: Category[];
    saved: Favorite[];
}
export interface Collection {
    id: string;
    name: string;
    library: Library;
}
export interface Workspace {
    workspaceVersion: 1;
    activeId: string;
    collections: Collection[];
}
export type Change =
    | { type: "create"; id: string; name: string; categoryId?: string | null; }
    | { type: "rename"; id: string; name: string; }
    | { type: "delete"; id: string; }
    | { type: "assign"; url: string; folderId: string; }
    | { type: "assignMany"; urls: string[]; folderId: string; }
    | { type: "createCategory"; id: string; name: string; }
    | { type: "renameCategory"; id: string; name: string; }
    | { type: "deleteCategory"; id: string; }
    | { type: "toggleCategory"; id: string; }
    | { type: "moveFolder"; id: string; before: string | null; categoryId: string | null; };

export type WorkspaceChange =
    | { type: "edit"; collectionId: string; change: Change; }
    | { type: "selectCollection"; id: string; }
    | { type: "renameCollection"; id: string; name: string; }
    | { type: "importCollection"; id: string; name: string; library: Library; };

function record(value: unknown): value is Record<string, unknown> {
    return value !== null && typeof value === "object" && !Array.isArray(value);
}
function validId(id: unknown): id is string {
    return typeof id === "string" && id.length > 0 && id.length <= 200
        && !["all", "unfiled", "prototype"].includes(id) && !Object.hasOwn(Object.prototype, id);
}
function readName(value: unknown, max = 40): string {
    if (typeof value !== "string" || !value.trim() || value.trim().length > max)
        throw new Error("Use a name between 1 and " + max + " characters.");
    return value.trim();
}
function readUrls(value: unknown): string[] {
    if (!Array.isArray(value) || value.some(url => typeof url !== "string" || !httpUrl(url))
        || new Set(value).size !== value.length) throw new Error("GIF link list is invalid.");
    return value;
}
function readSavedFavorite(value: unknown): Favorite {
    if (!record(value) || typeof value.url !== "string" || !httpUrl(value.url)
        || !httpUrl(value.src) || typeof value.name !== "string" || value.name.length > 1000
        || typeof value.video !== "boolean" || typeof value.order !== "number" || !Number.isFinite(value.order))
        throw new Error("A shared GIF has invalid preview details.");
    return { url: value.url, src: httpUrl(value.src) as string, name: value.name, video: value.video, order: value.order };
}
export function readLibrary(value?: unknown): Library {
    if (value === undefined) return { version: 3, folders: [], categories: [], saved: [] };
    if (!record(value) || (value.version !== 1 && value.version !== 2 && value.version !== 3) || !Array.isArray(value.folders))
        throw new Error("Folder data could not be read. Your saved data has been left untouched.");
    const categories: Category[] = [];
    if (value.version === 3) {
        if (!Array.isArray(value.categories)) throw new Error("Category data is invalid.");
        for (const entry of value.categories) {
            if (!record(entry) || !validId(entry.id) || typeof entry.collapsed !== "boolean")
                throw new Error("Category data is invalid.");
            const name = readName(entry.name);
            if (categories.some(c => c.id === entry.id || c.name.toLowerCase() === name.toLowerCase()))
                throw new Error("Category names or IDs are duplicated.");
            categories.push({ id: entry.id, name, collapsed: entry.collapsed });
        }
    }
    const folders: Folder[] = [];
    const urls = new Set<string>();
    for (const entry of value.folders) {
        if (!record(entry) || !validId(entry.id)) throw new Error("Folder data is invalid.");
        const name = readName(entry.name);
        if (folders.some(f => f.id === entry.id || f.name.toLowerCase() === name.toLowerCase()))
            throw new Error("Folder names or IDs are duplicated.");
        const categoryId = value.version === 3 ? entry.categoryId : null;
        if (categoryId !== null && (typeof categoryId !== "string" || !categories.some(c => c.id === categoryId)))
            throw new Error("A folder refers to a missing category.");
        const members = readUrls(entry.urls);
        if (members.some(url => urls.has(url))) throw new Error("A GIF belongs to more than one folder.");
        members.forEach(url => urls.add(url));
        folders.push({ id: entry.id, name, categoryId, urls: members });
    }
    const saved = value.version === 1 ? [] : Array.isArray(value.saved) ? value.saved.map(readSavedFavorite) : null;
    if (!saved || new Set(saved.map(g => g.url)).size !== saved.length) throw new Error("Saved GIF data is invalid.");
    return { version: 3, folders, categories, saved };
}
export function readWorkspace(value?: unknown): Workspace {
    if (!record(value) || value.workspaceVersion === undefined) {
        return { workspaceVersion: 1, activeId: "mine", collections: [{ id: "mine", name: "My favorites", library: readLibrary(value) }] };
    }
    if (value.workspaceVersion !== 1 || !Array.isArray(value.collections)) throw new Error("Collection data is invalid.");
    const collections: Collection[] = [];
    for (const entry of value.collections) {
        if (!record(entry) || !validId(entry.id) || !record(entry.library)) throw new Error("Collection data is invalid.");
        const name = readName(entry.name, 80);
        if (collections.some(c => c.id === entry.id || c.name.toLowerCase() === name.toLowerCase()))
            throw new Error("Collection names or IDs are duplicated.");
        collections.push({ id: entry.id, name, library: readLibrary(entry.library) });
    }
    if (!collections.some(c => c.id === "mine") || !collections.some(c => c.id === value.activeId))
        throw new Error("The selected collection is missing.");
    return { workspaceVersion: 1, activeId: value.activeId as string, collections };
}
export function changeWorkspace(workspace: Workspace, change: WorkspaceChange): Workspace {
    if (change.type === "selectCollection") {
        if (!workspace.collections.some(c => c.id === change.id)) throw new Error("This collection no longer exists.");
        return { ...workspace, activeId: change.id };
    }
    if (change.type === "edit") {
        if (!workspace.collections.some(c => c.id === change.collectionId)) throw new Error("This collection no longer exists.");
        return { ...workspace, collections: workspace.collections.map(c => c.id === change.collectionId
            ? { ...c, library: changeLibrary(c.library, change.change) } : c) };
    }
    const name = readName(change.name, 80);
    if (workspace.collections.some(c => c.id !== (change.type === "renameCollection" ? change.id : null) && c.name.toLowerCase() === name.toLowerCase()))
        throw new Error("A collection with that name already exists.");
    if (change.type === "renameCollection") {
        if (!workspace.collections.some(c => c.id === change.id)) throw new Error("This collection no longer exists.");
        return { ...workspace, collections: workspace.collections.map(c => c.id === change.id ? { ...c, name } : c) };
    }
    if (!validId(change.id) || workspace.collections.some(c => c.id === change.id)) throw new Error("Collection ID already exists.");
    return { ...workspace, activeId: change.id,
        collections: [...workspace.collections, { id: change.id, name, library: readLibrary(change.library) }] };
}
export function changeLibrary(library: Library, change: Change): Library {
    if (change.type === "moveFolder") {
        const source = library.folders.find(f => f.id === change.id);
        if (!source || (change.categoryId !== null && !library.categories.some(c => c.id === change.categoryId)))
            throw new Error("The folder or category no longer exists.");
        if (change.before === change.id) return library;
        const rest = library.folders.filter(f => f.id !== change.id);
        let index = rest.length;
        if (change.before !== null) {
            index = rest.findIndex(f => f.id === change.before && f.categoryId === change.categoryId);
            if (index < 0) throw new Error("The destination folder changed. Please try again.");
        } else {
            const last = rest.findLastIndex(f => f.categoryId === change.categoryId);
            if (last >= 0) index = last + 1;
        }
        return { ...library, folders: [...rest.slice(0, index), { ...source, categoryId: change.categoryId }, ...rest.slice(index)] };
    }
    if (change.type === "deleteCategory")
        return { ...library, categories: library.categories.filter(c => c.id !== change.id),
            folders: library.folders.map(f => f.categoryId === change.id ? { ...f, categoryId: null } : f) };
    if (change.type === "toggleCategory")
        return { ...library, categories: library.categories.map(c => c.id === change.id ? { ...c, collapsed: !c.collapsed } : c) };
    if (change.type === "createCategory" || change.type === "renameCategory") {
        const name = readName(change.name);
        if (library.categories.some(c => c.id !== (change.type === "renameCategory" ? change.id : null) && c.name.toLowerCase() === name.toLowerCase()))
            throw new Error("A category with that name already exists.");
        if (change.type === "createCategory") {
            if (!validId(change.id) || library.categories.some(c => c.id === change.id)) throw new Error("Category ID already exists.");
            return { ...library, categories: [...library.categories, { id: change.id, name, collapsed: false }] };
        }
        if (!library.categories.some(c => c.id === change.id)) throw new Error("This category no longer exists.");
        return { ...library, categories: library.categories.map(c => c.id === change.id ? { ...c, name } : c) };
    }
    if (change.type === "create" || change.type === "rename") {
        const name = readName(change.name);
        if (library.folders.some(f => f.id !== (change.type === "rename" ? change.id : null) && f.name.toLowerCase() === name.toLowerCase()))
            throw new Error("A folder with that name already exists.");
        if (change.type === "create") {
            if (!validId(change.id) || library.folders.some(f => f.id === change.id)) throw new Error("Folder ID already exists.");
            const categoryId = change.categoryId ?? null;
            if (categoryId !== null && !library.categories.some(c => c.id === categoryId)) throw new Error("This category no longer exists.");
            return { ...library, folders: [...library.folders, { id: change.id, name, categoryId, urls: [] }] };
        }
        if (!library.folders.some(f => f.id === change.id)) throw new Error("This folder no longer exists.");
        return { ...library, folders: library.folders.map(f => f.id === change.id ? { ...f, name } : f) };
    }
    if (change.type === "delete") return { ...library, folders: library.folders.filter(f => f.id !== change.id) };
    const moving = new Set(readUrls(change.type === "assign" ? [change.url] : change.urls));
    if (change.folderId && !library.folders.some(f => f.id === change.folderId)) throw new Error("This folder no longer exists.");
    return { ...library, folders: library.folders.map(f => ({
        ...f, urls: f.id === change.folderId ? [...new Set([...f.urls, ...moving])] : f.urls.filter(url => !moving.has(url))
    })) };
}
export function httpUrl(value: unknown): string | undefined {
    if (typeof value !== "string") return;
    try {
        const url = new URL(value.startsWith("//") ? "https:" + value : value);
        if (url.protocol === "https:" || url.protocol === "http:") return url.href;
    } catch { /* Ignore malformed media URLs. */ }
}
export function readFavorites(value: unknown): Favorite[] {
    if (value === undefined) return [];
    if (!record(value)) throw new Error("Discord's favorite GIF format has changed.");
    return Object.entries(value).flatMap(([url, gif]) => {
        if (!httpUrl(url) || !record(gif)) return [];
        const src = httpUrl(gif.src);
        if (!src) return [];
        let name = new URL(url).pathname.split("/").filter(Boolean).pop() || "Favorite GIF";
        try { name = decodeURIComponent(name).replace(/[-_]/g, " "); } catch { /* Keep the original path. */ }
        return [{ url, src, name, video: gif.format === 2 || /\.(?:mp4|webm)(?:$|[?#])|\/mp4(?:$|[?#])/i.test(src),
            order: typeof gif.order === "number" ? gif.order : 0 }];
    }).sort((a, b) => b.order - a.order);
}
export function mergeFavorites(favorites: Favorite[], library: Library): Favorite[] {
    const native = new Set(favorites.map(g => g.url));
    return [...favorites, ...library.saved.filter(g => !native.has(g.url)).sort((a, b) => b.order - a.order)];
}
export function selectFavorites(favorites: Favorite[], library: Library, selected: string, query = ""): Favorite[] {
    const members = new Set(selected === "unfiled" ? library.folders.flatMap(f => f.urls) : library.folders.find(f => f.id === selected)?.urls);
    const search = query.trim().toLowerCase();
    return mergeFavorites(favorites, library).filter(gif => (selected === "all" || (selected === "unfiled" ? !members.has(gif.url) : members.has(gif.url)))
        && (!search || (gif.name + " " + gif.url).toLowerCase().includes(search)));
}
export interface LibraryExport {
    format: "FavoriteGifFolders";
    version: 3;
    name: string;
    library: Library;
}
export function createExport(library: Library, favorites: Favorite[], name = "Shared collection"): LibraryExport {
    const saved = mergeFavorites(favorites, library);
    const known = new Set(saved.map(g => g.url));
    for (const folder of library.folders) for (const url of folder.urls) {
        if (known.has(url)) continue;
        known.add(url);
        saved.push({ url, src: url, name: "Shared GIF", video: /\.(mp4|webm)(?:$|[?#])/i.test(url), order: 0 });
    }
    return { format: "FavoriteGifFolders", version: 3, name: readName(name, 80), library: readLibrary({ ...library, saved }) };
}
export function parseCollectionExport(value: unknown): { name: string; library: Library; } {
    if (!record(value) || value.format !== "FavoriteGifFolders" || (value.version !== 2 && value.version !== 3) || !record(value.library))
        throw new Error("Choose a Favorite GIF Folders JSON export.");
    return { name: typeof value.name === "string" ? readName(value.name, 80) : "Imported collection", library: readLibrary(value.library) };
}
export function parseExport(value: unknown): Library {
    return parseCollectionExport(value).library;
}
