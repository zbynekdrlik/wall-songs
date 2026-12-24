import { expect, Page } from "@playwright/test";
import { complaints, drawing, test } from "./fixtures";
import { Service } from "./service";

/** A beat is half a second. In the last chorus the first phrase has motions of its own. */
const SONG = `number = 900
title = "Koleda"
bpm = 120
[[part]]
from = 510
to = 520
motion = []
[[main]]
number = 1
text = "Narodil sa Kristus Pán"
beats = 4
motion = ["land", "punch"]
[[main]]
number = 2
text = "Radujme sa!"
beats = 8
`;

/** The first phrase after one second of the recording, after five and after ten. */
const NOTES = `2026-12-22T17:59:50Z 12 4 100
2026-12-22T18:00:01Z 14 0 100
2026-12-22T18:00:05Z 14 0 100
2026-12-22T18:00:10Z at 900 514 120
2026-12-22T18:00:10Z 14 0 100
`;

const RATE = 48_000;
/** How loud a second of the recording is; every one is as loud as no other. */
const loud = (second: number) => 1_000 * (second + 1);

/** A sound file of 16 bits and one channel. */
function wav(seconds: number, sample: (i: number) => number): Buffer {
  const count = seconds * RATE;
  const file = Buffer.alloc(44 + 2 * count);
  file.write("RIFF", 0);
  file.writeUInt32LE(36 + 2 * count, 4);
  file.write("WAVEfmt ", 8);
  file.writeUInt32LE(16, 16);
  file.writeUInt16LE(1, 20);
  file.writeUInt16LE(1, 22);
  file.writeUInt32LE(RATE, 24);
  file.writeUInt32LE(2 * RATE, 28);
  file.writeUInt16LE(2, 32);
  file.writeUInt16LE(16, 34);
  file.write("data", 36);
  file.writeUInt32LE(2 * count, 40);
  for (let i = 0; i < count; i++) file.writeInt16LE(Math.round(sample(i)), 44 + 2 * i);
  return file;
}

async function start(service: Service, song = SONG) {
  service.write("songs/900.toml", song);
  service.write("decks.toml", "6 = 900\n");
  service.start();
  await drawing(service);
}

/** The band has played the song on this day of December, at 18:00. */
function record(service: Service, notes = NOTES, day = "22") {
  const name = `recordings/2026-12-${day}T18-00-00.000000Z`;
  const drum = (i: number) => 16_000 * Math.sin((i / RATE) * 60 * 2 * Math.PI);
  service.write(`${name}.motions.wav`, wav(20, drum));
  service.write(`logs/notes.2026-12-${day}.txt`, notes.replaceAll("12-22T", `12-${day}T`));
  service.write(`${name}.wav`, wav(20, (i) => loud(Math.floor(i / RATE))));
}

const state = (page: Page) => page.getByTestId("film-state");
const place = (page: Page) => page.getByTestId("place");
const sound = (page: Page) => page.getByTestId("sound");
const phrase = (page: Page, text: string) =>
  page.getByTestId("phrases").getByRole("button", { name: text });

const REAL = "Text sa hýbe podľa zvuku z nahrávky.";
const MADE_UP = "Bubon v ukážke je vymyslený.";

/** What the player does, and where the film is, in the same moment. */
const player = (page: Page) =>
  page.getByTestId("player").evaluate(async (audio: HTMLAudioElement) => {
    // The page moves the film before each of its own pictures, however long the last one took.
    await new Promise((done) => requestAnimationFrame(done));
    const film = document.querySelector<HTMLInputElement>("[data-testid=time]");
    const { paused, currentTime, duration } = audio;
    return { paused, currentTime, duration, film: Number(film?.value) };
  });

/** The sound goes on, and the film with it. */
async function plays(page: Page) {
  const from = (await player(page)).currentTime;
  await expect.poll(async () => (await player(page)).currentTime).not.toBe(from);
  for (let i = 0; i < 10; i++) {
    const now = await player(page);
    expect(now.paused).toBe(false);
    // Both begin again at the end.
    const apart = Math.abs(now.film - now.currentTime);
    expect(Math.min(apart, now.duration - apart)).toBeLessThan(0.1);
    await page.waitForTimeout(70);
  }
}

/** How loud the sound in the player begins. */
const begins = (page: Page) =>
  page.getByTestId("player").evaluate(async (audio: HTMLAudioElement) => {
    const file = await (await fetch(audio.src)).arrayBuffer();
    return new DataView(file).getInt16(44, true);
  });

