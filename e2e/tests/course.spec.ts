import { expect, Page } from "@playwright/test";
import { readFileSync, rmSync } from "fs";
import { resolve } from "path";
import { complaints, drawing, test } from "./fixtures";
import { climbing, DRUMS, hits, OTHER, played } from "./recording";
import { Service, Site } from "./service";

/** A beat is half a second. */
const SONG = `number = 900
title = "Koleda"
bpm = 120

[[main]]
number = 1
text = "Narodil sa Kristus Pán"
[[main]]
number = 3
text = "Veseľme sa!"
motion = []
[[second]]
number = 1
text = "Radujme sa!"  # all of them

[[background]]
number = 1
loops = [{ live = "rays" }]
[[background]]
number = 2
loops = [{ live = "waves" }]
`;

/** The song begins with the recording and ends in its nineteenth second, at beat 36. */
const NOTES = `2026-12-22T18:00:00.2Z at 900 0.4 120
2026-12-22T18:00:00.25Z 13 0 100
2026-12-22T18:00:02Z 14 0 100
2026-12-22T18:00:08Z 9 0 100
2026-12-22T18:00:10Z 13 1 100
2026-12-22T18:00:14Z 14 0 100
2026-12-22T18:00:18.6Z at -
`;

async function start(service: Service, site: Site, song = SONG) {
  site.setlist = ["MODE GO LIVE 1 !!!", "900 Koleda {A 120 4/4}", "MODE REC STOP"];
  site.passages = {
    "900 Koleda {A 120 4/4}": [
      ["Sloha", 0],
      ["Refrén", 16],
      ["Záver", 40],
    ],
  };
  service.write("songs/900.toml", song);
  service.write("decks.toml", "6 = 900\n");
  service.start();
  await drawing(service);
}

/** Opens the side of the page with the whole song. */
async function open(page: Page, service: Service) {
  await page.goto(`${service.url}/prepare/900`);
  await page.getByTestId("halves").getByRole("button", { name: "Priebeh" }).click();
}

const texts = (page: Page) => page.getByTestId("steps-texts").getByRole("button");
const behind = (page: Page) => page.getByTestId("steps-behind").getByRole("button");

/** What the browser reads out for every step of a row. */
const told = (page: Page, row: string) =>
  page
    .getByTestId(row)
    .getByRole("button")
    .evaluateAll((all) => all.map((one) => one.getAttribute("aria-label")));

const time = (page: Page) => page.getByTestId("line-time");
const player = (page: Page) =>
  page.getByTestId("song-player").evaluate((audio: HTMLAudioElement) => {
    const { paused, currentTime, duration } = audio;
    return { paused, currentTime, duration };
  });

