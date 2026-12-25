import { expect, Locator, Page } from "@playwright/test";
import { complaints, drawing, test } from "./fixtures";
import { Service } from "./service";

/** As an AI leaves it, with remarks for whoever comes next. */
const SONG = `# The song of the shepherds.
number = 900
title = "Koleda"
bpm = 120

[[main]]
number = 1
text = "Narodil sa Kristus Pán"   # softly
beats = 4

# Here it gets loud.
[[main]]
number = 2
text = "Radujme sa!"
beats = 8
motion = ["rise", { use = "pulse", strength = 0.5 }, "leave"]   # with the drum

[[second]]
number = 1
text = "Veseľme sa!"
`;

const OTHER = `number = 901
title = "Druhá"
bpm = 90
[[main]]
number = 1
text = "Čas radosti"
`;

async function start(service: Service) {
  service.write("songs/900.toml", SONG);
  service.write("songs/901.toml", OTHER);
  service.write("decks.toml", "6 = 900\n7 = 901\n");
  service.start();
  await drawing(service);
}

const saved = (page: Page) => page.getByTestId("saved");
const phrase = (page: Page, text: string) =>
  page.getByTestId("phrases").getByRole("button", { name: text });

/** The film of the phrase as it is now is there. */
async function filmed(page: Page) {
  await expect(page.getByTestId("film-state")).toHaveText("Bubon v ukážke je vymyslený.");
}

const picture = (page: Page) =>
  page.getByTestId("film").evaluate((film: HTMLCanvasElement) => film.toDataURL());

/** How many pixels a beat has. The phrase is `beats` long. */
async function beat(page: Page, beats: number): Promise<number> {
  const end = (await page.getByTestId("phrase-end").boundingBox())!;
  const rail = (await page.locator(".marks .rail").boundingBox())!;
  return (end.x + end.width / 2 - rail.x) / beats;
}

/** Away from the bar at the bottom, as a person scrolls to it. */
const show = (what: Locator) => what.evaluate((it) => it.scrollIntoView({ block: "center" }));

/** From the middle of something, by so many pixels to the right. */
async function drag(page: Page, what: Locator, by: number) {
  await show(what);
  const box = (await what.boundingBox())!;
  const [x, y] = [box.x + box.width / 2, box.y + box.height / 2];
  await page.mouse.move(x, y);
  await page.mouse.down();
  await page.mouse.move(x + by / 2, y + 5, { steps: 4 });
  // The finger may leave the block.
  await page.mouse.move(x + by, y + 90, { steps: 4 });
  await page.mouse.up();
}

