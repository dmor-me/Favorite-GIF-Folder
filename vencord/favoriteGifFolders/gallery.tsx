/*
 * Vencord, a Discord client mod
 * Copyright (c) 2026 Vendicated and contributors
 * SPDX-License-Identifier: GPL-3.0-or-later
 */

import { definePluginSettings } from "@api/Settings";
import ErrorBoundary from "@components/ErrorBoundary";
import { OptionType } from "@utils/types";
import { React, useEffect, useLayoutEffect, useRef, useState } from "@webpack/common";
import type { ReactNode } from "react";

import type { Favorite } from "./model";

export const settings = definePluginSettings({
    visibleOnly: { type: OptionType.BOOLEAN, displayName: "Render Visible GIFs Only", description: "Render only visible GIF rows and a small scrolling buffer.", default: true },
    lazyPreviews: { type: OptionType.BOOLEAN, displayName: "Load Previews as You Scroll", description: "Load GIF previews as you scroll toward them.", default: true },
    pauseOffscreen: { type: OptionType.BOOLEAN, displayName: "Pause Offscreen Animations", description: "Pause animations outside the visible GIF area.", default: true },
    hoverOnly: { type: OptionType.BOOLEAN, displayName: "Animate on Hover Only", description: "Show still previews until hovered or focused.", default: false }
});

export const GifGrid = ErrorBoundary.wrap(({ items, children }: { items: Favorite[]; children(gif: Favorite): ReactNode; }) => {
    const { visibleOnly } = settings.use(["visibleOnly"]);
    const grid = useRef<HTMLDivElement>(null);
    const [range, setRange] = useState({ start: 0, end: 40, columns: 1 });
    useLayoutEffect(() => {
        const node = grid.current;
        const scroll = node?.closest<HTMLElement>(".vc-fgf-main");
        if (!node || !scroll || !visibleOnly) return;
        let frame = 0;
        const measure = () => {
            const box = node.getBoundingClientRect();
            const viewport = scroll.getBoundingClientRect();
            if (!box.width || !viewport.height) return;
            const columns = Math.max(1, Math.floor((box.width + 12) / 142));
            const rows = Math.ceil(items.length / columns);
            const first = Math.max(0, Math.min(rows - 1, Math.floor((viewport.top - box.top) / 208) - 2));
            const last = Math.min(rows, Math.max(first + 1, Math.ceil((viewport.bottom - box.top) / 208) + 2));
            const next = { start: first * columns, end: last * columns, columns };
            setRange(old => old.start === next.start && old.end === next.end && old.columns === columns ? old : next);
        };
        const queue = () => { cancelAnimationFrame(frame); frame = requestAnimationFrame(measure); };
        const observer = new ResizeObserver(queue);
        observer.observe(node); observer.observe(scroll);
        scroll.addEventListener("scroll", queue, { passive: true });
        measure();
        return () => { observer.disconnect(); scroll.removeEventListener("scroll", queue); cancelAnimationFrame(frame); };
    }, [visibleOnly, items.length]);
    const start = visibleOnly ? Math.min(range.start, Math.max(0, items.length - 1)) : 0;
    const end = visibleOnly ? Math.max(start + 1, range.end) : items.length;
    return <div ref={grid} className={visibleOnly ? "vc-fgf-virtual" : "vc-fgf-grid"}
        style={visibleOnly ? { height: Math.max(0, Math.ceil(items.length / range.columns) * 208 - 12) } : undefined}>
        <div className={visibleOnly ? "vc-fgf-grid vc-fgf-virtual-rows" : "vc-fgf-grid-contents"}
            style={visibleOnly ? { top: Math.floor(start / range.columns) * 208, gridTemplateColumns: "repeat(" + range.columns + ", minmax(0, 1fr))" } : undefined}>
            {items.slice(start, end).map(children)}
        </div>
    </div>;
}, { noop: false });

