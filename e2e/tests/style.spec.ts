import { expect, Page } from "@playwright/test";
import { complaints, drawing, test } from "./fixtures";
import { Service } from "./service";

const song = (number: number, title: string, more: string) => `number = ${number}
title = "${title}"
bpm = 120
motion = []
${more}
`;

/** One song has the look of the event, the other one a font and a colour of its own, and a phrase
 * with yet another colour. */
const PLAIN = song(900, "Koleda", `[[main]]\nnumber = 1\ntext = "Radujme sa!"`);
const OWN = song(
  901,
  "Hviezda",
  `[style]
font = "Big Shoulders"
weight = 900
colour = "#0000ff"   # the night
glow = "#0000ff"

[[main]]
number = 1
text = "Narodil sa Kristus Pán"

[[main]]
number = 2
text = "Radujme sa, veseľme sa!"
lock = { colour = "#00ff00", glow = "#00ff00" }`,
);

async function start(page: Page, service: Service) {
  service.write("songs/900.toml", PLAIN);
  service.write("songs/901.toml", OWN);
  service.start();
  await drawing(service);
}

/** The colour that most of the light of each picture has. */
const lights = (page: Page) =>
  page.getByTestId("posters").evaluate(async (wall) => {
    const posters = [...wall.querySelectorAll<HTMLElement>("[data-testid=poster]")];
    const all = posters.map(async (poster) => {
      const image = new Image();
      image.src = poster.style.backgroundImage.slice(5, -2);
      await image.decode();
      // The same part of the sheet that the style sheet cuts out.
      const part = (text: string, whole: number, size: number) =>
        (parseFloat(text) / 100) * (whole - size);
      const [across, down] = poster.style.backgroundSize.split(" ").map((s) => parseFloat(s) / 100);
      const [width, height] = [image.width / across, image.height / down];
      const [left, top] = poster.style.backgroundPosition.split(" ");
      const canvas = Object.assign(document.createElement("canvas"), { width, height });
      const context = canvas.getContext("2d", { willReadFrequently: true })!;
      context.drawImage(
        image,
        part(left, image.width, width),
        part(top, image.height, height),
        width,
        height,
        0,
        0,
        width,
        height,
      );
      const light = [0, 0, 0];
      context.getImageData(0, 0, width, height).data.forEach((value, i) => {
        if (i % 4 < 3) light[i % 4] += value;
      });
      const most = Math.max(...light);
      if (most === 0) return "dark";
      return ["red", "green", "blue"].filter((_, i) => light[i] > most / 2).join("+");
    });
    return Promise.all(all);
  });

const show = (page: Page, expected: string[]) =>
  expect(async () => expect(await lights(page)).toEqual(expected)).toPass();
const row = (page: Page, name: string) => page.getByTestId(name);