test("a phrase is moved by hand, looked at and saved", async ({ page, idle, site }) => {
  const heard = complaints(page);
  site.setlist = [
    "MODE GO LIVE 1 !!!",
    "900 Koleda {A 120 4/4}",
    "902 Bez súboru",
    "MODE REC STOP",
  ];
  await start(idle);
  await page.setViewportSize({ width: 1280, height: 900 });
  await page.goto(idle.url);
  await page.getByRole("link", { name: "príprava skladieb" }).click();

  // The event first; what has no file cannot be opened.
  const event = page.getByTestId("event").locator("li");
  await expect(event).toHaveText([/^900Koleda/, /^902Bez súboru/]);
  await expect(event.nth(1).getByRole("link")).toHaveCount(0);
  await expect(page.getByTestId("others").locator("li")).toHaveText([/^901Druhá/]);
  await event.first().getByRole("link").click();
  await expect(page.getByRole("heading", { level: 1 })).toHaveText("900 Koleda");
  await expect(page.getByTestId("version")).toHaveText(`v${(await idle.status()).version}`);

  // Both tracks by their numbers, and the film of the first one moves.
  await expect(page.getByTestId("phrases").getByRole("button")).toHaveText([
    /^1Narodil sa Kristus Pán4 doby/,
    /^1Veseľme sa!do ďalšej frázy/,
    /^2Radujme sa!8 dôb · Zdola, Pulz, Zhasnutie$/,
  ]);
  await filmed(page);
  const first = await picture(page);
  await expect.poll(() => picture(page)).not.toBe(first);

  // Another phrase, stopped where its text has come.
  await phrase(page, "Radujme sa!").click();
  await expect(page.getByTestId("lane-rise")).toBeVisible();
  await filmed(page);
  await page.getByTestId("time").fill("0.8");
  await expect(page.getByTestId("play")).toHaveText("Prehrať");
  const there = await picture(page);
  await expect(saved(page)).toHaveText("Všetko je uložené.");
  await expect(page.getByTestId("save")).toBeDisabled();

  // Three beats later the text is not there yet at that time.
  const rise = page.getByTestId("lane-rise").locator(".block");
  const pixels = await beat(page, 8);
  await drag(page, rise, 3 * pixels);
  await expect(saved(page)).toHaveText("Máš neuložené zmeny.");
  await expect(page.getByTestId("motion").getByRole("heading")).toHaveText("Zdola");
  await expect(async () => {
    await filmed(page);
    expect(await picture(page)).not.toBe(there);
  }).toPass();
  expect(idle.read("songs/900.toml"), "it is not saved").toBe(SONG);

  // Its end two beats later makes it slower, the end of the phrase two beats sooner shorter.
  const end = page.getByTestId("lane-rise").locator(".grip.end");
  const before = (await rise.boundingBox())!;
  await drag(page, end, 2 * pixels);
  const longer = (await rise.boundingBox())!;
  expect(Math.abs(longer.x - before.x)).toBeLessThan(3);
  expect(longer.width).toBeGreaterThan(before.width + 1.7 * pixels);
  await drag(page, page.getByTestId("phrase-end"), -2 * pixels);
  await expect(page.getByTestId("length")).toHaveText("Fráza trvá 6 dôb.");
  await filmed(page);

  await page.getByTestId("save").click();
  await expect(saved(page)).toHaveText("Všetko je uložené.");
  const file = idle.read("songs/900.toml");
  const written = /\{ use = "rise", speed = ([\d.]+), delay = \{ beat = 3 \} \}/.exec(file)!;
  const speed = Number(written[1]);
  expect(speed).toBeGreaterThan(0.1);
  expect(speed).toBeLessThan(0.6);
  // Nothing else has changed.
  const expected = SONG.replace("beats = 8", "beats = 6").replace('"rise"', written[0]);
  expect(file).toBe(expected);

  // The version before comes back, and counts when it is saved.
  await page.getByTestId("before").click();
  await expect(saved(page)).toHaveText("Toto je predošlá verzia. Platiť bude, až keď ju uložíš.");
  await expect(page.getByTestId("length")).toHaveText("Fráza trvá 8 dôb.");
  expect(idle.read("songs/900.toml")).toBe(expected);
  await page.getByTestId("save").click();
  await expect(saved(page)).toHaveText("Všetko je uložené.");
  expect(idle.read("songs/900.toml")).toBe(SONG);
  await filmed(page);
  expect(heard).toEqual([]);
});

test("while a song is being saved, nobody asks about the version before", async ({ page, idle }) => {
  const heard = complaints(page);
  await start(idle);
  await page.goto(`${idle.url}/prepare/900`);
  await filmed(page);
  // The song is written at once, and the page learns it a second later.
  await page.route("**/api/prepare/songs/900", async (route) => {
    if (route.request().method() !== "PUT") return await route.continue();
    const response = await route.fetch();
    await new Promise((done) => setTimeout(done, 1000));
    await route.fulfill({ response });
  });
  await page.getByTestId("text").fill("Narodil sa nám");
  await page.getByTestId("save").click();
  await expect(saved(page)).toHaveText("Všetko je uložené.");
  await filmed(page);
  await expect(page.getByTestId("trouble")).toHaveCount(0);
  expect(heard).toEqual([]);
});

