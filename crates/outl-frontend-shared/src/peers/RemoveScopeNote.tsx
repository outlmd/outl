/**
 * What "Remove" on a paired device actually does (issue 158): it stops
 * *this* device syncing with the other, and nothing more. A bare button
 * reads as "cut it off", a promise no client can keep, so every client
 * that offers Remove shows this sentence, from here, in the same words.
 */

import type { JSX } from "solid-js";

export function RemoveScopeNote(props: { id?: string; class?: string }): JSX.Element {
  return (
    <p id={props.id} class={props.class}>
      Removing a device only stops <em>this</em> device syncing with it. Your other devices
      keep their own list, so remove it there too. It also keeps the copy of your notes it
      already has.
    </p>
  );
}
