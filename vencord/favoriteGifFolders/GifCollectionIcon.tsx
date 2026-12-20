/*
 * Vencord, a Discord client mod
 * Copyright (c) 2026 Vendicated and contributors
 * SPDX-License-Identifier: GPL-3.0-or-later
 */

import { React } from "@webpack/common";
import type { SVGProps } from "react";

export function GifCollectionIcon({ width = 24, height = 24, ...props }: SVGProps<SVGSVGElement>) {
    return (
        <svg width={width} height={height} viewBox="0 0 24 24" fill="none" aria-hidden="true" {...props}>
            <path d="M12 3H4a2 2 0 0 0-2 2v10" stroke="currentColor" strokeWidth="1.9" strokeLinecap="round" opacity=".65" />
            <rect x="5" y="8" width="16" height="13" rx="2.5" stroke="currentColor" strokeWidth="1.9" />
            <path d="m11 11.3 4.6 3.2-4.6 3.2v-6.4Z" fill="currentColor" stroke="currentColor" strokeWidth=".5" strokeLinejoin="round" />
            <path d="m18.5 1.4 1.2 2.4 2.65.4-1.92 1.86.45 2.64-2.38-1.25-2.38 1.25.45-2.64-1.92-1.86 2.65-.4 1.2-2.4Z" fill="currentColor" />
        </svg>
    );
}
