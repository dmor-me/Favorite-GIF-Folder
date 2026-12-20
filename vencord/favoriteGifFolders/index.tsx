/*
 * Vencord, a Discord client mod
 * Copyright (c) 2026 Vendicated and contributors
 * SPDX-License-Identifier: GPL-3.0-or-later
 */

import "./styles.css";

import { ChatBarButton } from "@api/ChatButtons";
import * as DataStore from "@api/DataStore";
import { migratePluginSettings } from "@api/Settings";
import { Button } from "@components/Button";
import ErrorBoundary from "@components/ErrorBoundary";
import { DeleteIcon, PencilIcon } from "@components/Icons";
import { insertTextIntoChatInputBox } from "@utils/discord";
import { Logger } from "@utils/Logger";
import definePlugin from "@utils/types";
import { chooseFile, saveFile } from "@utils/web";
import { RenderModalProps } from "@vencord/discord-types";
import { ComponentDispatch, ExpressionPickerStore, openModal, React, ScrollerThin, Select, showToast, TextInput, useEffect, useLayoutEffect, useRef, UserSettingsActionCreators, UserSettingsProtoStore, UserStore, useState, useStateFromStores } from "@webpack/common";
import type { MouseEvent, PointerEvent, ReactNode } from "react";

import { GifGrid, PreviewMedia, settings } from "./gallery";
import { GifCollectionIcon } from "./GifCollectionIcon";
import { Change, changeWorkspace, createExport, Favorite, Library, mergeFavorites, parseCollectionExport, readFavorites, readWorkspace, selectFavorites, Workspace, WorkspaceChange } from "./model";

const storageKey = (userId: string) => "FavoriteGifFolders:v1:" + userId;
const message = (error: unknown) => error instanceof Error ? error.message : "Could not save folders. Please try again.";
const logger = new Logger("FavoriteGifFolders");

interface FolderSelectProps {
    label: string;
    folders: { id: string; name: string; }[];
    emptyLabel?: string;
    value: string | null;
    disabled: boolean;
    placeholder?: string;
    onChange(value: string): void;
}

const FolderSelect = ErrorBoundary.wrap(({ label, folders, value, disabled, placeholder, emptyLabel = "Unfiled", onChange }: FolderSelectProps) => (
    <div className="vc-fgf-select" role="group" aria-label={label}>
        <Select placeholder={placeholder}
            options={[{ label: emptyLabel, value: "" }, ...folders.map(f => ({ label: f.name, value: f.id }))]}
            isSelected={id => id === value} serialize={id => String(id)} select={onChange} isDisabled={disabled}
            popoutClassName="vc-fgf-options" optionClassName="vc-fgf-option" maxVisibleItems={6}
            popoutWidth={300} renderOptionLabel={option => <span className="vc-fgf-folder-name">{option.label}</span>}
            renderOptionValue={options => <span className="vc-fgf-folder-value" title={options[0]?.label}>{options[0]?.label}</span>} />
    </div>
), { noop: false });

interface PreviewProps {
    gif: Favorite;
    selecting: boolean;
    picked: boolean;
    activate(event: MouseEvent<HTMLButtonElement>): void;
}

const GifPreview = ErrorBoundary.wrap(({ gif, selecting, picked, activate }: PreviewProps) => {
    const [playing, setPlaying] = useState(false);
    const action = selecting ? (picked ? "Deselect " : "Select ") + gif.name : "Insert " + gif.name + " Into Your Message";
    return (
        <Button variant="none" className="vc-fgf-preview" title={action} aria-label={action}
            aria-pressed={selecting ? picked : undefined} draggable={false} onDragStart={event => event.preventDefault()}
            onMouseEnter={() => setPlaying(true)} onMouseLeave={() => setPlaying(false)}
            onFocus={() => setPlaying(true)} onBlur={() => setPlaying(false)} onClick={activate}>
            <PreviewMedia gif={gif} hovered={playing} />
            {selecting && <span className="vc-fgf-check" aria-hidden="true">{picked ? "✓" : ""}</span>}
        </Button>
    );
}, { noop: false });

