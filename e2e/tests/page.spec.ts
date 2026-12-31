import { expect, Page } from "@playwright/test";
import { existsSync, readFileSync } from "fs";
import { join } from "path";
import { complaints, drawing, test } from "./fixtures";

const version = /^version = "([^"]+)"/m.exec(
  readFileSync(join(__dirname, "../../Cargo.toml"), "utf8"),
)![1];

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
  await expect(page.getByTestId("state")).toContainText("Obraz sa kreslí, ale nevysiela");
  await expect(page.getByTestId("state")).toContainText("Install NDI 6 Runtime");
  await expect(page.getByTestId("state")).toHaveClass("state bad");
  await expect(page.getByTestId("rows")).toContainText("900 Narodil sa Kristus Pán (ukážka)");
  await expect(page.getByTestId("rows")).toContainText("640 × 360, 30 za sekundu");
  // The missing port is told in the same place, and who leads without notes.
  await expect(row(page, "MIDI")).toHaveText("no-port-here, port chýba, skúša sa znova");
  await expect(row(page, "Riadi")).toHaveText("nikto, skladba hrá sama do prvej noty");
  await expect(row(page, "Posledná nota")).toHaveText("–");
  await expect(row(page, "Presenter")).toHaveText("nesleduje sa");

  // The numbers move without a reload.
  const before = await numberIn(page, "Nakreslené");
  await expect.poll(() => numberIn(page, "Nakreslené")).toBeGreaterThan(before);

  await expect(page.locator('link[rel="icon"]')).toHaveCount(1);
  expect(heard).toEqual([]);
});

const loading = (page: Page) => page.getByText("Stránka sa načítava…");
const failed = (page: Page) => page.getByText("Stránka sa nenačítala.");

test("the page says that it is coming", async ({ page, service }) => {
  const heard = complaints(page);
  let come = () => {};
  const until = new Promise<void>((resolve) => (come = resolve));
  await page.route("**/*.wasm", async (route) => {
    await until;
    await route.continue();
  });
  await page.goto(service.url, { waitUntil: "commit" });
  await expect(loading(page)).toBeVisible();
  await expect(failed(page)).toBeHidden();
  come();
  await expect(page.getByTestId("version")).toHaveText(`v${version}`);
  await expect(loading(page)).toHaveCount(0);
  await expect(failed(page)).toHaveCount(0);
  expect(heard).toEqual([]);
});

for (const [what, files] of [
  ["its program", "**/*.wasm"],
  ["what loads it", "**/wstack-load.js"],
] as const) {
  test(`without ${what} the page says so and can be tried again`, async ({ page, service }) => {
    const heard = complaints(page);
    await page.route(files, (route) => route.abort());
    // An address that only the page itself knows.
    await page.goto(`${service.url}/live`);
    await expect(failed(page)).toBeVisible();
    await expect(loading(page)).toBeHidden();
    // The browser names what did not come, and nothing else.
    const missing = /ERR_FAILED|the page did not load/;
    expect(heard.length).toBeGreaterThan(0);
    expect(heard.filter((line) => !missing.test(line))).toEqual([]);
    await page.unroute(files);
    await page.getByRole("button", { name: "Skúsiť znova" }).click();
    await expect(page.getByRole("button", { name: "Čierny obraz" })).toBeVisible();
    await expect(failed(page)).toHaveCount(0);
  });
}