test("the course of a song is seen and heard, and changed by hand", async ({
  page,
  idle,
  site,
}) => {
  const heard = complaints(page);
  played(idle, NOTES);
  await start(idle, site);
  await open(page, idle);

  // What the notes began when the band played it last, under the passages of AbleSet. Both tracks
  // stand in the same place of the wall, so their texts take turns in one row.
  await expect(page.getByTestId("passages").locator("span")).toHaveText([
    "Sloha",
    "Refrén",
    "Záver",
  ]);
  await expect(texts(page)).toHaveText([
    "Narodil sa Kristus Pán",
    "Radujme sa!",
    "Narodil sa Kristus Pán",
  ]);
  const notes = ["fráza 1 od 0:02,0", "druhá fráza 1 od 0:08,0", "fráza 1 od 0:14,0"];
  expect(await told(page, "steps-texts")).toEqual(notes);
  const lights = ["pozadie 1 od 0:00,3", "pozadie 2 od 0:10,0"];
  expect(await told(page, "steps-behind")).toEqual(lights);
  await expect(behind(page).first().locator("img")).toBeVisible();
  await expect(page.getByTestId("played")).toContainText("Takto skladba hrala 22. 12.");
  await expect(page.getByTestId("unheard")).toContainText("ani pozadia: Záver od 0:20,0.");
  await expect(page.getByTestId("led-texts")).toContainText("Texty idú podľa nôt z Abletonu.");
  await expect(page.getByTestId("steps-below")).toHaveCount(0);

  // A tap on a text goes there, and the page says what is on the wall then.
  await expect(page.getByTestId("begin-here")).toBeDisabled();
  await texts(page).nth(1).click();
  await expect(time(page)).toHaveText("0:08,0");
  await expect(page.getByTestId("on-now")).toContainText("Radujme sa!");
  await expect(page.getByTestId("on-now")).not.toContainText("Narodil sa Kristus Pán");
  await expect(page.getByTestId("passage-now")).toHaveText("Refrén");
  await expect(page.getByTestId("step-from")).toHaveText("Text od 0:08,0");

  // The line goes with the sound of the hall.
  await page.getByTestId("play-song").click();
  await expect.poll(async () => (await player(page)).currentTime).toBeGreaterThan(8.2);
  const now = await player(page);
  expect(now.paused).toBe(false);
  expect(now.duration).toBeCloseTo(17.8, 1);
  // The recording begins a fifth of a second after beat 0. Both are read in one moment, however
  // slowly this computer answers the test.
  const apart = await page.getByTestId("song-player").evaluate((audio: HTMLAudioElement) => {
    const line = document.querySelector<HTMLInputElement>("[data-testid=line]")!;
    return Number(line.value) / 2 - audio.currentTime - 0.2;
  });
  expect(Math.abs(apart)).toBeLessThan(0.3);

  // Whoever sings along taps at each text, and the next one waits for its tap.
  const begin = page.getByTestId("begin-here");
  await expect(begin).toHaveText("Začať teraz: Radujme sa!");
  await begin.click();
  await expect(begin).toHaveText("Začať teraz: Narodil sa Kristus Pán");
  await expect(page.getByTestId("step-from")).toHaveText("Text od 0:14,0");
  await page.getByTestId("play-song").click();
  await expect.poll(async () => (await player(page)).paused).toBe(true);
  const sung = (await told(page, "steps-texts"))[1]!;
  expect(sung).toMatch(/^druhá fráza 1 od 0:(08,[2-9]|09,\d|1\d,\d)$/);
  await expect(page.getByTestId("led-texts")).toContainText("Texty idú podľa tejto osi");
  await expect(page.getByTestId("led-behind")).toContainText("Pozadia idú podľa nôt");
  await expect(page.getByTestId("saved")).toHaveText("Máš neuložené zmeny.");

  // Step by step, by a finger, and another phrase in the place of this one.
  await page.getByTestId("line").fill("24");
  await expect(time(page)).toHaveText("0:12,0");
  await begin.click();
  await expect(page.getByTestId("step-from")).toHaveText("Text od 0:12,0");
  for (let i = 0; i < 4; i++) await page.getByTestId("later-step").click();
  await expect(page.getByTestId("step-from")).toHaveText("Text od 0:12,3");
  const grip = page.getByTestId("grip");
  await grip.scrollIntoViewIfNeeded();
  const box = (await grip.boundingBox())!;
  const long = (await page.getByTestId("passages").boundingBox())!.width;
  const [x, y] = [box.x + box.width / 2, box.y + box.height / 2];
  await page.mouse.move(x, y);
  await page.mouse.down();
  // Six beats to the right; there is room for 56.
  await page.mouse.move(x + (long / 56) * 3, y, { steps: 4 });
  await page.mouse.move(x + (long / 56) * 6, y, { steps: 4 });
  await expect(page.getByTestId("step-from")).toHaveText("Text od 0:15,3");
  await page.mouse.up();
  await expect(page.getByTestId("step-from")).toHaveText("Text od 0:15,3");
  await page.getByTestId("step-text").selectOption({ label: "3 · Veseľme sa!" });
  await expect(texts(page).nth(2)).toHaveText("Veseľme sa!");

  // Something new where the line is: a background, and the end of a text.
  await page.getByTestId("line").fill("33");
  await page.getByTestId("new-behind").click();
  await expect(page.getByTestId("step-from")).toHaveText("Pozadie od 0:16,5");
  const kinds = page.getByTestId("step-behind").getByRole("button");
  await expect(kinds).toHaveText(["pozadie 1", "pozadie 2", "pokoj"]);
  await kinds.nth(1).click();
  await expect(kinds.nth(1)).toHaveAttribute("aria-pressed", "true");
  await expect(page.getByTestId("work-on")).toBeEnabled();
  // At the end of the song it gets calm, and there is nothing to change on that.
  await kinds.nth(2).click();
  await expect(kinds.nth(2)).toHaveAttribute("aria-pressed", "true");
  await expect(page.getByTestId("work-on")).toBeDisabled();
  await expect(behind(page).last()).toHaveText("pokoj");
  expect((await told(page, "steps-behind")).at(-1)).toBe("pokoj od 0:16,5");
  await page.getByTestId("line").fill("35");
  await page.getByTestId("new-text").click();
  await page.getByTestId("step-text").selectOption({ label: "Bez textu" });
  await expect(page.getByTestId("work-on")).toBeDisabled();
  await page.getByTestId("step-before").click();
  await expect(page.getByTestId("step-from")).toHaveText("Text od 0:15,3");

  // The way to the phrase that is on there, and back.
  await page.getByTestId("work-on").click();
  await expect(page.getByTestId("text")).toHaveValue("Veseľme sa!");
  await page.getByTestId("halves").getByRole("button", { name: "Priebeh" }).click();
  // Whoever leaves while it plays leaves nothing behind that still moves the line.
  await page.getByTestId("play-song").click();
  await page.getByTestId("halves").getByRole("button", { name: "Texty" }).click();
  await expect(page.getByTestId("text")).toBeVisible();
  await page.getByTestId("halves").getByRole("button", { name: "Priebeh" }).click();
  await expect(texts(page)).toHaveCount(4);

  // It is in the file, and the rest of the file is as it was.
  await page.getByTestId("save").click();
  await expect(page.getByTestId("saved")).toHaveText("Všetko je uložené.");
  const file = idle.read("songs/900.toml");
  expect(file.startsWith(`${SONG}\n[course]\nmain = [\n    [4, 1], [30.5, 3], [35, 0],\n]\n`)).toBe(
    true,
  );
  expect(file).toMatch(/\nsecond = \[\n    \[(1[6-9]|2\d)(\.\d+)?, 1\],\n\]\n/);
  expect(file).toContain("background = [\n    [0.5, 1], [20, 2], [33, 0],\n]\n");
  await page.reload();
  await page.getByTestId("halves").getByRole("button", { name: "Priebeh" }).click();
  await expect(texts(page)).toHaveCount(4);
  expect((await told(page, "steps-texts"))[1]).toBe(sung);

  // Back to the notes, and without the first text.
  await page.getByTestId("led-behind").getByRole("button").click();
  await expect(behind(page)).toHaveCount(2);
  await texts(page).first().click();
  await page.getByTestId("drop-step").click();
  await expect(texts(page)).toHaveCount(3);
  await page.getByTestId("save").click();
  await expect(page.getByTestId("saved")).toHaveText("Všetko je uložené.");
  expect(idle.read("songs/900.toml")).toContain("background = []\n");
  expect(heard).toEqual([]);
});