test("a phrase is seen and heard as the band played it", async ({ page, idle }) => {
  const heard = complaints(page);
  record(idle);
  await start(idle);
  await page.goto(`${idle.url}/prepare/900`);

  // Every place of the phrase, and the way to the others.
  await expect(place(page)).toHaveText("V piesni 0:11 (1. z 3)");
  await expect(state(page)).toHaveText(REAL);
  await expect(page.getByTestId("no-sound")).toHaveCount(0);
  await expect(page.getByTestId("earlier")).toBeDisabled();
  await page.getByTestId("later").click();
  await expect(place(page)).toHaveText("V piesni 0:15 (2. z 3)");
  await expect(page.getByTestId("passage")).toHaveCount(0);
  await page.getByTestId("later").click();
  await expect(place(page)).toHaveText("V piesni 4:17 (3. z 3)");
  await expect(page.getByTestId("passage")).toBeVisible();
  await expect(page.getByTestId("later")).toBeDisabled();
  await expect(state(page)).toHaveText(REAL);

  // The film begins silent; the sound comes with a tap, and then the film goes by it.
  expect((await player(page)).paused).toBe(true);
  await expect(sound(page)).toHaveText("Pustiť zvuk");
  await sound(page).click();
  await expect(sound(page)).toHaveText("Vypnúť zvuk");
  await plays(page);
  expect((await player(page)).duration).toBe(2);
  expect(Math.abs((await begins(page)) - loud(10))).toBeLessThan(20);

  // Another place has another sound, without another tap.
  await page.getByTestId("earlier").click();
  await expect(place(page)).toHaveText("V piesni 0:15 (2. z 3)");
  await expect(state(page)).toHaveText(REAL);
  await expect(sound(page)).toHaveText("Vypnúť zvuk");
  await plays(page);
  expect(Math.abs((await begins(page)) - loud(5))).toBeLessThan(20);

  // Who looks at one moment hears nothing, and then it goes on from there.
  await page.getByTestId("time").fill("1.2");
  await expect.poll(async () => (await player(page)).paused).toBe(true);
  const from = await page.getByTestId("player").evaluate(
    (audio: HTMLAudioElement) =>
      new Promise<number>((done) => {
        const play = audio.play.bind(audio);
        audio.play = () => {
          done(audio.currentTime);
          return play();
        };
        document.querySelector<HTMLButtonElement>("[data-testid=play]")!.click();
      }),
  );
  expect(from).toBeCloseTo(1.2, 2);
  await plays(page);

  // A phrase that was not played has no sound, and the first one still has its place.
  await phrase(page, "Radujme sa!").click();
  await expect(page.getByTestId("no-sound")).toContainText("nezaznela");
  await expect(state(page)).toHaveText(MADE_UP);
  await expect(page.getByTestId("places")).toHaveCount(0);
  expect((await player(page)).paused).toBe(true);
  await phrase(page, "Narodil sa Kristus Pán").click();
  await expect(place(page)).toHaveText("V piesni 0:15 (2. z 3)");
  await expect(sound(page)).toHaveText("Vypnúť zvuk");
  await plays(page);

  // With other words it is not what the band sang.
  await page.getByTestId("text").fill("Haj, haj");
  await expect(page.getByTestId("no-sound")).toContainText("iný text");
  await expect(state(page)).toHaveText(MADE_UP);
  await expect(sound(page)).toBeDisabled();
  expect((await player(page)).paused).toBe(true);
  page.once("dialog", (dialog) => dialog.accept());
  await page.getByTestId("back").click();
  await expect(state(page)).toHaveText(REAL);
  await plays(page);

  // The look of the song is judged with the same sound.
  await page.getByTestId("halves").getByRole("button", { name: "Vzhľad" }).click();
  await expect(place(page)).toHaveText("V piesni 0:15 (2. z 3)");
  await plays(page);
  const film = page.waitForResponse("**/film");
  await page.getByTestId("colour").locator("input").fill("#ff0000");
  expect((await film).request().postDataJSON().take).toBeGreaterThan(0);
  await expect(state(page)).toHaveText(REAL);
  await expect(sound(page)).toHaveText("Vypnúť zvuk");
  await plays(page);

  // Without the sound the film goes on.
  await sound(page).click();
  await expect(sound(page)).toHaveText("Pustiť zvuk");
  const silent = await player(page);
  expect(silent.paused).toBe(true);
  await expect.poll(async () => (await player(page)).film).not.toBe(silent.film);
  expect(heard).toEqual([]);
});