interface LibraryProps {
    userId: string;
    onClose(): void;
}
interface ItemAction {
    kind: "folder" | "category";
    id: string;
}
interface FolderDrop {
    categoryId: string | null;
    before: string | null;
}

const FolderLibrary = ErrorBoundary.wrap(({ userId, onClose }: LibraryProps) => {
    const [workspace, setWorkspace] = useState<Workspace>();
    const [error, setError] = useState("");
    const [status, setStatus] = useState("");
    const [busy, setBusy] = useState(false);
    const [selected, setSelected] = useState("all");
    const [query, setQuery] = useState("");
    const [name, setName] = useState("");
    const [creationCategory, setCreationCategory] = useState("");
    const [editing, setEditing] = useState<ItemAction | null>(null);
    const [deleting, setDeleting] = useState<ItemAction | null>(null);
    const [selecting, setSelecting] = useState(false);
    const [picked, setPicked] = useState<Set<string>>(new Set());
    const [drop, setDrop] = useState<FolderDrop | null>(null);
    const [draggedFolder, setDraggedFolder] = useState<string | null>(null);
    const [incoming, setIncoming] = useState<{ name: string; library: Library; } | null>(null);
    const [collectionName, setCollectionName] = useState("");
    const alive = useRef(true);
    const saving = useRef(false);
    const dragging = useRef<{ id: string; x: number; y: number; moved: boolean; handle: HTMLButtonElement; pointerId: number; } | null>(null);
    const dropTarget = useRef<FolderDrop | null>(null);
    const folderNodes = useRef(new Map<string, HTMLDivElement>());
    const categoryNodes = useRef(new Map<string, HTMLDivElement>());
    const endNodes = useRef(new Map<string, HTMLDivElement>());
    const anchor = useRef<string | null>(null);
    const favorites = useStateFromStores([UserSettingsProtoStore], () => {
        try {
            const proto = UserSettingsActionCreators.FrecencyUserSettingsActionCreators.getCurrentValue();
            return { items: readFavorites(proto?.favoriteGifs?.gifs), error: "" };
        } catch {
            return { items: [] as Favorite[], error: "Could not read Discord favorites. Open the GIF picker's Favorites tab, then reopen folders." };
        }
    });
    const collection = workspace?.collections.find(c => c.id === workspace.activeId);
    useEffect(() => { setCollectionName(collection?.name ?? ""); }, [collection?.id, collection?.name]);
    useEffect(() => {
        alive.current = true;
        void DataStore.get(storageKey(userId)).then(readWorkspace).then(value => {
            if (alive.current) setWorkspace(value);
        }).catch(reason => {
            if (alive.current) setError(message(reason));
        });
        return () => { alive.current = false; };
    }, [userId]);

    async function save(change: WorkspaceChange) {
        if (saving.current || !workspace || UserStore.getCurrentUser()?.id !== userId) return false;
        saving.current = true; setBusy(true); setError("");
        try {
            await DataStore.update<Workspace>(storageKey(userId), old => changeWorkspace(readWorkspace(old), change));
            const next = readWorkspace(await DataStore.get(storageKey(userId)));
            if (alive.current) setWorkspace(next);
            return true;
        } catch (reason) {
            if (alive.current) setError(message(reason));
            return false;
        } finally {
            saving.current = false;
            if (alive.current) setBusy(false);
        }
    }

    async function importFile() {
        setError("");
        try {
            const file = await chooseFile(".json,application/json");
            if (!file || !alive.current) return;
            if (file.size > 20 * 1024 * 1024) throw new Error("Choose a JSON export smaller than 20 MB.");
            const parsed = parseCollectionExport(JSON.parse(await file.text()));
            let name = parsed.name === "Imported collection" ? file.name?.replace(/\.json$/i, "").slice(0, 70) || parsed.name : parsed.name;
            const base = name.slice(0, 70);
            let suffix = 2;
            while (workspace?.collections.some(c => c.name.toLowerCase() === name.toLowerCase())) name = base + " (" + suffix++ + ")";
            if (alive.current) setIncoming({ ...parsed, name });
        } catch (reason) {
            if (alive.current) setError(message(reason));
        }
    }

    if (!workspace || !collection) return <div className="vc-fgf-status" role="status">{error || "Loading your collections…"}</div>;
    const { library } = collection;
    const native = collection.id === "mine" ? favorites.items : [];
    const all = mergeFavorites(native, library);
    const visible = selectFavorites(native, library, selected, query);
    const currentUrls = new Set(all.map(g => g.url));
    const assignments = new Map(library.folders.flatMap(f => f.urls.map(url => [url, f.id] as const)));
    const unfiled = all.filter(g => !assignments.has(g.url)).length;
    const chosen = all.filter(g => picked.has(g.url)).map(g => g.url);
    const folder = library.folders.find(f => f.id === selected);
    const edit = (change: Change) => save({ type: "edit", collectionId: collection.id, change });
    const choose = (id: string) => {
        setSelected(id); setEditing(null); setName(""); setDeleting(null);
        setPicked(new Set()); anchor.current = null;
    };
    const switchCollection = async (id: string) => {
        if (await save({ type: "selectCollection", id })) {
            choose("all"); setQuery(""); setCreationCategory(""); setSelecting(false); setStatus("");
        }
    };
    const createItem = async (kind: "folder" | "category") => {
        const id = crypto.randomUUID();
        const change: Change = kind === "folder" ? { type: "create", id, name, categoryId: creationCategory || null }
            : { type: "createCategory", id, name };
        if (await edit(change)) {
            setName("");
            if (kind === "folder") choose(id);
            else { setCreationCategory(id); setStatus("Category created. Choose it below the name field when creating a folder."); }
        }
    };
    const moveToFolder = async (urls: string[], folderId: string) => {
        if (await edit({ type: "assignMany", urls, folderId }) && alive.current) {
            setPicked(new Set()); setStatus("Moved " + urls.length + " GIF" + (urls.length === 1 ? "" : "s") + ".");
        }
    };
    const finishDrag = () => {
        const { current } = dragging;
        dragging.current = null; dropTarget.current = null; setDraggedFolder(null); setDrop(null);
        if (current?.handle.hasPointerCapture?.(current.pointerId)) current.handle.releasePointerCapture(current.pointerId);
    };
    const updatePointer = (event: PointerEvent<HTMLDivElement>) => {
        const { current } = dragging;
        if (!current || event.pointerId !== current.pointerId) return;
        if (!current.moved && Math.hypot(event.clientX - current.x, event.clientY - current.y) < 5) return;
        current.moved = true; event.preventDefault(); setDraggedFolder(current.id);
        const contains = (node: HTMLDivElement) => {
            const rect = node.getBoundingClientRect();
            return rect.width > 0 && rect.height > 0 && event.clientX >= rect.left && event.clientX <= rect.right
                && event.clientY >= rect.top && event.clientY <= rect.bottom;
        };
        let target: FolderDrop | null = null;
        for (const [id, node] of folderNodes.current) {
            if (!contains(node)) continue;
            const item = library.folders.find(f => f.id === id);
            if (!item) continue;
            const rect = node.getBoundingClientRect();
            const group = library.folders.filter(f => f.categoryId === item.categoryId);
            const index = group.findIndex(f => f.id === id);
            target = { categoryId: item.categoryId, before: event.clientY > rect.top + rect.height / 2 ? group[index + 1]?.id ?? null : id };
            break;
        }
        if (!target) for (const [id, node] of categoryNodes.current) {
            if (contains(node)) { target = { categoryId: id, before: null }; break; }
        }
        if (!target) for (const [id, node] of endNodes.current) {
            if (contains(node)) { target = { categoryId: id === "" ? null : id, before: null }; break; }
        }
        dropTarget.current = target; setDrop(target);
    };
    const releasePointer = (event: PointerEvent<HTMLDivElement>) => {
        const { current } = dragging;
        if (!current || event.pointerId !== current.pointerId) return;
        const target = dropTarget.current;
        const { moved } = current;
        finishDrag();
        if (moved && target) void edit({ type: "moveFolder", id: current.id, ...target });
    };
    const renderFolders = (categoryId: string | null) => {
        const group = library.folders.filter(f => f.categoryId === categoryId);
        return <>
            {group.map((f, index) => (
                <React.Fragment key={f.id}>
                    {drop?.categoryId === categoryId && drop.before === f.id && <div className="vc-fgf-insertion" role="separator" aria-label="Folder Insertion Point" />}
                    <div className="vc-fgf-folder-row" data-moving={draggedFolder === f.id}
                        ref={node => { if (node) folderNodes.current.set(f.id, node); else folderNodes.current.delete(f.id); }}>
                        <Button variant="none" className="vc-fgf-grip" draggable={false} disabled={busy}
                            aria-label={"Reorder Folder " + f.name} title="Reorder Folder (Hold and Move, or Use Arrow Keys)"
                            onPointerDown={event => {
                                if (event.button !== 0 || busy) return;
                                event.preventDefault(); event.stopPropagation();
                                event.currentTarget.focus();
                                event.currentTarget.setPointerCapture(event.pointerId);
                                dragging.current = { id: f.id, x: event.clientX, y: event.clientY, moved: false,
                                    handle: event.currentTarget, pointerId: event.pointerId };
                            }} onLostPointerCapture={finishDrag} onClick={event => event.stopPropagation()}
                            onKeyDown={event => {
                                if (event.key === "Escape") { event.preventDefault(); event.stopPropagation(); finishDrag(); return; }
                                if (busy || (event.key !== "ArrowUp" && event.key !== "ArrowDown")) return;
                                event.preventDefault();
                                if (event.key === "ArrowUp" && index > 0)
                                    void edit({ type: "moveFolder", id: f.id, before: group[index - 1].id, categoryId });
                                if (event.key === "ArrowDown" && index < group.length - 1)
                                    void edit({ type: "moveFolder", id: f.id, before: group[index + 2]?.id ?? null, categoryId });
                            }}>⠿</Button>
                        <Button variant="none" className="vc-fgf-folder" aria-current={selected === f.id ? "page" : undefined}
                            onClick={() => choose(f.id)}><span>{f.name}</span><span>{f.urls.filter(url => currentUrls.has(url)).length}</span></Button>
                    </div>
                </React.Fragment>
            ))}
            {draggedFolder && <div className="vc-fgf-folder-end"
                ref={node => { if (node) endNodes.current.set(categoryId ?? "", node); else endNodes.current.delete(categoryId ?? ""); }}>
                {drop?.categoryId === categoryId && drop.before === null && <div className="vc-fgf-insertion" role="separator" aria-label="Folder Insertion Point" />}
            </div>}
        </>;
    };
    const deleteName = deleting?.kind === "category" ? library.categories.find(c => c.id === deleting.id)?.name
        : library.folders.find(f => f.id === deleting?.id)?.name;

    return (
        <div className="vc-fgf-library" aria-busy={busy} onPointerMove={updatePointer} onPointerUp={releasePointer} onPointerCancel={finishDrag}>
            <aside className="vc-fgf-sidebar" aria-label="GIF folders">
                <form className="vc-fgf-editor" onSubmit={async event => {
                    event.preventDefault();
                    if (editing) {
                        if (await edit({ type: editing.kind === "folder" ? "rename" : "renameCategory", id: editing.id, name })) { setEditing(null); setName(""); }
                    } else await createItem("folder");
                }}>
                    <TextInput value={name} maxLength={40} placeholder={editing ? "Rename " + (editing.kind === "folder" ? "Folder" : "Category") : "Folder or Category Name"} disabled={busy} onChange={setName} />
                    {editing ? <div className="vc-fgf-actions">
                        <Button size="small" type="submit" disabled={busy || !name.trim()}>Save Name</Button>
                        <Button size="small" variant="secondary" type="button" onClick={() => { setEditing(null); setName(""); }}>Cancel</Button>
                    </div> : <>
                        <Button size="small" type="submit" disabled={busy || !name.trim()}>Create Folder</Button>
                        <Button size="small" variant="secondary" type="button" disabled={busy || !name.trim()} onClick={() => { void createItem("category"); }}>Create Category</Button>
                        {library.categories.length > 0 && <FolderSelect label="Create Folders in category" folders={library.categories} emptyLabel="Uncategorized"
                            value={creationCategory} disabled={busy} onChange={setCreationCategory} />}
                    </>}
                </form>
                <ScrollerThin className="vc-fgf-scroll vc-fgf-folder-list" fade={true}>
                    <Button variant="none" className="vc-fgf-folder" aria-current={selected === "all" ? "page" : undefined} onClick={() => choose("all")}>
                        <span>All Favorites</span><span>{all.length}</span>
                    </Button>
                    <Button variant="none" className="vc-fgf-folder" aria-current={selected === "unfiled" ? "page" : undefined} onClick={() => choose("unfiled")}>
                        <span>Unfiled</span><span>{unfiled}</span>
                    </Button>
                    <div className="vc-fgf-label">YOUR FOLDERS</div>
                    {renderFolders(null)}
                    {library.categories.map(category => (
                        <div className="vc-fgf-category" key={category.id}>
                            <div className="vc-fgf-category-header"
                                ref={node => { if (node) categoryNodes.current.set(category.id, node); else categoryNodes.current.delete(category.id); }}>
                                <Button variant="none" className="vc-fgf-category-toggle" aria-expanded={!category.collapsed}
                                    onClick={() => { setCreationCategory(category.id); void edit({ type: "toggleCategory", id: category.id }); }}>
                                    <span aria-hidden="true">{category.collapsed ? "▸" : "▾"}</span><span>{category.name}</span>
                                </Button>
                                <div className="vc-fgf-category-actions">
                                    <Button variant="none" size="iconOnly" className="vc-fgf-category-action" title="Rename Category" aria-label={"Rename Category " + category.name}
                                        onClick={() => { setEditing({ kind: "category", id: category.id }); setName(category.name); }}><PencilIcon width={16} height={16} /></Button>
                                    <Button variant="none" size="iconOnly" className="vc-fgf-category-action vc-fgf-category-delete" title="Delete Category" aria-label={"Delete Category " + category.name}
                                        onClick={() => setDeleting({ kind: "category", id: category.id })}><DeleteIcon width={16} height={16} /></Button>
                                </div>
                            </div>
                            {!category.collapsed ? <div className="vc-fgf-category-folders">{renderFolders(category.id)}</div>
                                : drop?.categoryId === category.id && <div className="vc-fgf-insertion" role="separator" aria-label="Folder insertion point" />}
                        </div>
                    ))}
                </ScrollerThin>
            </aside>
            <section className="vc-fgf-main-panel" aria-label="Favorite GIFs">
                <ScrollerThin className="vc-fgf-scroll vc-fgf-main" fade={true}>
                    <div className="vc-fgf-toolbar">
                        <h2>{folder?.name ?? (selected === "all" ? "All Favorites" : "Unfiled")}</h2>
                        {folder && <>
                            <Button size="small" variant="secondary" disabled={busy} onClick={() => { setEditing({ kind: "folder", id: folder.id }); setName(folder.name); setDeleting(null); }}>Rename</Button>
                            <Button size="small" variant="dangerSecondary" disabled={busy} onClick={() => setDeleting({ kind: "folder", id: folder.id })}>Delete</Button>
                        </>}
                    </div>
                    {folder && library.categories.length > 0 && <FolderSelect label="Folder Category" folders={library.categories} emptyLabel="Uncategorized"
                        value={folder.categoryId ?? ""} disabled={busy} onChange={id => {
                            void edit({ type: "moveFolder", id: folder.id, before: null, categoryId: id || null });
                        }} />}
                    <div className="vc-fgf-controls">
                        <TextInput placeholder="Search Favorite GIF Links…" value={query} onChange={value => { setQuery(value); setPicked(new Set()); anchor.current = null; }} />
                        <Button size="small" variant={selecting ? "primary" : "secondary"} aria-pressed={selecting}
                            onClick={() => { setSelecting(!selecting); setPicked(new Set()); anchor.current = null; }}>
                            {selecting ? "Done Selecting" : "Select GIFs"}
                        </Button>
                    </div>
                    {selecting && <div className="vc-fgf-bulk">
                        <strong>{chosen.length} selected</strong>
                        <Button size="small" variant="secondary" disabled={busy} onClick={() => setPicked(new Set(visible.map(g => g.url)))}>Select All Results</Button>
                        <Button size="small" variant="secondary" onClick={() => setPicked(new Set())}>Clear</Button>
                        <FolderSelect label="Move Selected GIFs to Folder" folders={library.folders} value={null} placeholder="Move Selected To…" disabled={busy || !chosen.length}
                            onChange={id => { void moveToFolder(chosen, id); }} />
                    </div>}
                    {deleting && deleteName && <div className="vc-fgf-delete" role="alert">
                        <strong>Delete “{deleteName}”?</strong>
                        <p>{deleting.kind === "category" ? "Its folders will become uncategorized. All GIFs are kept." : "Its GIFs will become unfiled. Your Discord Favorites are kept."}</p>
                        <div className="vc-fgf-actions">
                            <Button size="small" variant="dangerPrimary" disabled={busy} onClick={async () => {
                                if (await edit({ type: deleting.kind === "folder" ? "delete" : "deleteCategory", id: deleting.id })) {
                                    if (deleting.kind === "folder") choose("unfiled");
                                    else { setDeleting(null); setCreationCategory(""); }
                                }
                            }}>Delete {deleting.kind === "folder" ? "Folder" : "Category"}</Button>
                            <Button size="small" variant="secondary" disabled={busy} onClick={() => setDeleting(null)}>Cancel</Button>
                        </div>
                    </div>}
                    {(error || (collection.id === "mine" && favorites.error)) && <p className="vc-fgf-error" role="alert">{error || favorites.error}</p>}
                    <p className="vc-fgf-hint">{selecting ? "Click GIFs to select them. Shift-click selects a range. Use Move Selected To… to move them together." : "Click a GIF to return to chat with it in your draft."}</p>
                    {status && <p className="vc-fgf-feedback" role="status" aria-live="polite">{status}</p>}
                    <GifGrid items={visible}>
                        {gif => (
                            <article key={gif.url} className="vc-fgf-card" data-picked={picked.has(gif.url)}>
                                <GifPreview gif={gif} selecting={selecting} picked={picked.has(gif.url)} activate={event => {
                                    if (busy) return;
                                    if (selecting || event.ctrlKey || event.metaKey || event.shiftKey) {
                                        setSelecting(true);
                                        const next = new Set(picked);
                                        const from = visible.findIndex(g => g.url === anchor.current);
                                        const to = visible.findIndex(g => g.url === gif.url);
                                        if (event.shiftKey && from >= 0) visible.slice(Math.min(from, to), Math.max(from, to) + 1).forEach(g => next.add(g.url));
                                        else if (next.has(gif.url)) next.delete(gif.url);
                                        else next.add(gif.url);
                                        anchor.current = gif.url; setPicked(next); return;
                                    }
                                    try {
                                        insertTextIntoChatInputBox(gif.url + " ");
                                        ExpressionPickerStore.closeExpressionPicker(); onClose();
                                    } catch (reason) {
                                        logger.error("Could not insert GIF", reason);
                                        showToast({ text: "Open a chat before inserting a GIF.", variant: "critical" });
                                    }
                                }} />
                                <FolderSelect label={"Folder For " + gif.name} folders={library.folders} value={assignments.get(gif.url) ?? ""} disabled={busy}
                                    onChange={id => { void moveToFolder([gif.url], id); }} />
                            </article>
                        )}
                    </GifGrid>
                    {!visible.length && <p className="vc-fgf-status">{query ? "No matching GIF links." : selected === "all" ? "No GIFs in this collection yet." : "No GIFs in this folder yet. Choose GIFs in All Favorites and use their folder menus."}</p>}
                </ScrollerThin>
            </section>
            <aside className="vc-fgf-collections" aria-label="Collections">
                <h3>Collections</h3>
                <div className="vc-fgf-actions">
                    <Button size="small" variant="secondary" disabled={busy} onClick={() => {
                        try {
                            saveFile(new File([JSON.stringify(createExport(library, native, collection.name), null, 2)], "FavoriteGifFolders.json", { type: "application/json" }));
                            setStatus("Collection exported.");
                        } catch (reason) { setError(message(reason)); }
                    }}>Export</Button>
                    <Button size="small" variant="secondary" disabled={busy} onClick={() => { void importFile(); }}>Import</Button>
                </div>
                <div className="vc-fgf-collection-editor">
                    <TextInput value={collectionName} maxLength={80} placeholder="Collection Name" disabled={busy} onChange={setCollectionName} />
                    <Button size="small" variant="secondary" disabled={busy || !collectionName.trim() || collectionName.trim() === collection.name}
                        onClick={() => { void save({ type: "renameCollection", id: collection.id, name: collectionName }); }}>Rename Collection</Button>
                </div>
                <ScrollerThin className="vc-fgf-scroll vc-fgf-collection-list" fade={true}>
                    {incoming && <div className="vc-fgf-import" role="region" aria-label="Save Imported Collection">
                        <strong>{incoming.library.folders.length} folders · {incoming.library.saved.length} GIF links</strong>
                        <TextInput value={incoming.name} maxLength={80} placeholder="Imported Collection Name" disabled={busy}
                            onChange={name => setIncoming({ ...incoming, name })} />
                        <p>This will be saved as a separate collection.</p>
                        <div className="vc-fgf-actions">
                            <Button size="small" disabled={busy || !incoming.name.trim()} onClick={async () => {
                                if (await save({ type: "importCollection", id: crypto.randomUUID(), name: incoming.name, library: incoming.library })) {
                                    setIncoming(null); choose("all"); setQuery(""); setCreationCategory(""); setSelecting(false); setStatus("Collection saved.");
                                }
                            }}>Save Collection</Button>
                            <Button size="small" variant="secondary" disabled={busy} onClick={() => setIncoming(null)}>Cancel</Button>
                        </div>
                    </div>}
                    {workspace.collections.map(item => <Button variant="none" className="vc-fgf-collection" key={item.id} disabled={busy}
                        aria-current={collection.id === item.id ? "page" : undefined} onClick={() => { void switchCollection(item.id); }}>
                        <span>{item.name}</span><small>{item.id === "mine" ? "Your Discord Favorites" : "Saved Collection"}</small>
                    </Button>)}
                    <p className="vc-fgf-hint">Imports stay separate. Switch collections here. Exports include folders, categories and GIF links, not media files.</p>
                </ScrollerThin>
            </aside>
        </div>
    );
}, { noop: false });

