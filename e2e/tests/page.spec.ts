import { test as base, expect, Page } from "@playwright/test";
import { readFileSync } from "fs";
import { join } from "path";
import { Service } from "./service";

const version = /^version = "([^"]+)"/m.exec(
  readFileSync(join(__dirname, "../../Cargo.toml"), "utf8"),
)![1];

/** Everything the browser complains about on the page. */
function complaints(page: Page): string[] {
  const all: string[] = [];
  page.on("console", (message) => {
    if (["error", "warning"].includes(message.type())) {
      all.push(`${message.type()}: ${message.text()}`);
    }
  });
  page.on("pageerror", (error) => all.push(`exception: ${error.message}`));
  page.on("response", (answer) => {
    if (answer.status() >= 400) all.push(`${answer.status()} ${answer.url()}`);
  });
  return all;
}

async function drawing(service: Service) {
  await expect(async () => {
    expect((await service.status()).engine.pictures).toBeGreaterThan(0);
  }).toPass({ timeout: 60_000 });
}

const test = base.extend<{ idle: Service; service: Service }>({
  /** Not started yet. */
  idle: async ({}, use) => {
    const service = new Service(18941);
    await use(service);
    await service.remove();
  },
  service: async ({ idle }, use) => {
    idle.start();
    await drawing(idle);
    await use(idle);
  },
});

/** The value in a row of the table. */
function row(page: Page, name: string) {
  return page.locator("dl div").filter({ has: page.locator("dt", { hasText: name }) }).locator("dd");
}

/** The number in a row of the table. */
async function numberIn(page: Page, row: string): Promise<number> {
  const value = page.locator("dl div", { hasText: row }).locator("dd");
  return Number((await value.textContent())!.replace(/\D/g, ""));
}

test("the page shows the version and what the engine does", async ({ page, service }) => {
  const heard = complaints(page);
  await page.goto(service.url);

  await expect(page.getByTestId("version")).toHaveText(`v${version}`);
  expect((await service.status()).version).toBe(version);
  // It draws, but NDI is not there: said in the headline, with the reason and the way out.
  await expect(page.getByTestId("state")).toContainText("Kreslí, ale nevysiela");
  await expect(page.getByTestId("state")).toContainText("Install NDI 6 Runtime");
  await expect(page.getByTestId("state")).toHaveClass("state attention");
  await expect(page.getByTestId("rows")).toContainText("900 Narodil sa Kristus Pán (ukážka)");
  await expect(page.getByTestId("rows")).toContainText("640 × 360, 30 za sekundu");
  // The missing port is told in the same place, and who leads without notes.
  await expect(row(page, "MIDI")).toHaveText("no-port-here, port chýba, skúša sa znova");
  await expect(row(page, "Riadi")).toHaveText("nikto, skladba hrá sama do prvej noty");
  await expect(row(page, "Posledná nota")).toHaveText("–");

  // The numbers move without a reload.
  const before = await numberIn(page, "Nakreslené");
  await expect.poll(() => numberIn(page, "Nakreslené")).toBeGreaterThan(before);

  await expect(page.locator('link[rel="icon"]')).toHaveCount(1);
  expect(heard).toEqual([]);
});

test("the engine draws on when the page is closed", async ({ page, service }) => {
  const heard = complaints(page);
  await page.goto(service.url);
  await expect(page.getByTestId("state")).toContainText("Kreslí");
  const open = await service.status();
  expect(heard).toEqual([]);
  await page.close();

  await expect
    .poll(async () => (await service.status()).engine.pictures)
    .toBeGreaterThan(open.engine.pictures + 30);
  const closed = await service.status();
  expect(closed.engine.state).toBe("drawing");
  expect(closed.uptime_s, "it was not started again").toBeGreaterThanOrEqual(open.uptime_s);
});