test("a song without a recording has a made-up drum and says so", async ({ page, idle }) => {
  const heard = complaints(page);
  await start(idle);
  await page.goto(`${idle.url}/prepare/900`);
  await expect(page.getByTestId("no-sound")).toContainText("nie je v žiadnej nahrávke");
  await expect(state(page)).toHaveText(MADE_UP);
  await expect(page.getByTestId("places")).toHaveCount(0);

  // The band plays it; the page finds that when it is opened again.
  record(idle);
  await page.reload();
  await expect(place(page)).toHaveText("V piesni 0:11 (1. z 3)");
  await expect(state(page)).toHaveText(REAL);
  expect(heard).toEqual([]);
});

test("a song led by the slides says that its text is another one, and draws once", async ({
  page,
  idle,
}) => {
  const heard = complaints(page);
  const films: string[] = [];
  page.on("request", (request) => {
    if (request.url().endsWith("/film")) films.push(request.url());
  });
  record(
    idle,
    "2026-12-22T18:00:01Z text 900 Narodil sa Kristus Pán\n2026-12-22T18:00:04Z text 900 Haj\n",
  );
  await start(idle, SONG.replace("bpm", 'led_by = "presenter"\nbpm'));
  await page.goto(`${idle.url}/prepare/900`);
  await expect(place(page)).toHaveText("V piesni 0:00");
  await expect(page.getByTestId("later")).toHaveCount(0);
  await expect(state(page)).toHaveText(REAL);

  const before = films.length;
  await page.getByTestId("text").fill("Narodil sa nám");
  await expect(page.getByTestId("no-sound")).toContainText("iný text");
  await expect(state(page)).toHaveText(MADE_UP);
  // More would come by themselves within this time.
  await page.waitForTimeout(3_000);
  expect(films.length).toBe(before + 1);

  // A place that is not there makes the page ask for the places again. When they are the same,
  // the film is not drawn again for that.
  await page.route("**/film", async (route) => {
    const answer = await route.fetch();
    await route.fulfill({
      response: answer,
      headers: { ...answer.headers(), "x-sound-lack": '"phrase"' },
    });
  });
  const again = page.waitForRequest("**/takes");
  await page.getByTestId("text").fill("Narodil sa vám");
  await again;
  await expect(page.getByTestId("no-sound")).toContainText("nezaznela");
  await page.waitForTimeout(3_000);
  expect(films.length).toBe(before + 2);
  expect(heard).toEqual([]);
});

test("the sound that did not come can be asked for again", async ({ page, idle }) => {
  const heard = complaints(page);
  record(idle);
  await start(idle);
  await page.goto(`${idle.url}/prepare/900`);
  await expect(state(page)).toHaveText(REAL);
  await page.route("**/sound", (route) => route.abort(), { times: 1 });
  await sound(page).click();
  await expect(page.getByTestId("no-sound")).toContainText("nepodarilo načítať");
  await expect(sound(page)).toHaveText("Pustiť zvuk");
  await sound(page).click();
  await expect(sound(page)).toHaveText("Vypnúť zvuk");
  await expect(page.getByTestId("no-sound")).toHaveCount(0);
  await plays(page);
  const expected = /ERR_FAILED|the sound did not come/;
  expect(heard.filter((line) => !expected.test(line))).toEqual([]);

  // The band plays the song again while the page is open: the newest recording counts.
  await sound(page).click();
  await page.getByTestId("later").click();
  await expect(state(page)).toHaveText(REAL);
  const again = "2026-12-22T17:59:50Z 12 4 100\n2026-12-22T18:00:03Z 14 0 100\n";
  record(idle, again, "23");
  await sound(page).click();
  await expect(place(page)).toHaveText("V piesni 0:13");
  await expect(state(page)).toHaveText(REAL);
  await expect(sound(page)).toHaveText("Vypnúť zvuk");
  await plays(page);
  expect(Math.abs((await begins(page)) - loud(3))).toBeLessThan(20);
  const refused = /ERR_FAILED|the sound did not come|422/;
  expect(heard.filter((line) => !refused.test(line))).toEqual([]);
});
