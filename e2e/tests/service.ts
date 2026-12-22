import { spawn, ChildProcess } from "child_process";
import { mkdtempSync, rmSync, writeFileSync } from "fs";
import { tmpdir } from "os";
import { join, resolve } from "path";

const PROGRAM =
  process.env.WALL_SONGS ?? resolve(__dirname, "../../target/debug/wall-songs");

/** The real program with a root directory and a port of its own. NDI is pointed at a place where
 * it is not, so that every machine shows the same. */
export class Service {
  readonly root = mkdtempSync(join(tmpdir(), "wall-songs-e2e-"));
  readonly url: string;
  private child?: ChildProcess;

  constructor(port: number) {
    this.url = `http://127.0.0.1:${port}`;
    writeFileSync(
      join(this.root, "config.toml"),
      `port = ${port}\nwidth = 640\nheight = 360\nfps = 30\n[ndi]\nruntime = "no-ndi-here"\n`,
    );
  }

  start() {
    this.child = spawn(PROGRAM, ["--root", this.root], { stdio: "inherit" });
  }

  async stop() {
    const child = this.child;
    this.child = undefined;
    if (!child || child.exitCode !== null) return;
    const ended = new Promise((done) => child.once("exit", done));
    child.kill("SIGKILL");
    await ended;
  }

  async remove() {
    await this.stop();
    rmSync(this.root, { recursive: true });
  }

  async status() {
    const answer = await fetch(`${this.url}/api/status`);
    return await answer.json();
  }
}