test("the style of the event is changed once for all songs", async ({ page, idle }) => {
  const heard = complaints(page);
  await start(page, idle);
  await page.setViewportSize({ width: 1280, height: 900 });
  await page.goto(`${idle.url}/prepare`);
  await page.getByRole("link", { name: "Štýl akcie" }).click();
  await expect(page).toHaveURL(`${idle.url}/prepare/style`);
  await expect(page.getByTestId("posters-state")).toHaveText(
    "Takto budú skladby vyzerať na stene.",
  );
  const names = page.getByTestId("posters").locator("figcaption");
  await expect(names).toHaveText([
    "900 Koleda",
    "901 Hviezda",
    "901 Hviezda · vlastný vzhľad",
  ]);

  // A change reaches the song that says nothing else, and the page says which one does not.
  await row(page, "colour").locator("input").fill("#ff0000");
  await row(page, "glow").locator("input").fill("#ff0000");
  await show(page, ["red", "blue", "green"]);
  await expect(row(page, "colour").getByTestId("reach")).toHaveText("Niečo vlastné tu má 901.");
  await expect(row(page, "size").getByTestId("reach")).toHaveText(
    "Platí vo všetkých skladbách, žiadna nemá vlastné.",
  );
  for (const name of ["colour", "glow"]) {
    await row(page, name).getByTestId("turn").click();
  }
  await show(page, ["red", "red", "red"]);
  await expect(row(page, "colour").getByTestId("reach")).toHaveText(
    "Platí v každej fráze každej skladby.",
  );

  // The font is seen in its own letters, and nothing is saved yet.
  const fonts = page.getByTestId("fonts").getByRole("button");
  await expect(fonts).toHaveCount(4);
  await fonts.filter({ hasText: "najhrubšie" }).click();
  const isThere = page.evaluate(async () => {
    const faces = await document.fonts.ready;
    return [...faces].map((face) => face.status);
  });
  expect(await isThere).toEqual(["loaded", "loaded"]);
  await expect(page.getByTestId("saved")).toHaveText("Máš neuložené zmeny.");

  await page.getByTestId("save").click();
  await expect(page.getByTestId("saved")).toHaveText("Všetko je uložené.");
  const written = idle.read("themes/event.toml");
  expect(written).toContain('everywhere = ["colour", "glow"]');
  expect(written).toContain('font = "Big Shoulders"\nweight = 900.0');
  expect(written).toContain('colour = "#ff0000"');
  // The songs are as they were.
  expect([idle.read("songs/900.toml"), idle.read("songs/901.toml")]).toEqual([PLAIN, OWN]);

  // Turned off again, every song has its own look back.
  for (const name of ["colour", "glow"]) {
    await row(page, name).getByTestId("turn").click();
  }
  await show(page, ["red", "blue", "green"]);
  page.once("dialog", (dialog) => dialog.accept());
  await page.getByTestId("back").click();
  await show(page, ["red", "red", "red"]);

  // The version before was the one that comes with wall-songs.
  await page.getByTestId("before").click();
  await expect(page.getByTestId("saved")).toHaveText(/predošlá verzia/);
  await expect(row(page, "colour").locator("input")).toHaveValue("#fff4dc");
  await page.getByTestId("save").click();
  await expect(page.getByTestId("saved")).toHaveText("Všetko je uložené.");
  expect(idle.read("themes/event.toml")).not.toContain("everywhere");
  expect(heard).toEqual([]);
});

test("a style that somebody else has changed is not written over", async ({ page, idle }) => {
  const heard = complaints(page);
  await start(page, idle);
  await page.setViewportSize({ width: 390, height: 844 });
  await page.goto(`${idle.url}/prepare/style`);
  await show(page, ["red+green+blue", "blue", "green"]);
  const wide = () => page.evaluate(() => document.documentElement.scrollWidth);
  expect(await wide(), "nothing is wider than a phone").toBe(390);
  await row(page, "capitals").getByRole("button", { name: "Ako je napísané" }).click();
  // Also the last row is changed with the songs in sight.
  await expect(page.getByTestId("poster").first()).toBeInViewport({ ratio: 1 });
  idle.write(
    "themes/event.toml",
    `name = "Vianoce"\n[style]\nfont = "Anton"\nweight = 400\nsize = 1\ncapitals = true\ncolour = "#ffffff"\nglow = "#0000ff"\n`,
  );
  await page.getByTestId("save").click();
  await expect(page.getByTestId("trouble")).toContainText("Štýl medzitým zmenil niekto iný.");
  page.once("dialog", (dialog) => dialog.accept());
  await page.getByRole("button", { name: "Načítať znova" }).click();
  await expect(page.getByTestId("trouble")).toHaveCount(0);
  await expect(row(page, "glow").locator("input")).toHaveValue("#0000ff");
  await expect(page.getByTestId("saved")).toHaveText("Všetko je uložené.");
  // The refusal is told twice, by the answer and by the browser, and nothing else is.
  expect(heard).toEqual([
    `409 ${idle.url}/api/prepare/style`,
    expect.stringContaining("status of 409"),
  ]);
});

/** The colour that most of the light of the film has. */
const shines = (page: Page, expected: string) =>
  expect(async () => {
    const light = await page.getByTestId("film").evaluate((film: HTMLCanvasElement) => {
      const { width, height } = film;
      // The browser complains when the canvas of the page itself is read again and again.
      const canvas = Object.assign(document.createElement("canvas"), { width, height });
      const context = canvas.getContext("2d", { willReadFrequently: true })!;
      context.drawImage(film, 0, 0);
      const { data } = context.getImageData(0, 0, width, height);
      const light = [0, 0, 0];
      data.forEach((value, i) => {
        if (i % 4 < 3) light[i % 4] += value;
      });
      const most = Math.max(...light);
      if (most === 0) return "dark";
      return ["red", "green", "blue"].filter((_, i) => light[i] > most / 2).join("+");
    });
    expect(light).toBe(expected);
  }).toPass();
