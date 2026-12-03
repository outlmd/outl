/** The sheet's title and its two pairing actions. */

import { QrIcon, ScanIcon } from "./icons";

interface TitleRowProps {
  scanning: boolean;
  busy: boolean;
  /** The host QR is on screen, so the second button hides it. */
  qrShowing: boolean;
  onScan: () => void;
  onMyQr: () => void;
}

export function TitleRow(props: TitleRowProps) {
  return (
    <div class="mb-4 flex items-center justify-between gap-3">
      <h2 class="text-title1 font-bold leading-tight">Devices</h2>
      <div class="flex items-stretch gap-2">
        <button
          type="button"
          aria-label="Scan a QR code from another device"
          onClick={() => props.onScan()}
          disabled={props.scanning || props.busy}
          class="flex min-h-11 min-w-14 flex-col items-center justify-center gap-0.5 rounded-xl bg-(--color-outl-accent) px-3 py-1.5 text-caption2 font-semibold text-(--color-outl-accent-fg) active:opacity-80 disabled:opacity-50"
        >
          <ScanIcon />
          {props.scanning ? "Scanning…" : "Scan"}
        </button>
        <button
          type="button"
          aria-label={props.qrShowing ? "Hide my QR code" : "Show my QR code"}
          onClick={() => props.onMyQr()}
          disabled={props.busy || props.scanning}
          class="flex min-h-11 min-w-14 flex-col items-center justify-center gap-0.5 rounded-xl border border-(--color-outl-border) px-3 py-1.5 text-caption2 font-semibold text-(--color-outl-accent) active:opacity-70 disabled:opacity-50"
          style={{
            background: "color-mix(in srgb, var(--color-outl-accent) 10%, transparent)",
          }}
        >
          <QrIcon />
          {props.qrShowing ? "Hide QR" : "My QR"}
        </button>
      </div>
    </div>
  );
}
