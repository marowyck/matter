// Opens the sample environment and captures every section.
import { Desktop } from "./app.mjs";

const d = new Desktop(9341, process.argv[2] ? { exe: process.argv[2] } : {});
try {
  const p = await d.launch();
  await d.shot("00-first-launch");
  await p.getByRole("button", { name: "Try the sample" }).click();
  await p.getByText("Sample environment").waitFor();
  await p.getByText("Up to date").waitFor({ timeout: 60_000 });
  await p.waitForTimeout(1500);
  await p.getByRole("button", { name: "atlas-api" }).first().click();
  await p.waitForTimeout(400);
  await d.shot("01-overview");
  await d.go("Explore");
  await p.waitForTimeout(1500);
  await d.shot("02-explore");
  await p.keyboard.press("Control+k");
  await p.getByRole("combobox", { name: "Search everything" }).fill("pool");
  await p.waitForTimeout(500);
  await d.shot("03-palette");
  await p.getByRole("option").filter({ hasText: "connection-pooling.md" }).first().click();
  await p.waitForTimeout(500);
  await d.shot("04-explore-selected");
  await p.getByRole("button", { name: "Radial" }).click();
  await p.waitForTimeout(1200);
  await d.shot("05-radial");
  await p.getByRole("button", { name: "Hierarchy" }).click();
  await p.waitForTimeout(1200);
  await d.shot("06-hierarchy");
  await d.go("Spaces");
  await p.getByRole("button", { name: "New space" }).click();
  await p.getByLabel("Name", { exact: true }).fill("University");
  await d.shot("07-space-panel");
  await p.getByRole("button", { name: "Create" }).click();
  await p.waitForTimeout(500);
  await d.go("Search");
  await p.getByRole("textbox", { name: "Search", exact: true }).fill("transaction pooling");
  await p.waitForTimeout(700);
  await d.shot("08-search");
  await d.go("Collections");
  await p.getByRole("navigation", { name: "Collections" }).getByRole("button").nth(1).click();
  await p.waitForTimeout(500);
  await p.getByRole("button", { name: "Edit collection" }).click();
  await p.waitForTimeout(500);
  await d.shot("09-collection");
  await d.go("Timeline");
  await p.waitForTimeout(600);
  await d.shot("10-timeline");
  await d.go("Indexing");
  await p.waitForTimeout(500);
  await d.shot("11-indexing");
  await d.go("Settings");
  await p.waitForTimeout(500);
  await d.shot("12-settings");
  // The smallest window the application allows.
  await p.setViewportSize({ width: 960, height: 600 });
  for (const s of ["Overview", "Explore", "Spaces", "Collections", "Timeline", "Search", "Indexing", "Settings"]) {
    await d.go(s);
    await p.waitForTimeout(700);
    await d.shot(`small-${s.toLowerCase()}`);
    const wide = await p.evaluate(() => document.documentElement.scrollWidth > innerWidth);
    if (wide) throw new Error(`${s} does not fit a small window`);
  }
} catch (e) {
  await d.shot("failure").catch(() => {});
  throw e;
} finally {
  console.log("page errors:", d.errors);
  await d.dispose();
}
