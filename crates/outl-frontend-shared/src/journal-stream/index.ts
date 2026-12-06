/**
 * Journal stream: scrolling past the end of a day shows the previous days.
 * Client-agnostic pieces; the rows and the scroller stay per client.
 * Pure except `pref`, which holds the per-device on/off signal both clients read.
 */
export * from "./model";
export * from "./sentinel";
export * from "./scroll-anchor";
export * from "./stream-step";
export * from "./pin";
export * from "./pref";
