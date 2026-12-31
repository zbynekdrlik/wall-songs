import { spawn, ChildProcess } from "child_process";
import { createSocket } from "dgram";
import {
  appendFileSync,
  mkdirSync,
  mkdtempSync,
  readFileSync,
  rmSync,
  writeFileSync,
} from "fs";
import { createServer } from "http";
import { AddressInfo } from "net";
import { tmpdir } from "os";
import { dirname, join, resolve } from "path";

export const PROGRAM =
  process.env.WALL_SONGS ?? resolve(__dirname, "../../target/debug/wall-songs");

/** A port nobody uses, so that the tests of two checkouts on one machine do not get the answers of
 * each other. Not one that the system chooses: it would give the same one to the next connection
 * of any program before the service is there. */
export async function freePort(): Promise<number> {
  const free = (port: number) =>
    new Promise<boolean>((done) => {
      const probe = createServer();
      probe.once("error", () => done(false));
      probe.listen(port, "0.0.0.0", () => probe.close(() => done(true)));
    });
  for (let i = 0; i < 10_000; i++) {
    const port = 20_000 + ((process.pid + i) % 10_000);
    if (await free(port)) return port;
  }
  throw new Error("no free port");
}

/** The real program with a root directory and a port of its own. NDI and the MIDI port are pointed
 * at places where they are not, so that every machine shows the same. */
export class Service {
  readonly root = mkdtempSync(join(tmpdir(), "wall-songs-e2e-"));
  readonly url: string;
  private child?: ChildProcess;

  constructor(readonly port: number) {
    this.url = `http://127.0.0.1:${port}`;
    writeFileSync(
      join(this.root, "config.toml"),
      `port = ${port}\nwidth = 640\nheight = 360\nfps = 30\n[ndi]\nruntime = "no-ndi-here"\n[midi]\nport = "no-port-here"\n`,
    );
  }

  /** Adds to the configuration, before the start. */
  configure(text: string) {
    appendFileSync(join(this.root, "config.toml"), text);
  }

  /** Writes a file of the root directory. */
  write(name: string, text: string | Buffer) {
    const path = join(this.root, name);
    mkdirSync(dirname(path), { recursive: true });
    writeFileSync(path, text);
  }

  read(name: string): string {
    return readFileSync(join(this.root, name), "utf8");
  }

  start(...args: string[]) {
    this.child = spawn(PROGRAM, [...args, "--root", this.root], { stdio: "inherit" });
  }

  /** Starts with notes from a file, which takes the place of the MIDI port. */
  replay(notes: string) {
    this.write("notes.txt", notes);
    this.start("replay", join(this.root, "notes.txt"));
  }

  /** Speaks for the program that listens to the band, until the returned function is called. */
  ears(message: () => object) {
    const socket = createSocket("udp4");
    const timer = setInterval(
      () => socket.send(JSON.stringify(message()), this.port, "127.0.0.1"),
      20,
    );
    return () => {
      clearInterval(timer);
      socket.close();
    };
  }