test("the engine draws on when the page is closed", async ({ page, service }) => {
  const heard = complaints(page);
  await page.goto(service.url);
  await expect(page.getByTestId("state")).toContainText("Obraz sa kreslí");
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
  await expect(page.getByTestId("state")).toContainText("Obraz sa kreslí");

  await service.stop();
  await expect(page.getByTestId("state")).toHaveText("Služba neodpovedá");
  await expect(page.getByTestId("state")).toHaveClass("state bad");
  service.start();
  await expect(page.getByTestId("state")).toContainText("Obraz sa kreslí, ale nevysiela");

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

test("the page says how ready every song of the next event is", async ({ page, idle, site }) => {
  const heard = complaints(page);
  const song = (number: number, text: string) =>
    `number = ${number}\ntitle = "Koleda"\nbpm = 90\n[[main]]\nnumber = 1\ntext = "${text}"\n`;
  idle.write("songs/900.toml", song(900, "Narodil sa Kristus Pán"));
  idle.write("songs/901.toml", song(901, "Radujme sa dnes"));
  // The deck where a song 54 would be belongs to another one.
  idle.write("decks.toml", "6 = 900\n7 = 901\n55 = 902\n");
  site.setlist = [
    "MODE GO LIVE 1 !!!",
    "900 Narodil sa {A 127 4/4}",
    "-904 Vynechaná {C 60 4/4}",
    "901 Radujme sa {D 90 4/4}",
    "MODE modlitba",
    "902 Čas radosti {E 75 6/8}",
    "054 Bez textu",
    "MODE REC STOP",
    "905 Po akcii",
  ];
  site.library = {
    "900 Narodil sa": ["Narodil sa\nKristus Pán!"],
    "901 Radujme sa": ["Radujme sa,", "veseľme sa!"],
    "902 Čas radosti": ["Čas radosti, veselosti"],
  };
  idle.start();
  await drawing(idle);
  await page.goto(idle.url);

  // The worst first, then every song in the order in which it is played.
  await expect(page.getByTestId("kinds").locator("li")).toHaveText([
    "Bez textu: 054",
    "Len slajdy z Presentera: 902",
    "Iné slová ako v Presenteri: 901",
    "Pripravené: 900",
  ]);
  const songs = page.getByTestId("songs").locator("li");
  await expect(songs).toHaveText([
    "900Narodil saPripravená.",
    "901Radujme saAnimovaný text má iné slová ako slajdy, navyše: dnes, chýba: veseľme.",
    "902Čas radostiNemá animovaný text, ukážu sa slajdy z Presentera.",
    "054Bez textuNemá text: ani frázy pre noty z Abletonu, ani slajdy v Presenteri.",
  ]);
  await expect(songs.last()).toHaveClass("bad");
  // From here a song is one tap away from its page.
  const way = (song: number) => songs.nth(song).getByRole("link");
  await expect(way(0)).toHaveAttribute("href", "/prepare/900");
  await expect(way(2)).toHaveAttribute("href", "/prepare");
  await expect(way(3)).toHaveCount(0);
  // Their slides are prepared before anybody chooses them.
  await expect(row(page, "Pripravené skladby")).toContainText("902 Čas radosti");
  const status = await idle.status();
  expect(status.event.songs[0]).toEqual({
    number: 900,
    title: "Narodil sa",
    bpm: 127,
    readiness: { state: "ready", compared: true },
  });

  // Somebody writes the text, and the operator puts another song into the event.
  idle.write("songs/54.toml", song(54, "Haj, haj"));
  await expect(songs.last()).toHaveText(
    "054Bez textuMá animovaný text, ale chýba v decks.toml, takže ju nota z Abletonu nespustí.",
  );
  await expect(songs.last()).toHaveClass("bad");
  idle.write("decks.toml", "6 = 900\n7 = 901\n");
  await expect(songs.last()).toHaveText(
    "054Bez textuPripravená, slová sa nedali porovnať s Presenterom.",
  );
  await expect(page.getByTestId("kinds")).not.toContainText("Bez textu");
  site.setlist[2] = "904 Pridaná {C 60 4/4}";
  await expect(songs.nth(1)).toHaveText("904PridanáNemá text: ani frázy pre noty z Abletonu, ani slajdy v Presenteri.");

  // AbleSet does not know the event any more: said, and the list stays.
  site.setlist = [];
  await expect(page.getByTestId("event")).toContainText("AbleSet teraz nepovie, čo sa bude hrať");
  await expect(songs).toHaveCount(5);
  const problems = async () => (await idle.status()).problems.join("\n");
  await expect.poll(problems).toContain("AbleSet nedáva skladby akcie: the setlist has no songs");
  expect(heard).toEqual([]);
});

test("without the address of AbleSet the page says what is missing", async ({ page, service }) => {
  const heard = complaints(page);
  await page.goto(service.url);
  await expect(page.getByTestId("event")).toContainText("V config.toml chýba adresa AbleSetu");
  await expect(page.getByTestId("songs").locator("li")).toHaveCount(0);
  expect(heard).toEqual([]);
});

/** A phrase has no length here: it stays until the next one. */
const CAROL = `number = 900
title = "Koleda"
bpm = 90
[[main]]
number = 1
text = "Narodil sa Kristus Pán"
[[main]]
number = 2
text = "Radujme sa!"
[[main]]
number = 3
text = "Veseľme sa!"
`;

test("the operator leads the wall by taps on the live page", async ({ page, idle }) => {
  const heard = complaints(page);
  idle.write("songs/900.toml", CAROL);
  idle.write("decks.toml", "6 = 900\n");
  idle.replay("0 deck 6\n0 text 900 Nesiem vám noviny\n0 text 900 Čas radosti\n0 text 900\n");
  await drawing(idle);
  await page.setViewportSize({ width: 800, height: 1100 });
  await page.goto(`${idle.url}/live`);
  const wall = async () => (await idle.status()).engine.showing;

  // The song of Ableton with its phrases; nothing is on, the first one is the next.
  await expect(page.getByTestId("song")).toHaveText("900 Koleda");
  const lines = page.getByTestId("lines").getByRole("button");
  await expect(lines.first()).toContainText("ďalší");
  expect(await wall()).toEqual([]);

  // A tap puts a phrase on the wall, and the next one is marked.
  const phrase = lines.filter({ hasText: "Radujme sa!" });
  await phrase.click();
  await expect(phrase).toHaveAttribute("aria-current", "true");
  await expect(phrase).toContainText("na stene");
  await expect(page.locator(".line.next")).toContainText("Veseľme sa!");
  await expect.poll(wall).toEqual(["Radujme sa!"]);

  // The text goes away and comes back with the next tap.
  const hide = page.getByTestId("hide");
  await hide.click();
  await expect(hide).toHaveText("Text je vypnutý – zapnúť");
  await expect.poll(wall).toEqual([]);
  await expect(page.locator(".line.on")).toHaveCount(0);
  await lines.first().click();
  await expect(hide).toHaveText("Vypnúť text");
  await expect.poll(wall).toEqual(["Narodil sa Kristus Pán"]);

  // The text of Presenter instead: its slides, and a tap on one of them.
  await page.getByTestId("source").getByRole("button", { name: "Presenter" }).click();
  await expect(lines).toHaveText([/^Nesiem vám noviny/, /^Čas radosti/]);
  await lines.nth(1).click();
  await expect.poll(wall).toEqual(["Čas radosti"]);

  // Black covers all of it.
  const black = page.getByTestId("black");
  await black.click();
  await expect(black).toHaveAttribute("aria-pressed", "true");
  await expect.poll(wall).toEqual([]);
  await black.click();
  await expect.poll(wall).toEqual(["Čas radosti"]);

  // A type for this song, then one for all; the previews move.
  const types = page.getByTestId("types");
  await expect(types.locator(".tiles button")).toHaveCount(6);
  await expect(types.getByRole("button", { name: "Pokojne" })).toHaveAttribute("aria-pressed", "true");
  const letter = types.locator(".tiles button").nth(3).locator(".word span").first();
  const still = await letter.getAttribute("style");
  const whole = types.locator(".tiles button").nth(3).locator(".whole");
  const before = [still, await whole.getAttribute("style")];
  await expect
    .poll(async () => [await letter.getAttribute("style"), await whole.getAttribute("style")])
    .not.toEqual(before);
  await types.getByRole("button", { name: "Silno" }).click();
  await expect(types.getByRole("button", { name: "Silno" })).toHaveAttribute("aria-pressed", "true");
  await expect(page.getByTestId("chosen")).toContainText("Zvolené pre túto skladbu.");
  await types.getByRole("button", { name: "Všetky skladby" }).click();
  await types.getByRole("button", { name: "Hravo" }).click();
  await expect(types.getByRole("button", { name: "Hravo" })).toHaveAttribute("aria-pressed", "true");
  await expect(page.getByTestId("chosen")).toContainText("Zvolené pre všetky skladby.");
  await types.getByRole("button", { name: "Zrušiť voľbu" }).click();
  await expect(types.getByRole("button", { name: "Pokojne" })).toHaveAttribute("aria-pressed", "true");
  // The text stays on through all of it.
  expect(await wall()).toEqual(["Čas radosti"]);

  // The wall does not need the page.
  expect(heard).toEqual([]);
  const open = await idle.status();
  await page.close();
  await expect
    .poll(async () => (await idle.status()).engine.pictures)
    .toBeGreaterThan(open.engine.pictures + 30);
  expect(await wall()).toEqual(["Čas radosti"]);
});

test("without a Resolume for the songs there is nothing to choose for the wall", async ({
  page,
  idle,
}) => {
  const heard = complaints(page);
  idle.write("songs/900.toml", CAROL);
  idle.write("decks.toml", "6 = 900\n");
  // Somebody chose Resolume when it was still there.
  idle.write("wall.json", JSON.stringify({ show: "resolume" }));
  idle.configure("[wall]\nresolume = false\n");
  idle.replay("0 deck 6\n");
  await drawing(idle);
  for (const place of ["/", "/live"]) {
    await page.goto(idle.url + place);
    const wall = page.getByTestId("wall");
    await expect(wall).toContainText("Resolume pre piesne na tomto počítači nie je.");
    await expect(wall.getByRole("button")).toHaveCount(0);
  }
  const chosen = await page.evaluate(async () => {
    const body = JSON.stringify({ show: "wall-songs" });
    const headers = { "Content-Type": "application/json" };
    return (await fetch("/api/wall", { method: "PUT", headers, body })).json();
  });
  expect(chosen).toMatchObject({ wish: "wall-songs", waits: false, start: "never" });
  expect(heard).toEqual([]);
});

test("one tap changes what the wall shows, and the page says what is on it", async ({
  page,
  idle,
  context,
}) => {
  const heard = complaints(page);
  idle.write("songs/900.toml", CAROL);
  idle.write("decks.toml", "6 = 900\n");
  idle.configure(`[wall]\nstart = ["touch", ${JSON.stringify(join(idle.root, "started"))}]\n`);
  idle.replay("0 deck 6\n");
  await drawing(idle);
  await page.setViewportSize({ width: 800, height: 1100 });
  await page.goto(`${idle.url}/live`);
  const wall = page.getByTestId("wall");
  const [resolume, ours] = ["Resolume", "wall-songs"].map((name) =>
    wall.getByRole("button", { name }),
  );
  await expect(resolume).toHaveAttribute("aria-pressed", "true");
  await expect(wall).toContainText("Prepínač nebeží.");

  // The program beside the service needs NDI, which is not here; a second page speaks for it.
  const beside = await context.newPage();
  await beside.goto(idle.url);
  await beside.evaluate(() => {
    const told = { shows: "resolume", receivers: [1, 1], resolume: true, direct: false, error: null };
    const beside = { told, obeys: true };
    const meet = () => {
      const socket = new WebSocket(`ws://${location.host}/api/wall/ws`);
      socket.onmessage = (message) => {
        if (beside.obeys) told.shows = JSON.parse(message.data).show;
        socket.send(JSON.stringify(told));
      };
      // As the real one does when the service has left it for a silence.
      socket.onclose = () => setTimeout(meet, 200);
    };
    meet();
    Object.assign(window, { beside });
  });
  await expect(wall).toContainText("Na stene je Resolume. Čo robíš tu, tam teraz nevidno.");
  await expect(resolume).toHaveText("Resolumevysiela");
  await expect(ours).toHaveText("wall-songsnevysiela");

  // Without NDI the streams do not go out, so the wall does not get them.
  await ours.click();
  await expect(ours).toHaveAttribute("aria-pressed", "true");
  await expect(resolume).toHaveAttribute("aria-pressed", "false");
  await expect(wall).toContainText("wall-songs sa ukáže, keď bude 10 sekúnd vysielať");
  await expect(page.getByTestId("trouble")).toBeVisible();
  // The wall comes first, the file after it.
  await expect(() => {
    expect(JSON.parse(idle.read("wall.json"))).toEqual({ show: "wall-songs" });
  }).toPass();

  await resolume.click();
  await expect(resolume).toHaveAttribute("aria-pressed", "true");
  await expect(wall).toContainText("Čo robíš tu");
  expect((await idle.status()).wall).toMatchObject({ wish: "resolume", waits: false });

  // The same two buttons are on the first page.
  await page.goto(idle.url);
  await ours.click();
  await expect(ours).toHaveAttribute("aria-pressed", "true");
  expect((await idle.status()).wall).toMatchObject({ wish: "wall-songs", waits: true });
  await resolume.click();
  await expect(resolume).toHaveAttribute("aria-pressed", "true");

  // Resolume is off: the wall stays with wall-songs, and a tap starts it.
  await beside.evaluate(() => {
    const { beside } = window as unknown as { beside: { told: object; obeys: boolean } };
    beside.obeys = false;
    Object.assign(beside.told, { shows: "wall-songs", resolume: false });
  });
  await expect(wall).toContainText("Na stene je wall-songs, lebo Resolume je vypnutý.");
  await expect(resolume).toHaveText("Resolumevypnutý");
  await ours.click();
  await expect(wall).toContainText("Resolume je vypnutý, ťuknutím sa spustí.");
  expect(existsSync(join(idle.root, "started"))).toBe(false);
  await resolume.click();
  await expect(wall).toContainText("Resolume sa spúšťa");
  await expect(resolume).toHaveText("Resolumespúšťa sa");
  await expect(() => expect(existsSync(join(idle.root, "started"))).toBe(true)).toPass();
  await beside.evaluate(() => {
    const { beside } = window as unknown as { beside: { told: object } };
    Object.assign(beside.told, { shows: "resolume", resolume: true });
  });
  await expect(wall).toContainText("Čo robíš tu");
  await expect(resolume).toHaveText("Resolumevysiela");

  // Resolume still has the names of the wall.
  await beside.evaluate(() => {
    const { beside } = window as unknown as { beside: { told: object; obeys: boolean } };
    beside.obeys = false;
    Object.assign(beside.told, { shows: null, direct: true });
  });
  await expect(wall).toContainText("Stena berie Resolume priamo");
  await expect(ours).toBeDisabled();
  await expect(resolume).toBeEnabled();

  // Nobody takes the picture from there.
  await beside.evaluate(() => {
    const { beside } = window as unknown as { beside: { told: object } };
    Object.assign(beside.told, { shows: "resolume", direct: false, receivers: [0, 0] });
  });
  await expect(wall).toContainText("Stena si tento obraz ešte neberie");
  await beside.close();
  await expect(wall).toContainText("Prepínač nebeží.");
  expect(heard).toEqual([]);
});

test("Presenter writes its texts into Resolume as soon as that runs", async ({
  page,
  idle,
  site,
  context,
}) => {
  const heard = complaints(page);
  const wall = (id: string, host: string) => ({ id, label: id, host, port: 8090, isEnabled: false });
  const other = wall("bridge", "bridge-pc.lan");
  site.walls = [other];
  idle.configure(`[machine]\nname = "songs-pc"\naddresses = ["10.0.0.7"]\n[wall]\n`);
  idle.start();
  await drawing(idle);
  await page.goto(idle.url);
  // A second page speaks for the program that switches the wall: Resolume has just started.
  const beside = await context.newPage();
  await beside.goto(idle.url);
  await beside.evaluate(() => {
    const socket = new WebSocket(`ws://${location.host}/api/wall/ws`);
    const told = { shows: "resolume", receivers: [1, 1], resolume: true, direct: false, error: null };
    socket.onmessage = () => socket.send(JSON.stringify(told));
  });

  // Presenter does not know this computer: the operator is told what to do.
  const onTheWall = page.getByTestId("wall");
  const remark = onTheWall.getByText("Presenter doň neposiela texty.");
  await expect(remark).toBeVisible();
  await expect(page.getByTestId("state")).toContainText("Presenter neposiela texty do Resolume");

  // As soon as it does, nobody has to do anything there.
  const ours = wall("songs", "songs-pc.lan");
  site.walls = [other, { ...ours }];
  await expect.poll(() => site.walls[1], { timeout: 20_000 }).toEqual({ ...ours, isEnabled: true });
  await expect(remark).toBeHidden();
  expect(site.walls[0]).toEqual(wall("bridge", "bridge-pc.lan"));
  expect(heard).toEqual([]);
});

test("two pages of the operator show the same", async ({ page, idle, context }) => {
  const heard = complaints(page);
  idle.write("songs/900.toml", CAROL);
  idle.write("decks.toml", "6 = 900\n");
  idle.replay("0 deck 6\n");
  await drawing(idle);
  await page.goto(`${idle.url}/live`);
  const other = await context.newPage();
  const heardThere = complaints(other);
  // A tablet held sideways has all of it at once.
  await other.setViewportSize({ width: 1280, height: 800 });
  await other.goto(`${idle.url}/live`);
  await expect(other.getByRole("button", { name: "Hravo" })).toBeInViewport({ ratio: 1 });
  await expect(other.getByTestId("lines")).toBeInViewport({ ratio: 1 });
  await expect(other.getByTestId("lines").getByRole("button").first()).toContainText("ďalší");
  await page.getByTestId("lines").getByRole("button").first().click();
  await expect(other.locator(".line.on")).toHaveCount(1);
  await other.getByTestId("hide").click();
  await expect(page.getByTestId("hide")).toHaveAttribute("aria-pressed", "true");
  expect([...heard, ...heardThere]).toEqual([]);
});
