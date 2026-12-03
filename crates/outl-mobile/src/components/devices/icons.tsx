/**
 * Inline glyphs for the Devices sheet. `currentColor` throughout, so a
 * glyph takes the colour of the text it sits in; none of them carries a
 * colour of its own. `@outl/shared/icons` has none of these shapes.
 */

import type { JSX } from "solid-js";

function Svg(props: { size?: number; children: JSX.Element }) {
  return (
    <svg
      width={props.size ?? 18}
      height={props.size ?? 18}
      viewBox="0 0 24 24"
      fill="none"
      stroke="currentColor"
      stroke-width="2"
      stroke-linecap="round"
      stroke-linejoin="round"
      aria-hidden="true"
    >
      {props.children}
    </svg>
  );
}

export const ScanIcon = () => (
  <Svg size={20}>
    <path d="M3 7V5a2 2 0 0 1 2-2h2M17 3h2a2 2 0 0 1 2 2v2M21 17v2a2 2 0 0 1-2 2h-2M7 21H5a2 2 0 0 1-2-2v-2" />
    <rect x="7" y="7" width="10" height="10" rx="1" />
  </Svg>
);

export const QrIcon = () => (
  <Svg size={20}>
    <rect x="3" y="3" width="7" height="7" rx="1" />
    <rect x="14" y="3" width="7" height="7" rx="1" />
    <rect x="3" y="14" width="7" height="7" rx="1" />
    <path d="M14 14h3v3h-3zM20 14v.01M14 20h.01M17 20h4v-3" />
  </Svg>
);

export const PencilIcon = () => (
  <Svg size={14}>
    <path d="M12 20h9" />
    <path d="M16.5 3.5a2.1 2.1 0 0 1 3 3L7 19l-4 1 1-4Z" />
  </Svg>
);

export const InfoIcon = (props: { size?: number }) => (
  <Svg size={props.size ?? 16}>
    <circle cx="12" cy="12" r="9" />
    <path d="M12 11v5M12 8v.01" />
  </Svg>
);

export const DownloadIcon = () => (
  <Svg size={18}>
    <path d="M12 3v12M7 10l5 5 5-5M4 21h16" />
  </Svg>
);

export const ChevronRightIcon = () => (
  <Svg size={16}>
    <path d="m9 6 6 6-6 6" />
  </Svg>
);

export const PhoneIcon = () => (
  <Svg size={16}>
    <rect x="7" y="2" width="10" height="20" rx="2.5" />
    <path d="M11 18h2" />
  </Svg>
);

/** A remote device: the op log cannot tell a phone from a laptop. */
export const DeviceSquareIcon = () => (
  <Svg size={16}>
    <rect x="4" y="4" width="16" height="16" rx="4" />
  </Svg>
);
