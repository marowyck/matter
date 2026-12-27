// The whole path on the real application, with real files in a temporary folder.
import assert from "node:assert/strict";
import fs from "node:fs";
import path from "node:path";
import { Desktop, step } from "./app.mjs";

const d = new Desktop(9342);
d.write("research/postgres-notes.md", "# Notes\n\nPostgreSQL pooling and vacuum. The numbers are in [the budget](../budget.csv).\n");
d.write("research/pool-tuning.md", "# Tuning\n\nPooling in PostgreSQL: vacuum, checkpoint and pooling limits explained with vacuum timings.\n");
d.write("budget.csv", "item,cost\nserver,10\n");
d.write("copy/budget.csv", "item,cost\nserver,10\n");
d.write("tool.bat", "@echo off\r\necho x> ran.txt\r\n");
d.write("broken.pdf", "%PDF-1.4 this is not really a document");
const count = () => p.getByRole("option").count();
let p;
try {
  p = await d.launch();
  const row = (name) => p.locator(".objects").getByRole("option").filter({ hasText: name });
  let inspector = p.getByRole("complementary", { name: "Inspector" });
  let search = p.getByRole("textbox", { name: "Search", exact: true });
  await p.getByText("Choose a folder to explore").waitFor();
  step("starts empty, with no invented data");

  await p.getByRole("button", { name: "Add folder" }).click();
  await p.getByText("Up to date").waitFor({ timeout: 40_000 });
  await d.go("Search");
  await row("postgres-notes.md").waitFor();
  assert.equal(await count(), 6);
  step("indexes a real folder");

  await search.fill("content:checkpoint");
  await row("postgres-notes.md").waitFor({ state: "detached" });
  await row("pool-tuning.md").waitFor();
  step("searches inside files");

  await search.fill("name:notes");
  await row("pool-tuning.md").waitFor({ state: "detached" });
  await row("postgres-notes.md").click();
  await inspector.locator("small", { hasText: "Links to budget.csv" }).waitFor();
  await inspector.getByText(/^[0-9a-f]{64}$/).waitFor();
  step("explains a connection and shows the hash");

  const why = inspector.getByRole("button", { name: "Why budget.csv is connected" });
  await why.first().click();
  await inspector.getByRole("button", { name: "Reject" }).click();
  await inspector.locator("small", { hasText: "Links to budget.csv" }).waitFor({ state: "detached" });
  step("a rejected connection leaves");

  await inspector.getByRole("combobox", { name: "Add a tag" }).fill("reading");
  await p.keyboard.press("Enter");
  await inspector.getByRole("button", { name: "Remove tag reading" }).waitFor();
  await search.fill("tag:reading");
  await row("postgres-notes.md").waitFor();
  step("tags a file and finds it by tag");

  await d.go("Spaces");
  await p.getByRole("button", { name: "New space" }).click();
  await p.getByLabel("Name", { exact: true }).fill("Database");
  await p.getByRole("button", { name: "Create" }).click();
  await p.getByText("This space is empty").waitFor();
  await d.go("Search");
  await search.fill("pool-tuning");
  await row("pool-tuning.md").waitFor();
  const from = await row("pool-tuning.md").boundingBox();
  await p.mouse.move(from.x + 60, from.y + 15);
  await p.mouse.down();
  await p.mouse.move(from.x + 90, from.y + 40, { steps: 4 });
  const target = p.locator(".dock > div").filter({ hasText: "Database" });
  await target.waitFor();
  const to = await target.boundingBox();
  await p.mouse.move(to.x + to.width / 2, to.y + to.height / 2, { steps: 6 });
  await p.mouse.move(to.x + to.width / 2 + 3, to.y + to.height / 2);
  await p.locator('.dock [data-over="true"]').waitFor();
  await p.mouse.up();
  await p.getByText("Added to Database").waitFor();
  await d.go("Spaces");
  await p.getByRole("button", { name: /^Database/ }).click();
  await row("pool-tuning.md").waitFor();
  assert.ok(fs.existsSync(path.join(d.files, "research/pool-tuning.md")));
  step("drags a file into a space, leaving it in its folder");

  await d.go("Collections");
  await p.getByRole("button", { name: "New collection" }).first().click();
  await p.getByLabel("Name", { exact: true }).fill("Sheets");
  await p.getByLabel("Value").fill("csv");
  await p.getByText("2 files match now").waitFor();
  await p.getByRole("button", { name: "Create", exact: true }).click();
  await row("budget.csv").first().waitFor();
  assert.equal(await row("budget.csv").count(), 2);
  step("a smart collection fills itself");

  await d.go("Search");
  await search.fill("tool");
  await row("tool.bat").dblclick();
  await p.getByRole("dialog").getByText("Run tool.bat?").waitFor();
  await p.getByRole("button", { name: "Cancel" }).click();
  assert.ok(!fs.existsSync(path.join(d.files, "ran.txt")));
  step("asks before running a program");

  await d.go("Indexing");
  await p.locator(".failure").filter({ hasText: "broken.pdf" }).waitFor();
  await d.shot("20-problems");
  step("reports a broken PDF and keeps going");

  await d.go("Settings");
  await p.getByRole("button", { name: "Back up now" }).click();
  await p.getByRole("button", { name: "Restore" }).first().waitFor();
  await d.go("Search");
  await search.fill("postgres-notes");
  await row("postgres-notes.md").click();
  await inspector.getByRole("button", { name: "Remove tag reading" }).click();
  await inspector.getByRole("button", { name: "Remove tag reading" }).waitFor({ state: "detached" });
  await d.go("Settings");
  await p.getByRole("button", { name: "Restore" }).first().click();
  await p.getByRole("dialog").getByRole("button", { name: "Restore" }).click();
  await inspector.getByRole("button", { name: "Remove tag reading" }).waitFor();
  step("restores a backup");

  await d.quit();
  p = await d.launch();
  inspector = p.getByRole("complementary", { name: "Inspector" });
  search = p.getByRole("textbox", { name: "Search", exact: true });
  await d.go("Spaces");
  await p.getByRole("button", { name: /^Database/ }).click();
  await row("pool-tuning.md").waitFor();
  await d.go("Search");
  await search.fill("name:notes");
  await row("postgres-notes.md").click();
  await inspector.getByRole("button", { name: "Remove tag reading" }).waitFor();
  assert.equal(await inspector.locator("small", { hasText: "Links to budget.csv" }).count(), 0);
  step("keeps spaces, tags and the rejection after a restart");

  await search.fill("budget");
  await row("budget.csv").first().click();
  fs.writeFileSync(path.join(d.files, "budget.csv"), "x".repeat(2048));
  await row("2.0 KB").waitFor();
  step("follows a modification");
  fs.renameSync(path.join(d.files, "budget.csv"), path.join(d.files, "budget-2027.csv"));
  await row("budget-2027.csv").waitFor();
  step("follows a rename");
  fs.rmSync(path.join(d.files, "budget-2027.csv"));
  await row("budget-2027.csv").waitFor({ state: "detached" });
  step("follows a deletion");

  await d.go("Indexing");
  await p.getByRole("button", { name: /^Remove C:/ }).click();
  await p.getByRole("button", { name: "Remove folder" }).click();
  await p.getByText("No folders yet").waitFor();
  assert.ok(fs.existsSync(path.join(d.files, "research", "postgres-notes.md")));
  step("forgets a folder without touching its files");
  assert.deepEqual(d.errors, []);
} catch (e) {
  await d.shot("milestone-failure").catch(() => {});
  console.log("page errors:", d.errors);
  throw e;
} finally {
  await d.dispose();
}