test("the slides of Presenter are a course too, and it can be given back to them", async ({
  page,
  idle,
  site,
}) => {
  const heard = complaints(page);
  // A slide has the words of a phrase in its own lines, and one was on before the band began.
  const slides = `2026-12-22T17:59:50Z text 900 Narodil sa\\nKristus Pán
2026-12-22T18:00:00.2Z at 900 0.4 120
2026-12-22T18:00:00.25Z 13 0 100
2026-12-22T18:00:08Z text 900 VESEĽME SA
2026-12-22T18:00:14Z text 900
2026-12-22T18:00:18.6Z at -
`;
  played(idle, slides);
  const song = SONG.replace("bpm", 'led_by = "presenter"\nbpm').replace(
    /\[\[second\]\][^[]*/,
    "",
  );
  await start(idle, site, song);
  await open(page, idle);

  const led = page.getByTestId("led-texts");
  await expect(texts(page)).toHaveText(["Narodil sa Kristus Pán", "Veseľme sa!", ""]);
  const began = ["fráza 1 od 0:00,0", "fráza 3 od 0:08,0", "bez textu od 0:14,0"];
  expect(await told(page, "steps-texts")).toEqual(began);
  expect(await told(page, "steps-behind")).toEqual(["pozadie 1 od 0:00,3"]);
  await expect(led).toContainText("Texty idú podľa slajdov z Presentera.");
  await expect(page.getByTestId("led-behind")).toContainText("Pozadia idú podľa nôt");
  await expect(led.getByRole("button")).toHaveCount(0);
  // The cut of the wall has the text of that place.
  await texts(page).first().click();
  await expect.poll(async () => (await shown(page)).middle).toBeGreaterThan(10);

  // The first change makes it the course of the song. Who leads without it stays in the file.
  await texts(page).nth(1).click();
  await page.getByTestId("later-step").click();
  await expect(page.getByTestId("step-from")).toHaveText("Text od 0:08,1");
  await expect(led).toContainText("Texty idú podľa tejto osi");
  await page.getByTestId("save").click();
  await expect(page.getByTestId("saved")).toHaveText("Všetko je uložené.");
  const main = "main = [\n    [0, 1], [16.125, 3], [28, 0],\n]\n";
  expect(idle.read("songs/900.toml")).toBe(`${song}\n[course]\n${main}`);

  await led.getByRole("button", { name: "Vrátiť na slajdy" }).click();
  await expect(led).toContainText("Texty idú podľa slajdov z Presentera.");
  expect(await told(page, "steps-texts")).toEqual(began);
  await page.getByTestId("save").click();
  await expect(page.getByTestId("saved")).toHaveText("Všetko je uložené.");
  expect(idle.read("songs/900.toml")).toBe(`${song}\n[course]\nmain = []\n`);
  expect(heard).toEqual([]);
});

/** The picture in the cut of the wall: its size, whether it is of the place of the line, how
 * light its middle is, and all of it to compare. */
const wall = (page: Page) =>
  page.getByTestId("wall-picture").evaluate((canvas: HTMLCanvasElement) => {
    const { width, height } = canvas;
    const small = document.createElement("canvas");
    [small.width, small.height] = [64, 16];
    const context = small.getContext("2d", { willReadFrequently: true })!;
    context.drawImage(canvas, width / 4, height / 4, width / 2, height / 2, 0, 0, 64, 16);
    const { data } = context.getImageData(0, 0, 64, 16);
    const light = data.reduce((sum, one, i) => sum + (i % 4 < 3 ? one : 0), 0);
    return {
      size: [width, height],
      late: canvas.classList.contains("old"),
      middle: light / (64 * 16 * 3),
      all: canvas.toDataURL(),
    };
  });

/** Waits for the picture of the place where the line stands. */
async function shown(page: Page) {
  await expect(page.getByTestId("wall-picture")).not.toHaveClass(/old/, { timeout: 60_000 });
  return wall(page);
}

const WALL = `name = "Vianoce"
[style]
font = "Anton"
weight = 400
size = 1.0
capitals = false
colour = "#ffffff"
glow = "#ff9a2e"
[wall]
width = 2560
height = 380
`;

test("the song is seen as on the LED wall, also what is not saved", async ({
  page,
  idle,
  site,
}) => {
  const heard = complaints(page);
  played(idle, NOTES);
  idle.write("themes/event.toml", WALL);
  // Without a background only the letters are light.
  const dark = `${SONG.slice(0, SONG.indexOf("[[background]]"))}[course]\nmain = [[4, 1], [28, 1]]\n`;
  await start(idle, site, dark);
  const asked: { beat: number; count: number; rate: number; zero: number; course?: object }[] = [];
  page.on("request", (one) => {
    if (!one.url().endsWith("/api/prepare/songs/900/stretch")) return;
    const { beat, count, rate, zero, course } = one.postDataJSON();
    asked.push({ beat, count, rate, zero, course });
  });
  await open(page, idle);

  // It begins where the line is, and there is nothing yet.
  const empty = await shown(page);
  expect(empty.size).toEqual([960, 142]);
  expect(empty.middle).toBeLessThan(2);
  expect(asked[0]).toMatchObject({ beat: 0, count: 1 });
  expect(asked[0]!.zero, "the time that the band has played it").toBeGreaterThan(1.7e15);

  // Whoever taps at a text sees it when it has come, though the line is at its beginning.
  await texts(page).first().click();
  await expect(time(page)).toHaveText("0:02,0");
  await expect.poll(async () => (await shown(page)).middle).toBeGreaterThan(10);
  expect(asked.at(-1)).toMatchObject({ beat: 7, count: 1 });
  // Where the line is put by hand, there is what the wall shows just then.
  await page.getByTestId("line").fill("3.9");
  await expect.poll(async () => (await shown(page)).middle).toBeLessThan(2);
  expect(asked.at(-1)!.beat).toBe(3.9);

  // What is only on the page counts: here the text begins later.
  await page.getByTestId("line").fill("10");
  await expect.poll(async () => (await shown(page)).middle).toBeGreaterThan(10);
  await page.getByTestId("line").fill("12");
  await page.getByTestId("begin-here").click();
  await page.getByTestId("line").fill("10");
  await expect.poll(async () => (await shown(page)).middle).toBeLessThan(2);
  expect(asked.at(-1)!.course).toMatchObject({ main: [[12, 1], [28, 1]] });
  expect(idle.read("songs/900.toml")).toBe(dark);

  // A song that plays is asked for in stretches ahead of the line, and it moves.
  await page.getByTestId("line").fill("13");
  await page.getByTestId("play-song").click();
  const stretches = () => asked.filter(({ count }) => count > 1);
  await expect.poll(() => stretches()[0]).toMatchObject({ count: 25, rate: 25 });
  const seen = new Set<string>();
  await expect
    .poll(
      async () => {
        const { late, all } = await wall(page);
        if (!late) seen.add(all);
        return seen.size;
      },
      { intervals: [100], timeout: 15_000 },
    )
    .toBeGreaterThan(3);
  // How many pictures a second there are is up to this computer; a stretch has three seconds.
  const last = stretches().at(-1)!;
  expect([25, 12, 6, 3]).toContain(last.rate);
  expect(last.count).toBe(last.rate * 3);
  await page.getByTestId("play-song").click();
  // It stands at the picture where it was stopped.
  await shown(page);
  const stands = await wall(page);
  await page.waitForTimeout(300);
  expect((await wall(page)).all).toBe(stands.all);
  expect(heard).toEqual([]);
});

test("a picture that made room for a film is asked for again, and one of a song that is off waits", async ({
  page,
  idle,
  site,
}) => {
  const heard = complaints(page);
  await start(idle, site, `${SONG}[course]\nmain = [[4, 1]]\n`);
  let gave = 0;
  await page.route(
    "**/stretch",
    async (route) => {
      gave += 1;
      await route.fulfill({ status: 204 });
    },
    { times: 2 },
  );
  await open(page, idle);
  await shown(page);
  expect(gave).toBe(2);

  // A loop that nobody has used yet takes seconds: until then the wall is dark, and it is said why.
  const drawing = page.getByTestId("wall-drawing");
  await expect(drawing).toHaveCount(0);
  let come = () => {};
  const until = new Promise<void>((resolve) => (come = resolve));
  await page.route("**/stretch", async (route) => {
    await until;
    await route.continue();
  });
  await open(page, idle);
  await expect(drawing).toHaveText("Kreslí sa…");
  await expect(drawing).toHaveCSS("opacity", "1");
  come();
  await shown(page);
  await expect(drawing).toHaveCount(0);
  await page.unroute("**/stretch");

  const turn = (state: string) =>
    fetch(`${idle.url}/api/state`, {
      method: "PUT",
      headers: { "content-type": "application/json" },
      body: JSON.stringify({ state }),
    });
  await turn("off");
  await page.getByTestId("line").fill("8");
  const trouble = page.getByTestId("trouble");
  await expect(trouble).toContainText("wall-songs je vypnutý");
  await expect(page.getByTestId("wall-picture")).toHaveClass(/old/);
  await expect(drawing, "nothing is drawn while it is off").toHaveCount(0);
  await turn("on");
  await shown(page);
  await expect(trouble).toHaveCount(0);
  const refusal = /^(503 .*\/stretch$|error: Failed to load resource: .* 503 )/;
  expect(heard.filter((line) => !refusal.test(line))).toEqual([]);
});

test("the texts go where they are sung in the recording", async ({ page, idle, site }) => {
  const heard = complaints(page);
  played(idle, NOTES, "22", climbing);
  await start(idle, site);
  await open(page, idle);
  await expect(page.getByTestId("wave").locator("polygon")).toBeVisible();
  const part = page.getByTestId("by-singing");
  await expect(part).toHaveCount(0);

  // The network of the tests is a small one with accidental weights: of a tone that climbs it
  // hears some letters well and others not.
  for (const name of ["model.safetensors", "config.json", "vocab.json"]) {
    const file = resolve(__dirname, "../../crates/ws-words/tests/data", name);
    idle.write(`words/${name}`, readFileSync(file));
  }
  await open(page, idle);
  await page.getByTestId("time-by-singing").click();
  await expect(part).toContainText("Hľadá sa, kedy sa ktorý text spieva");
  await page.getByTestId("end-listening").click();
  await expect(part).toContainText("Texty môžu začínať podľa spevu");
  const answer = async () => (await page.request.get(`${idle.url}/api/prepare/songs/900/sung`)).json();
  expect(await answer()).toBeNull();
  const before = await told(page, "steps-texts");

  await page.getByTestId("time-by-singing").click();
  await expect(part).toContainText("Texty začínajú podľa spevu.", { timeout: 60_000 });
  const { timed } = await answer();
  const { course, unsure } = timed;
  expect(unsure.length).toBeGreaterThan(0);
  expect(unsure.length).toBeLessThan(3);
  const steps = [
    ...course.main.map(([beat, number]: number[]) => ({ beat, name: `fráza ${number}`, track: "main" })),
    ...course.second.map(([beat, number]: number[]) => ({
      beat,
      name: `druhá fráza ${number}`,
      track: "second",
    })),
  ].sort((a, b) => a.beat - b.beat);
  const doubtful = (beat: number, track: string) =>
    unsure.some(([of, from]: [string, number]) => of === track && from === beat);
  const expected = steps.map(({ beat, name, track }) => {
    const tenths = Math.round(beat * 5);
    const time = `0:${String(Math.floor(tenths / 10)).padStart(2, "0")},${tenths % 10}`;
    return `${name} od ${time}${doubtful(beat, track) ? ", nebolo dobre počuť" : ""}`;
  });
  const after = await told(page, "steps-texts");
  expect(after).toEqual(expected);
  expect(after).not.toEqual(before);
  await expect(page.locator(".step.unsure")).toHaveCount(unsure.length);
  await expect(part).toContainText(unsure.length === 1 ? "je označený" : "sú označené");

  // A person looks at the text that is marked and moves it, and then it is his.
  await page.getByTestId("next-unsure").click();
  await expect(page.locator(".step.unsure.chosen")).toHaveCount(1);
  await page.getByTestId("later-step").click();
  await expect(page.locator(".step.unsure")).toHaveCount(unsure.length - 1);
  await page.getByTestId("save").click();
  const song = () => idle.read("songs/900.toml");
  await expect.poll(song).toContain("[course]\nmain = [\n");

  // Each phrase that was heard knows its words now, and a motion can go with them.
  expect(timed.words.length).toBeGreaterThan(0);
  for (const { sung } of timed.words) expect(song()).toContain(`sung = [${sung.join(", ")}]`);
  const known = new Set(timed.words.map(({ track, number }: any) => `${track} ${number}`));
  const phrases = {
    "Narodil sa Kristus Pán": "main 1",
    "Veseľme sa!": "main 3",
    "Radujme sa!": "second 1",
  };
  for (const [text, name] of Object.entries(phrases)) {
    await page.getByTestId("halves").getByRole("button", { name: "Texty" }).click();
    await page.getByTestId("phrases").getByRole("button", { name: text }).click();
    await page.getByTestId("add").click();
    await page.locator('[data-motion="sung-hit"]').click();
    await expect(page.getByTestId("sung-words")).toContainText(
      known.has(name) ? "Slová idú presne vtedy, keď sa spievajú." : "ešte nevie",
    );
  }
  expect(heard).toEqual([]);
});

test("the sound of a song is the band, never what the hall heard instead", async ({
  page,
  service,
  site,
}) => {
  const heard = complaints(page);
  // On the 23rd the hall was closed and had other music, while the band played in Ableton.
  played(service, NOTES, "22", hits(DRUMS), hits(DRUMS));
  played(service, NOTES, "23", hits(OTHER), hits(DRUMS));
  await start(service, site);
  await open(page, service);
  await expect(page.getByTestId("played")).toContainText("Takto skladba hrala 22. 12.");
  await expect(page.getByTestId("wave").locator("polygon")).toBeVisible();
  const sound = await page.getByTestId("song-player").getAttribute("src");
  expect((await page.request.get(`${service.url}${sound}`)).status()).toBe(200);

  // Without the older one there is no sound, and the page says why.
  rmSync(resolve(service.root, "recordings/2026-12-22T18-00-00.000000Z.wav"));
  await open(page, service);
  const why = "Skladba hrala 23. 12.";
  await expect(page.getByTestId("played")).toContainText(why);
  await expect(page.getByTestId("played")).toContainText("bola vtedy pustená iná hudba");
  await expect(page.getByTestId("wave").locator("polygon")).toHaveCount(0);
  await expect(page.getByTestId("song-player")).not.toHaveAttribute("src");
  await page.getByTestId("play-song").click();
  await expect(time(page)).not.toHaveText("0:00,0");
  expect(heard).toEqual([]);
});

test("the texts go by the sung words of the band's set, and there they are changed", async ({
  page,
  idle,
  site,
}) => {
  const heard = complaints(page);
  await start(idle, site, `${SONG}[course]\nmain = [[4, 1], [12, 3], [20, 1]]\nsecond = [[28, 1]]\n`);
  const words = (list: [string, number][]) =>
    idle.write(
      "sung.json",
      JSON.stringify({ 900: list.map(([text, beat]) => ({ text, beat, to: beat + 0.5 })) }),
    );
  const line = (from: number): [string, number][] =>
    ["Narodil", "sa", "Kristus", "Pán"].map((text, i) => [text, from + i]);
  words([...line(6), ...line(22), ["Radujme", 30], ["sa!", 31]]);
  await open(page, idle);
  // Each begins a quarter of a second before its first word, and the one that is not there goes
  // with the others.
  const expected = [
    "fráza 1 od 0:02,8",
    "fráza 3 od 0:06,0, v Abletone nie je",
    "fráza 1 od 0:10,8",
    "druhá fráza 1 od 0:14,8",
  ];
  await expect.poll(() => told(page, "steps-texts")).toEqual(expected);
  const part = page.getByTestId("by-singing");
  await expect(part).toContainText("Časy textov sú zo slov v Abletone a menia sa tam. Jeden text tam nie je");
  await expect(page.getByTestId("time-by-singing")).toHaveCount(0);

  // What is in the set is not moved here.
  await texts(page).nth(0).click();
  await expect(page.getByTestId("by-set")).toContainText("Zmeň to tam.");
  for (const id of ["earlier-step", "later-step", "drop-step", "begin-here"])
    await expect(page.getByTestId(id)).toBeDisabled();
  await expect(page.getByTestId("grip")).toHaveCount(0);
  await expect(page.getByTestId("step-text")).toHaveCount(0);
  await expect(page.getByTestId("work-on")).toBeEnabled();

  // The other one is.
  await page.getByTestId("next-unsure").click();
  await expect(page.locator(".step.unsure.chosen")).toHaveCount(1);
  await expect(page.getByTestId("grip")).toHaveCount(1);
  await page.getByTestId("line").fill("16");
  await page.getByTestId("begin-here").click();
  await page.getByTestId("save").click();
  await expect.poll(() => idle.read("songs/900.toml")).toContain("[16, 3]");
  expected[1] = "fráza 3 od 0:08,0, v Abletone nie je";
  await expect.poll(() => told(page, "steps-texts")).toEqual(expected);

  // Somebody moves a word in Ableton: the wall has it at once, the page when it is opened.
  words([...line(8), ...line(22), ["Radujme", 30], ["sa!", 31]]);
  await open(page, idle);
  await expect.poll(async () => (await told(page, "steps-texts"))[0]).toBe("fráza 1 od 0:03,8");
  expect(heard).toEqual([]);
});