const FolderModal = ErrorBoundary.wrap((props: RenderModalProps) => {
    const userId = useStateFromStores([UserStore], () => UserStore.getCurrentUser()?.id);
    const surface = useRef<HTMLDivElement>(null);
    const [offset, setOffset] = useState({ x: 0, y: 0 });
    useLayoutEffect(() => {
        const element = surface.current;
        if (!element) return;
        let frame = 0;
        const align = () => {
            const bounds = element.getBoundingClientRect();
            if (!bounds.width || !bounds.height) return;
            const x = window.innerWidth / 2 - (bounds.left + bounds.width / 2);
            const y = window.innerHeight / 2 - (bounds.top + bounds.height / 2);
            const scaleX = element.offsetWidth ? bounds.width / element.offsetWidth : 1;
            const scaleY = element.offsetHeight ? bounds.height / element.offsetHeight : 1;
            if (Math.abs(x) > 0.5 || Math.abs(y) > 0.5)
                setOffset(previous => ({ x: previous.x + x / scaleX, y: previous.y + y / scaleY }));
        };
        const queueAlign = () => { cancelAnimationFrame(frame); frame = requestAnimationFrame(align); };
        const observer = new ResizeObserver(queueAlign);
        observer.observe(element);
        window.addEventListener("resize", queueAlign);
        align();
        return () => { observer.disconnect(); window.removeEventListener("resize", queueAlign); cancelAnimationFrame(frame); };
    }, [props.transitionState]);
    return <section className="vc-fgf-modal-surface" ref={surface} role="dialog" aria-modal="true" aria-labelledby="vc-fgf-dialog-title"
        onPointerDown={event => event.stopPropagation()} onPointerUp={event => event.stopPropagation()}
        onMouseDown={event => event.stopPropagation()} onMouseUp={event => event.stopPropagation()} onClick={event => event.stopPropagation()}
        style={{ transform: "translate(" + offset.x + "px, " + offset.y + "px)" }} onKeyDown={event => {
            if (event.key === "Escape" && !event.defaultPrevented) { event.stopPropagation(); props.onClose(); }
        }}>
        <header className="vc-fgf-dialog-header">
            <div><h1 id="vc-fgf-dialog-title">Favorite GIF Folders</h1><p>Organize your favorites. Folders and imported collections are saved on this device.</p></div>
            <Button variant="none" size="iconOnly" className="vc-fgf-close" title="Close" aria-label="Close Favorite GIF Folders" onClick={props.onClose}>
                <svg width="24" height="24" viewBox="0 0 24 24" fill="none" aria-hidden="true"><path d="m6 6 12 12M18 6 6 18" stroke="currentColor" strokeWidth="2" strokeLinecap="round" /></svg>
            </Button>
        </header>
        <div className="vc-fgf-dialog-body">
            {userId ? <FolderLibrary key={userId} userId={userId} onClose={props.onClose} /> : <p>Sign in to Discord to view your GIF folders.</p>}
        </div>
    </section>;
}, { noop: false });

