# Desktop graph view

The graph button in the chrome capsule (before Trash) opens `components/GraphPanel.tsx` over the whole window: every page a node, every link an edge.
The `Local graph` button in the page header opens it around the page on screen instead, and both are in the `Cmd+P` palette as **Open graph view** and **Open local graph** (`OpenGraphView` / `OpenLocalGraph`, no chord yet).
Local graph with no page open says so on the status line rather than opening an empty graph.
A second press of the same button closes it, and `appState.graphOpen` (`false`, `"global"` or `{ focus }`) is the flag.

**It is visualization only.**
Nothing in the graph writes: opening a node goes through `openExistingPage` (`open_existing_page`), never `openPageBySlug` / `openJournalFor` / `openRef`, which would create a page that is not there.
A node whose page a peer deleted or renamed since the snapshot is reported on the status line and the graph stays open.

What you can do on the canvas (`src/graph/`, a lazy chunk with its physics in a worker):

- **Zoom** with the wheel or a trackpad pinch, anchored at the cursor, or `+` / `-` / `0` (fit) while the canvas has focus.
- **Pan** by dragging the background.
- **Drag a node** and its neighbours follow like springs; let go and it floats back.
  Shift+drag leaves it pinned, and a double-click on a pinned node unpins it.
- **Hover** dims everything that is not a neighbour and shows how many pages the node links to and how many link to it ("Links to 3 · Linked from 5").
- **Click** selects a node and lights up its neighbours; **double-click** or **Enter** opens it and closes the graph.
  A press that moves more than 4 px is a drag and never opens anything.

The header switches between **Global** and **Local** (depth 1 to 3 hops), hides or shows **Journals** (remembered per device in `localStorage`), filters the side list by title, and counts what is drawn: `N pages · M links · K without links`.
Hiding journals happens before the local graph is walked, so a hop never goes through a hidden day; a journal you opened the local graph on stays.
At most 200 labels are drawn at a time, in either mode: the hovered, selected and centre pages first, then their neighbours and the rest by how connected they are.
The side list holds the visible nodes, most connected first, capped at 200 with `200 of N` below it.
It is the keyboard and screen-reader path into the graph: focusing a row selects and centres its node, and Enter or Space opens it.
While the graph is open, keys without Cmd / Ctrl / Alt stay in it, so no editing command reaches the page behind.
Switching workspace closes it.

`Esc` clears the filter and the selection first, and closes the graph on the second press.

Nothing is read until the graph opens: the `graph_snapshot` call is gated on `graphOpen`, so the panel costs nothing at boot, on a page-list change or on a peer reload.
It reads the same cached backlink index the backlinks section does, so whichever of the two opens first pays the build and warms the other.
There is no live refresh while it is open: close and reopen to see a link written since.
Node colours are the theme's `graph_page_fg`, `graph_journal_fg` and `graph_tag_fg` ([theming](theming.md)); the terminal and the phone have no graph yet ([client parity](client-parity.md)).

Why it reads the warm index and what that costs: [performance](performance.md#the-page-graph-folded-out-of-the-same-index).
