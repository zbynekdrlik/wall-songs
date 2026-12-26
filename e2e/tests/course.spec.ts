import { expect, Page } from "@playwright/test";
import { complaints, drawing, test } from "./fixtures";
import { played } from "./recording";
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
  await expect(page.getByTestId("played")).toContainText("hrala naposledy, 22. 12.");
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
  await page.getByTestId("step-behind").getByRole("button", { name: "Pozadie 2" }).click();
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
  expect(file).toContain("background = [\n    [0.5, 1], [20, 2], [33, 2],\n]\n");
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