test("the page says when the service is gone and comes back with it", async ({ page, service }) => {
  const heard = complaints(page);
  await page.goto(service.url);
  await expect(page.getByTestId("state")).toContainText("Kreslí");

  await service.stop();
  await expect(page.getByTestId("state")).toHaveText("Služba neodpovedá");
  await expect(page.getByTestId("state")).toHaveClass("state bad");
  service.start();
  await expect(page.getByTestId("state")).toContainText("Kreslí, ale nevysiela");

  // Chrome itself writes a line for every attempt while nobody listens; nothing else may appear.
  const refused = /^error: WebSocket connection to .* failed: .*ERR_CONNECTION_REFUSED/;
  expect(heard.filter((line) => !refused.test(line))).toEqual([]);
});

test("the page follows the notes and names what is broken", async ({ page, idle }) => {
  const heard = complaints(page);
  const sample = join(__dirname, "../../assets/sample");
  idle.write("songs/900.toml", readFileSync(join(sample, "song.toml"), "utf8"));
  idle.write("songs/54.toml", "number = 54");
  idle.write("decks.toml", readFileSync(join(sample, "decks.toml"), "utf8"));
  // The pauses are long enough to see every state on a slow machine.
  idle.replay("0 deck 6\n6 main 3\n14 deck 7\n");
  await drawing(idle);
  await page.goto(idle.url);

  await expect(row(page, "Skladba")).toHaveText("900 Narodil sa Kristus Pán (ukážka)");
  await expect(row(page, "Riadi")).toHaveText("noty");
  await expect(row(page, "Pripravené skladby")).toHaveText("900");
  await expect(row(page, "Chybné súbory")).toContainText("54.toml");
  await expect(row(page, "MIDI")).toContainText("prehráva sa záznam, noty: 1");

  await expect(row(page, "Na obraze")).toHaveText("Veseľme sa!");
  await expect(row(page, "Posledná nota")).toHaveText(
    /^fráza 3 hlavného textu, pred \d+ s \(kanál 14, nota 2\)$/,
  );

  // A deck without a song: empty, with the reason.
  await expect(row(page, "Skladba")).toHaveText("–");
  await expect(row(page, "Na obraze")).toHaveText("–");
  await expect(row(page, "Upozornenia")).toContainText("deck 7 has no song");
  await expect(row(page, "MIDI")).toContainText("záznam dohral, noty: 3");

  // The repaired file is taken over while the page is open.
  idle.write("songs/54.toml", 'number = 54\ntitle = "Oprava"\nbpm = 90\n');
  await expect(row(page, "Pripravené skladby")).toHaveText("54, 900");
  await expect(row(page, "Chybné súbory")).toHaveCount(0);
  expect(heard).toEqual([]);
});

test("the page tells the operator what is heard of the band", async ({ page, service }) => {
  const heard = complaints(page);
  await page.goto(service.url);
  await expect(row(page, "Zvuk")).toHaveText("nenastavený, texty sa hýbu bez neho");

  // The sound itself has a moment on the clock of the computer.
  const sound = (level: number) => ({
    at: Number(process.hrtime.bigint()),
    ...{ low: level, mid: level, high: level, level, mood: level, kick: [], snare: [] },
  });
  let message: object = { version: 1, state: "refused", device: "wall" };
  const stop = service.ears(() => message);
  await expect(row(page, "Zvuk")).toHaveText("wall, sieť Dante nepúšťa wall-songs dnu");
  message = { version: 2, state: "hearing" };
  await expect(row(page, "Zvuk")).toHaveText("program, ktorý počúva kapelu, je z inej verzie");
  await expect(page.getByTestId("state")).toContainText("the ears speak version 2");
  message = { version: 1, state: "unconnected", device: "wall" };
  await expect(row(page, "Zvuk")).toContainText("nikto neposiela zvuk");
  await expect(page.getByTestId("state")).not.toContainText("the ears");
  stop();
  const stopSound = service.ears(() => ({
    ...{ version: 1, state: "hearing", device: "wall" },
    sound: sound(0.65),
  }));
  await expect(row(page, "Zvuk")).toHaveText("wall, počúva kapelu, sila 65 %");
  stopSound();
  // The program is gone. The configuration does not ask for one, so that is no trouble.
  await expect(row(page, "Zvuk")).toHaveText("nenastavený, texty sa hýbu bez neho");
  expect(heard).toEqual([]);
});
