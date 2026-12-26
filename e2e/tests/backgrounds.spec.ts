import { expect, Page } from "@playwright/test";
import { complaints, drawing, test } from "./fixtures";
import { Service } from "./service";

const SONG = `# The song of the shepherds.
number = 900
title = "Koleda"
bpm = 120

[[main]]
number = 1
text = "Radujme sa!"
motion = []

# Calm, for the verses.
[[background]]
number = 1
loops = [{ file = "Snow - Slow.png" }]   # from the winter set
`;

/** A photo of one colour, as a file. A background can be a photo as well as a loop. */
async function photo(page: Page, colour: string): Promise<Buffer> {
  const url = await page.evaluate((colour) => {
    const canvas = Object.assign(document.createElement("canvas"), { width: 320, height: 180 });
    const context = canvas.getContext("2d")!;
    context.fillStyle = colour;
    context.fillRect(0, 0, 320, 180);
    return canvas.toDataURL("image/png");
  }, colour);
  return Buffer.from(url.split(",")[1], "base64");
}

async function start(page: Page, service: Service) {
  service.write("songs/900.toml", SONG);
  service.write("decks.toml", "6 = 900\n");
  service.write("loops/Snow - Slow.png", await photo(page, "#000050"));
  service.write("loops/winter/Fire - Fast.png", await photo(page, "#c00000"));
  service.write("loops/winter/Dust - Subtle.png", await photo(page, "#006000"));
  const folder = JSON.stringify(`${service.root}/loops`);
  service.configure(`[backgrounds]\nname = "BG"\nfolders = [${folder}]\n`);
  service.start();
  await drawing(service);
}

/** Red, green and blue in the upper left corner of the film, where no text stands. */
const corner = (page: Page) =>
  page.getByTestId("film").evaluate((film: HTMLCanvasElement) => {
    // From a copy: the browser complains about a canvas that is read again and again.
    const copy = Object.assign(document.createElement("canvas"), { width: 1, height: 1 });
    const context = copy.getContext("2d")!;
    context.drawImage(film, 5, 5, 1, 1, 0, 0, 1, 1);
    const at = context.getImageData(0, 0, 1, 1).data;
    return [at[0], at[1], at[2]];
  });

/** Waits until the corner of the film has nearly this colour. */
async function shows(page: Page, colour: number[]) {
  await expect(async () => {
    const seen = await corner(page);
    const off = seen.map((value, i) => Math.abs(value - colour[i]));
    expect(Math.max(...off), `${seen} is not ${colour}`).toBeLessThan(14);
  }).toPass();
}

const side = (page: Page, name: string) =>
  page.getByTestId("halves").getByRole("button", { name });
const tiles = (page: Page) => page.getByTestId("gallery").locator("[data-loop]");
const tile = (page: Page, name: string) => page.locator(`[data-loop="${name}"]`);
const layers = (page: Page) => page.getByTestId("layers").locator("li");