  /** The same with the sound of the hall, silence here: a packet of 20 ms at a time, and only for
   * three seconds after the service has asked for it. */
  hall(connected: () => boolean) {
    const socket = createSocket("udp4");
    let asked = -Infinity;
    const isAsked = () => Date.now() - asked < 3_000;
    socket.on("message", (wish) => {
      if (wish.toString() === "hall") asked = Date.now();
    });
    const send = (what: string | Buffer) => socket.send(what, this.port, "127.0.0.1");
    const timer = setInterval(() => {
      const tape = { connected: connected() };
      send(JSON.stringify({ version: 1, state: "hearing", device: "wall", tape }));
      if (isAsked()) send(Buffer.from([0, 0xfc, 0xff, 0xfe]));
    }, 20);
    const stop = () => {
      clearInterval(timer);
      socket.close();
    };
    return { isAsked, stop };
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

/** The entries of the setlist begin so many beats after each other. */
const BEGINS = 1_000;
const TEMPO = 120;

export interface ResolumeOfPresenter {
  id: string;
  label: string;
  host: string;
  port: number;
  isEnabled: boolean;
}

/** A server that answers like the AbleSet and the Presenter of a site. What it says can be changed
 * while it runs. */
export class Site {
  /** The names of the setlist; those that begin with `-` are switched off. */
  setlist: string[] = [];
  /** The passages of a song of the setlist, by its name there: each with its first beat. */
  passages: Record<string, [string, number][]> = {};
  /** What AbleSet plays: a beat of its line, and when it was there. */
  private playing?: { beat: number; at: number };
  /** The slides of the presentations in the library of the band, by name. */
  library: Record<string, string[]> = {};
  /** The computers with a Resolume into which Presenter writes its texts. */
  walls: ResolumeOfPresenter[] = [];
  private readonly server = createServer((question, answer) => {
    let body = "";
    question.on("data", (part) => (body += part));
    question.on("end", () => {
      const found = this.answer(question.url!, body);
      answer.writeHead(found ? 200 : 404, { "content-type": "application/json" });
      answer.end(JSON.stringify(found ?? null));
    });
  });

  /** Returns the address. */
  async start(): Promise<string> {
    await new Promise<void>((done) => this.server.listen(0, "127.0.0.1", done));
    return `http://127.0.0.1:${(this.server.address() as AddressInfo).port}`;
  }

  async stop() {
    this.server.closeAllConnections();
    await new Promise((done) => this.server.close(done));
  }

  /** AbleSet plays from this beat of an entry of the setlist on. */
  play(entry: number, beat: number) {
    this.playing = { beat: BEGINS * entry + beat, at: Date.now() };
  }

  private answer(path: string, body: string) {
    const [, walls, id] = /^(\/integrations\/resolume\/hosts)(?:\/(.+))?$/.exec(path) ?? [];
    if (walls && !id) return this.walls;
    if (walls) {
      const wall = this.walls.find((wall) => wall.id === id);
      return wall && Object.assign(wall, JSON.parse(body));
    }
    const names = Object.keys(this.library);
    if (path === "/api/setlist") {
      const entry = (name: string, i: number) => {
        const raw = name.replace(/^-/, "");
        const meta = { raw, name: raw.split("{")[0].trim() };
        // The beats of the setlist go on from song to song.
        const time = BEGINS * i;
        const part = ([name, beat]: [string, number]) => ({ meta: { name }, time: time + beat });
        const children = (this.passages[name] ?? []).map(part);
        return { meta, internalMeta: { skipped: name.startsWith("-") }, time, children };
      };
      return { songs: this.setlist.map(entry) };
    }
    if (path === "/api/global/status") {
      const { beat, at } = this.playing ?? { beat: 0, at: 0 };
      const isPlaying = this.playing !== undefined;
      const songTime = isPlaying ? beat + ((Date.now() - at) / 60_000) * TEMPO : beat;
      return { songTime, tempo: TEMPO, isPlaying };
    }
    if (path === "/libraries/summary") {
      const presentations = names.map((name, i) => ({ id: `p${i}`, name }));
      return [{ id: "band", name: "TEST", presentations }];
    }
    const name = names[Number(/^\/presentations\/p(\d+)$/.exec(path)?.[1] ?? -1)];
    if (name === undefined) return undefined;
    const slide = (value: string, i: number) => ({ id: `s${i}`, content: { main: { value } } });
    const slides = this.library[name].map(slide);
    return { libraryName: "TEST", presentation: { id: path.split("/")[2], name, slides } };
  }
}

/** The small service beside BlinderKitten: its colour scenes, which one is on, and the tempo. */
export class Desk {
  readonly scenes = [
    { id: "scene-01", name: "Modrá", base: [0, 0, 1], effect: [0, 0.9, 1] },
    { id: "scene-06", name: "Jantárová", base: [1, 0.42, 0], effect: [1, 0.74, 0.48] },
  ];
  /** What was asked for, in this order. */
  readonly begun: { id: string; fade_s: number }[] = [];
  /** The tempos that were given, too. */
  readonly tempos: { bpm: number; beat_in_s?: number }[] = [];
  private tempo: { bpm: number; by: string } | null = null;
  private on: { id: string | null; name: string | null; by: string } = {
    id: null,
    name: null,
    by: "hand",
  };
  private readonly server = createServer((question, answer) => {
    let body = "";
    question.on("data", (part) => (body += part));
    question.on("end", () => {
      answer.writeHead(200, { "content-type": "application/json" });
      answer.end(JSON.stringify(this.answer(question.method!, question.url!, body)));
    });
  });

  /** Returns the address. */
  async start(): Promise<string> {
    await new Promise<void>((done) => this.server.listen(0, "127.0.0.1", done));
    return `http://127.0.0.1:${(this.server.address() as AddressInfo).port}`;
  }

  async stop() {
    this.server.closeAllConnections();
    await new Promise((done) => this.server.close(done));
  }

  /** Somebody at the lights chooses this one. */
  choose(id: string, by = "hand") {
    this.on = { id, name: this.scenes.find((scene) => scene.id === id)!.name, by };
  }

  /** Somebody at the lights taps it. */
  tap(bpm: number, by = "hand") {
    this.tempo = { bpm, by };
  }

  private answer(method: string, path: string, body: string) {
    if (path === "/api/scenes") return { scenes: this.scenes };
    if (path === "/api/tempo") {
      const wish = JSON.parse(body);
      this.tempos.push(wish);
      this.tap(wish.bpm, "wall-songs");
      return { taken: true };
    }
    if (method === "POST") {
      const wish = JSON.parse(body);
      this.begun.push(wish);
      this.choose(wish.id, "wall-songs");
      return { taken: true };
    }
    return { ...this.on, since: "2026-12-28T18:00:00Z", enabled: true, tempo: this.tempo };
  }
}