function openFolders() {
    openModal(props => <FolderModal {...props} />, {
        modalKey: "favorite-gif-folders",
        onCloseCallback: () => {
            try { ComponentDispatch.dispatchToLastSubscribed("TEXTAREA_FOCUS"); }
            catch (reason) { logger.debug("Chat focus could not be restored", reason); }
        }
    });
}

const FolderChatButton = ErrorBoundary.wrap(() => (
    <ChatBarButton tooltip="Favorite GIF Folders" onClick={openFolders}><GifCollectionIcon width={24} height={24} /></ChatBarButton>
), { noop: true });

migratePluginSettings("Favorite GIF Folders", "FavoriteGifFolders");

export default definePlugin({
    name: "Favorite GIF Folders",
    description: "Organize favorite GIFs into folders, categories and named collections with bulk selection.",
    authors: [{ name: "dmor-me", id: 0n }],
    tags: ["Media", "Organisation"],
    settings,
    dependencies: ["ChatInputButtonAPI"],
    patches: [{
        find: "renderHeaderContent(){",
        replacement: {
            match: /renderHeaderContent\(\)\{/,
            replace: "renderHeaderContent(){return $self.renderHeader({header:this.vcFgfOriginalHeader()});}vcFgfOriginalHeader(){"
        }
    }],
    renderHeader: ErrorBoundary.wrap(({ header }: { header: ReactNode; }) => <>
        {header}
        <div className="vc-fgf-picker-action"><Button size="small" variant="secondary" onClick={openFolders}>Favorite Folders</Button></div>
    </>, { noop: true }),
    chatBarButton: {
        icon: GifCollectionIcon,
        render: ({ isAnyChat, type }) => isAnyChat && type.gifs.allowSending ? <FolderChatButton /> : null
    },
    toolboxActions: { "Favorite GIF Folders": openFolders },
    settingsAboutComponent: ErrorBoundary.wrap(() => <div className="vc-fgf-about">
        <p>Folders and imported GIF links are stored locally for each Discord account. Export a collection to back it up or share it with friends.</p>
        <Button onClick={openFolders}>Open Favorite GIF Folders</Button>
    </div>, { noop: false })
});
