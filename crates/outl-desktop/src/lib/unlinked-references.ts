/** The desktop's one "Unlinked references" state, bound to the open page. */

import { createRoot } from "solid-js";

import { backlinkCommitPlan } from "@outl/shared/backlink-edit";
import { createUnlinkedReferences } from "@outl/shared/unlinked-references";

import { trackBacklinks } from "./backlinks-fetch";
import { appState } from "./store";
import { applyPageState } from "./page-view";

export const unlinkedReferences = createRoot(() =>
  createUnlinkedReferences({
    page: () => appState.page,
    onLinked: async (view, row) => {
      const plan = backlinkCommitPlan({
        sourcePageId: row.source_page?.id ?? "",
        openPageId: appState.page?.id,
      });
      if (plan.applyView) applyPageState(view);
      // The mention is now a linked reference of the open page.
      await trackBacklinks();
    },
  }),
);