const look = (page: Page) =>
  page.getByTestId("halves").getByRole("button", { name: "Vzhľad" }).click();
const reach = (page: Page, name: string) => row(page, name).getByTestId("reach");
const turn = (page: Page, name: string) => row(page, name).getByTestId("turn");

test("one song gets a look of its own and gives it back", async ({ page, idle }) => {
  const heard = complaints(page);
  await start(page, idle);
  await page.setViewportSize({ width: 1280, height: 900 });
  await page.goto(`${idle.url}/prepare/901`);
  await look(page);
  await shines(page, "blue");
  await expect(reach(page, "colour")).toHaveText(
    "Platí v celej skladbe, len fráza 2 má vlastné.",
  );
  await expect(reach(page, "font")).toHaveText("Platí v celej skladbe.");
  await expect(turn(page, "colour")).toHaveAttribute("aria-pressed", "false");
  await expect(turn(page, "size")).toHaveAttribute("aria-pressed", "true");

  // A change is seen in the film, also in that of another phrase, if that one has none of its own.
  for (const name of ["colour", "glow"]) {
    await row(page, name).locator("input").fill("#ff0000");
  }
  await shines(page, "red");
  const phrases = page.getByTestId("phrases").getByRole("button");
  await phrases.filter({ hasText: "veseľme sa" }).click();
  await shines(page, "green");
  await row(page, "size").locator("input").fill("0.8");
  await expect(turn(page, "size")).toHaveAttribute("aria-pressed", "false");
  await expect(page.getByTestId("saved")).toHaveText("Máš neuložené zmeny.");
  expect(idle.read("songs/901.toml")).toBe(OWN);
  await page.getByTestId("save").click();
  await expect(page.getByTestId("saved")).toHaveText("Všetko je uložené.");
  const red = OWN.replace('colour = "#0000ff"', 'colour = "#ff0000"')
    .replace('glow = "#0000ff"\n', 'glow = "#ff0000"\nsize = 0.8\n');
  expect(idle.read("songs/901.toml")).toBe(red);

  // Given back, it is that of the event, and the file does not say it any more.
  await turn(page, "colour").click();
  await expect(row(page, "colour").locator("input")).toHaveValue("#fff4dc");
  await page.getByTestId("save").click();
  await expect(page.getByTestId("saved")).toHaveText("Všetko je uložené.");
  const back = idle.read("songs/901.toml");
  expect(back).not.toContain('colour = "#ff0000"');
  expect(back).toContain("# the night");
  await expect(turn(page, "colour")).toHaveAttribute("aria-pressed", "true");
  expect(heard).toEqual([]);
});

test("what the event holds cannot be changed in a song", async ({ page, idle }) => {
  const heard = complaints(page);
  idle.write(
    "themes/event.toml",
    `name = "Vianoce"\neverywhere = ["colour", "glow"]\n[style]\nfont = "Anton"\nweight = 400\nsize = 1\ncapitals = true\ncolour = "#ff0000"\nglow = "#ff0000"\n`,
  );
  await start(page, idle);
  await page.setViewportSize({ width: 390, height: 844 });
  await page.goto(`${idle.url}/prepare/901`);
  await look(page);
  await shines(page, "red");
  await expect(reach(page, "colour")).toHaveText(
    "Štýl akcie to drží rovnaké vo všetkých skladbách.",
  );
  await expect(turn(page, "colour")).toBeDisabled();
  const held = row(page, "colour").locator("input");
  expect(await held.evaluate((input) => input.closest("[inert]") !== null)).toBe(true);
  await expect(turn(page, "font")).toBeEnabled();
  const wide = () => page.evaluate(() => document.documentElement.scrollWidth);
  expect(await wide(), "nothing is wider than a phone").toBe(390);
  // Also the last row is changed with the film in sight.
  await row(page, "capitals").getByRole("button", { name: "Ako je napísané" }).click();
  await expect(page.getByTestId("film")).toBeInViewport({ ratio: 1 });
  expect(heard).toEqual([]);
});
