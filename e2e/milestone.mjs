// Drives the real desktop window through the first milestone.
// Build first with: pnpm tauri build --debug --no-bundle
import assert from "node:assert/strict";
import { spawn } from "node:child_process";
import { once } from "node:events";
import fs from "node:fs";
import os from "node:os";
import path from "node:path";
import { chromium } from "playwright-core";

const exe = path.resolve(process.argv[2] ?? "target/debug/matter.exe");
const base = fs.realpathSync.native(fs.mkdtempSync(path.join(os.tmpdir(), "matter-e2e-")));
const files = path.join(base, "files");
const out = path.resolve("e2e/.out");
fs.mkdirSync(out, { recursive: true });
fs.mkdirSync(path.join(files, "research"), { recursive: true });
fs.writeFileSync(path.join(files, "research", "postgres-notes.md"), "# Notes");
fs.writeFileSync(path.join(files, "budget.csv"), "a,b\n1,2");
fs.writeFileSync(path.join(files, "tool.bat"), "echo should never run > ran.txt");

const port = 9333;
let app, browser;

async function launch() {
  app = spawn(exe, [], {
    env: {
      ...process.env,
      MATTER_DATA_DIR: path.join(base, "data"),
      MATTER_TEST_PICK: files,
      WEBVIEW2_USER_DATA_FOLDER: path.join(base, "webview"),
      WEBVIEW2_ADDITIONAL_BROWSER_ARGUMENTS: `--remote-debugging-port=${port}`,
    },
    stdio: "inherit",
  });
  for (let i = 0; ; i++) {
    try {
      browser = await chromium.connectOverCDP(`http://127.0.0.1:${port}`);
      const page = browser.contexts()[0]?.pages()[0];
      if (page) {
        page.setDefaultTimeout(10_000);
        page.on("console", (m) => m.type() === "error" && console.log("page error:", m.text()));
        await page.getByText("Matter", { exact: true }).waitFor();
        return page;
      }
    } catch (e) {
      if (i > 40) throw e;
    }
    await new Promise((r) => setTimeout(r, 250));
  }
}

async function quit() {
  await browser?.close();
  if (app && app.exitCode === null) {
    const gone = once(app, "exit");
    app.kill();
    await gone;
  }
}

const step = (s) => console.log("ok  ", s);
try {
  let page = await launch();
  const row = (name) => page.getByRole("option").filter({ hasText: name });
  await page.getByText("Add a folder to begin").waitFor();
  step("starts empty, with no invented data");

  await page.getByRole("button", { name: "Add folder" }).click();
  await row("postgres-notes.md").waitFor();
  assert.equal(await page.getByRole("option").count(), 3);
  step("indexes a real folder");

  await row("budget.csv").click();
  const inspector = page.getByLabel("Inspector");
  await inspector.getByText("text/csv").waitFor();
  await inspector.getByText(/^[0-9a-f]{64}$/).waitFor();
  step("inspects metadata and hash");

  await row("tool.bat").dblclick();
  await page.getByRole("dialog").getByText("Run tool.bat?").waitFor();
  await page.screenshot({ path: path.join(out, "confirm.png") });
  await page.getByRole("button", { name: "Cancel" }).click();
  assert.ok(!fs.existsSync(path.join(files, "ran.txt")));
  step("asks before running a program");

  await page.getByLabel("Search files").fill("postgres");
  await row("budget.csv").waitFor({ state: "detached" });
  assert.equal(await page.getByRole("option").count(), 1);
  step("searches");
  await page.screenshot({ path: path.join(out, "main.png") });

  await quit();
  page = await launch();
  await row("postgres-notes.md").waitFor();
  step("keeps the index after a restart");

  await row("budget.csv").click();
  fs.writeFileSync(path.join(files, "budget.csv"), "x".repeat(2048));
  await page.getByLabel("Inspector").getByText("2.0 KB").waitFor();
  step("follows a modification");
  fs.renameSync(path.join(files, "budget.csv"), path.join(files, "budget-2027.csv"));
  await row("budget-2027.csv").waitFor();
  step("follows a rename");
  fs.rmSync(path.join(files, "budget-2027.csv"));
  await row("budget-2027.csv").waitFor({ state: "detached" });
  step("follows a deletion");

  await page.getByRole("button", { name: "Remove", exact: true }).click();
  await page.getByRole("button", { name: "Remove folder" }).click();
  await page.getByText("Add a folder to begin").waitFor();
  assert.ok(fs.existsSync(path.join(files, "research", "postgres-notes.md")));
  step("forgets a folder without touching its files");
} finally {
  await quit();
  // WebView2 helpers outlive the window for a few seconds and hold their profile.
  await new Promise((r) => setTimeout(r, 3000));
  try {
    fs.rmSync(base, { recursive: true, force: true, maxRetries: 5, retryDelay: 300 });
  } catch (e) {
    console.log("left behind:", base, e.code);
  }
}
