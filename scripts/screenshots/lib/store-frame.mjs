// Composes one App Store screenshot: headline, one line of support copy
// and the app inside a device body, at the exact pixel size App Store
// Connect accepts for that slot. Rendered by Chromium, like frame.mjs.
import { readFileSync } from "node:fs";

const SIGNAL = `<svg width="19" height="12" viewBox="0 0 19 12" fill="#fff"><rect y="8" width="3.4" height="4" rx="1"/><rect x="5" y="5.5" width="3.4" height="6.5" rx="1"/><rect x="10" y="3" width="3.4" height="9" rx="1"/><rect x="15" width="3.4" height="12" rx="1"/></svg>`;
const BATTERY = `<svg width="27" height="13" viewBox="0 0 27 13"><rect x=".5" y=".5" width="23" height="12" rx="3.8" fill="none" stroke="#fff" opacity=".45"/><rect x="2" y="2" width="20" height="9" rx="2.5" fill="#fff"/><rect x="25" y="4.3" width="1.6" height="4.4" rx=".8" fill="#fff" opacity=".5"/></svg>`;

export async function storeFrame(browser, { raw, out, device, copy }) {
  const { canvas, viewport, body } = device;
  const src = `data:image/png;base64,${readFileSync(raw).toString("base64")}`;
  const lines = (s) => s.split("\n").join("<br>");
  const page = await browser.newPage({ deviceScaleFactor: 1, viewport: canvas });
  try {
    await page.setContent(`<!doctype html><style>
      *{box-sizing:border-box}
      html,body{margin:0}
      body{width:${canvas.width}px;height:${canvas.height}px;overflow:hidden;position:relative;text-align:center;
        font-family:"Helvetica Neue",Helvetica,Arial,sans-serif;-webkit-font-smoothing:antialiased;
        background:linear-gradient(180deg,#2f1d5e 0%,#1e1343 45%,#0c0a1a 100%)}
      h1{position:absolute;top:${body.headlineTop}px;width:100%;margin:0;color:#fff;font-size:${body.headline}px;line-height:1.14;font-weight:700;letter-spacing:-.01em}
      p{position:absolute;top:${body.supportTop}px;width:100%;margin:0;color:#cbbcff;font-size:${body.support}px;line-height:1.3;font-weight:500}
      .device{position:absolute;top:${body.top}px;left:50%;width:${viewport.width + 2 * body.bezel}px;
        padding:${body.bezel}px;border-radius:${body.radius + body.bezel}px;background:#15131d;
        transform:translateX(-50%) scale(${body.scale});transform-origin:top center;
        box-shadow:0 0 0 1px #3a3450,0 24px 60px rgba(0,0,0,.55)}
      .screen{position:relative;width:${viewport.width}px;height:${viewport.height}px;border-radius:${body.radius}px;overflow:hidden}
      img{display:block;width:100%;height:100%}
      .bar{position:absolute;top:0;left:0;right:0;height:${body.statusHeight}px;padding:0 ${body.statusPad}px;display:flex;justify-content:space-between;align-items:center;
        color:#fff;font:600 ${body.statusFont}px "Helvetica Neue",Helvetica,Arial,sans-serif}
      .bar span{display:flex;gap:7px;align-items:center}
      .island{position:absolute;top:11px;left:50%;width:125px;height:37px;margin-left:-62.5px;border-radius:19px;background:#000}
    </style>
    <h1>${lines(copy.headline)}</h1><p>${lines(copy.support)}</p>
    <div class="device"><div class="screen"><img src="${src}">
      <div class="bar"><b>9:41</b><span>${SIGNAL}${BATTERY}</span></div>${body.island ? '<div class="island"></div>' : ""}
    </div></div>`);
    await page.locator("img").evaluate((img) => img.decode());
    await page.screenshot({ path: out });
  } finally {
    await page.close();
  }
}
