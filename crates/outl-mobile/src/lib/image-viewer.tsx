import { createSignal, Show } from "solid-js";
import { render } from "solid-js/web";

import { ImageViewer } from "../components/ImageViewer";

/**
 * The open image viewer, owned by the app and not by the row that
 * opened it.
 *
 * A row is rebuilt whenever `applyView` swaps in a new outline (the 3 s
 * peer poll, a plugin reply, a capture drain), and a viewer whose state
 * lived in the row closed mid-pinch every time a peer edited the page.
 * So the state is a module signal, and the viewer is drawn by a root of
 * its own, created on first open, that no outline render can unmount.
 */
interface OpenImage {
  src: string;
  alt: string;
}

const [current, setCurrent] = createSignal<OpenImage>();
let host: HTMLElement | null = null;

function ensureHost() {
  if (host?.isConnected) return;
  host = document.createElement("div");
  document.body.appendChild(host);
  render(
    () => (
      <Show when={current()}>
        {(img) => <ImageViewer src={img().src} alt={img().alt} onClose={closeImageViewer} />}
      </Show>
    ),
    host,
  );
}

export function openImageViewer(src: string, alt: string): void {
  setCurrent({ src, alt });
  ensureHost();
}

export function closeImageViewer(): void {
  setCurrent(undefined);
}
