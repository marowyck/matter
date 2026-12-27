// Opens the application on an existing large index and times what a person would feel.
//   node e2e/large.mjs <database> [exe]
import fs from "node:fs";
import path from "node:path";
import { Desktop } from "./app.mjs";

const [, , db, exe] = process.argv;
const d = new Desktop(9344, exe ? { exe } : {});
fs.mkdirSync(path.join(d.base, "data"), { recursive: true });
for (const s of ["", "-wal"]) if (fs.existsSync(db + s)) fs.copyFileSync(db + s, path.join(d.base, "data", `matter.db${s}`));

const report = (name, ms) => console.log(`${name.padEnd(34)} ${Math.round(ms)} ms`);
try {
  const t = performance.now();
  const p = await d.launch();
  await p.locator(".figures").waitFor();
  report("start to overview", performance.now() - t);
  const timed = async (name, act, ready) => {
    const s = performance.now();
    await act();
    await ready.waitFor({ timeout: 30_000 });
    report(name, performance.now() - s);
  };
  await p.waitForTimeout(500);
  await d.shot("30-large-overview");
  await timed("open search", () => d.go("Search"), p.locator(".rows .row").first());
  const box = p.getByRole("textbox", { name: "Search", exact: true });
  await timed("find one file by name", () => box.fill("file-4321."), p.locator(".rows .row").filter({ hasText: "file-4321." }).first());
  await timed("find a word inside files", () => box.fill("content:bababa type:md"), p.locator(".rows .snippet mark").first());
  await timed("open timeline", () => d.go("Timeline"), p.locator(".entries .line").first());
  await timed("open graph", () => d.go("Explore"), p.locator(".explore-legend .mono").first());
  await p.waitForTimeout(1200);
  await d.shot("31-large-graph");
  // Longest gap between frames while the map is dragged.
  await p.evaluate(() => {
    window.gaps = [];
    let last = performance.now();
    const f = (n) => (window.gaps.push(n - last), (last = n), requestAnimationFrame(f));
    requestAnimationFrame(f);
  });
  await p.mouse.move(600, 650);
  await p.mouse.down();
  for (let i = 0; i < 60; i++) await p.mouse.move(600 + i * 3, 650 - i);
  await p.mouse.up();
  const gaps = (await p.evaluate(() => window.gaps)).slice(2).sort((a, b) => a - b);
  report("frame while dragging, median", gaps[gaps.length >> 1]);
  report("frame while dragging, 95%", gaps[Math.floor(gaps.length * 0.95)]);
  const s = performance.now();
  await p.getByText("Up to date").waitFor({ timeout: 60_000 });
  report("start scan finished after another", performance.now() - s);
  console.log("page errors:", d.errors);
} finally {
  await d.dispose();
}