test.describe("on a tablet", () => {
  test.use({ hasTouch: true, viewport: { width: 800, height: 1100 } });

  test("a finger drags a block, and motions come and go", async ({ page, idle, context }) => {
    const heard = complaints(page);
    await start(idle);
    await page.goto(`${idle.url}/prepare/900`);
    await phrase(page, "Radujme sa!").tap();
    const lanes = page.locator("[data-testid^=lane-]");
    await expect(lanes).toHaveCount(3);

    // A real finger, which the browser could also take for scrolling.
    const pulse = page.getByTestId("lane-pulse").locator(".block");
    await show(pulse);
    const pixels = await beat(page, 8);
    const box = (await pulse.boundingBox())!;
    const finger = await context.newCDPSession(page);
    const touch = (type: "touchStart" | "touchMove" | "touchEnd", x?: number, y?: number) =>
      finger.send("Input.dispatchTouchEvent", {
        type,
        touchPoints: x === undefined ? [] : [{ x, y: y! }],
      });
    const [x, y] = [box.x + 60, box.y + box.height / 2];
    await touch("touchStart", x, y);
    for (let i = 1; i <= 8; i++) await touch("touchMove", x + (i * pixels) / 4, y + i * 4);
    await touch("touchEnd");
    // The browser must not take that for a throw: it would swallow the next tap.
    const motion = page.getByTestId("motion");
    await page.getByTestId("lane-rise").getByRole("button").tap();
    await expect(motion.getByRole("heading")).toHaveText("Zdola");
    // The same with the beginning of a block that cannot be moved as a whole.
    const leaves = page.getByTestId("lane-leave").locator(".block");
    const late = (await leaves.boundingBox())!;
    const grip = (await leaves.locator(".grip").boundingBox())!;
    const [gx, gy] = [grip.x + grip.width / 2, grip.y + grip.height / 2];
    await touch("touchStart", gx, gy);
    for (let i = 1; i <= 8; i++) await touch("touchMove", gx - (i * pixels) / 8, gy + i * 4);
    await touch("touchEnd");
    await page.getByTestId("lane-rise").getByRole("button").tap();
    await expect(motion.getByRole("heading")).toHaveText("Zdola");
    await expect
      .poll(async () => late.x - (await leaves.boundingBox())!.x)
      .toBeGreaterThan(0.7 * pixels);
    // On the block itself there is nothing to drag, so a finger there scrolls the page.
    const block = (await leaves.boundingBox())!;
    const before = await page.evaluate(() => window.scrollY);
    const [bx, by] = [block.x + block.width - 8, block.y + block.height / 2];
    await touch("touchStart", bx, by);
    for (let i = 1; i <= 8; i++) await touch("touchMove", bx, by + i * 20);
    await page.waitForTimeout(150);
    await touch("touchEnd");
    await expect.poll(() => page.evaluate(() => window.scrollY)).toBeLessThan(before - 50);
    await expect(saved(page)).toHaveText("Máš neuložené zmeny.");
    await expect
      .poll(async () => (await pulse.boundingBox())!.x - box.x)
      .toBeGreaterThan(1.9 * pixels);

    // Weaker, then another one instead of the first.
    await pulse.tap();
    await expect(motion.getByRole("heading")).toHaveText("Pulz");
    await page.getByTestId("strength").fill("0.3");
    await expect(motion).toContainText("30 %");
    await page.getByTestId("lane-rise").getByRole("button").tap();
    await expect(motion.getByRole("heading")).toHaveText("Zdola");
    await page.getByTestId("another").tap();
    const motions = page.getByTestId("motions").getByRole("button");
    // By their feeling, and instead of one that brings the text only such that do the same.
    const feelings = page.getByTestId("motions").getByRole("heading");
    await expect(feelings).toHaveText(["Pokojné", "Radostné", "Silné"]);
    await expect(motions.filter({ hasText: "príchod" })).toHaveCount(await motions.count());
    await motions.filter({ has: page.getByText("Zhora", { exact: true }) }).tap();
    await expect(lanes.locator(".name")).toHaveText(["Zhora", "Pulz", "Zhasnutie"]);
    await expect(page.getByTestId("lane-drop").locator(".block")).toBeVisible();
    // One goes away and a new one comes.
    await page.getByTestId("lane-leave").getByRole("button").tap();
    await page.getByTestId("away").tap();
    await expect(lanes).toHaveCount(2);
    await page.getByTestId("add").tap();
    await expect(feelings).toHaveText(["Pokojné", "Radostné", "Silné", "Tvrdé"]);
    await motions.filter({ has: page.getByText("Porucha", { exact: true }) }).tap();
    await expect(motion.getByRole("heading")).toHaveText("Porucha");
    await expect(page.getByTestId("lane-glitch").locator(".block")).toBeVisible();
    // A word is corrected; without any it cannot be saved.
    await page.getByTestId("text").fill("");
    await expect(saved(page)).toHaveText("Nedá sa uložiť: Fráza 2 nemá text.");
    await expect(page.getByTestId("save")).toBeDisabled();
    await page.getByTestId("text").fill("Radujme sa všetci!");
    await filmed(page);

    await page.getByTestId("save").tap();
    await expect(saved(page)).toHaveText("Všetko je uložené.");
    const list =
      '["drop", { use = "pulse", strength = 0.3, delay = { beat = 2 } }, "glitch"]   # with the drum';
    expect(idle.read("songs/900.toml")).toBe(
      SONG.replace(/\["rise".*/, list).replace("Radujme sa!", "Radujme sa všetci!"),
    );
    expect(heard).toEqual([]);
  });
});

test("a light is silent while its phrase jumps, and the page says why", async ({ page, idle }) => {
  const heard = complaints(page);
  await start(idle);
  await page.goto(`${idle.url}/prepare/900`);
  await phrase(page, "Radujme sa!").click();
  await page.getByTestId("add").click();
  const motions = page.getByTestId("motions").getByRole("button");
  await motions.filter({ has: page.getByText("Záblesk s bubnom", { exact: true }) }).click();
  const flash = page.getByTestId("lane-flash");
  await expect(flash.locator(".rail")).toHaveText("fráza skáče, preto toto svetlo mlčí");
  // Without the jump on every beat the light has its place.
  await page.getByTestId("lane-pulse").getByRole("button").click();
  await page.getByTestId("away").click();
  await expect(flash.locator(".block")).toBeVisible();
  await expect(flash.locator(".rail")).toHaveText("");
  await page.getByTestId("save").click();
  await expect(saved(page)).toHaveText("Všetko je uložené.");
  expect(idle.read("songs/900.toml")).toContain('motion = ["rise", "leave", "flash"]');
  expect(heard).toEqual([]);
});

test("nothing that is not saved is lost without a question", async ({ page, idle }) => {
  const heard = complaints(page);
  await start(idle);
  await page.goto(`${idle.url}/prepare/900`);
  const text = page.getByTestId("text");
  await expect(text).toHaveValue("Narodil sa Kristus Pán");
  const asked: string[] = [];
  let answer = false;
  page.on("dialog", async (dialog) => {
    asked.push(dialog.type());
    await (answer ? dialog.accept() : dialog.dismiss());
  });

  await text.fill("Narodil sa nám");
  const away = page.getByRole("link", { name: "všetky skladby" });
  await away.click();
  await expect.poll(() => asked).toEqual(["confirm"]);
  // The browser asks when somebody closes the page or loads it again.
  await page.close({ runBeforeUnload: true });
  await expect.poll(() => asked).toEqual(["confirm", "beforeunload"]);
  await page.getByTestId("back").click();
  await expect.poll(() => asked.length).toBe(3);
  await expect(text).toHaveValue("Narodil sa nám");

  answer = true;
  await page.getByTestId("back").click();
  await expect(text).toHaveValue("Narodil sa Kristus Pán");
  await expect(saved(page)).toHaveText("Všetko je uložené.");
  expect(asked.length).toBe(4);
  // With nothing to lose there is no question, and with a yes only one.
  await away.click();
  await expect(page.getByTestId("others")).toBeVisible();
  await page.getByRole("link", { name: "Koleda" }).click();
  await text.fill("Narodil sa nám");
  await away.click();
  await expect(page.getByTestId("others")).toBeVisible();
  expect(asked.slice(4)).toEqual(["confirm"]);
  expect(idle.read("songs/900.toml")).toBe(SONG);
  expect(heard).toEqual([]);
});

test("the list in another tab does not take the warning away", async ({ page, idle, context }) => {
  const heard = complaints(page);
  await start(idle);
  await page.goto(`${idle.url}/prepare/900`);
  const text = page.getByTestId("text");
  await expect(text).toHaveValue("Narodil sa Kristus Pán");
  const list = context.waitForEvent("page");
  const away = page.getByRole("link", { name: "všetky skladby" });
  await away.click({ modifiers: ["ControlOrMeta"] });
  await expect((await list).getByTestId("others")).toBeVisible();

  await text.fill("Narodil sa nám");
  const asked: string[] = [];
  page.on("dialog", async (dialog) => {
    asked.push(dialog.type());
    await dialog.dismiss();
  });
  await page.close({ runBeforeUnload: true });
  await expect.poll(() => asked).toEqual(["beforeunload"]);
  await expect(text).toHaveValue("Narodil sa nám");
  expect(heard).toEqual([]);
});

test("a film that made room for a newer one waits for its turn", async ({ page, idle }) => {
  const heard = complaints(page);
  await start(idle);
  // The answer of the service when somebody else has asked for a film meanwhile. When that
  // happens depends on the speed of the graphics card, so here it is said once in its name.
  await page.route("**/film", (route) => route.fulfill({ status: 204 }), { times: 1 });
  const films: string[] = [];
  page.on("response", (answer) => {
    const [, film] = answer.url().split("/api/prepare/songs/900/film");
    if (film !== undefined) films.push(`${answer.status()}${film}`);
  });
  await page.goto(`${idle.url}/prepare/900`);
  await filmed(page);
  // The question after it ends no other film.
  expect(films).toEqual(["204", "200?wait=true"]);
  expect(heard).toEqual([]);
});

test("what can be changed only in the file is said in words", async ({ page, idle }) => {
  const heard = complaints(page);
  await start(idle);
  const table = SONG.replace(/motion = \["rise".*/, 'motion.use = "rise"');
  idle.write("songs/900.toml", table);
  await page.setViewportSize({ width: 800, height: 700 });
  await page.goto(`${idle.url}/prepare/900`);
  // This change stays.
  await page.getByTestId("text").fill("Narodil sa nám");
  await phrase(page, "Radujme sa!").click();
  await page.getByTestId("text").fill("Radujme sa všetci!");
  await page.getByTestId("lane-rise").getByRole("button").click();
  await expect(page.getByTestId("block")).toHaveText(/^Príde a skončí\./);
  await filmed(page);
  await page.getByTestId("away").click();
  const trouble = page.getByTestId("trouble");
  await expect(trouble).toHaveText(
    /^Toto sa vo fráze 2 dá zmeniť len priamo v súbore skladby\. .* popros o to AI\./,
  );
  // The page is scrolled down to the motions.
  await show(page.getByTestId("add"));
  expect(await page.evaluate(() => window.scrollY)).toBeGreaterThan(200);
  await expect(trouble.getByRole("button")).toBeInViewport({ ratio: 1, timeout: 2000 });
  await trouble.getByRole("button", { name: "Vrátiť späť" }).click();
  await expect(trouble).toHaveCount(0);
  await expect(page.getByTestId("lane-rise")).toBeVisible();
  await expect(page.getByTestId("text")).toHaveValue("Radujme sa všetci!");
  // A sign that the font does not have.
  await page.getByTestId("text").fill("Radujme sa 中");
  await expect(page.getByTestId("lack")).toHaveText(/^Na stene to bude vyzerať inak:/);
  await filmed(page);
  await page.getByTestId("save").click();
  await expect(saved(page)).toHaveText("Všetko je uložené.");
  expect(idle.read("songs/900.toml")).toBe(
    table.replace("Narodil sa Kristus Pán", "Narodil sa nám").replace("Radujme sa!", "Radujme sa 中"),
  );

  // What was refused is all the browser complains about: as an answer and in the console.
  const refusal =
    /^(422 .*\/api\/prepare\/songs\/900\/(look|film)$|error: Failed to load resource: .* 422 )/;
  expect(heard.filter((line) => !refusal.test(line))).toEqual([]);
});

test("a song that somebody else has changed is not overwritten", async ({ page, idle }) => {
  const heard = complaints(page);
  await start(idle);
  await page.goto(`${idle.url}/prepare/900`);
  await filmed(page);
  await page.getByTestId("text").fill("Narodil sa nám");
  await filmed(page);
  const theirs = SONG.replace("Radujme sa!", "Radujme sa všetci!");
  idle.write("songs/900.toml", theirs);

  await page.getByTestId("save").click();
  const trouble = page.getByTestId("trouble");
  await expect(trouble).toContainText("Skladbu medzitým zmenil niekto iný.");
  expect(idle.read("songs/900.toml")).toBe(theirs);
  // What was written here is still there to be read.
  await expect(page.getByTestId("text")).toHaveValue("Narodil sa nám");
  // It is not asked about any more, however long that takes; the film is the last one there was.
  await page.waitForTimeout(1000);
  await filmed(page);
  page.on("dialog", (dialog) => dialog.accept());
  await trouble.getByRole("button", { name: "Načítať znova" }).click();
  await expect(trouble).toHaveCount(0);
  await expect(page.getByTestId("text")).toHaveValue("Narodil sa Kristus Pán");
  await expect(phrase(page, "Radujme sa všetci!")).toBeVisible();
  await filmed(page);

  // The refusal itself is all the browser complains about: as an answer and in the console.
  const refusal = /^(409 .*\/api\/prepare\/songs\/900$|error: Failed to load resource: .* 409 )/;
  expect(heard.filter((line) => !refusal.test(line))).toEqual([]);
  expect(heard).toHaveLength(2);
});

test("a song whose file is broken meanwhile is not asked for again and again", async ({ page, idle }) => {
  const heard = complaints(page);
  await start(idle);
  await page.goto(`${idle.url}/prepare/900`);
  await filmed(page);
  let looks = 0;
  page.on("request", (request) => {
    if (request.url().endsWith("/look")) looks += 1;
  });

  idle.write("songs/900.toml", "number = ");
  await phrase(page, "Radujme sa!").click();
  const trouble = page.getByTestId("trouble");
  await expect(trouble).toContainText("the song file cannot be read");
  await page.waitForTimeout(2000);
  expect(looks).toBe(1);
  await expect(trouble).toContainText("the song file cannot be read");
  // The film of the phrase before says nothing about this one.
  await expect(page.getByTestId("film-state")).not.toHaveText("Bubon v ukážke je vymyslený.");

  idle.write("songs/900.toml", SONG);
  await phrase(page, "Narodil sa Kristus Pán").click();
  await expect(trouble).toHaveCount(0);
  await filmed(page);
  // Also the one that was refused.
  await phrase(page, "Radujme sa!").click();
  await expect(page.getByTestId("text")).toHaveValue("Radujme sa!");
  await filmed(page);
  const refusal = /^(4\d\d .*\/api\/prepare\/songs\/900|error: Failed to load resource: .* 4\d\d )/;
  expect(heard.filter((line) => !refusal.test(line))).toEqual([]);
});

test("a save that did not arrive says so until it is tried again", async ({ page, idle }) => {
  await start(idle);
  await page.goto(`${idle.url}/prepare/900`);
  await filmed(page);
  await page.getByTestId("text").fill("Narodil sa nám");
  await filmed(page);
  await idle.stop();
  await page.getByTestId("save").click();
  const trouble = page.getByTestId("trouble");
  await expect(trouble).toContainText("skús to ešte raz");
  await page.waitForTimeout(1000);
  await expect(trouble).toContainText("skús to ešte raz");
});

test("while wall-songs is off, the film waits until somebody turns it on", async ({ page, idle }) => {
  const heard = complaints(page);
  await start(idle);
  const turn = (state: string) =>
    fetch(`${idle.url}/api/state`, {
      method: "PUT",
      headers: { "content-type": "application/json" },
      body: JSON.stringify({ state }),
    });
  expect((await turn("off")).status).toBe(202);
  await page.goto(`${idle.url}/prepare/900`);
  const trouble = page.getByTestId("trouble");
  await expect(trouble).toHaveText("wall-songs je vypnutý, preto tu nie je ukážka.Zapnúť");
  // The song itself is only a file.
  await expect(phrase(page, "Radujme sa!")).toBeVisible();
  expect((await turn("on")).status).toBe(202);
  await filmed(page);
  await expect(trouble).toHaveCount(0);

  const refusal = /^(503 .*\/api\/prepare\/songs\/900\/film(\?.*)?$|error: Failed to load resource: .* 503 )/;
  expect(heard.filter((line) => !refusal.test(line))).toEqual([]);
});

test("a song that nobody has prepared begins with its slides", async ({ page, idle, site }) => {
  const heard = complaints(page);
  site.setlist = [
    "MODE GO LIVE 1 !!!",
    "901 Dobrá novina {A 93 4/4}",
    "902 Bez slajdov {A 80 4/4}",
    "MODE REC STOP",
  ];
  site.library = {
    "901 Dobrá novina": ["Nesiem vám noviny", "", "Radujme sa!", "Nesiem vám\nnoviny"],
  };
  idle.write("decks.toml", "6 = 901\n");
  // What the operator chose on the page for the hall counts for this song too.
  idle.write("live.toml", 'type = "Silno"\n');
  idle.start();
  await drawing(idle);
  await page.goto(`${idle.url}/prepare`);
  const songs = page.getByTestId("event").locator("li");
  await expect(songs.nth(0)).toContainText("Nemá animovaný text, ukážu sa slajdy z Presentera.");
  await expect(songs.nth(1)).toContainText("Nemá text");
  await expect(songs.nth(1).getByTestId("begin"), "there is nothing to begin with").toHaveCount(0);
  await songs.nth(0).getByTestId("begin").click();

  await page.waitForURL(`${idle.url}/prepare/901`);
  await expect(page.getByTestId("phrases").getByRole("button")).toHaveText([
    /^1Nesiem vám noviny/,
    /^2Radujme sa!/,
  ]);
  const film = page.getByTestId("film-state");
  await expect(film).toHaveText("Bubon v ukážke je vymyslený.");
  const file = idle.read("songs/901.toml");
  expect(file).toContain('title = "Dobrá novina"\nbpm = 93\nled_by = "presenter"\n');
  expect(file).toContain('motion = ["slam", "pulse", "fly"]\n');

  // From here on it is a song like every other one.
  await page.getByTestId("phrases").getByRole("button", { name: "Radujme sa!" }).click();
  await page.getByTestId("text").fill("Radujme sa, veseľme sa!");
  await page.getByTestId("save").click();
  await expect(page.getByTestId("saved")).toHaveText("Všetko je uložené.");
  expect(idle.read("songs/901.toml")).toContain('text = "Radujme sa, veseľme sa!"');
  await page.goto(`${idle.url}/prepare`);
  await expect(songs.nth(0)).toContainText("Animovaný text má iné slová ako slajdy");
  await expect(page.getByTestId("begin")).toHaveCount(0);
  expect(heard).toEqual([]);
});
