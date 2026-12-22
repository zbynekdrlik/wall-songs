import { spawn, ChildProcess } from "child_process";
import { mkdirSync, mkdtempSync, rmSync, writeFileSync } from "fs";
import { tmpdir } from "os";
import { dirname, join, resolve } from "path";

const PROGRAM =
  process.env.WALL_SONGS ?? resolve(__dirname, "../../target/debug/wall-songs");

/** The real program with a root directory and a port of its own. NDI and the MIDI port are pointed
 * at places where they are not, so that every machine shows the same. */
export class Service {
  readonly root = mkdtempSync(join(tmpdir(), "wall-songs-e2e-"));
  readonly url: string;
  private child?: ChildProcess;

  constructor(port: number) {
    this.url = `http://127.0.0.1:${port}`;
    writeFileSync(
      join(this.root, "config.toml"),
      `port = ${port}\nwidth = 640\nheight = 360\nfps = 30\n[ndi]\nruntime = "no-ndi-here"\n[midi]\nport = "no-port-here"\n`,
    );
  }

  /** Writes a file of the root directory. */
  write(name: string, text: string) {
    const path = join(this.root, name);
    mkdirSync(dirname(path), { recursive: true });
    writeFileSync(path, text);
  }

  start(...args: string[]) {
    this.child = spawn(PROGRAM, [...args, "--root", this.root], { stdio: "inherit" });
  }

  /** Starts with notes from a file, which takes the place of the MIDI port. */
  replay(notes: string) {
    this.write("notes.txt", notes);
    this.start("replay", join(this.root, "notes.txt"));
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
