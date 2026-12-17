/**
 * The sheet behind the count at the end of a block: which blocks cite it.
 *
 * Its own module because `Journal.tsx` is at its file-size baseline, and
 * because the load is a race by construction: the user can tap another
 * count, or close the sheet, while the first answer is still in flight.
 * The token below is what keeps a slow reply from landing on a sheet
 * that has moved on.
 *
 * The list is lazy and reads nothing while the sheet is closed: the
 * count on the row comes from one batched call per outline
 * (`Journal.embeds.ts`), the rows themselves only from a tap.
 */

import { createSignal, type Accessor } from "solid-js";

import { blockRefBacklinks } from "@outl/shared/api/block-refs";
import type { Backlink } from "@outl/shared/api/types";

import type { LandingLink } from "./Journal.landing";

export interface BlockRefsDeps {
  /** `createBacklinkLanding(...).jump`: open the citing block's page there. */
  jump: (link: LandingLink) => Promise<void>;
  /** A sentence for the status line. */
  notify: (message: string) => void;
}

/** What `<BlockRefsSheet />` takes, as getters so a spread stays reactive. */
export interface BlockRefsSheetProps {
  open: boolean;
  /** `null` while the list is loading. */
  links: Backlink[] | null;
  onClose: () => void;
  onJump: (link: Backlink) => void;
}

export interface BlockRefs {
  /** The block whose citations are on screen, `null` when closed. */
  openId: Accessor<string | null>;
  open: (id: string) => void;
  close: () => void;
  sheetProps: BlockRefsSheetProps;
}

export function createBlockRefs(deps: BlockRefsDeps): BlockRefs {
  const [openId, setOpenId] = createSignal<string | null>(null);
  const [links, setLinks] = createSignal<Backlink[] | null>(null);
  let token = 0;

  function close() {
    token++;
    setOpenId(null);
    setLinks(null);
  }

  function open(id: string) {
    const mine = ++token;
    setOpenId(id);
    setLinks(null);
    blockRefBacklinks(id)
      .then((rows) => {
        if (mine === token) setLinks(rows);
      })
      .catch(() => {
        if (mine !== token) return;
        close();
        deps.notify("Could not load the blocks that cite this one.");
      });
  }

  return {
    openId,
    open,
    close,
    sheetProps: {
      get open() {
        return openId() !== null;
      },
      get links() {
        return links();
      },
      onClose: close,
      onJump: (link) => {
        close();
        void deps.jump(link);
      },
    },
  };
}