test("a background is chosen by looking, seen behind the text and saved", async ({
  page,
  idle,
}) => {
  const heard = complaints(page);
  await start(page, idle);
  await page.setViewportSize({ width: 1280, height: 900 });
  await page.goto(`${idle.url}/prepare/900`);
  await expect(page.getByTestId("film-state")).toHaveText("Bubon v ukážke je vymyslený.");
  await shows(page, [0, 0, 0]);

  // The background of the song as it is.
  await side(page, "Pozadia").click();
  await expect(page.getByTestId("backgrounds").getByRole("button")).toHaveText(/^1Snow1 obraz/);
  await shows(page, [0, 0, 80]);
  await expect(page.getByTestId("film-state")).toHaveText("Prvé sekundy pozadia.");
  await expect(page.getByTestId("saved")).toHaveText("Všetko je uložené.");

  // Another loop, found by its picture, its pace and its name.
  await layers(page).first().getByTestId("another-loop").click();
  await expect(tiles(page)).toHaveCount(3);
  await expect(page.getByTestId("found")).toHaveText("3 slučky z 3");
  const picture = tile(page, "Fire - Fast.png").locator("img");
  await expect(picture).toBeVisible();
  await expect
    .poll(() => picture.evaluate((image: HTMLImageElement) => image.naturalWidth))
    .toBe(320);
  await expect(tile(page, "Snow - Slow.png")).toHaveAttribute("aria-pressed", "true");
  await page.getByTestId("paces").getByRole("button", { name: "Rýchle" }).click();
  await expect(tiles(page)).toHaveCount(1);
  await expect(page.getByTestId("found")).toHaveText("1 slučka z 3");
  await tile(page, "Fire - Fast.png").click();
  await shows(page, [192, 0, 0]);
  await expect(page.getByTestId("saved")).toHaveText("Máš neuložené zmeny.");
  await page.getByTestId("paces").getByRole("button", { name: "Rýchle" }).click();
  await page.getByTestId("shades").getByRole("button", { name: "Zelené" }).click();
  await expect(tiles(page)).toHaveCount(1);
  await page.getByTestId("shades").getByRole("button", { name: "Zelené" }).click();

  // One more over it: half of its light.
  await page.getByTestId("loop-over").click();
  await page.getByTestId("search").fill("dust");
  await expect(tiles(page)).toHaveCount(1);
  await tile(page, "Dust - Subtle.png").click();
  await expect(layers(page)).toHaveCount(2);
  await shows(page, [192, 48, 0]);
  await layers(page).nth(1).getByTestId("light").fill("1");
  await expect(layers(page).nth(1)).toContainText("100 %");
  await shows(page, [192, 96, 0]);
  await page.getByTestId("close-gallery").click();
  await expect(page.getByTestId("gallery")).toHaveCount(0);

  // The lower loop jumps with the bass drum.
  const jolt = layers(page).first().getByTestId("jolt");
  await expect(jolt).toHaveValue("0");
  await jolt.fill("0.06");
  await expect(layers(page).first()).toContainText("6 %");

  // Behind the text.
  await side(page, "Texty").click();
  await shows(page, [0, 0, 0]);
  await page.getByTestId("behind").getByRole("button", { name: "1" }).click();
  await shows(page, [192, 96, 0]);

  // A second background of one loop.
  await side(page, "Pozadia").click();
  await page.getByTestId("new-background").click();
  await tile(page, "Snow - Slow.png").click();
  await expect(page.getByTestId("backgrounds").getByRole("button")).toHaveText([/^1Fire \+ Dust/, /^2Snow/]);
  await shows(page, [0, 0, 80]);

  expect(idle.read("songs/900.toml"), "it is not saved").toBe(SONG);
  await page.getByTestId("save").click();
  await expect(page.getByTestId("saved")).toHaveText("Všetko je uložené.");
  const file = idle.read("songs/900.toml");
  // The remark stays, and the texts are as they were.
  expect(file).toContain('# Calm, for the verses.\n[[background]]\nnumber = 1\n');
  expect(file).toContain('{ file = "Fire - Fast.png", pulse = 0.06 }');
  expect(file).toMatch(/\{ file = "Dust - Subtle.png", over = "screen"(, strength = 1(\.0)?)? \}/);
  expect(file).toMatch(/\[\[background\]\]\nnumber = 2\nloops = \[\s*\{ file = "Snow - Slow.png" \}/);
  expect(file.split("[[background]]")[0]).toBe(SONG.split("[[background]]")[0]);

  // Without its last loop a background is gone.
  await page.getByTestId("backgrounds").getByRole("button", { name: "Snow" }).click();
  await layers(page).getByTestId("loop-away").click();
  await expect(page.getByTestId("backgrounds").getByRole("button")).toHaveCount(1);
  await shows(page, [192, 96, 0]);
  expect(heard).toEqual([]);
});

test("a drawing is chosen like a loop, in the colours of the song", async ({ page, idle }) => {
  const heard = complaints(page);
  for (let i = 0; i < 40; i++) {
    idle.write(`loops/many/Lamp ${i}.png`, await photo(page, "#404040"));
  }
  const pictures: string[] = [];
  page.on("request", (request) => {
    if (request.url().includes("/drawings/")) pictures.push(request.url());
  });
  await start(page, idle);
  await page.setViewportSize({ width: 1280, height: 900 });
  await page.goto(`${idle.url}/prepare/900`);
  await side(page, "Pozadia").click();
  await layers(page).first().getByTestId("another-loop").click();
  const drawings = page.getByTestId("drawings").locator("[data-live]");
  await expect(drawings).toHaveCount(6);
  for (const image of await drawings.locator("img").all()) {
    await image.scrollIntoViewIfNeeded();
    await expect
      .poll(() => image.evaluate((image: HTMLImageElement) => image.naturalWidth))
      .toBe(320);
  }
  // However many loops there are, a drawing is seen whole.
  const wall = page.getByTestId("drawings");
  expect(
    await wall.evaluate((wall) => wall.scrollHeight - wall.clientHeight),
    "the drawings are cut off",
  ).toBeLessThanOrEqual(1);
  await shows(page, [0, 0, 80]);
  const aurora = page.locator('[data-live="aurora"]');
  await aurora.click();
  await expect(aurora).toHaveAttribute("aria-pressed", "true");
  await expect(layers(page).first()).toContainText("Polárna žiara");
  // It answers the drums by itself.
  await expect(page.getByTestId("jolt")).toHaveCount(0);
  await expect(page.getByTestId("backgrounds").getByRole("button")).toHaveText(/^1Polárna žiara1 obraz/);

  // The colours of the song come into the drawing.
  /** How red and how blue the whole film is. */
  const light = () =>
    page.getByTestId("film").evaluate((film: HTMLCanvasElement) => {
      const copy = Object.assign(document.createElement("canvas"), { width: 32, height: 18 });
      const context = copy.getContext("2d")!;
      context.drawImage(film, 0, 0, 32, 18);
      const points = context.getImageData(0, 0, 32, 18).data;
      const sum = (part: number) => points.filter((_, i) => i % 4 === part).reduce((a, b) => a + b, 0);
      return { red: sum(0), blue: sum(2) };
    });
  await side(page, "Vzhľad").click();
  for (const property of ["glow", "accent"]) {
    await page.getByTestId(property).locator("input").fill("#0000ff");
  }
  await side(page, "Pozadia").click();
  await expect(async () => {
    const { red, blue } = await light();
    expect(blue).toBeGreaterThan(2000);
    expect(red * 10).toBeLessThan(blue);
  }).toPass();
  await layers(page).first().getByTestId("another-loop").click();
  await expect.poll(() => pictures.filter((url) => url.includes("light=%230000ff")).length).toBe(6);

  // A loop over it, as over another loop.
  await page.getByTestId("loop-over").click();
  await tile(page, "Dust - Subtle.png").click();
  await expect(layers(page)).toHaveCount(2);
  await page.getByTestId("save").click();
  await expect(page.getByTestId("saved")).toHaveText("Všetko je uložené.");
  expect(idle.read("songs/900.toml")).toMatch(
    /loops = \[\s*\{ live = "aurora" \},\s*\{ file = "Dust - Subtle.png", over = "screen", strength = 0.5 \},?\s*\]/,
  );
  expect(heard).toEqual([]);
});

test("a loop that is not there is told", async ({ page, idle }) => {
  const heard = complaints(page);
  await start(page, idle);
  idle.write("songs/900.toml", SONG.replace("Snow - Slow", "Lost - Slow"));
  await page.goto(`${idle.url}/prepare/900`);
  await side(page, "Pozadia").click();
  await expect(layers(page).first()).toContainText(
    "Tento súbor v priečinkoch nie je, na stene bude chýbať.",
  );
  await shows(page, [0, 0, 0]);
  expect(heard).toEqual([]);
});
