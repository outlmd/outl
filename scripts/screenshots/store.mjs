// The App Store listing images: which shots, in what order, and their copy.
//
// Two App Review rules this copy has already been rejected under:
//   2.3.7   no price in a screenshot, and "free" counts as a price.
//   2.3.10  no other platform by name, in the copy or in the fixture on screen.
// `refuseRejectedWords` below holds the copy to both.
import { mobileShots } from "./shots.mjs";

const shot = (order, name, headline, support) => {
  const base = mobileShots.find((s) => s.name === name);
  if (!base) throw new Error(`store.mjs: no mobile shot named ${name}`);
  return { ...base, name: `${order}-${name}`, copy: { headline, support } };
};

/** Settings, then its "Devices and sync" row: the sheet that lists the paired devices. */
const devices = async (page, fx) => {
  await mobileShots.find((s) => s.name === "settings").act(page, fx);
  await page.getByText(/^Devices (and|&) sync$/i).first().click();
  await page.waitForTimeout(1200);
};

export const storeShots = [
  shot("01", "journal", "Write first.\nOrganize later.", "A journal page every day.\nEvery line is a block."),
  shot("02", "person-backlinks", "Link anything\nwith [[ ]]", "Backlinks find every\nmention for you."),
  { name: "03-devices", act: devices, copy: { headline: "Device to device.\nNo account.", support: "Peer-to-peer sync,\nend-to-end encrypted." } },
  shot("04", "project", "Plain markdown.\nReally.", "Regular .md files.\nNo IDs, no lock-in."),
  shot("05", "tasks", "Tasks from\nevery page.", "Grouped by day,\nwith reminders."),
  shot("06", "search-blocks", "Find anything.\nOffline.", "Search every page and block,\nright on your device."),
];

const REJECTED = /\b(free|price|pricing|discount|sale|trial|android|google|windows|linux)\b|[$€£]\s?\d/i;

/** Throws when listing copy carries a word App Review has rejected (or would, by the same rule). */
export function refuseRejectedWords(shots) {
  for (const { name, copy } of shots) {
    const hit = `${copy.headline} ${copy.support}`.match(REJECTED);
    if (hit) throw new Error(`store shot ${name}: "${hit[0]}" is not allowed in App Store screenshots (2.3.7 / 2.3.10)`);
  }
}
refuseRejectedWords(storeShots);

export const storeDevices = [
  {
    prefix: "iphone",
    canvas: { width: 1206, height: 2622 },
    viewport: { width: 402, height: 874 },
    dpr: 3,
    mobile: true,
    schemes: ["dark"],
    safeAreaTop: 59,
    body: { headlineTop: 150, headline: 118, supportTop: 465, support: 54, top: 700, scale: 2.45, bezel: 7, radius: 55, statusHeight: 59, statusPad: 38, statusFont: 17, island: true },
  },
  {
    prefix: "ipad",
    canvas: { width: 2064, height: 2752 },
    viewport: { width: 820, height: 1180 },
    dpr: 2.5,
    mobile: true,
    schemes: ["dark"],
    safeAreaTop: 32,
    body: { headlineTop: 150, headline: 128, supportTop: 490, support: 56, top: 730, scale: 2.12, bezel: 16, radius: 30, statusHeight: 32, statusPad: 26, statusFont: 15, island: false },
  },
];
