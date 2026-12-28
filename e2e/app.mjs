// Starts the real desktop application with its own data folder and connects to its window.
import { spawn, spawnSync } from "node:child_process";
import { once } from "node:events";
import fs from "node:fs";
import os from "node:os";
import path from "node:path";
import { chromium } from "playwright-core";

export const out = path.resolve("e2e/.out");
fs.mkdirSync(out, { recursive: true });

/** What a person would see on a machine that nobody is looking at. */
function describeDesktop() {
  const script = `
    Get-CimInstance Win32_Process | Where-Object Name -match 'matter|webview2' | Select-Object ProcessId, ParentProcessId, CommandLine | Format-List | Out-String -Width 400
    Add-Type -AssemblyName System.Windows.Forms, System.Drawing
    $b = [System.Windows.Forms.SystemInformation]::VirtualScreen
    $i = New-Object System.Drawing.Bitmap $b.Width, $b.Height
    [System.Drawing.Graphics]::FromImage($i).CopyFromScreen($b.Location, [System.Drawing.Point]::Empty, $b.Size)
    $i.Save('${path.join(out, "desktop.png")}')`;
  const r = spawnSync("powershell", ["-NoProfile", "-Command", script], { encoding: "utf8" });
  console.log(r.stdout, r.stderr);
}

export class Desktop {
  constructor(port, { exe = "target/debug/matter.exe", files } = {}) {
    this.port = port;
    this.exe = path.resolve(exe);
    this.base = fs.realpathSync.native(fs.mkdtempSync(path.join(os.tmpdir(), "matter-e2e-")));
    this.files = files ?? path.join(this.base, "files");
    fs.mkdirSync(this.files, { recursive: true });
    this.errors = [];
  }
  write(rel, body) {
    const p = path.join(this.files, rel);
    fs.mkdirSync(path.dirname(p), { recursive: true });
    fs.writeFileSync(p, body);
    return p;
  }
  async launch() {
    this.app = spawn(this.exe, [], {
      env: {
        ...process.env,
        MATTER_DATA_DIR: path.join(this.base, "data"),
        MATTER_TEST_PICK: this.files,
        MATTER_TEST_PORT: String(this.port),
        WEBVIEW2_USER_DATA_FOLDER: path.join(this.base, "webview"),
        WEBVIEW2_ADDITIONAL_BROWSER_ARGUMENTS: `--remote-debugging-port=${this.port}`,
      },
      stdio: "inherit",
    });
    // A first start on a fresh machine can take much longer than usual.
    const deadline = Date.now() + 90_000;
    let last;
    for (;;) {
      if (this.app.exitCode !== null) throw new Error(`Matter closed at start with code ${this.app.exitCode}`);
      if (Date.now() > deadline) {
        if (process.env.CI) describeDesktop();
        throw new Error(`The window did not answer: ${last ?? "no page"}`);
      }
      try {
        this.browser = await chromium.connectOverCDP(`http://127.0.0.1:${this.port}`);
        const page = this.browser.contexts()[0]?.pages()[0];
        if (page) {
          page.setDefaultTimeout(10_000);
          page.on("console", (m) => m.type() === "error" && this.errors.push(m.text()));
          page.on("pageerror", (e) => this.errors.push(e.message));
          await page.getByRole("navigation", { name: "Sections" }).waitFor();
          return (this.page = page);
        }
      } catch (e) {
        last = e.message;
      }
      await new Promise((r) => setTimeout(r, 250));
    }
  }
  async quit() {
    await this.browser?.close();
    if (this.app && this.app.exitCode === null) {
      const gone = once(this.app, "exit");
      this.app.kill();
      await gone;
    }
  }
  async dispose() {
    await this.quit();
    // WebView2 helpers outlive the window for a few seconds and hold their profile.
    await new Promise((r) => setTimeout(r, 3000));
    try {
      fs.rmSync(this.base, { recursive: true, force: true, maxRetries: 5, retryDelay: 300 });
    } catch (e) {
      console.log("left behind:", this.base, e.code);
    }
  }
  go(name) {
    return this.page.getByRole("navigation", { name: "Sections" }).getByRole("button", { name }).click();
  }
  async shot(name) {
    if (!this.page) return;
    await this.page.screenshot({ path: path.join(out, `${name}.png`) });
  }
}

export const step = (s) => console.log("ok  ", s);