export const PreviewMedia = ErrorBoundary.wrap(({ gif, hovered }: { gif: Favorite; hovered: boolean; }) => {
    const { lazyPreviews, pauseOffscreen, hoverOnly } = settings.use(["lazyPreviews", "pauseOffscreen", "hoverOnly"]);
    const container = useRef<HTMLDivElement>(null);
    const image = useRef<HTMLImageElement>(null);
    const canvas = useRef<HTMLCanvasElement>(null);
    const video = useRef<HTMLVideoElement>(null);
    const [requested, setRequested] = useState(false);
    const [visible, setVisible] = useState(false);
    const [captured, setCaptured] = useState(false);
    const [fallback, setFallback] = useState(false);
    const [failed, setFailed] = useState(false);
    const [reduced, setReduced] = useState(() => matchMedia("(prefers-reduced-motion: reduce)").matches);
    useEffect(() => {
        const media = matchMedia("(prefers-reduced-motion: reduce)");
        const update = () => setReduced(media.matches);
        media.addEventListener("change", update);
        return () => media.removeEventListener("change", update);
    }, []);
    useEffect(() => {
        const node = container.current;
        if (!node) return;
        const root = node.closest(".vc-fgf-main");
        const nearby = new IntersectionObserver(entries => { if (entries[0].isIntersecting) setRequested(true); }, { root, rootMargin: "300px" });
        const onscreen = new IntersectionObserver(entries => setVisible(entries[0].isIntersecting), { root });
        nearby.observe(node); onscreen.observe(node);
        return () => { nearby.disconnect(); onscreen.disconnect(); };
    }, []);
    const load = !lazyPreviews || requested;
    const animate = !reduced && (!hoverOnly || hovered) && (!pauseOffscreen || visible);
    useEffect(() => {
        if (!load || animate || captured || gif.video) return;
        if (typeof ImageDecoder === "undefined") { setFallback(true); return; }
        const abort = new AbortController();
        let decoder: ImageDecoder | undefined;
        void (async () => {
            try {
                const response = await fetch(gif.src, { signal: abort.signal, credentials: "omit" });
                if (!response.ok || !response.body) throw new Error("Preview could not be loaded");
                const type = response.headers.get("content-type")?.split(";")[0] ?? "image/gif";
                decoder = new ImageDecoder({ data: response.body, type });
                const { image: frame } = await decoder.decode({ frameIndex: 0 });
                try {
                    const target = canvas.current;
                    if (!abort.signal.aborted && target) {
                        const scale = Math.min(1, 320 / frame.displayWidth);
                        target.width = Math.max(1, Math.round(frame.displayWidth * scale));
                        target.height = Math.max(1, Math.round(frame.displayHeight * scale));
                        const context = target.getContext("2d");
                        if (context) { context.drawImage(frame, 0, 0, target.width, target.height); setCaptured(true); }
                    }
                } finally { frame.close(); }
            } catch {
                if (!abort.signal.aborted) setFallback(true);
            } finally { decoder?.close(); abort.abort(); }
        })();
        return () => { abort.abort(); decoder?.close(); };
    }, [load, animate, captured, gif.src, gif.video]);
    const freeze = () => {
        const img = image.current;
        const target = canvas.current;
        if (!img?.naturalWidth || !target) return;
        const scale = Math.min(1, 320 / img.naturalWidth);
        target.width = Math.max(1, Math.round(img.naturalWidth * scale));
        target.height = Math.max(1, Math.round(img.naturalHeight * scale));
        const context = target.getContext("2d");
        if (context) { context.drawImage(img, 0, 0, target.width, target.height); setCaptured(true); }
    };
    useLayoutEffect(() => { if (!animate && !gif.video) freeze(); }, [animate]);
    useEffect(() => {
        const element = video.current;
        if (!element) return;
        if (animate && load) void element.play().catch(() => {});
        else element.pause();
        return () => element.pause();
    }, [animate, load]);
    return <div className="vc-fgf-media" ref={container}>
        {failed ? <span>Preview Unavailable</span> : gif.video ?
            <video ref={video} src={load ? gif.src : undefined} muted loop playsInline preload={load ? "metadata" : "none"} draggable={false} onError={() => setFailed(true)} /> : <>
                <canvas ref={canvas} hidden={animate || !captured} />
                {load && (animate || (!captured && fallback)) && <img ref={image} src={gif.src} alt="" hidden={!animate} loading={animate && lazyPreviews ? "lazy" : "eager"} draggable={false}
                    onLoad={() => { if (!animate) freeze(); }} onError={() => setFailed(true)} />}
            </>}
    </div>;
}, { noop: false });
